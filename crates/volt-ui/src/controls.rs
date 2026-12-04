//! Precision Direct2D Fluent controls for Volt.

use crate::icons::{
    GlyphKind, build_device_silhouette, draw_device_icon_outline, draw_device_internal_details,
    draw_glyph,
};
use crate::layout::{HitId, InteractionState, NodeKind};
use crate::render::D2dCanvas;
use crate::theme::ThemeTokens;
use crate::typography::{HAlign, TextStyle, VAlign};
use volt_model::{
    BatteryLevel, BatteryStatus, Color, ConnectionKind, ConnectionState, ControlState, DeviceKind,
    DeviceSnapshot, EnduranceEstimate, FlyoutMode, Locale, PointF, PowerState, RectF,
};

pub fn draw_focus_indicator(canvas: &D2dCanvas, theme: &ThemeTokens, dpi: f32, rect: RectF, radius: f32) {
    let outer = rect.inset(-2.0);
    canvas.stroke_rounded_rect(outer, radius + 2.0, 1.5, dpi, theme.text_primary);
}

/// Circular battery gauge with silky arc & optical value+unit centering.
pub fn draw_battery_ring(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
    stroke_dip: f32,
    show_center_icon: bool,
) {
    draw_battery_ring_animated(canvas, theme, dpi, rect, dev, stroke_dip, show_center_icon, None);
}

/// Circular battery gauge supporting an optional animated arc percentage `[0.0..=100.0]`.
#[allow(clippy::too_many_arguments)]
pub fn draw_battery_ring_animated(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    _dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
    stroke_dip: f32,
    show_center_icon: bool,
    animated_pct: Option<f32>,
) {
    let r = rect.sanitize();
    let size = r.width.min(r.height);
    if size <= stroke_dip * 2.0 {
        return;
    }
    let center = r.center();
    let radius = (size - stroke_dip) * 0.5;

    canvas.stroke_ellipse(center, radius, radius, stroke_dip, theme.progress_track);

    let accent = theme.battery_accent_color(dev);
    let arc_pct = match (dev.battery, animated_pct) {
        (BatteryLevel::Known(target), Some(anim)) => Some(anim.clamp(0.0, 100.0).max(if target == 0 { 0.0 } else { 0.5 })),
        (BatteryLevel::Known(p), None) => Some(p.min(100) as f32),
        (BatteryLevel::Unknown | BatteryLevel::Unsupported, _) => None,
    };
    if let Some(pct) = arc_pct {
        if pct >= 99.8 {
            canvas.stroke_ellipse(center, radius, radius, stroke_dip, accent);
        } else if pct > 0.2 {
            let sweep = (pct / 100.0) * 360.0;
            canvas.draw_arc(center, radius, -90.0, sweep, stroke_dip, accent, pct >= 3.0);
        }
    }

    if show_center_icon {
        let icon_sz = (size * 0.46).max(10.0);
        let icon_rect = RectF::new(
            center.x - icon_sz * 0.5,
            center.y - icon_sz * 0.5,
            icon_sz,
            icon_sz,
        );
        let icon_color = match dev.connection_state {
            ConnectionState::Offline => theme.status_offline,
            _ => theme.text_primary,
        };
        draw_device_icon_outline(canvas, icon_rect, dev.kind, icon_color, 1.15);
    } else if size >= 44.0 {
        let val_str = match dev.battery {
            BatteryLevel::Known(p) => format!("{}", p.min(100)),
            BatteryLevel::Unknown | BatteryLevel::Unsupported => "—".to_string(),
        };
        let unit = if matches!(dev.battery, BatteryLevel::Known(_)) {
            "%"
        } else {
            ""
        };
        let val_style = if size >= 60.0 {
            TextStyle::RingLarge
        } else {
            TextStyle::RingMedium
        };
        canvas.draw_value_with_unit(
            &val_str,
            unit,
            r,
            val_style,
            TextStyle::RingUnit,
            theme.battery_text_color(dev),
            theme.text_secondary,
            HAlign::Center,
        );
    } else {
        let label = dev.battery.format_short(false);
        canvas.draw_text(
            &label,
            r,
            TextStyle::TaskbarSub,
            theme.battery_text_color(dev),
            HAlign::Center,
            VAlign::Center,
            true,
            false,
        );
    }

    if dev.power_state == PowerState::Charging {
        let badge_sz = (size * 0.28).clamp(8.0, 14.0);
        let badge_rect = RectF::new(
            r.x + size - badge_sz,
            r.y + size - badge_sz,
            badge_sz,
            badge_sz,
        );
        canvas.fill_ellipse(
            badge_rect.center(),
            badge_sz * 0.56,
            badge_sz * 0.56,
            theme.background,
        );
        draw_glyph(canvas, badge_rect, GlyphKind::ChargingBolt, theme.status_charging, 1.2);
    }
}

