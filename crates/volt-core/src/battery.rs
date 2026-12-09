//! Transition-based remaining endurance estimator with sleep-aware active time,
//! startup edge-truncation immunity, charging-safe learned rates, and cross-session anchors.

use std::collections::HashMap;
use volt_model::{EnduranceEstimate, PowerState};

const MIN_RATE_PCT_PER_HR: f32 = 0.05;
const MAX_RATE_PCT_PER_HR: f32 = 40.0;

#[derive(Debug, Clone)]
struct DeviceTrack {
    /// Long-term learned drain rate (%/hr); preserved across charging cycles & restarts.
    learned_rate_pct_per_hr: f32,
    /// Current discharging session drain rate (%/hr).
    session_rate_pct_per_hr: f32,
    last_power: PowerState,
    last_online_mono: Option<u64>,
    active_secs: u64,
    session_start_pct: Option<u8>,
    session_start_active_secs: u64,
    first_drop_pct: Option<u8>,
    first_drop_active_secs: u64,
    last_pct: Option<u8>,
    anchor_unix_secs: u64,
    anchor_pct: Option<u8>,
}

impl Default for DeviceTrack {
    fn default() -> Self {
        Self {
            learned_rate_pct_per_hr: 0.0,
            session_rate_pct_per_hr: 0.0,
            last_power: PowerState::Unknown,
            last_online_mono: None,
            active_secs: 0,
            session_start_pct: None,
            session_start_active_secs: 0,
            first_drop_pct: None,
            first_drop_active_secs: 0,
            last_pct: None,
            anchor_unix_secs: 0,
            anchor_pct: None,
        }
    }
}

impl DeviceTrack {
    fn new() -> Self {
        Self::default()
    }

    fn reset_session(&mut self) {
        self.session_rate_pct_per_hr = 0.0;
        self.last_online_mono = None;
        self.active_secs = 0;
        self.session_start_pct = None;
        self.session_start_active_secs = 0;
        self.first_drop_pct = None;
        self.first_drop_active_secs = 0;
        self.last_pct = None;
        self.anchor_unix_secs = 0;
        self.anchor_pct = None;
    }

    fn blend_learned_rate(&mut self, new_rate: f32) {
        if !(MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&new_rate) {
            return;
        }
        if self.learned_rate_pct_per_hr <= 0.0 {
            self.learned_rate_pct_per_hr = new_rate;
        } else {
            self.learned_rate_pct_per_hr =
                (self.learned_rate_pct_per_hr * 0.75 + new_rate * 0.25).clamp(MIN_RATE_PCT_PER_HR, MAX_RATE_PCT_PER_HR);
        }
    }

    fn effective_rate(&self) -> Option<f32> {
        let has_learned = (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&self.learned_rate_pct_per_hr);
        let has_session = (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&self.session_rate_pct_per_hr);
        match (has_learned, has_session) {
            (true, true) => Some(self.learned_rate_pct_per_hr * 0.65 + self.session_rate_pct_per_hr * 0.35),
            (true, false) => Some(self.learned_rate_pct_per_hr),
            (false, true) => Some(self.session_rate_pct_per_hr),
            (false, false) => None,
        }
    }
}

/// Tracks battery transitions per `device_id` and estimates remaining endurance.
#[derive(Debug, Default)]
pub struct EnduranceTracker {
    devices: HashMap<String, DeviceTrack>,
}

