//! DirectWrite typography cache with Segoe UI Variable (Display/Text/Small),
//! tabular figures (`tnum`), and ellipsis trimming.

use volt_model::SizeF;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_WEIGHT_SEMI_LIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory,
    IDWriteInlineObject, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
};
use windows::core::{PCWSTR, Result, w};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    DisplayLarge,
    DisplayMedium,
    RingLarge,
    RingMedium,
    RingUnit,
    UnitSmall,
    TaskbarDigit,
    TaskbarSub,
    TrayBig2,
    TrayBig3,
    PanelTitle,
    DeviceName,
    DevicePercent,
    Endurance,
    SettingLabel,
    SectionTitle,
    Caption,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Center,
}

pub struct TypographyCache {
    factory: IDWriteFactory,
    tabular: IDWriteTypography,
    display_large: IDWriteTextFormat,
    display_medium: IDWriteTextFormat,
    ring_large: IDWriteTextFormat,
    ring_medium: IDWriteTextFormat,
    ring_unit: IDWriteTextFormat,
    unit_small: IDWriteTextFormat,
    taskbar_digit: IDWriteTextFormat,
    taskbar_sub: IDWriteTextFormat,
    tray_big2: IDWriteTextFormat,
    tray_big3: IDWriteTextFormat,
    panel_title: IDWriteTextFormat,
    device_name: IDWriteTextFormat,
    device_percent: IDWriteTextFormat,
    endurance: IDWriteTextFormat,
    setting_label: IDWriteTextFormat,
    section_title: IDWriteTextFormat,
    caption: IDWriteTextFormat,
    ellipsis_sign: IDWriteInlineObject,
}

impl TypographyCache {
    pub fn new(factory: &IDWriteFactory) -> Result<Self> {
        let tabular = unsafe {
            let t = factory.CreateTypography()?;
            t.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            t
        };

        let make_fmt = |family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT| -> Result<IDWriteTextFormat> {
            unsafe {
                let fmt = factory
                    .CreateTextFormat(
                        family,
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("zh-CN"),
                    )
                    .or_else(|_| {
                        factory.CreateTextFormat(
                            w!("Segoe UI"),
                            None,
                            weight,
                            DWRITE_FONT_STYLE_NORMAL,
                            DWRITE_FONT_STRETCH_NORMAL,
                            size,
                            w!("zh-CN"),
                        )
                    })?;
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(fmt)
            }
        };

        let display_large = make_fmt(w!("Segoe UI Variable Display"), 26.0, DWRITE_FONT_WEIGHT_SEMI_LIGHT)?;
        let display_medium = make_fmt(w!("Segoe UI Variable Display"), 20.0, DWRITE_FONT_WEIGHT_REGULAR)?;
        let ring_large = make_fmt(w!("Segoe UI Variable Display"), 17.0, DWRITE_FONT_WEIGHT_REGULAR)?;
        let ring_medium = make_fmt(w!("Segoe UI Variable Text"), 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let ring_unit = make_fmt(w!("Segoe UI Variable Small"), 9.5, DWRITE_FONT_WEIGHT_REGULAR)?;
        let unit_small = make_fmt(w!("Segoe UI Variable Text"), 12.0, DWRITE_FONT_WEIGHT_REGULAR)?;
        let taskbar_digit = make_fmt(w!("Segoe UI Variable Text"), 14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let taskbar_sub = make_fmt(w!("Segoe UI Variable Small"), 11.5, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let tray_big2 = make_fmt(w!("Segoe UI Variable Display"), 21.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let tray_big3 = make_fmt(w!("Segoe UI Variable Text"), 16.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let panel_title = make_fmt(w!("Segoe UI Variable Text"), 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let device_name = make_fmt(w!("Segoe UI Variable Text"), 13.5, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let device_percent = make_fmt(w!("Segoe UI Variable Text"), 13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let endurance = make_fmt(w!("Segoe UI Variable Small"), 11.5, DWRITE_FONT_WEIGHT_REGULAR)?;
        let setting_label = make_fmt(w!("Segoe UI Variable Text"), 12.5, DWRITE_FONT_WEIGHT_REGULAR)?;
        let section_title = make_fmt(w!("Segoe UI Variable Text"), 13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let caption = make_fmt(w!("Segoe UI Variable Small"), 11.0, DWRITE_FONT_WEIGHT_REGULAR)?;

        let ellipsis_sign = unsafe { factory.CreateEllipsisTrimmingSign(&device_name)? };

        Ok(Self {
            factory: factory.clone(),
            tabular,
            display_large,
            display_medium,
            ring_large,
            ring_medium,
            ring_unit,
            unit_small,
            taskbar_digit,
            taskbar_sub,
            tray_big2,
            tray_big3,
            panel_title,
            device_name,
            device_percent,
            endurance,
            setting_label,
            section_title,
            caption,
            ellipsis_sign,
        })
    }

    fn format_for(&self, style: TextStyle) -> &IDWriteTextFormat {
        match style {
            TextStyle::DisplayLarge => &self.display_large,
            TextStyle::DisplayMedium => &self.display_medium,
            TextStyle::RingLarge => &self.ring_large,
            TextStyle::RingMedium => &self.ring_medium,
            TextStyle::RingUnit => &self.ring_unit,
            TextStyle::UnitSmall => &self.unit_small,
            TextStyle::TaskbarDigit => &self.taskbar_digit,
            TextStyle::TaskbarSub => &self.taskbar_sub,
            TextStyle::TrayBig2 => &self.tray_big2,
            TextStyle::TrayBig3 => &self.tray_big3,
            TextStyle::PanelTitle => &self.panel_title,
            TextStyle::DeviceName => &self.device_name,
            TextStyle::DevicePercent => &self.device_percent,
            TextStyle::Endurance => &self.endurance,
            TextStyle::SettingLabel => &self.setting_label,
            TextStyle::SectionTitle => &self.section_title,
            TextStyle::Caption => &self.caption,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_layout(
        &self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        max_height: f32,
        h_align: HAlign,
        v_align: VAlign,
        tabular_digits: bool,
        ellipsis: bool,
    ) -> Result<IDWriteTextLayout> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let fmt = self.format_for(style);
        let w = max_width.max(1.0);
        let h = max_height.max(1.0);
        unsafe {
            let layout = self.factory.CreateTextLayout(&utf16, fmt, w, h)?;
            let ha: DWRITE_TEXT_ALIGNMENT = match h_align {
                HAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                HAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                HAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let va: DWRITE_PARAGRAPH_ALIGNMENT = match v_align {
                VAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                VAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            };
            layout.SetTextAlignment(ha)?;
            layout.SetParagraphAlignment(va)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

            if tabular_digits && !utf16.is_empty() {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: utf16.len() as u32,
                };
                let _ = layout.SetTypography(&self.tabular, range);
            }

            if ellipsis {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = layout.SetTrimming(&trimming, &self.ellipsis_sign);
            }
            Ok(layout)
        }
    }

    pub fn measure(&self, text: &str, style: TextStyle, tabular_digits: bool) -> SizeF {
        let Ok(layout) = self.create_layout(
            text,
            style,
            2048.0,
            256.0,
            HAlign::Left,
            VAlign::Top,
            tabular_digits,
            false,
        ) else {
            return SizeF::default();
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            if layout.GetMetrics(&mut metrics).is_ok() {
                return SizeF::new(metrics.widthIncludingTrailingWhitespace, metrics.height);
            }
        }
        SizeF::default()
    }
}
