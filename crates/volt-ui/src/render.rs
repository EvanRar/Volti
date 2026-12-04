//! Software Direct2D + DirectWrite + 32bpp DIBSection canvas for crisp alpha composition
//! over Windows 11 DWM Mica/Acrylic without spinning up D3D11/DXGI GPU driver overhead.

use crate::pixel::{snap_rect_fill, snap_stroke_center, snap_stroke_width};
use crate::theme::ThemeTokens;
use crate::typography::{HAlign, TextStyle, TypographyCache, VAlign};
use core::cell::{OnceCell, RefCell};
use core::mem::ManuallyDrop;
use volt_model::{BackdropMode, Color, PointF, RectF, SizeF};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
    ID2D1Geometry, ID2D1Layer, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACKNESS, BLENDFUNCTION,
    BitBlt, CreateBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, PatBlt, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, HICON, ICONINFO, ULW_ALPHA, UpdateLayeredWindow,
};
use windows::core::{BOOL, Result};
use windows_numerics::{Matrix3x2, Vector2};

#[inline]
pub fn to_d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

#[inline]
pub fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    let r = r.sanitize();
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.width,
        bottom: r.y + r.height,
    }
}

pub struct D2dCanvas {
    pub d2d_factory: ID2D1Factory,
    typography: OnceCell<TypographyCache>,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    layer: RefCell<Option<ID2D1Layer>>,
    pub round_stroke: ID2D1StrokeStyle,
    pub flat_stroke: ID2D1StrokeStyle,
    mem_dc: HDC,
    dib_bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    dib_bits: *mut u8,
    dib_width: i32,
    dib_height: i32,
}

impl D2dCanvas {
    pub fn new() -> Result<Self> {
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };

        let round_stroke = unsafe {
            d2d_factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?
        };

        let flat_stroke = unsafe {
            d2d_factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_FLAT,
                    endCap: D2D1_CAP_STYLE_FLAT,
                    dashCap: D2D1_CAP_STYLE_FLAT,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?
        };

        let (target, brush) = Self::create_target_resources(&d2d_factory)?;
        let mem_dc = unsafe { CreateCompatibleDC(None) };

