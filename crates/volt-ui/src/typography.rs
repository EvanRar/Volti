//! DirectWrite typography cache with unified Segoe UI Variable Text,
//! lazy per-style text format creation, tabular figures (`tnum`), and ellipsis trimming.

use core::cell::{OnceCell, RefCell};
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
use windows::core::{Result, w};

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

impl TextStyle {
    const COUNT: usize = 17;

    const fn index(self) -> usize {
        match self {
            Self::DisplayLarge => 0,
            Self::DisplayMedium => 1,
            Self::RingLarge => 2,
            Self::RingMedium => 3,
            Self::RingUnit => 4,
            Self::UnitSmall => 5,
            Self::TaskbarDigit => 6,
            Self::TaskbarSub => 7,
            Self::TrayBig2 => 8,
            Self::TrayBig3 => 9,
            Self::PanelTitle => 10,
            Self::DeviceName => 11,
            Self::DevicePercent => 12,
            Self::Endurance => 13,
            Self::SettingLabel => 14,
            Self::SectionTitle => 15,
            Self::Caption => 16,
        }
    }

    const fn spec(self) -> (f32, DWRITE_FONT_WEIGHT) {
        match self {
            Self::DisplayLarge => (26.0, DWRITE_FONT_WEIGHT_SEMI_LIGHT),
            Self::DisplayMedium => (20.0, DWRITE_FONT_WEIGHT_REGULAR),
            Self::RingLarge => (17.0, DWRITE_FONT_WEIGHT_REGULAR),
            Self::RingMedium => (13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::RingUnit => (9.5, DWRITE_FONT_WEIGHT_REGULAR),
            Self::UnitSmall => (12.0, DWRITE_FONT_WEIGHT_REGULAR),
            Self::TaskbarDigit => (14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::TaskbarSub => (11.5, DWRITE_FONT_WEIGHT_MEDIUM),
            Self::TrayBig2 => (21.5, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::TrayBig3 => (16.5, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::PanelTitle => (15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::DeviceName => (13.5, DWRITE_FONT_WEIGHT_MEDIUM),
            Self::DevicePercent => (13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Endurance => (11.5, DWRITE_FONT_WEIGHT_REGULAR),
            Self::SettingLabel => (12.5, DWRITE_FONT_WEIGHT_REGULAR),
            Self::SectionTitle => (13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Caption => (11.0, DWRITE_FONT_WEIGHT_REGULAR),
        }
    }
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
    tabular: OnceCell<IDWriteTypography>,
    formats: RefCell<[Option<IDWriteTextFormat>; TextStyle::COUNT]>,
    ellipsis_sign: OnceCell<IDWriteInlineObject>,
}

impl TypographyCache {
    pub fn new(factory: &IDWriteFactory) -> Result<Self> {
        Ok(Self {
            factory: factory.clone(),
            tabular: OnceCell::new(),
            formats: RefCell::new([const { None }; TextStyle::COUNT]),
            ellipsis_sign: OnceCell::new(),
        })
    }

    fn create_format(&self, style: TextStyle) -> Result<IDWriteTextFormat> {
        let (size, weight) = style.spec();
        unsafe {
            let fmt = self
                .factory
                .CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("zh-CN"),
                )
                .or_else(|_| {
                    self.factory.CreateTextFormat(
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
    }

    fn format_for(&self, style: TextStyle) -> Result<IDWriteTextFormat> {
        let idx = style.index();
        if let Some(existing) = &self.formats.borrow()[idx] {
            return Ok(existing.clone());
        }
        let created = self.create_format(style)?;
        self.formats.borrow_mut()[idx] = Some(created.clone());
        Ok(created)
    }

    fn tabular_typography(&self) -> Result<&IDWriteTypography> {
        if let Some(t) = self.tabular.get() {
            return Ok(t);
        }
        let t = unsafe {
            let t = self.factory.CreateTypography()?;
            t.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            t
        };
        Ok(self.tabular.get_or_init(|| t))
    }

    fn ellipsis(&self) -> Result<&IDWriteInlineObject> {
        if let Some(e) = self.ellipsis_sign.get() {
            return Ok(e);
        }
        let fmt = self.format_for(TextStyle::DeviceName)?;
        let e = unsafe { self.factory.CreateEllipsisTrimmingSign(&fmt)? };
        Ok(self.ellipsis_sign.get_or_init(|| e))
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
        let fmt = self.format_for(style)?;
        let w = max_width.max(1.0);
        let h = max_height.max(1.0);
        unsafe {
            let layout = self.factory.CreateTextLayout(&utf16, &fmt, w, h)?;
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
                if let Ok(tabular) = self.tabular_typography() {
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: utf16.len() as u32,
                    };
                    let _ = layout.SetTypography(tabular, range);
                }
            }

            if ellipsis {
                if let Ok(sign) = self.ellipsis() {
                    let trimming = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = layout.SetTrimming(&trimming, sign);
                }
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
