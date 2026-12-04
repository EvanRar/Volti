//! Adaptive single-thread refresh scheduler with per-device failure backoff & display-off pause.

use std::collections::HashMap;
use std::time::{Duration, Instant};
use volt_model::{ConnectionState, DeviceSnapshot, RefreshPolicy};

const MIN_WAIT_MS: u32 = 1_000;
const MAX_WAIT_MS: u32 = 300_000;
const DISPLAY_OFF_SLEEP_MS: u32 = 60_000;

#[derive(Debug, Clone)]
struct ScheduleEntry {
    next_due: Instant,
    consecutive_failures: u32,
}

#[derive(Debug)]
pub struct AdaptiveScheduler {
    entries: HashMap<String, ScheduleEntry>,
    default_interval: Duration,
    pause_on_display_off: bool,
    display_is_off: bool,
    global_next_due: Instant,
}

impl Default for AdaptiveScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptiveScheduler {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            entries: HashMap::new(),
            default_interval: Duration::from_secs(60),
            pause_on_display_off: true,
            display_is_off: false,
            global_next_due: now + Duration::from_secs(60),
        }
    }

    pub fn set_display_policy(&mut self, pause_on_display_off: bool, display_is_off: bool) {
        self.pause_on_display_off = pause_on_display_off;
        self.display_is_off = display_is_off;
    }

    pub fn is_paused(&self) -> bool {
        self.pause_on_display_off && self.display_is_off
    }

    /// Recomputes per-device due times after a poll batch finishes.
    pub fn update_after_poll(
        &mut self,
        now: Instant,
        devices: &[DeviceSnapshot],
        policies: &HashMap<String, RefreshPolicy>,
    ) {
        if devices.is_empty() {
            self.global_next_due = now + Duration::from_secs(45);
            return;
        }

        let mut earliest = Duration::from_secs(300);
        for dev in devices {
            let policy = policies.get(&dev.id).copied().unwrap_or(dev.refresh_policy);
            let base_secs = policy.effective_seconds(dev).unwrap_or(120);
            let entry = self.entries.entry(dev.id.clone()).or_insert(ScheduleEntry {
                next_due: now + Duration::from_secs(base_secs as u64),
                consecutive_failures: 0,
            });

            if dev.connection_state == ConnectionState::Stale {
                entry.consecutive_failures = (entry.consecutive_failures + 1).min(5);
                let backoff = (base_secs as u64)
                    .saturating_mul(1u64 << entry.consecutive_failures.min(3))
                    .min(45);
                entry.next_due = now + Duration::from_secs(backoff);
            } else {
                entry.consecutive_failures = 0;
                entry.next_due = now + Duration::from_secs(base_secs as u64);
            }

            let dur = entry.next_due.saturating_duration_since(now);
            if dur < earliest {
                earliest = dur;
            }
        }
        self.default_interval = earliest.clamp(Duration::from_secs(5), Duration::from_secs(300));
        self.global_next_due = now + self.default_interval;
    }

    /// Marks an immediate wake/rescan due right away.
    pub fn trigger_now(&mut self, now: Instant) {
        self.global_next_due = now;
        for e in self.entries.values_mut() {
            e.next_due = now;
        }
    }

    /// Returns wait duration in milliseconds for `WaitForSingleObject(wake_event, wait_ms)`.
    pub fn next_wait_ms(&self, now: Instant) -> u32 {
        if self.is_paused() {
            return DISPLAY_OFF_SLEEP_MS;
        }
        let earliest = self
            .entries
            .values()
            .map(|e| e.next_due)
            .min()
            .unwrap_or(self.global_next_due)
            .min(self.global_next_due);
        let ms = earliest
            .saturating_duration_since(now)
            .as_millis()
            .min(u128::from(MAX_WAIT_MS)) as u32;
        ms.max(MIN_WAIT_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use volt_model::{
        BatteryLevel, ConnectionKind, DeviceKind, EnduranceEstimate, PowerState,
    };

    fn mk_dev(id: &str, pct: u8, power: PowerState) -> DeviceSnapshot {
        DeviceSnapshot {
            id: id.to_string(),
            name: id.to_string(),
            kind: DeviceKind::Gamepad,
            connection: ConnectionKind::XboxGip,
            connection_state: ConnectionState::Online,
            battery: BatteryLevel::Known(pct),
            power_state: power,
            endurance: EnduranceEstimate::Estimating,
            low_threshold: 20,
            critical_threshold: 10,
            urgent_threshold: 4,
            refresh_policy: RefreshPolicy::Adaptive,
            refresh_interval_label: "自适应".to_string(),
            protocol_label: "Xbox One (GIP)".to_string(),
            notify_on_full: true,
            show_in_widget: true,
        }
    }

    #[test]
    fn adaptive_scheduler_shortens_wait_when_battery_is_low_and_pauses_on_display_off() {
        let mut sched = AdaptiveScheduler::new();
        let t0 = Instant::now();
        let dev_normal = mk_dev("pad", 85, PowerState::Discharging);
        sched.update_after_poll(t0, &[dev_normal], &HashMap::new());
        assert_eq!(sched.next_wait_ms(t0), 30_000);

        let dev_urgent = mk_dev("pad", 3, PowerState::Discharging);
        sched.update_after_poll(t0, &[dev_urgent], &HashMap::new());
        assert_eq!(sched.next_wait_ms(t0), 15_000);

        let mut dev_stale = mk_dev("pad", 85, PowerState::Discharging);
        dev_stale.connection_state = ConnectionState::Stale;
        for _ in 0..4 {
            sched.update_after_poll(t0, &[dev_stale.clone()], &HashMap::new());
        }
        assert!(sched.next_wait_ms(t0) <= 45_000);

        sched.set_display_policy(true, true);
        assert_eq!(sched.next_wait_ms(t0), DISPLAY_OFF_SLEEP_MS);
    }
}