        Ok(Self {
            d2d_factory,
            typography: OnceCell::new(),
            target,
            brush,
            layer: RefCell::new(None),
            round_stroke,
            flat_stroke,
            mem_dc,
            dib_bitmap: HBITMAP::default(),
            old_bitmap: HGDIOBJ::default(),
            dib_bits: core::ptr::null_mut(),
            dib_width: 0,
            dib_height: 0,
        })
    }

    fn ensure_typography(&self) -> Result<&TypographyCache> {
        if let Some(t) = self.typography.get() {
            return Ok(t);
        }
        let dw: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let cache = TypographyCache::new(&dw)?;
        Ok(self.typography.get_or_init(|| cache))
    }

    fn ensure_layer(&self) -> Result<ID2D1Layer> {
        if let Some(layer) = &*self.layer.borrow() {
            return Ok(layer.clone());
        }
        let layer = unsafe { self.target.CreateLayer(None)? };
        *self.layer.borrow_mut() = Some(layer.clone());
        Ok(layer)
    }

    fn create_target_resources(
        factory: &ID2D1Factory,
    ) -> Result<(ID2D1DCRenderTarget, ID2D1SolidColorBrush)> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        unsafe {
            let target = factory.CreateDCRenderTarget(&props)?;
            let brush =
                target.CreateSolidColorBrush(&to_d2d_color(Color::from_hex_rgb(0xFFFFFF)), None)?;
            Ok((target, brush))
        }
    }

    fn recreate_target(&mut self) -> Result<()> {
        let (target, brush) = Self::create_target_resources(&self.d2d_factory)?;
        self.target = target;
        self.brush = brush;
        *self.layer.borrow_mut() = None;
        Ok(())
    }

    /// Releases the offscreen DIB bitmap so hidden popup windows keep near-zero GDI memory.
    pub fn release_dib(&mut self) {
        unsafe {
            if !self.old_bitmap.is_invalid() && !self.mem_dc.is_invalid() {
                SelectObject(self.mem_dc, self.old_bitmap);
                self.old_bitmap = HGDIOBJ::default();
            }
            if !self.dib_bitmap.is_invalid() {
                let _ = DeleteObject(self.dib_bitmap.into());
                self.dib_bitmap = HBITMAP::default();
            }
        }
        self.dib_bits = core::ptr::null_mut();
        self.dib_width = 0;
        self.dib_height = 0;
    }

    fn ensure_dib(&mut self, width_px: i32, height_px: i32) -> Result<()> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        if self.dib_width == w
            && self.dib_height == h
            && !self.dib_bitmap.is_invalid()
            && !self.dib_bits.is_null()
        {
            return Ok(());
        }

        self.release_dib();

        unsafe {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
            let bmp = CreateDIBSection(Some(self.mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            self.old_bitmap = SelectObject(self.mem_dc, bmp.into());
            self.dib_bitmap = bmp;
            self.dib_bits = bits as *mut u8;
            self.dib_width = w;
            self.dib_height = h;
        }
        Ok(())
    }

    /// Renders a 32x32 DIP scene into a transparent straight-alpha `HICON` at `size_px` (e.g. 32/40/48px).
    /// Un-premultiplies BGRA pixels so `Shell_NotifyIconW` preserves crisp anti-aliased light strokes.
    pub fn render_hicon<F>(&mut self, size_px: i32, mut draw_fn: F) -> Result<HICON>
    where
        F: FnMut(&mut Self, f32),
    {
        let px = size_px.clamp(16, 64);
        let dpi = px as f32 * 3.0; // 32px -> 96 DPI, 40px -> 120 DPI, 48px -> 144 DPI (32x32 DIP viewport)
        self.ensure_dib(px, px)?;

        let rc = RECT {
            left: 0,
            top: 0,
            right: px,
            bottom: px,
        };

        unsafe {
            let byte_len = (px as usize) * (px as usize) * 4;
            core::ptr::write_bytes(self.dib_bits, 0, byte_len);

            self.target.BindDC(self.mem_dc, &rc)?;
            self.target.SetDpi(dpi, dpi);
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.BeginDraw();
            self.target.Clear(Some(&to_d2d_color(Color::TRANSPARENT)));

            draw_fn(self, dpi);

            if let Err(err) = self.target.EndDraw(None, None) {
                if err.code() == D2DERR_RECREATE_TARGET {
                    let _ = self.recreate_target();
                }
                return Err(err);
            }
            let _ = GdiFlush();

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: px,
                    biHeight: -px,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut icon_bits: *mut core::ffi::c_void = core::ptr::null_mut();
            let color_bmp =
                CreateDIBSection(Some(self.mem_dc), &bmi, DIB_RGB_COLORS, &mut icon_bits, None, 0)?;
            if icon_bits.is_null() {
                let _ = DeleteObject(color_bmp.into());
                return Err(windows::core::Error::from_thread());
            }

            let dst = core::slice::from_raw_parts_mut(icon_bits as *mut u8, byte_len);
            let src = core::slice::from_raw_parts(self.dib_bits, byte_len);
            dst.copy_from_slice(src);

            // Convert premultiplied BGRA -> straight BGRA for Win32 HICON alpha compositing.
            for p in dst.chunks_exact_mut(4) {
                let a = p[3] as u32;
                if a > 0 && a < 255 {
                    p[0] = (((p[0] as u32) * 255 + (a / 2)) / a).min(255) as u8;
                    p[1] = (((p[1] as u32) * 255 + (a / 2)) / a).min(255) as u8;
                    p[2] = (((p[2] as u32) * 255 + (a / 2)) / a).min(255) as u8;
                }
            }

            let mask_bmp = CreateBitmap(px, px, 1, 1, None);
            let mask_dc = CreateCompatibleDC(None);
            if !mask_bmp.is_invalid() && !mask_dc.is_invalid() {
                let old = SelectObject(mask_dc, mask_bmp.into());
                let _ = PatBlt(mask_dc, 0, 0, px, px, BLACKNESS);
                SelectObject(mask_dc, old);
            }
            if !mask_dc.is_invalid() {
                let _ = DeleteDC(mask_dc);
            }

            let ii = ICONINFO {
                fIcon: BOOL(1),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color_bmp,
            };
            let hicon = CreateIconIndirect(&ii);
            if !mask_bmp.is_invalid() {
                let _ = DeleteObject(mask_bmp.into());
            }
            let _ = DeleteObject(color_bmp.into());
            hicon
        }
    }

    pub fn render_frame<F>(
        &mut self,
        present_hdc: Option<HDC>,
        width_px: i32,
        height_px: i32,
        dpi: f32,
        backdrop: BackdropMode,
        theme: &ThemeTokens,
        mut draw_fn: F,
    ) -> Result<()>
    where
        F: FnMut(&mut Self),
    {
        let w = width_px.max(1);
        let h = height_px.max(1);
        self.ensure_dib(w, h)?;

        let rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };

        unsafe {
            self.target.BindDC(self.mem_dc, &rc)?;
            self.target.SetDpi(dpi, dpi);
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let text_aa = if theme.is_dark || backdrop != BackdropMode::Solid {
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
            } else {
                D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
            };
            self.target.SetTextAntialiasMode(text_aa);
            self.target.BeginDraw();

            match backdrop {
                BackdropMode::Mica | BackdropMode::Acrylic => {
                    self.target.Clear(Some(&to_d2d_color(Color::TRANSPARENT)));
                }
                BackdropMode::Solid => {
                    self.target.Clear(Some(&to_d2d_color(theme.background)));
                }
                BackdropMode::AlphaGrid => {
                    self.target.Clear(Some(&to_d2d_color(Color::TRANSPARENT)));
                    self.draw_alpha_checkerboard(
                        w as f32 * 96.0 / dpi,
                        h as f32 * 96.0 / dpi,
                        theme.is_dark,
                    );
                }
            }

            draw_fn(self);

            if let Err(err) = self.target.EndDraw(None, None) {
                if err.code() == D2DERR_RECREATE_TARGET {
                    let _ = self.recreate_target();
                }
                return Err(err);
            }

            if let Some(hdc) = present_hdc {
                let _ = BitBlt(hdc, 0, 0, w, h, Some(self.mem_dc), 0, 0, SRCCOPY);
            }
        }
        Ok(())
    }

    /// Renders a pure per-pixel alpha scene directly to a `WS_EX_LAYERED` window via
    /// `UpdateLayeredWindow` (`ULW_ALPHA`), allowing crisp floating taskbar inline rendering.
    #[allow(clippy::too_many_arguments)]
    pub fn render_layered<F>(
        &mut self,
        hwnd: HWND,
        x_px: i32,
        y_px: i32,
        width_px: i32,
        height_px: i32,
        dpi: f32,
        mut draw_fn: F,
    ) -> Result<()>
    where
        F: FnMut(&mut Self),
    {
        let w = width_px.max(1);
        let h = height_px.max(1);
        self.ensure_dib(w, h)?;

        let rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };

        unsafe {
            let byte_len = (w as usize) * (h as usize) * 4;
            core::ptr::write_bytes(self.dib_bits, 0, byte_len);

            self.target.BindDC(self.mem_dc, &rc)?;
            self.target.SetDpi(dpi, dpi);
            self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.BeginDraw();
            self.target.Clear(Some(&to_d2d_color(Color::TRANSPARENT)));

            draw_fn(self);

            if let Err(err) = self.target.EndDraw(None, None) {
                if err.code() == D2DERR_RECREATE_TARGET {
                    let _ = self.recreate_target();
                }
                return Err(err);
            }
            let _ = GdiFlush();

            let screen_dc = GetDC(None);
            let dst_pt = POINT { x: x_px, y: y_px };
            let src_pt = POINT { x: 0, y: 0 };
            let sz = SIZE { cx: w, cy: h };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let res = UpdateLayeredWindow(
                hwnd,
                Some(screen_dc),
                Some(&dst_pt),
                Some(&sz),
                Some(self.mem_dc),
                Some(&src_pt),
                windows::Win32::Foundation::COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            if !screen_dc.is_invalid() {
                let _ = ReleaseDC(None, screen_dc);
            }
            res?;
        }
        Ok(())
    }

    fn draw_alpha_checkerboard(&self, width_dip: f32, height_dip: f32, is_dark: bool) {
        let c1 = if is_dark {
            Color::from_hex_rgb(0x18191C)
        } else {
            Color::from_hex_rgb(0xE8E8E8)
        };
        let c2 = if is_dark {
            Color::from_hex_rgb(0x222328)
        } else {
            Color::from_hex_rgb(0xD6D6D6)
        };
        self.fill_rect(RectF::new(0.0, 0.0, width_dip, height_dip), c1);
        let tile = 12.0;
        let cols = (width_dip / tile).ceil() as i32;
        let rows = (height_dip / tile).ceil() as i32;
        unsafe {
            self.brush.SetColor(&to_d2d_color(c2));
            for r in 0..rows {
                for c in 0..cols {
                    if (r + c) % 2 == 1 {
                        let rect = to_d2d_rect(RectF::new(
                            c as f32 * tile,
                            r as f32 * tile,
                            tile,
                            tile,
                        ));
                        self.target.FillRectangle(&rect, &self.brush);
                    }
                }
            }
        }
    }

    pub fn fill_rect(&self, rect: RectF, color: Color) {
        let r = rect.sanitize();
        if r.width <= 0.0 || r.height <= 0.0 || color.a <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.FillRectangle(&to_d2d_rect(r), &self.brush);
        }
    }

    pub fn fill_rect_snapped(&self, rect: RectF, dpi: f32, color: Color) {
        self.fill_rect(snap_rect_fill(rect, dpi), color);
    }

    pub fn fill_rounded_rect(&self, rect: RectF, radius: f32, color: Color) {
        let r = rect.sanitize();
        if r.width <= 0.0 || r.height <= 0.0 || color.a <= 0.0 {
            return;
        }
        let rad = radius.clamp(0.0, (r.width * 0.5).min(r.height * 0.5));
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(r),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.FillRoundedRectangle(&rr, &self.brush);
        }
    }

    pub fn stroke_rounded_rect(&self, rect: RectF, radius: f32, stroke_dip: f32, dpi: f32, color: Color) {
        let r = rect.sanitize();
        if r.width <= 0.0 || r.height <= 0.0 || color.a <= 0.0 {
            return;
        }
        let (sw, _) = snap_stroke_width(stroke_dip, dpi);
        let rad = radius.clamp(0.0, (r.width * 0.5).min(r.height * 0.5));
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(r),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target
                .DrawRoundedRectangle(&rr, &self.brush, sw, Some(&self.round_stroke));
        }
    }

    /// Pure anti-aliased rounded rect stroke without integer pixel snapping (ideal for geometric icons).
    pub fn stroke_rounded_rect_aa(&self, rect: RectF, radius: f32, stroke_dip: f32, color: Color) {
        let r = rect.sanitize();
        if r.width <= 0.0 || r.height <= 0.0 || stroke_dip <= 0.0 || color.a <= 0.0 {
            return;
        }
        let rad = radius.clamp(0.0, (r.width * 0.5).min(r.height * 0.5));
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(r),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target
                .DrawRoundedRectangle(&rr, &self.brush, stroke_dip, Some(&self.round_stroke));
        }
    }

    /// Draws an axis-aligned horizontal or vertical line with physical pixel center alignment.
    pub fn draw_line_snapped(&self, p0: PointF, p1: PointF, stroke_dip: f32, dpi: f32, color: Color) {
        if color.a <= 0.0 {
            return;
        }
        let (sw, _) = snap_stroke_width(stroke_dip, dpi);
        let is_horiz = (p0.y - p1.y).abs() < 0.01;
        let is_vert = (p0.x - p1.x).abs() < 0.01;
        let (a, b) = if is_horiz {
            let y = snap_stroke_center(p0.y, stroke_dip, dpi);
            (Vector2 { x: p0.x, y }, Vector2 { x: p1.x, y })
        } else if is_vert {
            let x = snap_stroke_center(p0.x, stroke_dip, dpi);
            (Vector2 { x, y: p0.y }, Vector2 { x, y: p1.y })
        } else {
            (Vector2 { x: p0.x, y: p0.y }, Vector2 { x: p1.x, y: p1.y })
        };

        unsafe {
            if is_horiz || is_vert {
                self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            }
            self.brush.SetColor(&to_d2d_color(color));
            self.target.DrawLine(a, b, &self.brush, sw, Some(&self.flat_stroke));
            if is_horiz || is_vert {
                self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
        }
    }

    /// Draws an anti-aliased line segment (ideal for diagonal strokes & geometric icons).
    pub fn draw_line_aa(&self, p0: PointF, p1: PointF, stroke_dip: f32, color: Color, round_cap: bool) {
        if stroke_dip <= 0.0 || color.a <= 0.0 {
            return;
        }
        let style = if round_cap {
            &self.round_stroke
        } else {
            &self.flat_stroke
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.DrawLine(
                Vector2 { x: p0.x, y: p0.y },
                Vector2 { x: p1.x, y: p1.y },
                &self.brush,
                stroke_dip,
                Some(style),
            );
        }
    }

    /// Draws a clockwise circular arc starting at `start_deg` (0 = 3 o'clock, -90 = 12 o'clock).
    pub fn draw_arc(
        &self,
        center: PointF,
        radius: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke_dip: f32,
        color: Color,
        round_cap: bool,
    ) {
        if radius <= 0.0 || stroke_dip <= 0.0 || color.a <= 0.0 || sweep_deg <= 0.0 {
            return;
        }
        if sweep_deg >= 359.9 {
            self.stroke_ellipse(center, radius, radius, stroke_dip, color);
            return;
        }

        let start_rad = start_deg.to_radians();
        let end_rad = (start_deg + sweep_deg).to_radians();
        let start = Vector2 {
            x: center.x + radius * start_rad.cos(),
            y: center.y + radius * start_rad.sin(),
        };
        let end = Vector2 {
            x: center.x + radius * end_rad.cos(),
            y: center.y + radius * end_rad.sin(),
        };
        let arc_size = if sweep_deg > 180.0 {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        };

        if let Ok(geom) = (|| -> Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
            unsafe {
                let g = self.d2d_factory.CreatePathGeometry()?;
                let sink = g.Open()?;
                sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: end,
                    size: D2D_SIZE_F {
                        width: radius,
                        height: radius,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: arc_size,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                Ok(g)
            }
        })() {
            self.draw_geometry_stroke(&geom, stroke_dip, color, round_cap);
        }
    }

    pub fn fill_ellipse(&self, center: PointF, rx: f32, ry: f32, color: Color) {
        if rx <= 0.0 || ry <= 0.0 || color.a <= 0.0 {
            return;
        }
        let ellipse = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: Vector2 {
                x: center.x,
                y: center.y,
            },
            radiusX: rx,
            radiusY: ry,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.FillEllipse(&ellipse, &self.brush);
        }
    }

    pub fn stroke_ellipse(&self, center: PointF, rx: f32, ry: f32, stroke_dip: f32, color: Color) {
        if rx <= 0.0 || ry <= 0.0 || stroke_dip <= 0.0 || color.a <= 0.0 {
            return;
        }
        let ellipse = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: Vector2 {
                x: center.x,
                y: center.y,
            },
            radiusX: rx,
            radiusY: ry,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target
                .DrawEllipse(&ellipse, &self.brush, stroke_dip, Some(&self.round_stroke));
        }
    }

    pub fn draw_geometry_stroke(&self, geom: &ID2D1Geometry, stroke_dip: f32, color: Color, round: bool) {
        if stroke_dip <= 0.0 || color.a <= 0.0 {
            return;
        }
        let style = if round {
            &self.round_stroke
        } else {
            &self.flat_stroke
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.DrawGeometry(geom, &self.brush, stroke_dip, Some(style));
        }
    }

    pub fn draw_geometry_fill(&self, geom: &ID2D1Geometry, color: Color) {
        if color.a <= 0.0 {
            return;
        }
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.FillGeometry(geom, &self.brush, None);
        }
    }

    /// Fills a vertical slice `[bottom - fill_height .. bottom]` clipped inside any `ID2D1Geometry`
    /// using a bottom-to-top same-hue linear gradient (or solid fill in High Contrast).
    pub fn draw_masked_vertical_gradient(
        &self,
        mask_geom: &ID2D1Geometry,
        bounds: RectF,
        fill_fraction: f32,
        base_color: Color,
        high_contrast: bool,
    ) {
        let frac = fill_fraction.clamp(0.0, 1.0);
        if frac <= 0.0 {
            return;
        }
        let r = bounds.sanitize();
        let fill_h = r.height * frac;
        let fill_rect = RectF::new(r.x, r.y + r.height - fill_h, r.width, fill_h);

        let Ok(layer) = self.ensure_layer() else {
            return;
        };

        let mut params = D2D1_LAYER_PARAMETERS {
            contentBounds: to_d2d_rect(r),
            geometricMask: ManuallyDrop::new(Some(mask_geom.clone())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };

        unsafe {
            self.target.PushLayer(&params, &layer);
            ManuallyDrop::drop(&mut params.geometricMask);
            ManuallyDrop::drop(&mut params.opacityBrush);

            if high_contrast {
                self.fill_rect(fill_rect, base_color);
            } else {
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: to_d2d_color(base_color.darken(0.10)),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: to_d2d_color(base_color.lighten(0.22)),
                    },
                ];
                if let Ok(stop_col) = self.target.CreateGradientStopCollection(
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) {
                    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 {
                            x: r.x,
                            y: r.y + r.height,
                        },
                        endPoint: Vector2 { x: r.x, y: r.y },
                    };
                    if let Ok(grad_brush) = self.target.CreateLinearGradientBrush(&props, None, &stop_col) {
                        self.target.FillRectangle(&to_d2d_rect(fill_rect), &grad_brush);
                    } else {
                        self.fill_rect(fill_rect, base_color);
                    }
                } else {
                    self.fill_rect(fill_rect, base_color);
                }
            }

            self.target.PopLayer();
        }
    }

    pub fn draw_text(
        &self,
        text: &str,
        rect: RectF,
        style: TextStyle,
        color: Color,
        h_align: HAlign,
        v_align: VAlign,
        tabular_digits: bool,
        ellipsis: bool,
    ) {
        let r = rect.sanitize();
        if r.width <= 0.0 || r.height <= 0.0 || color.a <= 0.0 || text.is_empty() {
            return;
        }
        let Ok(typography) = self.ensure_typography() else {
            return;
        };
        let Ok(layout) = typography.create_layout(
            text,
            style,
            r.width,
            r.height,
            h_align,
            v_align,
            tabular_digits,
            ellipsis,
        ) else {
            return;
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.target.DrawTextLayout(
                Vector2 { x: r.x, y: r.y },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// Draws a large numeric value paired with a smaller muted unit (e.g. `86` + `%`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_value_with_unit(
        &self,
        value: &str,
        unit: &str,
        rect: RectF,
        val_style: TextStyle,
        unit_style: TextStyle,
        val_color: Color,
        unit_color: Color,
        h_align: HAlign,
    ) {
        let r = rect.sanitize();
        if r.width <= 0.0 || r.height <= 0.0 {
            return;
        }
        if unit.is_empty() {
            self.draw_text(
                value,
                r,
                val_style,
                val_color,
                h_align,
                VAlign::Center,
                true,
                false,
            );
            return;
        }
        let vm = self.measure_text(value, val_style, true);
        let um = self.measure_text(unit, unit_style, false);
        let gap = 1.5;
        let total_w = vm.width + gap + um.width;

        let start_x = match h_align {
            HAlign::Left => r.x,
            HAlign::Center => r.x + (r.width - total_w) * 0.5,
            HAlign::Right => r.right() - total_w,
        };

        let val_rect = RectF::new(start_x, r.y, vm.width + 2.0, r.height);
        self.draw_text(
            value,
            val_rect,
            val_style,
            val_color,
            HAlign::Left,
            VAlign::Center,
            true,
            false,
        );

        let baseline_nudge = (vm.height - um.height) * 0.20;
        let unit_rect = RectF::new(
            start_x + vm.width + gap,
            r.y + baseline_nudge,
            um.width + 2.0,
            r.height - baseline_nudge.max(0.0),
        );
        self.draw_text(
            unit,
            unit_rect,
            unit_style,
            unit_color,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
        );
    }

    pub fn measure_text(&self, text: &str, style: TextStyle, tabular_digits: bool) -> SizeF {
        let Ok(typography) = self.ensure_typography() else {
            return SizeF::default();
        };
        typography.measure(text, style, tabular_digits)
    }

    pub fn set_scale_around(&self, center: PointF, scale: f32) {
        let s = scale.max(0.1);
        let m = Matrix3x2 {
            m11: s,
            m12: 0.0,
            m21: 0.0,
            m22: s,
            m31: center.x * (1.0 - s),
            m32: center.y * (1.0 - s),
        };
        unsafe {
            self.target.SetTransform(&m);
        }
    }

    pub fn reset_transform(&self) {
        let m = Matrix3x2 {
            m11: 1.0,
            m12: 0.0,
            m21: 0.0,
            m22: 1.0,
            m31: 0.0,
            m32: 0.0,
        };
        unsafe {
            self.target.SetTransform(&m);
        }
    }

    pub fn push_clip(&self, rect: RectF) {
        let r = rect.sanitize();
        unsafe {
            self.target
                .PushAxisAlignedClip(&to_d2d_rect(r), D2D1_ANTIALIAS_MODE_ALIASED);
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.target.PopAxisAlignedClip();
        }
    }

    pub fn layer_size_hint(&self) -> D2D_SIZE_F {
        D2D_SIZE_F {
            width: self.dib_width as f32,
            height: self.dib_height as f32,
        }
    }
}

impl Drop for D2dCanvas {
    fn drop(&mut self) {
        unsafe {
            if !self.old_bitmap.is_invalid() && !self.mem_dc.is_invalid() {
                SelectObject(self.mem_dc, self.old_bitmap);
            }
            if !self.dib_bitmap.is_invalid() {
                let _ = DeleteObject(self.dib_bitmap.into());
            }
            if !self.mem_dc.is_invalid() {
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}
