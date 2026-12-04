//! Mathematically pure geometric Fluent device icons & UI glyphs.
//! Authored on a normalized 24x24 optical grid with dedicated 16 DIP simplification
//! and smooth closed silhouettes for FilledDeviceIcon clipping.

use crate::render::{D2dCanvas, to_d2d_rect};
use volt_model::{Color, DeviceKind, PointF, RectF};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_F, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1Factory,
    ID2D1Geometry,
};
use windows::core::Result;
use windows_numerics::Vector2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphKind {
    ChevronRight,
    ChevronDown,
    ChevronUp,
    BackArrow,
    Pin,
    Settings,
    Refresh,
    ChargingBolt,
    Moon,
    Check,
    BatteryMini,
    Edit,
}

#[inline]
fn square_icon_rect(rect: RectF) -> (f32, f32, f32) {
    let r = rect.sanitize();
    let size = r.width.min(r.height);
    let ox = r.x + (r.width - size) * 0.5;
    let oy = r.y + (r.height - size) * 0.5;
    (ox, oy, size)
}

#[inline]
fn map_pt(ox: f32, oy: f32, scale: f32, x: f32, y: f32) -> PointF {
    PointF::new(ox + x * scale, oy + y * scale)
}

#[inline]
fn map_rect(ox: f32, oy: f32, scale: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> RectF {
    RectF::new(
        ox + x1 * scale,
        oy + y1 * scale,
        (x2 - x1) * scale,
        (y2 - y1) * scale,
    )
}

/// Draws crisp geometric outline device icon with airy, refined stroke weights.
pub fn draw_device_icon_outline(
    canvas: &D2dCanvas,
    rect: RectF,
    kind: DeviceKind,
    color: Color,
    stroke_dip: f32,
) {
    let (ox, oy, size) = square_icon_rect(rect);
    if size <= 4.0 || color.a <= 0.0 {
        return;
    }
    let s = size / 24.0;
    let is_small = size <= 18.5;

    match kind {
        DeviceKind::Mouse => {
            let body = map_rect(ox, oy, s, 6.7, 3.0, 17.3, 21.0);
            canvas.stroke_rounded_rect_aa(body, 5.3 * s, stroke_dip, color);
            canvas.draw_line_aa(
                map_pt(ox, oy, s, 12.0, 6.6),
                map_pt(ox, oy, s, 12.0, 9.7),
                stroke_dip,
                color,
                true,
            );
        }
        DeviceKind::Keyboard => {
            let body = map_rect(ox, oy, s, 2.6, 6.4, 21.4, 17.6);
            canvas.stroke_rounded_rect_aa(body, 2.3 * s, stroke_dip, color);
            if is_small {
                for &kx in &[7.4, 12.0, 16.6] {
                    canvas.fill_ellipse(map_pt(ox, oy, s, kx, 10.2), 0.70 * s, 0.70 * s, color);
                }
                canvas.draw_line_aa(
                    map_pt(ox, oy, s, 8.2, 14.3),
                    map_pt(ox, oy, s, 15.8, 14.3),
                    (stroke_dip * 0.9).max(0.9),
                    color,
                    true,
                );
            } else {
                for &kx in &[6.6, 10.2, 13.8, 17.4] {
                    canvas.fill_ellipse(map_pt(ox, oy, s, kx, 9.8), 0.62 * s, 0.62 * s, color);
                }
                for &kx in &[7.8, 12.0, 16.2] {
                    canvas.fill_ellipse(map_pt(ox, oy, s, kx, 12.3), 0.62 * s, 0.62 * s, color);
                }
                canvas.draw_line_aa(
                    map_pt(ox, oy, s, 7.8, 14.9),
                    map_pt(ox, oy, s, 16.2, 14.9),
                    (stroke_dip * 0.9).max(0.95),
                    color,
                    true,
                );
            }
        }
        DeviceKind::Headset => {
            canvas.draw_arc(
                map_pt(ox, oy, s, 12.0, 12.2),
                7.5 * s,
                180.0,
                180.0,
                stroke_dip,
                color,
                true,
            );
            let left_cup = map_rect(ox, oy, s, 3.4, 12.0, 6.4, 18.8);
            let right_cup = map_rect(ox, oy, s, 17.6, 12.0, 20.6, 18.8);
            canvas.stroke_rounded_rect_aa(left_cup, 1.5 * s, stroke_dip, color);
            canvas.stroke_rounded_rect_aa(right_cup, 1.5 * s, stroke_dip, color);
        }
        DeviceKind::Gamepad => {
            if let Ok(geom) = build_gamepad_silhouette(&canvas.d2d_factory, ox, oy, s, false) {
                canvas.draw_geometry_stroke(&geom, stroke_dip, color, true);
            }
            draw_gamepad_details(canvas, ox, oy, s, is_small, color, stroke_dip);
        }
        DeviceKind::Earbuds => {
            if let Ok(geom) = build_earbuds_silhouette(&canvas.d2d_factory, ox, oy, s, false) {
                canvas.draw_geometry_stroke(&geom, stroke_dip, color, true);
            }
            draw_earbuds_details(canvas, ox, oy, s, is_small, color, stroke_dip);
        }
        DeviceKind::Stylus => {
            let pts = [
                (16.8_f32, 3.6_f32),
                (20.4, 7.2),
                (8.6, 19.0),
                (4.0, 20.0),
                (5.0, 15.4),
            ];
            if let Ok(geom) = build_closed_poly(&canvas.d2d_factory, &pts, ox, oy, s, false) {
                canvas.draw_geometry_stroke(&geom, stroke_dip, color, true);
            }
            if !is_small {
                canvas.draw_line_aa(
                    map_pt(ox, oy, s, 14.4, 6.0),
                    map_pt(ox, oy, s, 18.0, 9.6),
                    (stroke_dip * 0.85).max(0.95),
                    color,
                    true,
                );
            }
        }
        DeviceKind::Speaker => {
            let body = map_rect(ox, oy, s, 5.8, 3.0, 18.2, 21.0);
            canvas.stroke_rounded_rect_aa(body, 2.5 * s, stroke_dip, color);
            canvas.stroke_ellipse(
                map_pt(ox, oy, s, 12.0, 7.6),
                1.15 * s,
                1.15 * s,
                (stroke_dip * 0.85).max(0.95),
                color,
            );
            canvas.stroke_ellipse(
                map_pt(ox, oy, s, 12.0, 14.8),
                2.9 * s,
                2.9 * s,
                stroke_dip,
                color,
            );
        }
    }
}

fn draw_gamepad_details(
    canvas: &D2dCanvas,
    ox: f32,
    oy: f32,
    s: f32,
    is_small: bool,
    color: Color,
    stroke_dip: f32,
) {
    let fine = (stroke_dip * 0.90).max(0.95);
    let arm = if is_small { 1.3 } else { 1.5 };
    // Clean minimalist '+' D-pad on left
    canvas.draw_line_aa(
        map_pt(ox, oy, s, 8.1 - arm, 10.8),
        map_pt(ox, oy, s, 8.1 + arm, 10.8),
        fine,
        color,
        true,
    );
    canvas.draw_line_aa(
        map_pt(ox, oy, s, 8.1, 10.8 - arm),
        map_pt(ox, oy, s, 8.1, 10.8 + arm),
        fine,
        color,
        true,
    );

    // Clean 2 diagonal action dots on right
    let dot_r = if is_small { 0.80 * s } else { 0.78 * s };
    canvas.fill_ellipse(map_pt(ox, oy, s, 15.1, 9.9), dot_r, dot_r, color);
    canvas.fill_ellipse(map_pt(ox, oy, s, 16.9, 11.7), dot_r, dot_r, color);
}

fn draw_earbuds_details(
    canvas: &D2dCanvas,
    ox: f32,
    oy: f32,
    s: f32,
    is_small: bool,
    color: Color,
    stroke_dip: f32,
) {
    if !is_small {
        let fine = (stroke_dip * 0.85).max(0.9);
        let c = color.with_alpha(color.a * 0.75);
        canvas.draw_line_aa(map_pt(ox, oy, s, 7.2, 8.4), map_pt(ox, oy, s, 7.2, 9.8), fine, c, true);
        canvas.draw_line_aa(map_pt(ox, oy, s, 16.8, 8.4), map_pt(ox, oy, s, 16.8, 9.8), fine, c, true);
    }
}

/// Draws ONLY internal device details on top of a filled silhouette (used by `FilledDeviceIcon`).
pub fn draw_device_internal_details(
    canvas: &D2dCanvas,
    rect: RectF,
    kind: DeviceKind,
    color: Color,
    stroke_dip: f32,
) {
    let (ox, oy, size) = square_icon_rect(rect);
    if size <= 4.0 || color.a <= 0.0 {
        return;
    }
    let s = size / 24.0;
    let is_small = size <= 18.5;

    match kind {
        DeviceKind::Mouse => {
            canvas.draw_line_aa(
                map_pt(ox, oy, s, 12.0, 6.6),
                map_pt(ox, oy, s, 12.0, 9.7),
                stroke_dip,
                color,
                true,
            );
        }
        DeviceKind::Keyboard => {
            if is_small {
                for &kx in &[7.4, 12.0, 16.6] {
                    canvas.fill_ellipse(map_pt(ox, oy, s, kx, 10.2), 0.70 * s, 0.70 * s, color);
                }
                canvas.draw_line_aa(
                    map_pt(ox, oy, s, 8.2, 14.3),
                    map_pt(ox, oy, s, 15.8, 14.3),
                    stroke_dip,
                    color,
                    true,
                );
            } else {
                for &kx in &[6.6, 10.2, 13.8, 17.4] {
                    canvas.fill_ellipse(map_pt(ox, oy, s, kx, 9.8), 0.62 * s, 0.62 * s, color);
                }
                for &kx in &[7.8, 12.0, 16.2] {
                    canvas.fill_ellipse(map_pt(ox, oy, s, kx, 12.3), 0.62 * s, 0.62 * s, color);
                }
                canvas.draw_line_aa(
                    map_pt(ox, oy, s, 7.8, 14.9),
                    map_pt(ox, oy, s, 16.2, 14.9),
                    stroke_dip,
                    color,
                    true,
                );
            }
        }
        DeviceKind::Headset => {
            canvas.draw_line_aa(
                map_pt(ox, oy, s, 5.0, 13.6),
                map_pt(ox, oy, s, 5.0, 17.4),
                stroke_dip,
                color,
                true,
            );
            canvas.draw_line_aa(
                map_pt(ox, oy, s, 19.0, 13.6),
                map_pt(ox, oy, s, 19.0, 17.4),
                stroke_dip,
                color,
                true,
            );
        }
        DeviceKind::Gamepad => {
            draw_gamepad_details(canvas, ox, oy, s, is_small, color, stroke_dip);
        }
        DeviceKind::Earbuds => {
            draw_earbuds_details(canvas, ox, oy, s, is_small, color, stroke_dip);
        }
        DeviceKind::Stylus => {
            canvas.draw_line_aa(
                map_pt(ox, oy, s, 14.4, 6.0),
                map_pt(ox, oy, s, 18.0, 9.6),
                stroke_dip,
                color,
                true,
            );
        }
        DeviceKind::Speaker => {
            canvas.stroke_ellipse(
                map_pt(ox, oy, s, 12.0, 7.6),
                1.15 * s,
                1.15 * s,
                stroke_dip,
                color,
            );
            canvas.stroke_ellipse(
                map_pt(ox, oy, s, 12.0, 14.8),
                2.9 * s,
                2.9 * s,
                stroke_dip,
                color,
            );
        }
    }
}

/// Builds a smooth closed geometric silhouette `ID2D1Geometry` for `FilledDeviceIcon` clipping.
pub fn build_device_silhouette(
    factory: &ID2D1Factory,
    kind: DeviceKind,
    rect: RectF,
) -> Result<ID2D1Geometry> {
    let (ox, oy, size) = square_icon_rect(rect);
    let s = size / 24.0;
    let rr_geom = |x1: f32, y1: f32, x2: f32, y2: f32, rad: f32| -> Result<ID2D1Geometry> {
        let r = map_rect(ox, oy, s, x1, y1, x2, y2);
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(r),
            radiusX: rad * s,
            radiusY: rad * s,
        };
        unsafe { Ok(factory.CreateRoundedRectangleGeometry(&rr)?.into()) }
    };

    match kind {
        DeviceKind::Mouse => rr_geom(6.7, 3.0, 17.3, 21.0, 5.3),
        DeviceKind::Keyboard => rr_geom(2.6, 6.4, 21.4, 17.6, 2.3),
        DeviceKind::Gamepad => build_gamepad_silhouette(factory, ox, oy, s, true),
        DeviceKind::Earbuds => build_earbuds_silhouette(factory, ox, oy, s, true),
        DeviceKind::Speaker => rr_geom(5.8, 3.0, 18.2, 21.0, 2.5),
        DeviceKind::Stylus => {
            let pts = [
                (16.8_f32, 3.6_f32),
                (20.4, 7.2),
                (8.6, 19.0),
                (4.0, 20.0),
                (5.0, 15.4),
            ];
            Ok(build_closed_poly(factory, &pts, ox, oy, s, true)?.into())
        }
        DeviceKind::Headset => build_headset_silhouette(factory, ox, oy, s),
    }
}

