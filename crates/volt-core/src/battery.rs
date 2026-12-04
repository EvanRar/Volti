//! EWMA short/long-term remaining endurance estimator backed by a fixed 64-slot ring buffer per device.

use std::collections::HashMap;
use volt_model::{EnduranceEstimate, PowerState};

const RING_CAP: usize = 64;

#[derive(Debug, Clone, Copy, Default)]
struct Sample {
    ts_secs: u64,
    pct: u8,
}

#[derive(Debug, Clone)]
struct DeviceRing {
    slots: [Sample; RING_CAP],
    head: usize,
    len: usize,
    last_power: PowerState,
    ewma_drain_pct_per_hr: f32,
}

impl Default for DeviceRing {
    fn default() -> Self {
        Self {
            slots: [Sample::default(); RING_CAP],
            head: 0,
            len: 0,
            last_power: PowerState::Unknown,
            ewma_drain_pct_per_hr: 0.0,
        }
    }
}

impl DeviceRing {
    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
        self.ewma_drain_pct_per_hr = 0.0;
    }

    fn push(&mut self, ts_secs: u64, pct: u8) {
        self.slots[self.head] = Sample { ts_secs, pct };
        self.head = (self.head + 1) % RING_CAP;
        if self.len < RING_CAP {
            self.len += 1;
        }
    }

    fn oldest(&self) -> Option<Sample> {
        if self.len == 0 {
            return None;
        }
        let idx = if self.len < RING_CAP {
            0
        } else {
            self.head
        };
        Some(self.slots[idx])
    }

    fn latest(&self) -> Option<Sample> {
        if self.len == 0 {
            return None;
        }
        let idx = if self.head == 0 {
            RING_CAP - 1
        } else {
            self.head - 1
        };
        Some(self.slots[idx])
    }
}

/// Tracks battery history per `device_id` and estimates remaining endurance.
#[derive(Debug, Default)]
pub struct EnduranceTracker {
    devices: HashMap<String, DeviceRing>,
}

impl EnduranceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn seed_rate(&mut self, device_id: &str, rate_pct_per_hr: f32) {
        if !(0.15..=50.0).contains(&rate_pct_per_hr) {
            return;
        }
        let ring = self.devices.entry(device_id.to_string()).or_default();
        if ring.ewma_drain_pct_per_hr <= 0.0 {
            ring.ewma_drain_pct_per_hr = rate_pct_per_hr;
        }
    }

    pub fn learned_rate(&self, device_id: &str) -> Option<f32> {
        self.devices
            .get(device_id)
            .map(|r| r.ewma_drain_pct_per_hr)
            .filter(|&rate| (0.15..=50.0).contains(&rate))
    }

    /// Records an observation (`ts_secs` monotonic seconds, `pct` 0..=100) and returns an estimate.
    pub fn record(
        &mut self,
        device_id: &str,
        ts_secs: u64,
        pct: Option<u8>,
        power_state: PowerState,
    ) -> EnduranceEstimate {
        if power_state == PowerState::Charging {
            let ring = self.devices.entry(device_id.to_string()).or_default();
            ring.clear();
            ring.last_power = power_state;
            return EnduranceEstimate::Charging;
        }

        let Some(pct) = pct.map(|p| p.min(100)) else {
            return EnduranceEstimate::Unavailable;
        };

        let ring = self.devices.entry(device_id.to_string()).or_default();

        // Reset slope when unplugging from charger/full or when battery jumps noticeably upward.
        if ring.last_power == PowerState::Charging {
            ring.clear();
        } else if let Some(prev) = ring.latest()
            && pct >= prev.pct.saturating_add(4)
        {
            ring.clear();
        }
        ring.last_power = power_state;

        // Avoid redundant duplicate timestamps or same-minute noisy pushes unless pct changed.
        let should_push = match ring.latest() {
            None => true,
            Some(prev) => ts_secs > prev.ts_secs && (pct != prev.pct || ts_secs - prev.ts_secs >= 180),
        };
        if should_push {
            // Compute instantaneous step rate before appending if delta is significant.
            if let Some(prev) = ring.latest() {
                let dt_secs = ts_secs.saturating_sub(prev.ts_secs);
                if dt_secs >= 120 && prev.pct > pct {
                    let step_rate = ((prev.pct - pct) as f32) * 3600.0 / (dt_secs as f32);
                    // Clamp implausible single-step spikes (0.1%/hr .. 60%/hr).
                    if (0.1..=60.0).contains(&step_rate) {
                        ring.ewma_drain_pct_per_hr = if ring.ewma_drain_pct_per_hr <= 0.0 {
                            step_rate
                        } else {
                            ring.ewma_drain_pct_per_hr * 0.72 + step_rate * 0.28
                        };
                    }
                }
            }
            ring.push(ts_secs, pct);
        }

        if ring.len < 2 {
            if ring.ewma_drain_pct_per_hr >= 0.15 {
                return hours_to_estimate(pct, ring.ewma_drain_pct_per_hr);
            }
            return EnduranceEstimate::Estimating;
        }

        let (Some(first), Some(last)) = (ring.oldest(), ring.latest()) else {
            return EnduranceEstimate::Estimating;
        };

        let span_secs = last.ts_secs.saturating_sub(first.ts_secs);
        let drop = first.pct.saturating_sub(last.pct);
        if span_secs < 300 || drop < 1 {
            if ring.ewma_drain_pct_per_hr >= 0.15 {
                return hours_to_estimate(pct, ring.ewma_drain_pct_per_hr);
            }
            return EnduranceEstimate::Estimating;
        }

        let long_rate = (drop as f32) * 3600.0 / (span_secs as f32);
        let blended_rate = if ring.ewma_drain_pct_per_hr > 0.05 {
            long_rate * 0.55 + ring.ewma_drain_pct_per_hr * 0.45
        } else {
            long_rate
        };

        hours_to_estimate(pct, blended_rate)
    }
}

