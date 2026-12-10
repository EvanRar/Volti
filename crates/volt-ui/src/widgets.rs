//! Shared renderers for all 8 core taskbar styles + refined desktop card widgets.

use crate::controls::{
    draw_device_outline_icon, draw_filled_device_icon, draw_mini_bar_row, draw_progress_bar,
};
use crate::icons::{GlyphKind, draw_glyph};
use crate::render::D2dCanvas;
use crate::theme::ThemeTokens;
use crate::typography::{HAlign, TextStyle, VAlign};
use volt_model::{
    BatteryLevel, Color, DeviceSnapshot, Locale, PointF, PowerState, RectF, WidgetStyle,
};

fn draw_charging_corner_badge(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dev: &DeviceSnapshot,
    center: PointF,
    radius: f32,
) {
    let bg = if theme.is_dark {
        Color::from_hex_rgb(0x141A24).with_alpha(0.92)
    } else {
        Color::from_hex_rgb(0xFFFFFF).with_alpha(0.95)
    };
    canvas.fill_ellipse(center, radius, radius, bg);
    let bolt_sz = radius * 1.6;
    draw_glyph(
        canvas,
        RectF::new(
            center.x - bolt_sz * 0.5,
            center.y - bolt_sz * 0.5,
            bolt_sz,
            bolt_sz,
        ),
        GlyphKind::ChargingBolt,
        theme.battery_vibrant_color(dev),
        1.2,
    );
}

/// Computes a tight, optically balanced taskbar pill width (in DIP) for `devices`.
pub fn estimated_bar_dip_width(style: WidgetStyle, devices: &[DeviceSnapshot]) -> f32 {
    let visible: Vec<&DeviceSnapshot> = devices
        .iter()
        .filter(|d| d.show_in_widget)
        .take(4)
        .collect();
    let count = visible.len().clamp(1, 4);
    let n = count as f32;
    let body = match style {
        WidgetStyle::Inline => {
            if visible.is_empty() {
                52.0
            } else {
                let slots_w: f32 = visible
                    .iter()
                    .map(|d| {
                        let txt = d.battery.format_short(true);
                        let txt_w = match txt.chars().count() {
                            0 | 1 => 16.0,
                            2 => 21.0,
                            3 => 28.0,
                            _ => 36.0,
                        };
                        18.5 + 4.5 + txt_w
                    })
                    .sum();
                slots_w + (count.saturating_sub(1) as f32) * 12.0
            }
        }
        WidgetStyle::Numeric => {
            if visible.is_empty() {
                34.0
            } else {
                let slots_w: f32 = visible
                    .iter()
                    .map(|d| {
                        let txt = d.battery.format_short(true);
                        let txt_w = match txt.chars().count() {
                            0 | 1 => 16.0,
                            2 => 21.0,
                            3 => 28.0,
                            _ => 36.0,
                        };
                        txt_w + if d.power_state == PowerState::Charging { 12.0 } else { 0.0 }
                    })
                    .sum();
                slots_w + (count.saturating_sub(1) as f32) * 10.0
            }
        }
        WidgetStyle::Fill => n * 26.0 + (n - 1.0) * 14.0,
        WidgetStyle::Ring => n * 28.0 + (n - 1.0) * 12.0,
        WidgetStyle::Array => n * 34.0 + (n - 1.0) * 8.0 + 12.0,
        _ => n * 52.0 + (n - 1.0) * 12.0,
    };
    body + 20.0
}