fn build_gamepad_silhouette(
    factory: &ID2D1Factory,
    ox: f32,
    oy: f32,
    s: f32,
    filled: bool,
) -> Result<ID2D1Geometry> {
    let v = |x: f32, y: f32| Vector2 {
        x: ox + x * s,
        y: oy + y * s,
    };
    let begin = if filled {
        D2D1_FIGURE_BEGIN_FILLED
    } else {
        D2D1_FIGURE_BEGIN_HOLLOW
    };
    unsafe {
        let geom = factory.CreatePathGeometry()?;
        let sink = geom.Open()?;
        // Xbox / GameSir G7 Pro silhouette: center dip -> bumper shoulders -> dual grips
        sink.BeginFigure(v(9.6, 5.5), begin);
        sink.AddLine(v(14.4, 5.5));
        sink.AddLine(v(15.6, 4.7));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(17.2, 4.8),
            point2: v(19.0, 5.5),
            point3: v(19.8, 6.8),
        });
        // Right outer grip curve down to rounded bottom tip
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(20.9, 9.6),
            point2: v(21.7, 14.8),
            point3: v(21.1, 17.6),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(20.7, 19.3),
            point2: v(18.8, 19.5),
            point3: v(17.7, 18.2),
        });
        // Right inner grip up to lower bridge
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(16.7, 16.9),
            point2: v(15.8, 15.2),
            point3: v(14.6, 15.1),
        });
        sink.AddLine(v(9.4, 15.1));
        // Left inner grip down to left tip
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(8.2, 15.2),
            point2: v(7.3, 16.9),
            point3: v(6.3, 18.2),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(5.2, 19.5),
            point2: v(3.3, 19.3),
            point3: v(2.9, 17.6),
        });
        // Left outer grip curve up to left shoulder
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(2.3, 14.8),
            point2: v(3.1, 9.6),
            point3: v(4.2, 6.8),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(5.0, 5.5),
            point2: v(6.8, 4.8),
            point3: v(8.4, 4.7),
        });
        sink.AddLine(v(9.6, 5.5));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geom.into())
    }
}