impl EnduranceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seeds a persisted historical drain rate (`%/hr`) before live transitions arrive.
    pub fn seed_rate(&mut self, device_id: &str, rate_pct_per_hr: f32) {
        if !(MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&rate_pct_per_hr) {
            return;
        }
        let track = self
            .devices
            .entry(device_id.to_string())
            .or_insert_with(DeviceTrack::new);
        if track.learned_rate_pct_per_hr <= 0.0 {
            track.learned_rate_pct_per_hr = rate_pct_per_hr;
        }
    }

    /// Restores a persisted cross-restart discharging anchor if the session has not started yet.
    pub fn seed_anchor(
        &mut self,
        device_id: &str,
        anchor_unix: u64,
        anchor_pct: u8,
        active_secs: u64,
    ) {
        if anchor_unix == 0 || anchor_pct > 100 {
            return;
        }
        let track = self
            .devices
            .entry(device_id.to_string())
            .or_insert_with(DeviceTrack::new);
        if track.session_start_pct.is_none() && track.anchor_pct.is_none() {
            track.anchor_unix_secs = anchor_unix;
            track.anchor_pct = Some(anchor_pct);
            track.active_secs = active_secs;
        }
    }

    pub fn learned_rate(&self, device_id: &str) -> Option<f32> {
        self.devices
            .get(device_id)
            .map(|t| t.learned_rate_pct_per_hr)
            .filter(|&rate| (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&rate))
    }

    pub fn anchor_snapshot(&self, device_id: &str) -> Option<(u64, u8, u64)> {
        let track = self.devices.get(device_id)?;
        if matches!(track.last_power, PowerState::Charging | PowerState::Full) {
            return None;
        }
        let pct = track.anchor_pct?;
        if track.anchor_unix_secs == 0 {
            return None;
        }
        Some((track.anchor_unix_secs, pct, track.active_secs))
    }

    /// Records an observation and returns a smoothed remaining endurance estimate.
    pub fn record(
        &mut self,
        device_id: &str,
        now_mono_secs: u64,
        now_unix_secs: u64,
        pct: Option<u8>,
        power_state: PowerState,
        is_online_active: bool,
    ) -> EnduranceEstimate {
        let track = self
            .devices
            .entry(device_id.to_string())
            .or_insert_with(DeviceTrack::new);

        if power_state == PowerState::Charging {
            track.reset_session();
            track.last_power = PowerState::Charging;
            return EnduranceEstimate::Charging;
        }

        if power_state == PowerState::Full {
            track.reset_session();
            track.last_power = PowerState::Full;
            return EnduranceEstimate::Full;
        }

        let Some(pct) = pct.map(|p| p.min(100)) else {
            track.last_online_mono = None;
            return EnduranceEstimate::Unavailable;
        };

        if !is_online_active {
            // Pause active discharge clock while peripheral sleeps or is temporarily stale.
            track.last_online_mono = None;
            return match track.effective_rate() {
                Some(rate) => hours_to_estimate(pct, rate),
                None => EnduranceEstimate::Estimating,
            };
        }

        // Reset session counters when unplugging from charger/full or when battery jumps noticeably upward.
        if matches!(track.last_power, PowerState::Charging | PowerState::Full) {
            track.reset_session();
        } else if let Some(prev) = track.last_pct
            && pct >= prev.saturating_add(4)
        {
            track.reset_session();
        }
        track.last_power = power_state;

        if let Some(prev_mono) = track.last_online_mono {
            track.active_secs = track
                .active_secs
                .saturating_add(now_mono_secs.saturating_sub(prev_mono).min(300));
        }
        track.last_online_mono = Some(now_mono_secs);

        if track.session_start_pct.is_none() {
            let mut preserved_anchor = false;
            if let Some(a_pct) = track.anchor_pct
                && track.anchor_unix_secs > 0
                && a_pct >= pct
            {
                let drop = a_pct - pct;
                if drop <= 40 {
                    if drop > 0 {
                        let elapsed_unix = now_unix_secs.saturating_sub(track.anchor_unix_secs);
                        if (drop >= 2 && elapsed_unix >= 3600) || (drop >= 1 && elapsed_unix >= 7200) {
                            let cal_rate = (drop as f32) * 3600.0 / (elapsed_unix as f32);
                            if (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&cal_rate) {
                                track.blend_learned_rate(cal_rate);
                            }
                        }
                    }
                    if track.active_secs > 0 {
                        track.session_start_pct = Some(a_pct);
                        track.session_start_active_secs = 0;
                        if pct < a_pct {
                            track.first_drop_pct = Some(pct);
                            track.first_drop_active_secs = track.active_secs;
                            if (drop >= 2 && track.active_secs >= 1200)
                                || (drop >= 1 && track.active_secs >= 2400)
                            {
                                let rate = (drop as f32) * 3600.0 / (track.active_secs as f32);
                                if (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&rate) {
                                    track.session_rate_pct_per_hr = rate;
                                    track.blend_learned_rate(rate);
                                }
                            }
                        }
                        preserved_anchor = true;
                    }
                }
            }
            if !preserved_anchor {
                track.session_start_pct = Some(pct);
                track.session_start_active_secs = track.active_secs;
                track.anchor_pct = Some(pct);
                track.anchor_unix_secs = now_unix_secs;
            }
        } else if let Some(prev_pct) = track.last_pct
            && pct < prev_pct
        {
            if let Some(fd_pct) = track.first_drop_pct {
                if fd_pct > pct {
                    let dt = track.active_secs.saturating_sub(track.first_drop_active_secs);
                    if dt >= 600 {
                        let edge_rate = ((fd_pct - pct) as f32) * 3600.0 / (dt as f32);
                        if (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&edge_rate) {
                            track.session_rate_pct_per_hr = edge_rate;
                            track.blend_learned_rate(edge_rate);
                        }
                    }
                }
            } else {
                track.first_drop_pct = Some(pct);
                track.first_drop_active_secs = track.active_secs;
                let start_pct = track.session_start_pct.unwrap_or(prev_pct);
                let dt_start = track.active_secs.saturating_sub(track.session_start_active_secs);
                let drop_start = start_pct.saturating_sub(pct);
                if (drop_start >= 2 && dt_start >= 1200) || (drop_start >= 1 && dt_start >= 2400) {
                    let fallback_rate = (drop_start as f32) * 3600.0 / (dt_start as f32);
                    if (MIN_RATE_PCT_PER_HR..=MAX_RATE_PCT_PER_HR).contains(&fallback_rate) {
                        track.session_rate_pct_per_hr = fallback_rate;
                        track.blend_learned_rate(fallback_rate);
                    }
                }
            }
        }

        track.last_pct = Some(pct);

        match track.effective_rate() {
            Some(rate) => hours_to_estimate(pct, rate),
            None => EnduranceEstimate::Estimating,
        }
    }
}