/// Draws up to `max_devices` devices in the requested `WidgetStyle` inside `bounds`.
pub fn draw_widget_style(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    bounds: RectF,
    devices: &[DeviceSnapshot],
    style: WidgetStyle,
    locale: Locale,
    show_percent_sign: bool,
) {
    let r = bounds.sanitize();
    let visible: Vec<&DeviceSnapshot> = devices
        .iter()
        .filter(|d| d.show_in_widget)
        .take(4)
        .collect();
    if visible.is_empty() || r.width <= 0.0 || r.height <= 0.0 {
        return;
    }

    match style {
        WidgetStyle::Numeric => {
            let gap = 10.0;
            let items: Vec<(&DeviceSnapshot, String, f32, bool)> = visible
                .iter()
                .map(|&dev| {
                    let text = dev.battery.format_short(show_percent_sign);
                    let tw = canvas
                        .measure_text(&text, TextStyle::TaskbarDigit, true)
                        .width
                        .max(14.0);
                    let chg = dev.power_state == PowerState::Charging;
                    let sw = tw + if chg { 12.0 } else { 0.0 };
                    (dev, text, sw, chg)
                })
                .collect();
            let total_w: f32 = items.iter().map(|i| i.2).sum::<f32>()
                + (items.len().saturating_sub(1) as f32) * gap;
            let mut x = r.x + ((r.width - total_w) * 0.5).max(0.0);
            for (dev, text, sw, chg) in items {
                let col = if dev.connection_state == volt_model::ConnectionState::Offline {
                    theme.status_offline
                } else {
                    theme.battery_vibrant_color(dev)
                };
                let tw = sw - if chg { 12.0 } else { 0.0 };
                canvas.draw_text(
                    &text,
                    RectF::new(x, r.y, tw, r.height),
                    TextStyle::TaskbarDigit,
                    col,
                    HAlign::Center,
                    VAlign::Center,
                    true,
                    false,
                );
                if chg {
                    draw_glyph(
                        canvas,
                        RectF::new(x + tw + 1.5, r.y + (r.height - 10.5) * 0.5, 10.5, 10.5),
                        GlyphKind::ChargingBolt,
                        col,
                        1.25,
                    );
                }
                x += sw + gap;
            }
        }
        WidgetStyle::Inline => {
            let gap = 12.0;
            let items: Vec<(&DeviceSnapshot, String, f32)> = visible
                .iter()
                .map(|&dev| {
                    let text = dev.battery.format_short(show_percent_sign);
                    let tw = canvas
                        .measure_text(&text, TextStyle::TaskbarDigit, true)
                        .width
                        .max(14.0);
                    (dev, text, 18.5 + 4.5 + tw)
                })
                .collect();
            let total_w: f32 = items.iter().map(|i| i.2).sum::<f32>()
                + (items.len().saturating_sub(1) as f32) * gap;
            let mut x = r.x + ((r.width - total_w) * 0.5).max(0.0);
            for (dev, text, sw) in items {
                let icon_rect = RectF::new(x, r.y + (r.height - 18.5) * 0.5, 18.5, 18.5);
                draw_device_outline_icon(canvas, icon_rect, dev.kind, theme.text_primary, 1.45);
                if dev.power_state == PowerState::Charging {
                    draw_charging_corner_badge(
                        canvas,
                        theme,
                        dev,
                        PointF::new(icon_rect.right() - 1.5, icon_rect.bottom() - 2.0),
                        4.6,
                    );
                }
                let txt_rect = RectF::new(x + 23.0, r.y, (sw - 23.0).max(12.0), r.height);
                let col = if dev.connection_state == volt_model::ConnectionState::Offline {
                    theme.status_offline
                } else {
                    theme.battery_vibrant_color(dev)
                };
                canvas.draw_text(
                    &text,
                    txt_rect,
                    TextStyle::TaskbarDigit,
                    col,
                    HAlign::Left,
                    VAlign::Center,
                    true,
                    false,
                );
                x += sw + gap;
            }
        }
        WidgetStyle::Array => {
            let slot_w = 34.0;
            let gap = 8.0;
            let n = visible.len() as f32;
            let content_w = n * slot_w + (n - 1.0).max(0.0) * gap + 12.0;
            let pill_w = content_w.min(r.width);
            let pill_x = r.x + ((r.width - pill_w) * 0.5).max(0.0);
            let pill = RectF::new(pill_x, r.y + 1.5, pill_w, (r.height - 3.0).max(28.0));
            let pill_bg = if theme.is_dark {
                Color::new(1.0, 1.0, 1.0, 0.08)
            } else {
                Color::new(1.0, 1.0, 1.0, 0.62)
            };
            canvas.fill_rounded_rect(pill, 7.5, pill_bg);
            canvas.stroke_rounded_rect(pill, 7.5, 1.0, dpi, theme.stroke_subtle);

            let mut x = pill.x + 6.0;
            for (idx, dev) in visible.into_iter().enumerate() {
                if idx > 0 {
                    let div_x = x - gap * 0.5;
                    canvas.draw_line_snapped(
                        PointF::new(div_x, pill.y + 6.5),
                        PointF::new(div_x, pill.bottom() - 6.5),
                        1.0,
                        dpi,
                        theme.divider,
                    );
                }
                let col = if dev.connection_state == volt_model::ConnectionState::Offline {
                    theme.status_offline
                } else {
                    theme.battery_vibrant_color(dev)
                };
                let icon_col = if dev.connection_state == volt_model::ConnectionState::Offline {
                    theme.status_offline
                } else {
                    theme.text_primary.with_alpha(0.88)
                };
                let charging = dev.power_state == PowerState::Charging;
                let icon_sz = 13.5;
                let icon_x = x + (slot_w - icon_sz) * 0.5 - if charging { 2.5 } else { 0.0 };
                draw_device_outline_icon(
                    canvas,
                    RectF::new(icon_x, pill.y + 3.5, icon_sz, icon_sz),
                    dev.kind,
                    icon_col,
                    1.25,
                );
                if charging {
                    draw_glyph(
                        canvas,
                        RectF::new(x + slot_w - 9.5, pill.y + 4.0, 8.5, 8.5),
                        GlyphKind::ChargingBolt,
                        col,
                        1.2,
                    );
                }
                let text = dev.battery.format_short(false);
                canvas.draw_text(
                    &text,
                    RectF::new(x, pill.y + 17.0, slot_w, (pill.height - 18.0).max(14.0)),
                    TextStyle::RingMedium,
                    col,
                    HAlign::Center,
                    VAlign::Center,
                    true,
                    false,
                );
                x += slot_w + gap;
            }
        }
        WidgetStyle::Ring => {
            let ring_sz = (r.height - 4.0).clamp(26.0, 30.0);
            let gap = 12.0;
            let total_w = (visible.len() as f32) * ring_sz
                + (visible.len().saturating_sub(1) as f32) * gap;
            let mut x = r.x + ((r.width - total_w) * 0.5).max(0.0);
            for dev in visible {
                let ring_rect = RectF::new(x, r.y + (r.height - ring_sz) * 0.5, ring_sz, ring_sz);
                let c = ring_rect.center();
                let rad = (ring_sz - 2.8) * 0.5;
                canvas.stroke_ellipse(c, rad, rad, 2.6, theme.progress_track);
                if dev.connection_state != volt_model::ConnectionState::Offline
                    && let BatteryLevel::Known(pct) = dev.battery
                    && pct > 0
                {
                    let col = theme.battery_vibrant_color(dev);
                    if pct >= 100 {
                        canvas.stroke_ellipse(c, rad, rad, 2.6, col);
                    } else {
                        let sweep = (pct as f32 / 100.0) * 360.0;
                        canvas.draw_arc(c, rad, -90.0, sweep, 2.6, col, pct >= 4);
                    }
                }
                let glyph_sz = (ring_sz * 0.52).max(14.0);
                draw_device_outline_icon(
                    canvas,
                    RectF::new(c.x - glyph_sz * 0.5, c.y - glyph_sz * 0.5, glyph_sz, glyph_sz),
                    dev.kind,
                    theme.text_primary,
                    1.35,
                );
                if dev.power_state == PowerState::Charging {
                    draw_charging_corner_badge(
                        canvas,
                        theme,
                        dev,
                        PointF::new(ring_rect.right() - 3.5, ring_rect.bottom() - 3.5),
                        5.0,
                    );
                }
                x += ring_sz + gap;
            }
        }
        WidgetStyle::Fill => {
            let icon_sz = (r.height - 6.0).clamp(24.0, 28.0);
            let gap = 14.0;
            let total_w = (visible.len() as f32) * icon_sz
                + (visible.len().saturating_sub(1) as f32) * gap;
            let mut x = r.x + ((r.width - total_w) * 0.5).max(0.0);
            for dev in visible {
                let icon_rect = RectF::new(x, r.y + (r.height - icon_sz) * 0.5, icon_sz, icon_sz);
                draw_filled_device_icon(canvas, theme, dpi, icon_rect, dev);
                x += icon_sz + gap;
            }
        }
        WidgetStyle::Linear => {
            let slot_w = 60.0;
            let gap = 12.0;
            let mut x = r.x;
            for dev in visible {
                let icon_rect = RectF::new(x, r.y + 4.0, 15.0, 15.0);
                draw_device_outline_icon(canvas, icon_rect, dev.kind, theme.text_primary, 1.08);
                if dev.power_state == PowerState::Charging {
                    draw_charging_corner_badge(
                        canvas,
                        theme,
                        dev,
                        PointF::new(icon_rect.right() - 1.0, icon_rect.bottom() - 1.0),
                        3.8,
                    );
                }
                let text = dev.battery.format_short(show_percent_sign);
                let txt_rect = RectF::new(x + 18.0, r.y + 3.0, slot_w - 18.0, 18.0);
                canvas.draw_text(
                    &text,
                    txt_rect,
                    TextStyle::TaskbarDigit,
                    theme.battery_text_color(dev),
                    HAlign::Right,
                    VAlign::Center,
                    true,
                    false,
                );
                let bar_rect = RectF::new(x, r.y + 24.0, slot_w, 2.5);
                draw_progress_bar(canvas, theme, dpi, bar_rect, dev);
                x += slot_w + gap;
            }
        }
        WidgetStyle::Endurance => {
            let slot_w = 84.0;
            let gap = 10.0;
            let mut x = r.x;
            for dev in visible {
                let icon_rect = RectF::new(x, r.y + 5.0, 15.0, 15.0);
                draw_device_outline_icon(canvas, icon_rect, dev.kind, theme.text_primary, 1.08);
                if dev.power_state == PowerState::Charging {
                    draw_charging_corner_badge(
                        canvas,
                        theme,
                        dev,
                        PointF::new(icon_rect.right() - 1.0, icon_rect.bottom() - 1.0),
                        3.8,
                    );
                }
                let pct = dev.battery.format_short(show_percent_sign);
                let top_rect = RectF::new(x + 19.0, r.y + 2.0, slot_w - 19.0, 17.0);
                canvas.draw_text(
                    &pct,
                    top_rect,
                    TextStyle::TaskbarDigit,
                    theme.battery_text_color(dev),
                    HAlign::Left,
                    VAlign::Center,
                    true,
                    false,
                );
                let end_txt = dev.endurance.format_compact(locale);
                let sub_rect = RectF::new(x + 19.0, r.y + 19.0, slot_w - 19.0, 14.0);
                canvas.draw_text(
                    &end_txt,
                    sub_rect,
                    TextStyle::TaskbarSub,
                    theme.text_secondary,
                    HAlign::Left,
                    VAlign::Center,
                    false,
                    true,
                );
                x += slot_w + gap;
            }
        }
        WidgetStyle::Compact => {
            let col_w = 60.0;
            let col_gap = 12.0;
            let row_h = (r.height * 0.5).max(16.0);
            for (idx, dev) in visible.into_iter().enumerate() {
                let col = (idx / 2) as f32;
                let row = (idx % 2) as f32;
                let x = r.x + col * (col_w + col_gap);
                let y = r.y + row * row_h;
                let icon_rect = RectF::new(x, y + (row_h - 13.0) * 0.5, 13.0, 13.0);
                draw_device_outline_icon(canvas, icon_rect, dev.kind, theme.text_primary, 1.05);
                if dev.power_state == PowerState::Charging {
                    draw_charging_corner_badge(
                        canvas,
                        theme,
                        dev,
                        PointF::new(icon_rect.right() - 1.0, icon_rect.bottom() - 1.0),
                        3.4,
                    );
                }
                let pct = dev.battery.format_short(show_percent_sign);
                let txt_rect = RectF::new(x + 17.0, y, col_w - 17.0, row_h);
                canvas.draw_text(
                    &pct,
                    txt_rect,
                    TextStyle::TaskbarSub,
                    theme.battery_text_color(dev),
                    HAlign::Left,
                    VAlign::Center,
                    true,
                    false,
                );
            }
        }
    }
}