fn build_earbuds_silhouette(
    factory: &ID2D1Factory,
    ox: f32,
    oy: f32,
    s: f32,
    filled: bool,
) -> Result<ID2D1Geometry> {
    let v = |x: f32, y: f32| Vector2 {
        x: ox + x * s,
        y: oy + y * s,
    };
    let begin = if filled {
        D2D1_FIGURE_BEGIN_FILLED
    } else {
        D2D1_FIGURE_BEGIN_HOLLOW
    };
    unsafe {
        let geom = factory.CreatePathGeometry()?;
        let sink = geom.Open()?;

        // iOS AirPods Pro proportions: balanced rounded bulb + short slender stem (centered y=6.2..17.6)
        // Left bud (facing outward left, short stem descending on inner-right)
        sink.BeginFigure(v(7.1, 6.2), begin);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(9.5, 6.2),
            point2: v(10.4, 7.6),
            point3: v(10.1, 10.3),
        });
        sink.AddLine(v(9.8, 16.6));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(9.7, 17.6),
            point2: v(8.2, 17.6),
            point3: v(8.1, 16.6),
        });
        sink.AddLine(v(8.0, 12.1));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(6.0, 12.2),
            point2: v(3.9, 11.2),
            point3: v(3.9, 9.2),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(3.9, 7.2),
            point2: v(5.2, 6.2),
            point3: v(7.1, 6.2),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);

        // Right bud (exact mirror across x = 12.0)
        sink.BeginFigure(v(16.9, 6.2), begin);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(18.8, 6.2),
            point2: v(20.1, 7.2),
            point3: v(20.1, 9.2),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(20.1, 11.2),
            point2: v(18.0, 12.2),
            point3: v(16.0, 12.1),
        });
        sink.AddLine(v(15.9, 16.6));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(15.8, 17.6),
            point2: v(14.3, 17.6),
            point3: v(14.2, 16.6),
        });
        sink.AddLine(v(13.9, 10.3));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: v(13.6, 7.6),
            point2: v(14.5, 6.2),
            point3: v(16.9, 6.2),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);

        sink.Close()?;
        Ok(geom.into())
    }
}