/// Clean geometric outline device icon.
pub fn draw_device_outline_icon(
    canvas: &D2dCanvas,
    rect: RectF,
    kind: DeviceKind,
    color: Color,
    stroke_dip: f32,
) {
    draw_device_icon_outline(canvas, rect, kind, color, stroke_dip);
}

/// Clean borderless geometric silhouette with soft track, vivid bottom-up semantic fill,
/// knocked-out inner details, and crisp circular charging bolt badge.
pub fn draw_filled_device_icon(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    _dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
) {
    let r = rect.sanitize();
    let size = r.width.min(r.height);
    if size <= 4.0 {
        return;
    }
    let icon_rect = RectF::new(
        r.x + (r.width - size) * 0.5,
        r.y + (r.height - size) * 0.5,
        size,
        size,
    );

    if let Ok(sil_geom) = build_device_silhouette(&canvas.d2d_factory, dev.kind, icon_rect) {
        let track_fill = if theme.is_dark {
            Color::new(1.0, 1.0, 1.0, 0.24)
        } else {
            Color::from_hex_rgb(0x9AA5B4).with_alpha(0.55)
        };
        canvas.draw_geometry_fill(&sil_geom, track_fill);

        if dev.connection_state != ConnectionState::Offline
            && let BatteryLevel::Known(pct_raw) = dev.battery
        {
            let frac = (pct_raw.min(100) as f32) / 100.0;
            let fill_color = theme.battery_vibrant_color(dev);
            canvas.draw_masked_vertical_gradient(
                &sil_geom,
                icon_rect,
                frac,
                fill_color,
                theme.is_high_contrast,
            );
        }
    }

    let detail_w = if size <= 18.5 { 1.0 } else { 1.15 };
    let detail_color = if theme.is_dark {
        Color::new(1.0, 1.0, 1.0, 0.72)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.85)
    };
    draw_device_internal_details(canvas, icon_rect, dev.kind, detail_color, detail_w);

    if dev.power_state == PowerState::Charging {
        let badge_r = (size * 0.24).clamp(4.0, 6.2);
        let badge_c = PointF::new(icon_rect.right() - badge_r * 0.85, icon_rect.bottom() - badge_r * 0.85);
        let badge_bg = if theme.is_dark {
            Color::from_hex_rgb(0x1E293B)
        } else {
            Color::from_hex_rgb(0xFFFFFF)
        };
        canvas.fill_ellipse(badge_c, badge_r, badge_r, badge_bg);
        let bolt_sz = badge_r * 1.45;
        draw_glyph(
            canvas,
            RectF::new(
                badge_c.x - bolt_sz * 0.5,
                badge_c.y - bolt_sz * 0.5,
                bolt_sz,
                bolt_sz,
            ),
            GlyphKind::ChargingBolt,
            theme.battery_vibrant_color(dev),
            1.15,
        );
    }
}

/// Sleek pill progress bar (2.5-4.5 DIP height).
pub fn draw_progress_bar(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
) {
    draw_progress_bar_animated(canvas, theme, dpi, rect, dev, None);
}