fn hours_to_estimate(pct: u8, raw_rate: f32) -> EnduranceEstimate {
    let rate = raw_rate.clamp(0.15, 50.0);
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
    fn charging_resets_tracker_and_returns_charging() {
        let mut t = EnduranceTracker::new();
        assert_eq!(
            t.record("g7pro", 0, Some(80), PowerState::Charging),
            EnduranceEstimate::Charging
        );
        assert_eq!(
            t.record("g7pro", 100, Some(85), PowerState::Discharging),
            EnduranceEstimate::Estimating
        );
    }

    #[test]
    fn steady_drain_estimates_exact_hours_and_days() {
        let mut t = EnduranceTracker::new();
        // 5% drop per hour from 80% -> 75% over 3600s => 75 / 5 = 15h
        assert_eq!(
            t.record("g7pro", 0, Some(80), PowerState::Discharging),
            EnduranceEstimate::Estimating
        );
        let est = t.record("g7pro", 3600, Some(75), PowerState::Discharging);
        assert_eq!(est, EnduranceEstimate::ExactHours(15));

        // 1%/hr drain from 90% -> 86% over 4 hours => ~86h (~4 days)
        let mut t2 = EnduranceTracker::new();
        t2.record("mouse", 0, Some(90), PowerState::Discharging);
        let est2 = t2.record("mouse", 14_400, Some(86), PowerState::Discharging);
        assert!(matches!(est2, EnduranceEstimate::Days(d) if (3..=4).contains(&d)));

        // 0.5%/hr drain from 90% -> 88% over 4 hours => ~176h (~7-8 days)
        let mut t3 = EnduranceTracker::new();
        t3.record("kb", 0, Some(90), PowerState::Discharging);
        let est3 = t3.record("kb", 14_400, Some(88), PowerState::Discharging);
        assert_eq!(est3, EnduranceEstimate::DayRange(7, 8));
    }

    #[test]
    fn seeded_and_single_percent_drop_produce_estimate() {
        let mut t = EnduranceTracker::new();
        t.seed_rate("mouse", 2.0);
        assert_eq!(
            t.record("mouse", 0, Some(90), PowerState::Discharging),
            EnduranceEstimate::ExactHours(45)
        );

        let mut t2 = EnduranceTracker::new();
        assert_eq!(
            t2.record("mouse2", 0, Some(90), PowerState::Discharging),
            EnduranceEstimate::Estimating
        );
        // 1% drop over 10 min => 6%/hr => 89/6 ~ 15h
        assert_eq!(
            t2.record("mouse2", 600, Some(89), PowerState::Discharging),
            EnduranceEstimate::ExactHours(15)
        );
    }
}