fn build_closed_poly(
    factory: &ID2D1Factory,
    pts: &[(f32, f32)],
    ox: f32,
    oy: f32,
    s: f32,
    filled: bool,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
    unsafe {
        let geom = factory.CreatePathGeometry()?;
        let sink = geom.Open()?;
        let begin = if filled {
            D2D1_FIGURE_BEGIN_FILLED
        } else {
            D2D1_FIGURE_BEGIN_HOLLOW
        };
        sink.BeginFigure(
            Vector2 {
                x: ox + pts[0].0 * s,
                y: oy + pts[0].1 * s,
            },
            begin,
        );
        for &(x, y) in &pts[1..] {
            sink.AddLine(Vector2 {
                x: ox + x * s,
                y: oy + y * s,
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geom)
    }
}

fn build_headset_silhouette(factory: &ID2D1Factory, ox: f32, oy: f32, s: f32) -> Result<ID2D1Geometry> {
    let v = |x: f32, y: f32| Vector2 {
        x: ox + x * s,
        y: oy + y * s,
    };
    unsafe {
        let geom = factory.CreatePathGeometry()?;
        let sink = geom.Open()?;
        sink.BeginFigure(v(3.9, 12.2), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: v(20.1, 12.2),
            size: D2D_SIZE_F {
                width: 8.1 * s,
                height: 8.1 * s,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddLine(v(18.5, 12.2));
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: v(5.5, 12.2),
            size: D2D_SIZE_F {
                width: 6.5 * s,
                height: 6.5 * s,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);

        for &(x1, x2) in &[(3.4_f32, 6.4_f32), (17.6_f32, 20.6_f32)] {
            let r = 1.5;
            sink.BeginFigure(v(x1 + r, 12.0), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: v(x2, 12.0 + r),
                size: D2D_SIZE_F {
                    width: r * s,
                    height: r * s,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(v(x2, 18.8 - r));
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: v(x1, 18.8 - r),
                size: D2D_SIZE_F {
                    width: r * s,
                    height: r * s,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(v(x1, 12.0 + r));
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: v(x1 + r, 12.0),
                size: D2D_SIZE_F {
                    width: r * s,
                    height: r * s,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }

        sink.Close()?;
        Ok(geom.into())
    }
}

/// Draws crisp geometric UI glyphs (Settings gear, Refresh arc, Pin, Chevrons, BatteryMini, etc.).
pub fn draw_glyph(
    canvas: &D2dCanvas,
    rect: RectF,
    kind: GlyphKind,
    color: Color,
    stroke_dip: f32,
) {
    let (ox, oy, size) = square_icon_rect(rect);
    if size <= 4.0 || color.a <= 0.0 {
        return;
    }
    let s = size / 24.0;

    match kind {
        GlyphKind::ChevronRight => {
            canvas.draw_line_aa(map_pt(ox, oy, s, 9.5, 6.5), map_pt(ox, oy, s, 15.0, 12.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 15.0, 12.0), map_pt(ox, oy, s, 9.5, 17.5), stroke_dip, color, true);
        }
        GlyphKind::ChevronDown => {
            canvas.draw_line_aa(map_pt(ox, oy, s, 6.5, 9.5), map_pt(ox, oy, s, 12.0, 15.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 12.0, 15.0), map_pt(ox, oy, s, 17.5, 9.5), stroke_dip, color, true);
        }
        GlyphKind::ChevronUp => {
            canvas.draw_line_aa(map_pt(ox, oy, s, 6.5, 14.5), map_pt(ox, oy, s, 12.0, 9.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 12.0, 9.0), map_pt(ox, oy, s, 17.5, 14.5), stroke_dip, color, true);
        }
        GlyphKind::BackArrow => {
            canvas.draw_line_aa(map_pt(ox, oy, s, 19.0, 12.0), map_pt(ox, oy, s, 5.5, 12.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 10.5, 7.0), map_pt(ox, oy, s, 5.5, 12.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 5.5, 12.0), map_pt(ox, oy, s, 10.5, 17.0), stroke_dip, color, true);
        }
        GlyphKind::Refresh => {
            // Smooth 285-degree clockwise arc ending at 320 deg (top-right) + crisp arrowhead
            canvas.draw_arc(
                map_pt(ox, oy, s, 12.0, 12.0),
                7.5 * s,
                35.0,
                285.0,
                stroke_dip,
                color,
                true,
            );
            canvas.draw_line_aa(map_pt(ox, oy, s, 17.75, 7.18), map_pt(ox, oy, s, 17.75, 3.1), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 17.75, 7.18), map_pt(ox, oy, s, 13.65, 7.18), stroke_dip, color, true);
        }
        GlyphKind::Settings => {
            // Clean 6-tooth Fluent gear outline + centered inner ring (no overlapping spoke clutter)
            let mut gear_pts = [(0.0_f32, 0.0_f32); 24];
            let root_r = 6.2_f32;
            let outer_r = 8.8_f32;
            for k in 0..6 {
                let base = (k as f32) * 60.0 - 90.0;
                let angles = [base - 21.0, base - 13.0, base + 13.0, base + 21.0];
                let radii = [root_r, outer_r, outer_r, root_r];
                for j in 0..4 {
                    let rad = angles[j].to_radians();
                    gear_pts[k * 4 + j] = (12.0 + radii[j] * rad.cos(), 12.0 + radii[j] * rad.sin());
                }
            }
            if let Ok(geom) = build_closed_poly(&canvas.d2d_factory, &gear_pts, ox, oy, s, false) {
                canvas.draw_geometry_stroke(&geom, stroke_dip, color, true);
            }
            canvas.stroke_ellipse(map_pt(ox, oy, s, 12.0, 12.0), 2.8 * s, 2.8 * s, stroke_dip, color);
        }
        GlyphKind::Pin => {
            // 45-deg tilted thumbtack: clean closed cap-and-flange silhouette + single stem
            let pin_pts = [
                (14.2_f32, 3.4_f32),
                (20.6, 9.8),
                (19.2, 11.2),
                (15.4, 13.0),
                (16.2, 13.8),
                (14.8, 15.2),
                (8.8, 9.2),
                (10.2, 7.8),
                (11.0, 8.6),
                (12.8, 4.8),
            ];
            if let Ok(geom) = build_closed_poly(&canvas.d2d_factory, &pin_pts, ox, oy, s, false) {
                canvas.draw_geometry_stroke(&geom, stroke_dip, color, true);
            }
            canvas.draw_line_aa(map_pt(ox, oy, s, 11.8, 12.2), map_pt(ox, oy, s, 4.4, 19.6), stroke_dip, color, true);
        }
        GlyphKind::ChargingBolt => {
            let pts = [
                (13.4_f32, 3.2_f32),
                (6.8, 13.0),
                (11.6, 13.0),
                (10.6, 20.8),
                (17.2, 11.0),
                (12.4, 11.0),
            ];
            if let Ok(geom) = build_closed_poly(&canvas.d2d_factory, &pts, ox, oy, s, true) {
                canvas.draw_geometry_fill(&geom, color);
            }
        }
        GlyphKind::Moon => {
            let v = |x: f32, y: f32| Vector2 {
                x: ox + x * s,
                y: oy + y * s,
            };
            if let Ok(geom) = (|| -> Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
                unsafe {
                    let g = canvas.d2d_factory.CreatePathGeometry()?;
                    let sink = g.Open()?;
                    sink.BeginFigure(v(14.5, 4.2), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: v(18.8, 16.2),
                        size: D2D_SIZE_F {
                            width: 6.8 * s,
                            height: 6.8 * s,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: v(14.5, 4.2),
                        size: D2D_SIZE_F {
                            width: 8.2 * s,
                            height: 8.2 * s,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_LARGE,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    Ok(g)
                }
            })() {
                canvas.draw_geometry_fill(&geom, color);
            }
        }
        GlyphKind::Check => {
            canvas.draw_line_aa(map_pt(ox, oy, s, 5.5, 12.5), map_pt(ox, oy, s, 10.0, 17.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 10.0, 17.0), map_pt(ox, oy, s, 18.5, 7.5), stroke_dip, color, true);
        }
        GlyphKind::BatteryMini => {
            let body = map_rect(ox, oy, s, 3.0, 7.0, 19.0, 17.0);
            canvas.stroke_rounded_rect_aa(body, 2.0 * s, stroke_dip, color);
            let fill = map_rect(ox, oy, s, 5.2, 9.2, 13.6, 14.8);
            canvas.fill_rounded_rect(fill, 0.8 * s, color);
            canvas.draw_line_aa(
                map_pt(ox, oy, s, 21.0, 10.3),
                map_pt(ox, oy, s, 21.0, 13.7),
                stroke_dip * 1.1,
                color,
                true,
            );
        }
        GlyphKind::Edit => {
            canvas.draw_line_aa(map_pt(ox, oy, s, 16.0, 4.8), map_pt(ox, oy, s, 19.2, 8.0), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 16.0, 4.8), map_pt(ox, oy, s, 5.6, 15.2), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 19.2, 8.0), map_pt(ox, oy, s, 8.8, 18.4), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 5.6, 15.2), map_pt(ox, oy, s, 4.5, 19.5), stroke_dip, color, true);
            canvas.draw_line_aa(map_pt(ox, oy, s, 8.8, 18.4), map_pt(ox, oy, s, 4.5, 19.5), stroke_dip, color, true);
        }
    }
}

/// Draws the signature Volti pure-vector `V•` brand emblem (rounded-cap V + mist-blue floating dot).
pub fn draw_volti_brand_mark(
    canvas: &D2dCanvas,
    rect: RectF,
    v_color: Color,
    dot_color: Color,
    stroke_scale: f32,
) {
    let (ox, oy, size) = square_icon_rect(rect);
    if size <= 4.0 {
        return;
    }
    let s = size / 24.0;
    let stroke = (2.15 * s * stroke_scale).max(1.25);
    let left_top = map_pt(ox, oy, s, 5.8, 6.2);
    let vertex = map_pt(ox, oy, s, 11.3, 18.9);
    let right_tip = map_pt(ox, oy, s, 15.9, 9.7);
    let dot_center = map_pt(ox, oy, s, 17.6, 5.3);
    let dot_r = (1.45 * s * stroke_scale).max(0.95);

    if v_color.a > 0.0 {
        canvas.draw_line_aa(left_top, vertex, stroke, v_color, true);
        canvas.draw_line_aa(vertex, right_tip, stroke, v_color, true);
    }
    if dot_color.a > 0.0 {
        canvas.fill_ellipse(dot_center, dot_r, dot_r, dot_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_kinds_exist() {
        let all = [
            GlyphKind::ChevronRight,
            GlyphKind::ChevronDown,
            GlyphKind::ChevronUp,
            GlyphKind::BackArrow,
            GlyphKind::Pin,
            GlyphKind::Settings,
            GlyphKind::Refresh,
            GlyphKind::ChargingBolt,
            GlyphKind::Moon,
            GlyphKind::Check,
            GlyphKind::BatteryMini,
            GlyphKind::Edit,
        ];
        assert_eq!(all.len(), 12);
    }
}