/// Sleek pill progress bar supporting smooth animated percentage `[0.0..=100.0]`.
pub fn draw_progress_bar_animated(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    _dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
    animated_pct: Option<f32>,
) {
    let r = rect.sanitize();
    if r.width <= 0.0 || r.height <= 0.0 {
        return;
    }
    let radius = r.height * 0.5;
    canvas.fill_rounded_rect(r, radius, theme.progress_track);

    let pct_opt = match (dev.battery, animated_pct) {
        (BatteryLevel::Known(_), Some(a)) => Some(a.clamp(0.0, 100.0)),
        (BatteryLevel::Known(p), None) => Some(p.min(100) as f32),
        (BatteryLevel::Unknown | BatteryLevel::Unsupported, _) => None,
    };
    if let Some(pct) = pct_opt {
        if pct > 0.2 {
            let fill_w = if pct >= 99.8 {
                r.width
            } else {
                (r.width * (pct / 100.0)).max(r.height).min(r.width)
            };
            let fill_rect = RectF::new(r.x, r.y, fill_w, r.height);
            canvas.fill_rounded_rect(fill_rect, radius, theme.battery_accent_color(dev));
        }
    }
}

/// Windows 11 Fluent ToggleSwitch (40x20 DIP track, 10 DIP corner radius).
pub fn draw_toggle_switch(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    checked: bool,
    state: ControlState,
) {
    draw_toggle_switch_animated(
        canvas,
        theme,
        dpi,
        rect,
        if checked { 1.0 } else { 0.0 },
        state,
    );
}

/// Animated ToggleSwitch where `progress` glides smoothly in `[0.0..=1.0]`.
pub fn draw_toggle_switch_animated(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    progress: f32,
    state: ControlState,
) {
    let t = progress.clamp(0.0, 1.0);
    let r = rect.sanitize();
    let track_w = 40.0;
    let track_h = 20.0;
    let tx = r.x + (r.width - track_w) * 0.5;
    let ty = r.y + (r.height - track_h) * 0.5;
    let track = RectF::new(tx, ty, track_w, track_h);
    let disabled = state == ControlState::Disabled;

    let off_bg = match state {
        ControlState::Hover => theme.control_hover,
        ControlState::Pressed => theme.control_pressed,
        _ => theme.recessed_bg,
    };
    let on_bg = if disabled {
        theme.accent.with_alpha(0.38)
    } else if state == ControlState::Pressed {
        theme.accent.darken(0.12)
    } else if state == ControlState::Hover {
        theme.accent.lighten(0.10)
    } else {
        theme.accent
    };
    let bg = off_bg.lerp(on_bg, t);

    let off_thumb = if disabled {
        theme.text_disabled
    } else {
        theme.text_secondary
    };
    let on_thumb = if disabled {
        theme.on_accent_color().with_alpha(0.6)
    } else {
        theme.on_accent_color()
    };
    let thumb_color = off_thumb.lerp(on_thumb, t);

    canvas.fill_rounded_rect(track, 10.0, bg);
    if t < 0.98 {
        let border = if disabled {
            theme.text_disabled.with_alpha(0.45 * (1.0 - t))
        } else {
            theme.text_secondary.with_alpha(theme.text_secondary.a * (1.0 - t))
        };
        canvas.stroke_rounded_rect(track, 10.0, 1.0, dpi, border);
    }

    let thumb_r = match state {
        ControlState::Hover => 6.8,
        ControlState::Pressed => 7.2,
        _ => 6.0,
    };
    let left_cx = track.x + 10.0;
    let right_cx = track.x + track.width - 10.0;
    let thumb_cx = left_cx + (right_cx - left_cx) * t;
    canvas.fill_ellipse(PointF::new(thumb_cx, track.y + 10.0), thumb_r, thumb_r, thumb_color);

    if state == ControlState::Focused {
        draw_focus_indicator(canvas, theme, dpi, track, 10.0);
    }
}

pub fn draw_button(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    label: &str,
    state: ControlState,
) {
    let r = rect.sanitize();
    let selected = state == ControlState::Selected;
    let disabled = state == ControlState::Disabled;

    let bg = if selected {
        theme.accent
    } else {
        match state {
            ControlState::Hover => theme.control_hover,
            ControlState::Pressed => theme.control_pressed,
            ControlState::Disabled => theme.control_bg.with_alpha(0.35),
            _ => theme.control_bg,
        }
    };

    let fg = if selected {
        theme.on_accent_color()
    } else if disabled {
        theme.text_disabled
    } else {
        theme.text_primary
    };

    canvas.fill_rounded_rect(r, 5.0, bg);
    if !selected {
        canvas.stroke_rounded_rect(r, 5.0, 1.0, dpi, theme.stroke_subtle);
    }
    canvas.draw_text(
        label,
        r.inset(4.0),
        TextStyle::SettingLabel,
        fg,
        HAlign::Center,
        VAlign::Center,
        true,
        true,
    );
    if state == ControlState::Focused {
        draw_focus_indicator(canvas, theme, dpi, r, 5.0);
    }
}

