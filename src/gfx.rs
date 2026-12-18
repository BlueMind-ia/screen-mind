//! Dibujo con GDI+ (formas suaves y antialias) y GDI (texto ClearType) sobre un DC en memoria.

use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::WindowsAndMessaging::{DrawIconEx, HICON, DI_NORMAL};

static TOKEN: AtomicUsize = AtomicUsize::new(0);

pub fn startup() {
    unsafe {
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let mut out = GdiplusStartupOutput::default();
        let mut token = 0usize;
        GdiplusStartup(&mut token, &input, &mut out);
        TOKEN.store(token, Ordering::Relaxed);
    }
}

pub fn shutdown() {
    let t = TOKEN.swap(0, Ordering::Relaxed);
    if t != 0 {
        unsafe { GdiplusShutdown(t) };
    }
}

/// Color como (r, g, b).
pub type Rgb = (u8, u8, u8);

pub fn argb(c: Rgb, alpha: u8) -> u32 {
    ((alpha as u32) << 24) | ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | c.2 as u32
}

/// COLORREF de GDI (0x00BBGGRR).
pub fn cr(c: Rgb) -> COLORREF {
    COLORREF((c.2 as u32) << 16 | (c.1 as u32) << 8 | c.0 as u32)
}

pub struct Gfx {
    pub hdc: HDC,
    g: *mut GpGraphics,
    /// Origen del búfer dentro de la ventana (todas las coordenadas se restan de aquí).
    pub ox: i32,
    pub oy: i32,
}

impl Gfx {
    pub unsafe fn new(hdc: HDC, ox: i32, oy: i32) -> Gfx {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        GdipCreateFromHDC(hdc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        Gfx { hdc, g, ox, oy }
    }

    unsafe fn path(&self, x: i32, y: i32, w: i32, h: i32, r: i32) -> *mut GpPath {
        let (x, y) = ((x - self.ox) as f32, (y - self.oy) as f32);
        let (w, h) = (w as f32, h as f32);
        let r = (r as f32).min(h / 2.0).min(w / 2.0).max(0.5);
        let d = r * 2.0;
        let mut p: *mut GpPath = std::ptr::null_mut();
        GdipCreatePath(FillModeAlternate, &mut p);
        GdipAddPathArc(p, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(p, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(p, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(p);
        p
    }

    pub unsafe fn fill_round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        let p = self.path(x, y, w, h, r);
        let mut b: *mut GpSolidFill = std::ptr::null_mut();
        GdipCreateSolidFill(color, &mut b);
        GdipFillPath(self.g, b as *mut _, p);
        GdipDeleteBrush(b as *mut _);
        GdipDeletePath(p);
    }

    pub unsafe fn stroke_round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32, width: f32) {
        let p = self.path(x, y, w, h, r);
        let mut pen: *mut GpPen = std::ptr::null_mut();
        GdipCreatePen1(color, width, UnitPixel, &mut pen);
        GdipDrawPath(self.g, pen, p);
        GdipDeletePen(pen);
        GdipDeletePath(p);
    }

    pub unsafe fn fill_ellipse(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let mut b: *mut GpSolidFill = std::ptr::null_mut();
        GdipCreateSolidFill(color, &mut b);
        GdipFillEllipse(
            self.g,
            b as *mut _,
            (x - self.ox) as f32,
            (y - self.oy) as f32,
            w as f32,
            h as f32,
        );
        GdipDeleteBrush(b as *mut _);
    }

    /// Resplandor suave alrededor de una forma redondeada (como los botones de la web).
    pub unsafe fn glow(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Rgb, spread: i32) {
        for i in (1..=4).rev() {
            let e = spread * i / 4;
            self.fill_round(x - e, y - e, w + 2 * e, h + 2 * e, r + e, argb(c, (10 + (5 - i) * 6) as u8));
        }
    }

    pub unsafe fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        let rc = RECT { left: x - self.ox, top: y - self.oy, right: x - self.ox + w, bottom: y - self.oy + h };
        let br = CreateSolidBrush(cr(c));
        FillRect(self.hdc, &rc, br);
        let _ = DeleteObject(br.into());
    }

    /// Texto GDI (ClearType). `r` en coordenadas de ventana.
    pub unsafe fn text(&self, r: RECT, s: &str, font: HFONT, c: Rgb, flags: DRAW_TEXT_FORMAT) {
        let mut w: Vec<u16> = s.encode_utf16().collect();
        if w.is_empty() {
            return;
        }
        let mut rc = RECT { left: r.left - self.ox, top: r.top - self.oy, right: r.right - self.ox, bottom: r.bottom - self.oy };
        let old = SelectObject(self.hdc, font.into());
        SetBkMode(self.hdc, TRANSPARENT);
        SetTextColor(self.hdc, cr(c));
        DrawTextW(self.hdc, &mut w, &mut rc, flags);
        SelectObject(self.hdc, old);
    }

    pub unsafe fn icon(&self, icon: HICON, x: i32, y: i32, size: i32) {
        let _ = DrawIconEx(self.hdc, x - self.ox, y - self.oy, icon, size, size, 0, None, DI_NORMAL);
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
        }
    }
}