fn hours_to_estimate(pct: u8, raw_rate: f32) -> EnduranceEstimate {
    let rate = raw_rate.clamp(MIN_RATE_PCT_PER_HR, MAX_RATE_PCT_PER_HR);
    let hours = ((pct as f32) / rate).clamp(0.0, 24.0 * 90.0);

    if hours < 48.0 {
        let h = hours.round().max(1.0) as u32;
        EnduranceEstimate::ExactHours(h)
    } else {
        let days_f = hours / 24.0;
        if days_f <= 7.0 {
            EnduranceEstimate::Days(days_f.round().max(2.0) as u32)
        } else {
            let lo = days_f.floor().max(2.0) as u32;
            let hi = (lo + 1).max(days_f.ceil() as u32);
            EnduranceEstimate::DayRange(lo, hi)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charging_and_full_preserve_learned_rate_and_reset_session() {
        let mut t = EnduranceTracker::new();
        t.seed_rate("g7pro", 5.0);
        assert_eq!(
            t.record("g7pro", 0, 1_000_000, Some(80), PowerState::Charging, true),
            EnduranceEstimate::Charging
        );
        assert_eq!(
            t.record("g7pro", 60, 1_000_060, Some(100), PowerState::Full, true),
            EnduranceEstimate::Full
        );
        // Unplugging immediately leverages previously learned rate instead of getting stuck.
        assert_eq!(
            t.record("g7pro", 120, 1_000_120, Some(100), PowerState::Discharging, true),
            EnduranceEstimate::ExactHours(20)
        );
    }

    #[test]
    fn edge_to_edge_transition_avoids_startup_truncation_and_180s_heartbeat_spikes() {
        let mut t = EnduranceTracker::new();
        // Start at 80%, flat 180s heartbeats should not trigger any rate.
        assert_eq!(
            t.record("mouse", 0, 1_000_000, Some(80), PowerState::Discharging, true),
            EnduranceEstimate::Estimating
        );
        assert_eq!(
            t.record("mouse", 180, 1_000_180, Some(80), PowerState::Discharging, true),
            EnduranceEstimate::Estimating
        );
        // Immediate 80->79 drop at 240s (startup boundary truncation!) must stay Estimating rather than 15%/hr spike.
        assert_eq!(
            t.record("mouse", 240, 1_000_240, Some(79), PowerState::Discharging, true),
            EnduranceEstimate::Estimating
        );
        // True 1% edge-to-edge drop from 79% (t=240) to 78% (t=3840) => 3600s => 1.0%/hr => ~78h => ~3d.
        let mut ts = 240u64;
        for _ in 0..12 {
            ts += 300;
            t.record("mouse", ts, 1_000_000 + ts, Some(79), PowerState::Discharging, true);
        }
        let est = t.record("mouse", ts, 1_000_000 + ts, Some(78), PowerState::Discharging, true);
        assert_eq!(est, EnduranceEstimate::Days(3));
        assert!((t.learned_rate("mouse").unwrap() - 1.0).abs() < 0.05);
    }

    #[test]
    fn guarded_single_drop_and_low_drain_day_range_estimate() {
        let mut t = EnduranceTracker::new();
        assert_eq!(
            t.record("kb", 0, 1_000_000, Some(90), PowerState::Discharging, true),
            EnduranceEstimate::Estimating
        );
        // 2% drop over 4 hours (200s chunks <= 300s) => 0.5%/hr => 176h => 7-8d.
        let mut ts = 0u64;
        for _ in 0..72 {
            ts += 200;
            t.record("kb", ts, 1_000_000 + ts, Some(90), PowerState::Discharging, true);
        }
        let est = t.record("kb", ts, 1_000_000 + ts, Some(88), PowerState::Discharging, true);
        assert_eq!(est, EnduranceEstimate::DayRange(7, 8));
    }

    #[test]
    fn stale_sleep_pauses_active_discharge_clock() {
        let mut t = EnduranceTracker::new();
        t.record("mouse", 0, 1_000_000, Some(80), PowerState::Discharging, true);
        t.record("mouse", 60, 1_000_060, Some(79), PowerState::Discharging, true);
        // Sleeps for 2 hours without draining; must NOT count sleep as active drain time.
        t.record("mouse", 3600, 1_003_600, Some(79), PowerState::Discharging, false);
        t.record("mouse", 7200, 1_007_200, Some(79), PowerState::Discharging, false);
        // Wakes at 7260s, then actually runs active for 1800s and drops to 78% -> 2.0%/hr -> 39h.
        t.record("mouse", 7260, 1_007_260, Some(79), PowerState::Discharging, true);
        let mut ts = 7260u64;
        for _ in 0..6 {
            ts += 300;
            t.record("mouse", ts, 1_000_000 + ts, Some(79), PowerState::Discharging, true);
        }
        let est = t.record("mouse", ts, 1_000_000 + ts, Some(78), PowerState::Discharging, true);
        assert_eq!(est, EnduranceEstimate::ExactHours(39));
    }

    #[test]
    fn cross_session_anchor_learns_across_app_restarts() {
        let mut t = EnduranceTracker::new();
        t.seed_anchor("mouse", 1_000_000, 90, 0);
        // Reopened 4 hours later at 86% -> calendar rate = 1.0%/hr -> 86h => ~4d.
        let est = t.record("mouse", 0, 1_014_400, Some(86), PowerState::Discharging, true);
        assert!(matches!(est, EnduranceEstimate::Days(d) if (3..=4).contains(&d)));
        assert!((t.learned_rate("mouse").unwrap() - 1.0).abs() < 0.05);
    }
}