pub fn draw_icon_button(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    glyph: GlyphKind,
    state: ControlState,
    active: bool,
) {
    let r = rect.sanitize();
    let bg = match state {
        ControlState::Hover => theme.control_hover,
        ControlState::Pressed => theme.control_pressed,
        _ if active => theme.accent.with_alpha(0.18),
        _ => Color::TRANSPARENT,
    };
    if bg.a > 0.0 {
        canvas.fill_rounded_rect(r, 5.0, bg);
    }
    let fg = if state == ControlState::Disabled {
        theme.text_disabled
    } else if active {
        theme.accent
    } else if state == ControlState::Hover || state == ControlState::Pressed {
        theme.text_primary
    } else {
        theme.text_primary.with_alpha(0.82)
    };
    let icon_sz = (r.width.min(r.height) * 0.66).clamp(16.0, 20.0);
    let icon_rect = RectF::new(
        r.x + (r.width - icon_sz) * 0.5,
        r.y + (r.height - icon_sz) * 0.5,
        icon_sz,
        icon_sz,
    );
    let stroke = if active || state == ControlState::Hover {
        1.5
    } else {
        1.4
    };
    draw_glyph(canvas, icon_rect, glyph, fg, stroke);
    if state == ControlState::Focused {
        draw_focus_indicator(canvas, theme, dpi, r, 5.0);
    }
}

/// Recessed Win11 segmented pill selector (`Mica | Acrylic | 纯色`, `30秒 | 2分钟 | 5分钟`, etc.).
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented_control(
    canvas: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    labels: &[&str],
    selected_idx: usize,
    base_hit_id: u32,
    enabled: bool,
    accent_selected: bool,
) {
    draw_segmented_control_animated(
        canvas,
        interaction,
        theme,
        dpi,
        rect,
        labels,
        selected_idx,
        selected_idx as f32,
        base_hit_id,
        enabled,
        accent_selected,
    );
}

/// Animated Win11 segmented pill selector where `active_pos` glides smoothly between segment indices.
#[allow(clippy::too_many_arguments)]
pub fn draw_segmented_control_animated(
    canvas: &D2dCanvas,
    interaction: &mut InteractionState,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    labels: &[&str],
    selected_idx: usize,
    active_pos: f32,
    base_hit_id: u32,
    enabled: bool,
    accent_selected: bool,
) {
    let r = rect.sanitize();
    if labels.is_empty() || r.width <= 0.0 || r.height <= 0.0 {
        return;
    }
    canvas.fill_rounded_rect(r, 6.0, theme.recessed_bg);
    canvas.stroke_rounded_rect(r, 6.0, 1.0, dpi, theme.stroke_subtle);

    let pad = 2.0;
    let inner_w = (r.width - pad * 2.0).max(1.0);
    let seg_w = inner_w / labels.len() as f32;
    let seg_h = (r.height - pad * 2.0).max(1.0);

    // Draw inactive hover pills first, then gliding active pill, then labels
    for i in 0..labels.len() {
        let seg_r = RectF::new(r.x + pad + i as f32 * seg_w, r.y + pad, seg_w, seg_h);
        let id = HitId(base_hit_id + i as u32);
        interaction.push(id, NodeKind::Pill, seg_r, enabled, true);
        let st = interaction.state_for(id, enabled, selected_idx == i);
        if selected_idx != i {
            let hover_bg = match st {
                ControlState::Hover => theme.control_bg,
                ControlState::Pressed => theme.control_pressed,
                _ => Color::TRANSPARENT,
            };
            if hover_bg.a > 0.0 {
                canvas.fill_rounded_rect(seg_r, 4.5, hover_bg);
            }
        }
    }

    let clamped_pos = active_pos.clamp(0.0, (labels.len().saturating_sub(1)) as f32);
    let active_r = RectF::new(r.x + pad + clamped_pos * seg_w, r.y + pad, seg_w, seg_h);
    let active_bg = if accent_selected {
        if enabled { theme.accent } else { theme.accent.with_alpha(0.45) }
    } else {
        theme.control_hover
    };
    canvas.fill_rounded_rect(active_r, 4.5, active_bg);

    for (i, label) in labels.iter().enumerate() {
        let seg_r = RectF::new(r.x + pad + i as f32 * seg_w, r.y + pad, seg_w, seg_h);
        let id = HitId(base_hit_id + i as u32);
        let st = interaction.state_for(id, enabled, selected_idx == i);
        let is_sel = selected_idx == i;

        let fg = if !enabled {
            theme.text_disabled
        } else if is_sel && accent_selected {
            theme.on_accent_color()
        } else if is_sel {
            theme.text_primary
        } else {
            theme.text_secondary
        };

        canvas.draw_text(
            label,
            seg_r.inset(2.0),
            TextStyle::Caption,
            fg,
            HAlign::Center,
            VAlign::Center,
            true,
            true,
        );
        if st == ControlState::Focused {
            draw_focus_indicator(canvas, theme, dpi, seg_r, 4.5);
        }
    }
}

