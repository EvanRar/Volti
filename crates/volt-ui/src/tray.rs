//! High-DPI Direct2D system tray `HICON` rendering for Windows 11 notification area.

use crate::controls::{draw_device_outline_icon, draw_filled_device_icon};
use crate::icons::{GlyphKind, draw_glyph, draw_volti_brand_mark};
use crate::render::D2dCanvas;
use crate::theme::ThemeTokens;
use crate::typography::{HAlign, TextStyle, VAlign};
use volt_model::{
    BatteryLevel, Color, ConnectionState, DeviceSnapshot, PointF, PowerState, RectF, ThemeMode,
    TrayIconStyle,
};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::Result;

/// Recommended physical pixel dimension for Windows 11 tray icons at `taskbar_dpi`.
pub fn recommended_tray_icon_px(taskbar_dpi: u32) -> i32 {
    if taskbar_dpi >= 168 {
        48
    } else if taskbar_dpi >= 132 {
        40
    } else {
        32
    }
}

/// Renders either the active peripheral battery icon or the standalone Volti `V•` brand glyph
/// into a crisp straight-alpha `HICON` sized for the taskbar's DPI.
pub fn render_tray_icon(
    canvas: &mut D2dCanvas,
    dev: Option<&DeviceSnapshot>,
    style: TrayIconStyle,
    taskbar_dark: bool,
    icon_px: i32,
    scale_pct: u8,
) -> Result<HICON> {
    let mode = if taskbar_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    let theme = ThemeTokens::resolve(mode, None);
    let factor = match scale_pct {
        0..=112 => 0.84,
        113..=137 => 0.93,
        _ => 1.00,
    };

    canvas.render_hicon(icon_px, |c, dpi| {
        let viewport = RectF::new(0.0, 0.0, 32.0, 32.0);
        c.set_scale_around(PointF::new(16.0, 16.0), factor);
        match dev {
            None => draw_volti_idle_tray_glyph(c, &theme, viewport),
            Some(d) => match style {
                TrayIconStyle::BrandMark => draw_volti_idle_tray_glyph(c, &theme, viewport),
                TrayIconStyle::RingGlyph => draw_tray_ring_glyph(c, &theme, d),
                TrayIconStyle::FillSilhouette => draw_tray_fill_silhouette(c, &theme, dpi, d),
                TrayIconStyle::NumericBar => draw_tray_numeric_bar(c, &theme, d),
            },
        }
        c.reset_transform();
    })
}

fn draw_volti_idle_tray_glyph(canvas: &D2dCanvas, theme: &ThemeTokens, viewport: RectF) {
    let (v_col, dot_col) = if theme.is_dark {
        (Color::from_hex_rgb(0xF3F4F6), Color::from_hex_rgb(0x8CA3BE))
    } else {
        (Color::from_hex_rgb(0x181B22), Color::from_hex_rgb(0x4F729E))
    };
    let mark_rect = RectF::new(
        viewport.x + 2.5,
        viewport.y + 2.5,
        viewport.width - 5.0,
        viewport.height - 5.0,
    );
    draw_volti_brand_mark(canvas, mark_rect, v_col, dot_col, 1.15);
}

fn draw_tray_ring_glyph(canvas: &mut D2dCanvas, theme: &ThemeTokens, dev: &DeviceSnapshot) {
    let center = PointF::new(16.0, 16.0);
    let radius = 14.0;
    let stroke = 3.2;
    let track_col = if theme.is_dark {
        theme.text_primary.with_alpha(0.22)
    } else {
        theme.text_primary.with_alpha(0.20)
    };
    canvas.stroke_ellipse(center, radius, radius, stroke, track_col);

    if dev.connection_state != ConnectionState::Offline
        && let BatteryLevel::Known(pct) = dev.battery
    {
        let sweep = (pct.min(100) as f32 / 100.0) * 360.0;
        let ring_col = theme.battery_vibrant_color(dev);
        canvas.draw_arc(center, radius, -90.0, sweep, stroke, ring_col, true);
    }

    let glyph_col = if dev.connection_state == ConnectionState::Offline {
        theme.text_disabled
    } else {
        theme.text_primary
    };
    draw_device_outline_icon(canvas, RectF::new(7.25, 7.25, 17.5, 17.5), dev.kind, glyph_col, 1.65);

    if dev.power_state == PowerState::Charging {
        let badge = PointF::new(25.2, 25.2);
        canvas.fill_ellipse(badge, 5.2, 5.2, theme.surface);
        draw_glyph(
            canvas,
            RectF::new(badge.x - 4.4, badge.y - 4.4, 8.8, 8.8),
            GlyphKind::ChargingBolt,
            theme.status_charging,
            1.4,
        );
    }
}

fn draw_tray_fill_silhouette(
    canvas: &mut D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    dev: &DeviceSnapshot,
) {
    draw_filled_device_icon(canvas, theme, dpi, RectF::new(0.5, 0.5, 31.0, 31.0), dev);
}

fn draw_tray_numeric_bar(canvas: &mut D2dCanvas, theme: &ThemeTokens, dev: &DeviceSnapshot) {
    let text = match dev.battery {
        BatteryLevel::Known(p) if dev.connection_state != ConnectionState::Offline => {
            format!("{}", p.min(100))
        }
        _ => "—".to_string(),
    };
    let is_charging = dev.connection_state != ConnectionState::Offline
        && dev.power_state == PowerState::Charging;
    let style = if text.len() >= 3 {
        TextStyle::TrayBig3
    } else {
        TextStyle::TrayBig2
    };
    let text_col = if dev.connection_state == ConnectionState::Offline {
        theme.text_disabled
    } else if is_charging
        || (dev.battery.percent().unwrap_or(100) <= dev.low_threshold)
    {
        theme.battery_vibrant_color(dev)
    } else {
        theme.text_primary
    };

    canvas.draw_text(
        &text,
        RectF::new(0.0, -1.0, 32.0, 24.5),
        style,
        text_col,
        HAlign::Center,
        VAlign::Center,
        true,
        false,
    );

    let bar_rect = if is_charging {
        RectF::new(2.0, 26.0, 20.5, 4.0)
    } else {
        RectF::new(2.0, 26.0, 28.0, 4.0)
    };
    let track_col = theme.text_primary.with_alpha(if theme.is_dark { 0.24 } else { 0.20 });
    canvas.fill_rounded_rect(bar_rect, 2.0, track_col);

    if dev.connection_state != ConnectionState::Offline
        && let BatteryLevel::Known(pct) = dev.battery
    {
        let fill_w =
            (bar_rect.width * (pct.min(100) as f32 / 100.0)).max(if pct > 0 { 4.0 } else { 0.0 });
        if fill_w > 0.0 {
            canvas.fill_rounded_rect(
                RectF::new(bar_rect.x, bar_rect.y, fill_w, bar_rect.height),
                2.0,
                theme.battery_vibrant_color(dev),
            );
        }
    }

    if is_charging {
        draw_glyph(
            canvas,
            RectF::new(23.5, 22.5, 8.5, 8.5),
            GlyphKind::ChargingBolt,
            theme.battery_vibrant_color(dev),
            1.4,
        );
    }
}
