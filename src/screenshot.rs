//! Capturas de pantalla: GDI para copiar píxeles y WIC para guardar PNG.

use crate::util::wide;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::GMEM_MOVEABLE;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Copia un rectángulo del escritorio a un bitmap nuevo (el llamador lo libera).
pub fn grab(rect: RECT, with_cursor: bool) -> Result<HBITMAP> {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w <= 0 || h <= 0 {
        return Err(Error::from(E_INVALIDARG));
    }
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let blt = BitBlt(
            mem,
            0,
            0,
            w,
            h,
            Some(screen),
            rect.left,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        );
        if with_cursor {
            let mut ci = CURSORINFO {
                cbSize: std::mem::size_of::<CURSORINFO>() as u32,
                ..Default::default()
            };
            if GetCursorInfo(&mut ci).is_ok() && ci.flags.0 & CURSOR_SHOWING.0 != 0 {
                let mut ii = ICONINFO::default();
                let (mut hx, mut hy) = (0, 0);
                if GetIconInfo(ci.hCursor.into(), &mut ii).is_ok() {
                    hx = ii.xHotspot as i32;
                    hy = ii.yHotspot as i32;
                    if !ii.hbmMask.is_invalid() {
                        let _ = DeleteObject(ii.hbmMask.into());
                    }
                    if !ii.hbmColor.is_invalid() {
                        let _ = DeleteObject(ii.hbmColor.into());
                    }
                }
                let _ = DrawIconEx(
                    mem,
                    ci.ptScreenPos.x - rect.left - hx,
                    ci.ptScreenPos.y - rect.top - hy,
                    ci.hCursor.into(),
                    0,
                    0,
                    0,
                    None,
                    DI_NORMAL,
                );
            }
        }
        SelectObject(mem, old);
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if let Err(e) = blt {
            let _ = DeleteObject(bmp.into());
            return Err(e);
        }
        Ok(bmp)
    }
}

/// Guarda un bitmap como PNG usando WIC.
pub fn save_png(bmp: HBITMAP, path: &str) -> Result<()> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let source = factory.CreateBitmapFromHBITMAP(bmp, HPALETTE::default(), WICBitmapIgnoreAlpha)?;
        let (mut w, mut h) = (0u32, 0u32);
        source.GetSize(&mut w, &mut h)?;

        let stream = factory.CreateStream()?;
        let wpath = wide(path);
        stream.InitializeFromFilename(PCWSTR(wpath.as_ptr()), 0x4000_0000)?; // GENERIC_WRITE

        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        let mut props = None;
        encoder.CreateNewFrame(&mut frame, &mut props)?;
        let frame = frame.ok_or_else(|| Error::from(E_FAIL))?;
        frame.Initialize(props.as_ref())?;
        frame.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut fmt)?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}

/// Copia el bitmap al portapapeles (crea su propia copia; el original sigue siendo del llamador).
pub fn copy_to_clipboard(owner: HWND, bmp: HBITMAP) -> Result<()> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(
            bmp.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut _),
        ) == 0
        {
            return Err(Error::from(E_FAIL));
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        let stride = ((w * 24 + 31) / 32 * 4) as usize;
        let img_size = stride * h as usize;
        let hdr = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: h,
            biPlanes: 1,
            biBitCount: 24,
            biCompression: 0,
            biSizeImage: img_size as u32,
            ..Default::default()
        };
        let total = std::mem::size_of::<BITMAPINFOHEADER>() + img_size;
        let hmem = windows::Win32::System::Memory::GlobalAlloc(GMEM_MOVEABLE, total)?;
        let ptr = windows::Win32::System::Memory::GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            return Err(Error::from(E_OUTOFMEMORY));
        }
        std::ptr::copy_nonoverlapping(
            &hdr as *const _ as *const u8,
            ptr,
            std::mem::size_of::<BITMAPINFOHEADER>(),
        );
        let screen = GetDC(None);
        let lines = GetDIBits(
            screen,
            bmp,
            0,
            h as u32,
            Some(ptr.add(std::mem::size_of::<BITMAPINFOHEADER>()) as *mut _),
            ptr as *mut BITMAPINFO,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        let _ = windows::Win32::System::Memory::GlobalUnlock(hmem);
        if lines == 0 {
            return Err(Error::from(E_FAIL));
        }
        OpenClipboard(Some(owner))?;
        let _ = EmptyClipboard();
        let r = SetClipboardData(8, Some(HANDLE(hmem.0))); // CF_DIB
        let _ = CloseClipboard();
        r.map(|_| ())
    }
}