/// 2x2 Desktop Quad Grid card: subtle crosshair dividers, icon + status dot on top, DisplayLarge number below.
pub fn draw_quad_grid_widget(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    devices: &[DeviceSnapshot],
) {
    let r = rect.sanitize();
    canvas.fill_rounded_rect(r, 12.0, theme.card_bg);
    canvas.stroke_rounded_rect(r, 12.0, 1.0, dpi, theme.stroke_subtle);

    let pad = 12.0;
    let mid_x = r.x + r.width * 0.5;
    let mid_y = r.y + r.height * 0.5;
    canvas.draw_line_snapped(
        PointF::new(mid_x, r.y + pad),
        PointF::new(mid_x, r.bottom() - pad),
        1.0,
        dpi,
        theme.divider,
    );
    canvas.draw_line_snapped(
        PointF::new(r.x + pad, mid_y),
        PointF::new(r.right() - pad, mid_y),
        1.0,
        dpi,
        theme.divider,
    );

    let cw = r.width * 0.5;
    let ch = r.height * 0.5;
    for (i, dev) in devices.iter().take(4).enumerate() {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let cell = RectF::new(r.x + col * cw, r.y + row * ch, cw, ch);

        let icon_r = RectF::new(cell.x + cw * 0.5 - 16.0, cell.y + 12.0, 18.0, 18.0);
        draw_device_outline_icon(canvas, icon_r, dev.kind, theme.text_secondary, 1.15);

        let dot_color = theme.battery_accent_color(dev);
        canvas.fill_ellipse(
            PointF::new(cell.x + cw * 0.5 + 11.0, cell.y + 21.0),
            3.2,
            3.2,
            dot_color,
        );

        let num_str = dev.battery.format_short(false);
        canvas.draw_text(
            &num_str,
            RectF::new(cell.x + 6.0, cell.y + 32.0, cw - 12.0, ch - 36.0),
            TextStyle::DisplayLarge,
            theme.text_primary,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
        );
    }
}