fn format_connection_label(conn: ConnectionKind, locale: Locale) -> &'static str {
    conn.display_label(locale)
}

/// Calm Windows 11 flyout device card supporting both `Compact` (44 DIP) and `Detailed` (64 DIP) modes.
#[allow(clippy::too_many_arguments)]
pub fn draw_device_row(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
    locale: Locale,
    state: ControlState,
    mode: FlyoutMode,
    expanded: Option<bool>,
) {
    let r = rect.sanitize();
    let bg = match state {
        ControlState::Hover => theme.card_hover,
        ControlState::Pressed => theme.card_pressed,
        ControlState::Selected => theme.card_hover,
        _ => theme.card_bg,
    };
    let radius = if mode == FlyoutMode::Compact { 7.0 } else { 8.0 };
    canvas.fill_rounded_rect(r, radius, bg);
    canvas.stroke_rounded_rect(r, radius, 1.0, dpi, theme.stroke_subtle);

    let pad_x = 12.0;
    let right_edge = r.right() - pad_x;
    let chev_w = 14.0;
    let icon_color = if dev.connection_state == ConnectionState::Offline {
        theme.status_offline
    } else {
        theme.text_secondary
    };
    let name_color = if dev.connection_state == ConnectionState::Offline {
        theme.status_offline
    } else {
        theme.text_primary
    };
    let pct_text = dev.battery.format_short(true);
    let pct_color = match dev.status() {
        BatteryStatus::Normal => theme.text_primary,
        _ => theme.battery_accent_color(dev),
    };

    if mode == FlyoutMode::Compact {
        let icon_rect = RectF::new(r.x + pad_x, r.y + (r.height - 18.0) * 0.5, 18.0, 18.0);
        draw_device_icon_outline(canvas, icon_rect, dev.kind, icon_color, 1.15);

        let pct_w = 40.0;
        let bar_w = 72.0;
        let pct_x = right_edge - chev_w - 4.0 - pct_w;
        let bar_x = pct_x - 8.0 - bar_w;
        let bolt_gap = if dev.power_state == PowerState::Charging { 15.0 } else { 0.0 };
        let text_left = icon_rect.right() + 10.0;
        let name_w = (bar_x - bolt_gap - text_left - 6.0).max(48.0);

        canvas.draw_text(
            &dev.name,
            RectF::new(text_left, r.y, name_w, r.height),
            TextStyle::DeviceName,
            name_color,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        if dev.power_state == PowerState::Charging {
            draw_glyph(
                canvas,
                RectF::new(bar_x - 16.0, r.y + (r.height - 12.0) * 0.5, 12.0, 12.0),
                GlyphKind::ChargingBolt,
                theme.status_charging,
                1.2,
            );
        }

        draw_progress_bar(
            canvas,
            theme,
            dpi,
            RectF::new(bar_x, r.y + (r.height - 3.5) * 0.5, bar_w, 3.5),
            dev,
        );

        canvas.draw_text(
            &pct_text,
            RectF::new(pct_x, r.y, pct_w, r.height),
            TextStyle::DevicePercent,
            pct_color,
            HAlign::Right,
            VAlign::Center,
            true,
            false,
        );
    } else {
        let has_footer = r.height >= 74.0;
        let top_area_h = if has_footer { 53.0 } else { r.height };
        let icon_rect = RectF::new(r.x + pad_x, r.y + (top_area_h - 20.0) * 0.5, 20.0, 20.0);
        draw_device_icon_outline(canvas, icon_rect, dev.kind, icon_color, 1.2);

        let bar_w = 100.0;
        let right_col_x = right_edge - chev_w - 6.0 - bar_w;
        let text_left = icon_rect.right() + 12.0;
        let charging_chip_w = if dev.power_state == PowerState::Charging { 56.0 } else { 0.0 };
        let name_w = (right_col_x - charging_chip_w - text_left - 8.0).max(48.0);

        canvas.draw_text(
            &dev.name,
            RectF::new(text_left, r.y + 9.0, name_w, 20.0),
            TextStyle::DeviceName,
            name_color,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        let conn_lbl = format_connection_label(dev.connection, locale);
        let status_lbl = match (dev.status(), locale) {
            (BatteryStatus::Normal, Locale::ZhCn) => "正常",
            (BatteryStatus::Normal, Locale::EnUs) => "Normal",
            (BatteryStatus::Low, Locale::ZhCn) => "低电量",
            (BatteryStatus::Low, Locale::EnUs) => "Low",
            (BatteryStatus::Critical, Locale::ZhCn) => "严重低电",
            (BatteryStatus::Critical, Locale::EnUs) => "Critical",
            (BatteryStatus::Charging, Locale::ZhCn) => "充电中",
            (BatteryStatus::Charging, Locale::EnUs) => "Charging",
            (BatteryStatus::Full, Locale::ZhCn) => "已充满",
            (BatteryStatus::Full, Locale::EnUs) => "Full",
            (BatteryStatus::Offline, Locale::ZhCn) => "已离线",
            (BatteryStatus::Offline, Locale::EnUs) => "Offline",
            (BatteryStatus::Unknown, Locale::ZhCn) => "未知",
            (BatteryStatus::Unknown, Locale::EnUs) => "Unknown",
        };
        let sub_text = if dev.connection_state == ConnectionState::Offline
            || dev.power_state == PowerState::Charging
        {
            format!("{conn_lbl} · {status_lbl}")
        } else {
            match dev.endurance {
                EnduranceEstimate::ExactHours(_)
                | EnduranceEstimate::Days(_)
                | EnduranceEstimate::DayRange(_, _)
                | EnduranceEstimate::Estimating => {
                    format!("{conn_lbl} · {} · {status_lbl}", dev.endurance.format_text(locale))
                }
                _ => {
                    format!("{conn_lbl} · {status_lbl}")
                }
            }
        };
        canvas.draw_text(
            &sub_text,
            RectF::new(text_left, r.y + 30.0, (right_col_x - text_left - 8.0).max(48.0), 16.0),
            TextStyle::Endurance,
            theme.text_secondary,
            HAlign::Left,
            VAlign::Center,
            false,
            true,
        );

        if dev.power_state == PowerState::Charging {
            let chip_r = RectF::new(right_col_x - 2.0, r.y + 10.0, 56.0, 17.0);
            canvas.fill_rounded_rect(chip_r, 8.5, theme.status_charging.with_alpha(0.16));
            draw_glyph(
                canvas,
                RectF::new(chip_r.x + 5.0, chip_r.y + 3.0, 11.0, 11.0),
                GlyphKind::ChargingBolt,
                theme.status_charging,
                1.2,
            );
            canvas.draw_text(
                if locale == Locale::ZhCn { "充电中" } else { "Chg" },
                RectF::new(chip_r.x + 17.0, chip_r.y, chip_r.width - 21.0, chip_r.height),
                TextStyle::Caption,
                theme.status_charging,
                HAlign::Left,
                VAlign::Center,
                false,
                false,
            );
        }
        canvas.draw_text(
            &pct_text,
            RectF::new(right_col_x, r.y + 9.0, bar_w, 18.0),
            TextStyle::DevicePercent,
            pct_color,
            HAlign::Right,
            VAlign::Center,
            true,
            false,
        );

        let bar_rect = RectF::new(right_col_x, r.y + 35.0, bar_w, 4.0);
        draw_progress_bar(canvas, theme, dpi, bar_rect, dev);

        if has_footer {
            let div_y = r.y + 52.0;
            canvas.draw_line_snapped(
                PointF::new(r.x + pad_x, div_y),
                PointF::new(right_edge, div_y),
                1.0,
                dpi,
                theme.divider,
            );
            let proto = if dev.protocol_label.is_empty() {
                conn_lbl.to_string()
            } else {
                dev.protocol_label.clone()
            };
            let foot_w = right_edge - (r.x + pad_x);
            let left_foot_w = (foot_w * 0.56).max(120.0);
            canvas.draw_text(
                &proto,
                RectF::new(r.x + pad_x, div_y + 4.0, left_foot_w, 20.0),
                TextStyle::Caption,
                theme.text_tertiary,
                HAlign::Left,
                VAlign::Center,
                true,
                true,
            );
            let low_lbl = if dev.low_threshold == 0 {
                if locale == Locale::ZhCn { "关闭".to_string() } else { "Off".to_string() }
            } else {
                format!("{}%", dev.low_threshold)
            };
            let right_foot = if locale == Locale::ZhCn {
                format!("刷新 {} · 低电 {}", dev.refresh_interval_label, low_lbl)
            } else {
                format!("Poll {} · Low {}", dev.refresh_interval_label, low_lbl)
            };
            canvas.draw_text(
                &right_foot,
                RectF::new(
                    r.x + pad_x + left_foot_w + 6.0,
                    div_y + 4.0,
                    foot_w - left_foot_w - 6.0,
                    20.0,
                ),
                TextStyle::Caption,
                theme.text_tertiary,
                HAlign::Right,
                VAlign::Center,
                true,
                true,
            );
        }
    }

    let chev_top_h = if mode == FlyoutMode::Detailed && r.height >= 74.0 {
        53.0
    } else {
        r.height
    };
    let chev_rect = RectF::new(right_edge - 13.0, r.y + (chev_top_h - 13.0) * 0.5, 13.0, 13.0);
    let chev_glyph = match expanded {
        Some(true) => GlyphKind::ChevronUp,
        Some(false) => GlyphKind::ChevronDown,
        None => GlyphKind::ChevronRight,
    };
    draw_glyph(canvas, chev_rect, chev_glyph, theme.text_tertiary, 1.3);

    if state == ControlState::Focused {
        draw_focus_indicator(canvas, theme, dpi, r, radius);
    }
}

/// Ultra-minimalist single-line Mini Bar row: `[icon] Name  [━━━━──]  86%`.
pub fn draw_mini_bar_row(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
) {
    let r = rect.sanitize();
    let pad_x = 12.0;
    let icon_rect = RectF::new(r.x + pad_x, r.y + (r.height - 18.0) * 0.5, 18.0, 18.0);
    draw_device_icon_outline(canvas, icon_rect, dev.kind, theme.text_secondary, 1.15);

    let pct_w = 42.0;
    let name_x = icon_rect.right() + 10.0;
    let name_w = ((r.width - pad_x * 2.0) * 0.36).clamp(72.0, 130.0);
    canvas.draw_text(
        &dev.name,
        RectF::new(name_x, r.y, name_w, r.height),
        TextStyle::SettingLabel,
        theme.text_primary,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
    );

    let bar_x = name_x + name_w + 10.0;
    let bar_w = (r.right() - pad_x - pct_w - 8.0 - bar_x).max(32.0);
    let bar_y = r.y + (r.height - 4.0) * 0.5;
    draw_progress_bar(canvas, theme, dpi, RectF::new(bar_x, bar_y, bar_w, 4.0), dev);

    let pct_rect = RectF::new(r.right() - pad_x - pct_w, r.y, pct_w, r.height);
    canvas.draw_text(
        &dev.battery.format_short(true),
        pct_rect,
        TextStyle::DevicePercent,
        theme.battery_text_color(dev),
        HAlign::Right,
        VAlign::Center,
        true,
        false,
    );
}
