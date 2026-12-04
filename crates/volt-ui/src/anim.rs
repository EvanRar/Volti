//! On-demand zero-idle micro-animation helpers (`ease_out_cubic`, `Tween`).
//! Animations never run a continuous frame loop: callers spawn a 16ms Win32 timer ONLY while
//! `Tween::is_active()` is true, and kill it immediately once all tweens settle.

use std::time::Instant;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Queries Windows Accessibility "Show animations in Windows" setting.
pub fn detect_system_animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut i32 as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok { enabled != 0 } else { true }
}

/// Lightweight scalar tween driven by explicit timestamps.
#[derive(Debug, Clone)]
pub struct Tween {
    pub current: f32,
    start: f32,
    target: f32,
    start_time: Instant,
    duration_ms: u32,
    active: bool,
}

impl Tween {
    pub fn new(initial: f32) -> Self {
        Self {
            current: initial,
            start: initial,
            target: initial,
            start_time: Instant::now(),
            duration_ms: 0,
            active: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Sets a new target value. Snaps immediately when `enabled == false` or delta is negligible.
    pub fn set_target(&mut self, target: f32, duration_ms: u32, enabled: bool) {
        if (self.target - target).abs() < 0.0005 && !self.active {
            return;
        }
        if !enabled || duration_ms == 0 || (self.current - target).abs() < 0.001 {
            self.current = target;
            self.start = target;
            self.target = target;
            self.duration_ms = 0;
            self.active = false;
            return;
        }
        self.start = self.current;
        self.target = target;
        self.start_time = Instant::now();
        self.duration_ms = duration_ms;
        self.active = true;
    }

    /// Advances the tween at timestamp `now`. Returns `true` if still animating.
    pub fn step(&mut self, now: Instant) -> bool {
        if !self.active {
            return false;
        }
        let elapsed_ms = now.saturating_duration_since(self.start_time).as_secs_f32() * 1000.0;
        let t = (elapsed_ms / self.duration_ms.max(1) as f32).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        self.current = self.start + (self.target - self.start) * eased;
        if t >= 1.0 {
            self.current = self.target;
            self.active = false;
        }
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn disabled_tween_snaps_immediately_with_zero_active_state() {
        let mut tw = Tween::new(0.0);
        tw.set_target(1.0, 160, false);
        assert!(!tw.is_active());
        assert!((tw.current - 1.0).abs() < 1e-6);
    }

    #[test]
    fn enabled_tween_converges_and_deactivates_after_duration() {
        let mut tw = Tween::new(0.0);
        tw.set_target(100.0, 150, true);
        assert!(tw.is_active());
        let mid = tw.start_time + Duration::from_millis(75);
        assert!(tw.step(mid));
        assert!(tw.current > 50.0 && tw.current < 100.0);

        let done = tw.start_time + Duration::from_millis(160);
        assert!(!tw.step(done));
        assert!(!tw.is_active());
        assert!((tw.current - 100.0).abs() < 1e-6);
    }
}