/// Stacked minimalist desktop Mini Bar card.
pub fn draw_mini_bar_card_widget(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    devices: &[DeviceSnapshot],
) {
    let r = rect.sanitize();
    canvas.fill_rounded_rect(r, 10.0, theme.card_bg);
    canvas.stroke_rounded_rect(r, 10.0, 1.0, dpi, theme.stroke_subtle);

    let count = devices.len().min(3);
    if count == 0 {
        return;
    }
    let row_h = r.height / count as f32;
    for (i, dev) in devices.iter().take(count).enumerate() {
        let row_r = RectF::new(r.x, r.y + i as f32 * row_h, r.width, row_h);
        if i > 0 {
            canvas.draw_line_snapped(
                PointF::new(r.x + 12.0, row_r.y),
                PointF::new(r.right() - 12.0, row_r.y),
                1.0,
                dpi,
                theme.divider,
            );
        }
        draw_mini_bar_row(canvas, theme, dpi, row_r, dev);
    }
}

/// Soft Tile desktop widget (`柔角方块`): big `86` + small `%` + short accent pill below.
pub fn draw_soft_tile_widget(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
) {
    let r = rect.sanitize();
    canvas.fill_rounded_rect(r, 16.0, theme.card_bg);
    canvas.stroke_rounded_rect(r, 16.0, 1.0, dpi, theme.stroke_subtle);

    let num_str = dev.battery.format_short(false);
    let unit = if matches!(dev.battery, BatteryLevel::Known(_)) {
        "%"
    } else {
        ""
    };
    canvas.draw_value_with_unit(
        &num_str,
        unit,
        RectF::new(r.x + 8.0, r.y + 10.0, r.width - 16.0, r.height - 32.0),
        TextStyle::DisplayLarge,
        TextStyle::UnitSmall,
        theme.text_primary,
        theme.text_secondary,
        HAlign::Center,
    );

    let bar_w = (r.width * 0.42).max(26.0);
    let bar_r = RectF::new(r.x + (r.width - bar_w) * 0.5, r.bottom() - 18.0, bar_w, 3.5);
    draw_progress_bar(canvas, theme, dpi, bar_r, dev);
}

