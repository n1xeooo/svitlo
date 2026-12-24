//! Direct2D drawing into a 32-bit bitmap with an alpha channel. Units are logical pixels.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{Result, w};
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq)]
pub struct Color(pub u32, pub f32);

pub const fn rgb(c: u32) -> Color {
    Color(c, 1.0)
}

impl Color {
    fn d2d(self) -> D2D1_COLOR_F {
        let c = |shift: u32| ((self.0 >> shift) & 255) as f32 / 255.0;
        D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: self.1 }
    }
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

/// A memory bitmap selected into its own device context.
pub struct Bitmap {
    pub dc: HDC,
    pub width: i32,
    pub height: i32,
    handle: HBITMAP,
    old: HGDIOBJ,
    #[cfg_attr(not(test), allow(dead_code))]
    bits: *mut u32,
}

impl Bitmap {
    fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let handle = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, handle.into());
            Ok(Self { dc, width, height, handle, old, bits: bits.cast() })
        }
    }

    #[cfg(test)]
    pub fn pixels(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height) as usize) }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.handle.into());
        }
    }
}

pub struct Painter {
    target: ID2D1DCRenderTarget,
    fonts: IDWriteFactory,
}

/// Text style: size and boldness.
#[derive(Clone, Copy)]
pub struct Font(pub f32, pub bool);

pub struct Canvas<'a> {
    painter: &'a Painter,
    /// False while only measuring.
    live: bool,
}

impl Painter {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            })?;
            Ok(Self { target, fonts: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? })
        }
    }

    /// Runs drawing code without output, for its return value (sizes).
    pub fn measure<T>(&self, f: impl FnOnce(&Canvas) -> T) -> T {
        f(&Canvas { painter: self, live: false })
    }

    /// `width` and `height` are physical pixels.
    pub fn paint<T>(&self, width: i32, height: i32, scale: f32, f: impl FnOnce(&Canvas) -> T) -> Result<Bitmap> {
        let bmp = Bitmap::new(width.max(1), height.max(1))?;
        unsafe {
            let t = &self.target;
            t.BindDC(bmp.dc, &RECT { left: 0, top: 0, right: bmp.width, bottom: bmp.height })?;
            t.SetDpi(96.0 * scale, 96.0 * scale);
            t.BeginDraw();
            t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            t.Clear(Some(&D2D1_COLOR_F::default()));
            f(&Canvas { painter: self, live: true });
            t.EndDraw(None, None)?;
        }
        Ok(bmp)
    }
}

impl Canvas<'_> {
    fn with_brush(&self, c: Color, f: impl FnOnce(&ID2D1DCRenderTarget, &ID2D1SolidColorBrush)) {
        if self.live
            && let Ok(b) = unsafe { self.painter.target.CreateSolidColorBrush(&c.d2d(), None) }
        {
            f(&self.painter.target, &b);
        }
    }

    pub fn round_rect(&self, r: Rect, radius: f32, c: Color) {
        let shape = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        self.with_brush(c, |t, b| unsafe { t.FillRoundedRectangle(&shape, b) });
    }

    pub fn round_border(&self, r: Rect, radius: f32, c: Color) {
        let r = Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0);
        let shape = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        self.with_brush(c, |t, b| unsafe { t.DrawRoundedRectangle(&shape, b, 1.0, None) });
    }

    /// The part of a rounded bar between two x positions.
    pub fn bar_slice(&self, bar: Rect, from: f32, to: f32, c: Color) {
        if !self.live {
            return;
        }
        let clip = Rect::new(from, bar.y, to - from, bar.h).d2d();
        unsafe { self.painter.target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        self.round_rect(bar, bar.h / 2.0, c);
        unsafe { self.painter.target.PopAxisAlignedClip() };
    }

    pub fn circle(&self, x: f32, y: f32, radius: f32, c: Color) {
        let shape = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius };
        self.with_brush(c, |t, b| unsafe { t.FillEllipse(&shape, b) });
    }

    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Color) {
        let (p, q) = (Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 });
        self.with_brush(c, |t, b| unsafe { t.DrawLine(p, q, b, width, None) });
    }

    fn layout(&self, s: &str, font: Font) -> Result<(IDWriteTextLayout, f32, f32)> {
        let weight = if font.1 { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let text: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let format = self.painter.fonts.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font.0,
                w!("uk-UA"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.painter.fonts.CreateTextLayout(&text, &format, 4000.0, 200.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.widthIncludingTrailingWhitespace, m.height))
        }
    }

    pub fn text_width(&self, s: &str, font: Font) -> f32 {
        self.layout(s, font).map_or(0.0, |l| l.1)
    }

    /// Draws text whose vertical middle is `cy`; returns its width.
    pub fn text(&self, s: &str, x: f32, cy: f32, font: Font, c: Color) -> f32 {
        let Ok((layout, width, height)) = self.layout(s, font) else { return 0.0 };
        let at = Vector2 { X: x, Y: cy - height / 2.0 };
        self.with_brush(c, |t, b| unsafe { t.DrawTextLayout(at, &layout, b, D2D1_DRAW_TEXT_OPTIONS_NONE) });
        width
    }

    pub fn text_right(&self, s: &str, right: f32, cy: f32, font: Font, c: Color) -> f32 {
        let w = self.text_width(s, font);
        self.text(s, right - w, cy, font, c)
    }
}
