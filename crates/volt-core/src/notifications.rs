//! Smart Do-Not-Disturb detection (`SHQueryUserNotificationState`), hysteresis thresholds,
//! charging-cycle full-notification dedup, and deferred notification queue.

use std::collections::{HashMap, VecDeque};
use volt_model::{BatteryLevel, ConnectionState, DeviceSnapshot, DndState, PowerState};
use windows::Win32::UI::Shell::{
    QUNS_ACCEPTS_NOTIFICATIONS, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Low(u8),
    Critical(u8),
    Urgent(u8),
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEvent {
    pub device_id: String,
    pub device_name: String,
    pub kind: NotificationKind,
}

#[derive(Debug, Default)]
struct DeviceNotifyState {
    low_sent: bool,
    critical_sent: bool,
    urgent_sent: bool,
    full_sent_this_cycle: bool,
    was_charging: bool,
}

/// Queries Windows shell notification state to detect fullscreen D3D games, focus mode, or presentations.
pub fn detect_smart_dnd() -> DndState {
    let Ok(state) = (unsafe { SHQueryUserNotificationState() }) else {
        return DndState::Inactive;
    };
    if state == QUNS_RUNNING_D3D_FULL_SCREEN {
        DndState::FullscreenGame
    } else if state == QUNS_PRESENTATION_MODE || state == QUNS_BUSY {
        DndState::Presentation
    } else if state == QUNS_QUIET_TIME {
        DndState::FocusSession
    } else if state == QUNS_ACCEPTS_NOTIFICATIONS {
        DndState::Inactive
    } else {
        DndState::Inactive
    }
}

#[derive(Debug, Default)]
pub struct NotificationEngine {
    states: HashMap<String, DeviceNotifyState>,
    deferred: VecDeque<NotificationEvent>,
}

impl NotificationEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn evaluate(
        &mut self,
        devices: &[DeviceSnapshot],
        notifications_enabled: bool,
        smart_dnd_enabled: bool,
        dnd_state: DndState,
    ) -> Vec<NotificationEvent> {
        if !notifications_enabled {
            return Vec::new();
        }

        let dnd_active = smart_dnd_enabled && dnd_state != DndState::Inactive;
        let mut ready = Vec::new();

        // Flush deferred notifications once DND clears.
        if !dnd_active {
            while let Some(ev) = self.deferred.pop_front() {
                ready.push(ev);
            }
        }

        for dev in devices {
            if dev.connection_state == ConnectionState::Offline {
                continue;
            }
            let st = self.states.entry(dev.id.clone()).or_default();

            // Full notification once per charging cycle.
            if dev.power_state == PowerState::Charging {
                st.was_charging = true;
                // Re-arm low/critical/urgent when charger is plugged in.
                st.low_sent = false;
                st.critical_sent = false;
                st.urgent_sent = false;
            }

            if let BatteryLevel::Known(pct) = dev.battery {
                if dev.power_state == PowerState::Full || (st.was_charging && pct >= 99) {
                    if dev.notify_on_full && !st.full_sent_this_cycle {
                        st.full_sent_this_cycle = true;
                        let ev = NotificationEvent {
                            device_id: dev.id.clone(),
                            device_name: dev.name.clone(),
                            kind: NotificationKind::Full,
                        };
                        Self::push_or_defer(&mut self.deferred, ev, dnd_active, false, &mut ready);
                    }
                } else if pct <= 90 && dev.power_state == PowerState::Discharging {
                    st.was_charging = false;
                    st.full_sent_this_cycle = false;
                }

                if dev.power_state != PowerState::Charging {
                    let urgent_th = dev.urgent_threshold.max(1);
                    let crit_th = dev.critical_threshold;
                    let low_th = dev.low_threshold;

                    // Hysteresis re-arm (+5% above threshold).
                    if pct > urgent_th.saturating_add(5) {
                        st.urgent_sent = false;
                    }
                    if crit_th > 0 && pct > crit_th.saturating_add(5) {
                        st.critical_sent = false;
                    }
                    if low_th > 0 && pct > low_th.saturating_add(5) {
                        st.low_sent = false;
                    }

                    if pct <= urgent_th && !st.urgent_sent {
                        st.urgent_sent = true;
                        st.critical_sent = true;
                        st.low_sent = true;
                        let ev = NotificationEvent {
                            device_id: dev.id.clone(),
                            device_name: dev.name.clone(),
                            kind: NotificationKind::Urgent(pct),
                        };
                        // Urgent alerts bypass Smart DND!
                        Self::push_or_defer(&mut self.deferred, ev, dnd_active, true, &mut ready);
                    } else if crit_th > 0 && pct <= crit_th && !st.critical_sent {
                        st.critical_sent = true;
                        st.low_sent = true;
                        let ev = NotificationEvent {
                            device_id: dev.id.clone(),
                            device_name: dev.name.clone(),
                            kind: NotificationKind::Critical(pct),
                        };
                        Self::push_or_defer(&mut self.deferred, ev, dnd_active, false, &mut ready);
                    } else if low_th > 0 && pct <= low_th && !st.low_sent {
                        st.low_sent = true;
                        let ev = NotificationEvent {
                            device_id: dev.id.clone(),
                            device_name: dev.name.clone(),
                            kind: NotificationKind::Low(pct),
                        };
                        Self::push_or_defer(&mut self.deferred, ev, dnd_active, false, &mut ready);
                    }
                }
            }
        }

        ready
    }

    fn push_or_defer(
        deferred: &mut VecDeque<NotificationEvent>,
        ev: NotificationEvent,
        dnd_active: bool,
        is_urgent: bool,
        ready: &mut Vec<NotificationEvent>,
    ) {
        if dnd_active && !is_urgent {
            if deferred.len() >= 16 {
                deferred.pop_front();
            }
            deferred.push_back(ev);
        } else {
            ready.push(ev);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use volt_model::{ConnectionKind, DeviceKind, EnduranceEstimate, RefreshPolicy};

    fn mk_dev(pct: u8, power: PowerState) -> DeviceSnapshot {
        DeviceSnapshot {
            id: "pad".to_string(),
            name: "GameSir G7 Pro".to_string(),
            kind: DeviceKind::Gamepad,
            connection: ConnectionKind::Dongle24G,
            connection_state: ConnectionState::Online,
            battery: BatteryLevel::Known(pct),
            power_state: power,
            endurance: EnduranceEstimate::ExactHours(2),
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Adaptive,
            refresh_interval_label: "自适应".to_string(),
            protocol_label: "GameSir G7 Pro HID".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        }
    }

    #[test]
    fn smart_dnd_defers_low_until_inactive_but_allows_urgent() {
        let mut eng = NotificationEngine::new();
        let low = mk_dev(18, PowerState::Discharging);
        let evs = eng.evaluate(&[low.clone()], true, true, DndState::FullscreenGame);
        assert!(evs.is_empty());

        let urgent = mk_dev(4, PowerState::Discharging);
        let evs_u = eng.evaluate(&[urgent], true, true, DndState::FullscreenGame);
        assert_eq!(evs_u.len(), 1);
        assert_eq!(evs_u[0].kind, NotificationKind::Urgent(4));

        // Exiting fullscreen flushes deferred Low alert.
        let evs_flush = eng.evaluate(&[low], true, true, DndState::Inactive);
        assert_eq!(evs_flush.len(), 1);
        assert_eq!(evs_flush[0].kind, NotificationKind::Low(18));
    }

    #[test]
    fn full_charge_notifies_once_per_cycle_and_hysteresis_prevents_flicker() {
        let mut eng = NotificationEngine::new();
        let mut d = mk_dev(95, PowerState::Charging);
        assert!(eng.evaluate(&[d.clone()], true, false, DndState::Inactive).is_empty());

        d.battery = BatteryLevel::Known(100);
        d.power_state = PowerState::Full;
        let full1 = eng.evaluate(&[d.clone()], true, false, DndState::Inactive);
        assert_eq!(full1.len(), 1);
        assert_eq!(full1[0].kind, NotificationKind::Full);

        // Repeated full poll in same cycle does not spam.
        assert!(eng.evaluate(&[d], true, false, DndState::Inactive).is_empty());

        // Hysteresis: 19% triggers Low once; rising to 22% stays armed; 26% re-arms.
        let d19 = mk_dev(19, PowerState::Discharging);
        assert_eq!(eng.evaluate(&[d19.clone()], true, false, DndState::Inactive).len(), 1);
        assert!(eng.evaluate(&[mk_dev(22, PowerState::Discharging)], true, false, DndState::Inactive).is_empty());
        assert!(eng.evaluate(&[d19.clone()], true, false, DndState::Inactive).is_empty());
        assert!(eng.evaluate(&[mk_dev(26, PowerState::Discharging)], true, false, DndState::Inactive).is_empty());
        assert_eq!(eng.evaluate(&[d19], true, false, DndState::Inactive).len(), 1);
    }
}