/// Horizontal Capsule widget (`横向胶囊`): pill container + vertical battery fill icon + `86%`.
pub fn draw_capsule_widget(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
) {
    let r = rect.sanitize();
    let rad = r.height * 0.5;
    canvas.fill_rounded_rect(r, rad, theme.card_bg);
    canvas.stroke_rounded_rect(r, rad, 1.0, dpi, theme.stroke_subtle);

    // Mini vertical battery pill on left
    let bat_w = 10.0;
    let bat_h = 15.0;
    let bx = r.x + 14.0;
    let by = r.y + (r.height - bat_h) * 0.5;
    let bat_r = RectF::new(bx, by + 2.0, bat_w, bat_h - 2.0);
    canvas.fill_rounded_rect(
        RectF::new(bx + 3.0, by, 4.0, 2.0),
        1.0,
        theme.battery_accent_color(dev),
    );
    canvas.fill_rounded_rect(bat_r, 2.5, theme.progress_track);
    if let BatteryLevel::Known(pct) = dev.battery {
        let fh = (bat_r.height * (pct.min(100) as f32 / 100.0)).max(2.0);
        if pct > 0 {
            canvas.fill_rounded_rect(
                RectF::new(bat_r.x, bat_r.bottom() - fh, bat_r.width, fh),
                2.5,
                theme.battery_accent_color(dev),
            );
        }
    }

    let num_str = dev.battery.format_short(false);
    let unit = if matches!(dev.battery, BatteryLevel::Known(_)) {
        "%"
    } else {
        ""
    };
    canvas.draw_value_with_unit(
        &num_str,
        unit,
        RectF::new(bx + bat_w + 6.0, r.y, r.width - (bx - r.x + bat_w + 14.0), r.height),
        TextStyle::DisplayMedium,
        TextStyle::UnitSmall,
        theme.text_primary,
        theme.text_secondary,
        HAlign::Center,
    );
}

