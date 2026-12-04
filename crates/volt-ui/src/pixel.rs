//! Physical pixel alignment helpers for DIP coordinates across 100%-200%+ DPI.

use volt_model::RectF;

/// Converts DPI (e.g. 96.0, 120.0, 144.0, 192.0) into scale factor.
#[inline]
pub fn dpi_scale(dpi: f32) -> f32 {
    if dpi.is_finite() && dpi > 0.0 {
        dpi / 96.0
    } else {
        1.0
    }
}

/// Converts DIP to rounded integer physical pixels at `dpi`.
#[inline]
pub fn dip_to_px(dip: f32, dpi: f32) -> i32 {
    (dip * dpi_scale(dpi)).round() as i32
}

/// Snaps a DIP coordinate to the nearest physical pixel boundary, returned in DIP.
#[inline]
pub fn snap_coord(dip: f32, dpi: f32) -> f32 {
    let scale = dpi_scale(dpi);
    (dip * scale).round() / scale
}

/// Computes an integer physical stroke width (>= 1px) and returns it in DIP.
#[inline]
pub fn snap_stroke_width(stroke_dip: f32, dpi: f32) -> (f32, u32) {
    let scale = dpi_scale(dpi);
    let phys_px = (stroke_dip * scale).round().max(1.0) as u32;
    (phys_px as f32 / scale, phys_px)
}

/// Aligns the center of an axis-aligned stroke to avoid sub-pixel blur:
/// - Odd physical pixel stroke (1px, 3px...): center at `floor(px) + 0.5`
/// - Even physical pixel stroke (2px, 4px...): center at `round(px)`
#[inline]
pub fn snap_stroke_center(dip: f32, stroke_dip: f32, dpi: f32) -> f32 {
    let scale = dpi_scale(dpi);
    let (_, phys_px) = snap_stroke_width(stroke_dip, dpi);
    let px = dip * scale;
    let snapped_px = if phys_px % 2 == 1 {
        px.floor() + 0.5
    } else {
        px.round()
    };
    snapped_px / scale
}

/// Snaps filled rectangle edges to physical pixel boundaries in DIP.
#[inline]
pub fn snap_rect_fill(rect: RectF, dpi: f32) -> RectF {
    let r = rect.sanitize();
    let scale = dpi_scale(dpi);
    let left = (r.x * scale).round();
    let top = (r.y * scale).round();
    let right = ((r.x + r.width) * scale).round().max(left);
    let bottom = ((r.y + r.height) * scale).round().max(top);
    RectF::new(
        left / scale,
        top / scale,
        (right - left) / scale,
        (bottom - top) / scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_and_even_stroke_snapping_across_dpis() {
        for dpi in [96.0_f32, 120.0, 144.0, 168.0, 192.0] {
            let scale = dpi_scale(dpi);
            // 1 DIP stroke at 100%/125%/150%/175%/200%
            let (w_dip, phys) = snap_stroke_width(1.0, dpi);
            assert!(phys >= 1);
            let center_dip = snap_stroke_center(10.0, 1.0, dpi);
            let center_px = center_dip * scale;
            if phys % 2 == 1 {
                assert!((center_px.fract() - 0.5).abs() < 1e-4, "dpi={dpi}");
            } else {
                assert!(center_px.fract().abs() < 1e-4 || (center_px.fract() - 1.0).abs() < 1e-4, "dpi={dpi}");
            }
            assert!(w_dip > 0.0);
        }
    }

    #[test]
    fn snap_rect_keeps_non_negative_size() {
        let snapped = snap_rect_fill(RectF::new(10.3, 20.6, 100.2, 24.4), 144.0);
        assert!(snapped.width >= 100.0 && snapped.height >= 24.0);
    }
}