/// Classic horizontal Battery card widget (`经典电池`).
pub fn draw_classic_battery_widget(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    dpi: f32,
    rect: RectF,
    dev: &DeviceSnapshot,
) {
    let r = rect.sanitize();
    let body = RectF::new(r.x, r.y, (r.width - 7.0).max(20.0), r.height);
    let nub = RectF::new(body.right() + 2.5, r.y + r.height * 0.34, 3.5, r.height * 0.32);

    canvas.fill_rounded_rect(body, 9.0, theme.card_bg);
    canvas.stroke_rounded_rect(body, 9.0, 1.0, dpi, theme.stroke_subtle);

    let accent = theme.battery_accent_color(dev);
    if let BatteryLevel::Known(pct) = dev.battery {
        if pct > 0 {
            let fill_w = (body.width - 4.0) * (pct.min(100) as f32 / 100.0);
            canvas.fill_rounded_rect(
                RectF::new(body.x + 2.0, body.y + 2.0, fill_w, body.height - 4.0),
                7.0,
                accent.with_alpha(if theme.is_dark { 0.24 } else { 0.20 }),
            );
        }
    }
    canvas.fill_rounded_rect(nub, 1.75, accent);

    let num_str = dev.battery.format_short(false);
    let unit = if matches!(dev.battery, BatteryLevel::Known(_)) {
        "%"
    } else {
        ""
    };
    canvas.draw_value_with_unit(
        &num_str,
        unit,
        body,
        TextStyle::DisplayMedium,
        TextStyle::UnitSmall,
        theme.text_primary,
        theme.text_secondary,
        HAlign::Center,
    );
}

/// Helper for small colored status indicator pill used in Gallery swatches.
pub fn draw_color_swatch(
    canvas: &D2dCanvas,
    theme: &ThemeTokens,
    rect: RectF,
    swatch: Color,
    selected: bool,
) {
    let c = rect.center();
    let r = (rect.width.min(rect.height) * 0.5 - 3.0).max(5.0);
    canvas.fill_ellipse(c, r, r, swatch);
    if selected {
        canvas.stroke_ellipse(c, r + 2.5, r + 2.5, 1.5, theme.text_primary);
    }
}
