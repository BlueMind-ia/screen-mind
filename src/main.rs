#![windows_subsystem = "windows"]
//! Screen Mind: grabador de pantalla y capturas ultraliviano para Windows.
//! Interfaz Win32 nativa (sin frameworks) para mantener el consumo de memoria al mínimo.

mod config;
mod recorder;
mod screenshot;
mod util;

use config::*;
use recorder::{AreaSpec, RecSettings, Recorder};
use std::cell::RefCell;
use std::time::Instant;
use util::*;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---- Identificadores ------------------------------------------------------------------------
const ID_RES: i32 = 101;
const ID_FPS: i32 = 102;
const ID_QUAL: i32 = 103;
const ID_MON: i32 = 104;
const ID_COUNT: i32 = 105;
const ID_CURSOR: i32 = 106;
const ID_FOLDER: i32 = 107;
const ID_BROWSE: i32 = 108;
const ID_OPEN: i32 = 109;
const ID_HK_REC: i32 = 110;
const ID_HK_PAUSE: i32 = 111;
const ID_HK_SHOT: i32 = 112;
const ID_HK_REGION: i32 = 113;
const ID_CLIP: i32 = 114;
const ID_SOUND: i32 = 115;
const ID_TRAY: i32 = 116;
const ID_HIDDEN: i32 = 117;
const ID_INFO: i32 = 118;
const ID_MODE: i32 = 119;
const ID_BTN_REC: i32 = 120;
const ID_BTN_PAUSE: i32 = 121;
const ID_BTN_SHOT: i32 = 122;
const ID_BTN_REGION: i32 = 123;
const ID_STATUS: i32 = 130;

const TIMER_STATUS: usize = 1;
const TIMER_COUNTDOWN: usize = 2;
const TIMER_TRIM: usize = 3;

const WM_TRAY: u32 = WM_APP + 1;
const WM_SAVED: u32 = WM_APP + 2;
const WM_AREAS_DONE: u32 = WM_APP + 3;
const WM_SHOW_FROM_OTHER: u32 = WM_APP + 4;

const HK_REC: i32 = 1;
const HK_PAUSE: i32 = 2;
const HK_SHOT: i32 = 3;
const HK_REGION: i32 = 4;

const TRAY_OPEN: usize = 9001;
const TRAY_REC: usize = 9002;
const TRAY_SHOT: usize = 9003;
const TRAY_REGION: usize = 9004;
const TRAY_EXIT: usize = 9005;

const CB_ADDSTRING_: u32 = 0x0143;
const CB_GETCURSEL_: u32 = 0x0147;
const CB_SETCURSEL_: u32 = 0x014E;
const BM_GETCHECK_: u32 = 0x00F0;
const BM_SETCHECK_: u32 = 0x00F1;
const HKM_SETHOTKEY_: u32 = 0x0401;
const HKM_GETHOTKEY_: u32 = 0x0402;
const WM_SETFONT_: u32 = 0x0030;
const EN_CHANGE_: u32 = 0x0300;
const CBN_SELCHANGE_: u32 = 1;
const BN_CLICKED_: u32 = 0;

const CLASS_MAIN: PCWSTR = w!("ScreenMindMainWindow");
const CLASS_OVERLAY: PCWSTR = w!("ScreenMindRegionOverlay");

struct Ctl {
    hwnd: HWND,
    base: [i32; 4],
}

struct App {
    hwnd: HWND,
    cfg: Config,
    monitors: Vec<Monitor>,
    recs: Vec<Recorder>,
    pending: Vec<RECT>,
    countdown_left: u32,
    font: HFONT,
    dpi: u32,
    ctls: Vec<Ctl>,
    loading: bool,
    quitting: bool,
    last_msg: String,
    icon_idle: HICON,
    icon_big: HICON,
    icon_rec: HICON,
    c_res: HWND,
    c_fps: HWND,
    c_qual: HWND,
    c_mon: HWND,
    c_count: HWND,
    c_mode: HWND,
    c_cursor: HWND,
    c_folder: HWND,
    c_hk: [HWND; 4],
    c_clip: HWND,
    c_sound: HWND,
    c_tray: HWND,
    c_hidden: HWND,
    c_info: HWND,
    b_rec: HWND,
    b_pause: HWND,
    c_status: HWND,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

/// Acceso al estado de la aplicación. Si ya está prestado (reentrada de mensajes) no hace nada.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

unsafe fn send(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    SendMessageW(h, m, Some(w), Some(l))
}

unsafe fn post(h: Option<HWND>, m: u32, w: WPARAM, l: LPARAM) -> Result<()> {
    PostMessageW(h, m, w, l)
}

fn lo(v: usize) -> u32 {
    (v & 0xFFFF) as u32
}
fn hi(v: usize) -> u32 {
    ((v >> 16) & 0xFFFF) as u32
}

fn scale(v: i32, dpi: u32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

// ---- Punto de entrada -----------------------------------------------------------------------
fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_HOTKEY_CLASS | ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        // Una sola instancia: si ya hay una abierta, la muestra y termina.
        let _mutex = CreateMutexW(None, false, w!("Local\\ScreenMindSingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS_MAIN, PCWSTR::null()) {
                let _ = post(Some(other), WM_SHOW_FROM_OTHER, WPARAM(0), LPARAM(0));
            }
            return;
        }

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let icon_idle = load_logo(hinst, false);
        let icon_big = load_logo(hinst, true);
        let icon_rec = make_icon(true);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(main_proc),
            hInstance: hinst,
            hIcon: icon_big,
            hIconSm: icon_idle,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
            lpszClassName: CLASS_MAIN,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let wo = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(overlay_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: CLASS_OVERLAY,
            ..Default::default()
        };
        RegisterClassExW(&wo);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_MAIN,
            w!("Screen Mind"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            600,
            700,
            None,
            None,
            Some(hinst),
            None,
        )
        .expect("no se pudo crear la ventana");

        let cfg = Config::load();
        let dpi = GetDpiForWindow(hwnd).max(96);
        let monitors = monitors();
        let mut a = build_ui(hwnd, cfg, monitors, dpi, icon_idle, icon_big, icon_rec);
        a.last_msg = "Listo. Elegí la calidad y presioná Grabar.".to_string();
        let start_hidden = a.cfg.start_hidden;
        APP.with(|c| *c.borrow_mut() = Some(a));

        // Tamaño de ventana según DPI y centrado.
        resize_for_dpi(hwnd, dpi, true);
        apply_layout(dpi);
        register_hotkeys();
        add_tray(hwnd, icon_idle, "Screen Mind");
        refresh_info();
        update_buttons();

        if !start_hidden {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetTimer(Some(hwnd), TIMER_STATUS, 500, None);
        let _ = SetTimer(Some(hwnd), TIMER_TRIM, 4_000, None);
        trim_memory();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        CoUninitialize();
    }
}

// ---- Construcción de la interfaz ------------------------------------------------------------
unsafe fn make_font(dpi: u32) -> HFONT {
    CreateFontW(
        -((9 * dpi as i32) / 72),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        FONT_CHARSET(1),
        FONT_OUTPUT_PRECISION(0),
        FONT_CLIP_PRECISION(0),
        FONT_QUALITY(5),
        0,
        w!("Segoe UI"),
    )
}

unsafe fn build_ui(
    hwnd: HWND,
    cfg: Config,
    monitors: Vec<Monitor>,
    dpi: u32,
    icon_idle: HICON,
    icon_big: HICON,
    icon_rec: HICON,
) -> App {
    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let font = make_font(dpi);
    let mut ctls: Vec<Ctl> = Vec::new();

    let yoff = std::cell::Cell::new(0i32);
    let mut add = |class: PCWSTR,
                   text: &str,
                   style: u32,
                   ex: u32,
                   x: i32,
                   y: i32,
                   wd: i32,
                   h: i32,
                   id: i32|
     -> HWND {
        let wt = wide(text);
        let c = CreateWindowExW(
            WINDOW_EX_STYLE(ex),
            class,
            PCWSTR(wt.as_ptr()),
            WINDOW_STYLE(style | WS_CHILD.0 | WS_VISIBLE.0),
            scale(x, dpi),
            scale(y + yoff.get(), dpi),
            scale(wd, dpi),
            scale(h, dpi),
            Some(hwnd),
            Some(HMENU(id as usize as *mut _)),
            Some(hinst),
            None,
        )
        .unwrap_or_default();
        send(c, WM_SETFONT_, WPARAM(font.0 as usize), LPARAM(1));
        ctls.push(Ctl { hwnd: c, base: [x, y + yoff.get(), wd, h] });
        c
    };

    const TAB: u32 = 0x0001_0000; // WS_TABSTOP
    const GROUP: u32 = 0x0002_0000; // WS_GROUP
    const VSCROLL: u32 = 0x0020_0000;
    const CLIENTEDGE: u32 = 0x0000_0200;
    let btn = w!("BUTTON");
    let st = w!("STATIC");
    let cb = w!("COMBOBOX");
    let ed = w!("EDIT");
    let hk = w!("msctls_hotkey32");

    // Grupo: grabación de video
    add(btn, " Grabación de video ", 7, 0, 12, 8, 576, 186, 0);
    add(st, "Resolución", 0, 0, 28, 36, 90, 20, 0);
    let c_res = add(cb, "", 3 | TAB | VSCROLL, 0, 120, 32, 160, 240, ID_RES);
    add(st, "Cuadros por segundo", 0, 0, 306, 36, 130, 20, 0);
    let c_fps = add(cb, "", 3 | TAB | VSCROLL, 0, 440, 32, 130, 240, ID_FPS);
    add(st, "Calidad", 0, 0, 28, 70, 90, 20, 0);
    let c_qual = add(cb, "", 3 | TAB | VSCROLL, 0, 120, 66, 160, 240, ID_QUAL);
    add(st, "Pantalla", 0, 0, 306, 70, 60, 20, 0);
    let c_mon = add(cb, "", 3 | TAB | VSCROLL, 0, 370, 66, 200, 240, ID_MON);
    add(st, "Qué grabar", 0, 0, 28, 104, 90, 20, 0);
    let c_mode = add(cb, "", 3 | TAB | VSCROLL, 0, 120, 100, 160, 240, ID_MODE);
    let c_cursor = add(btn, "Grabar el cursor del mouse", 3 | TAB, 0, 306, 102, 264, 22, ID_CURSOR);
    add(st, "Cuenta regresiva", 0, 0, 28, 138, 90, 20, 0);
    let c_count = add(cb, "", 3 | TAB | VSCROLL, 0, 120, 134, 160, 240, ID_COUNT);
    let c_info = add(st, "", 0, 0, 28, 166, 540, 20, ID_INFO);
    yoff.set(38);

    // Grupo: carpeta
    add(btn, " Carpeta donde se guardan los archivos ", 7, 0, 12, 164, 576, 62, 0);
    let c_folder = add(ed, "", 0x80 | TAB, CLIENTEDGE, 28, 190, 380, 24, ID_FOLDER);
    add(btn, "Examinar…", TAB, 0, 416, 189, 86, 26, ID_BROWSE);
    add(btn, "Abrir", TAB, 0, 508, 189, 66, 26, ID_OPEN);

    // Grupo: atajos
    add(btn, " Atajos de teclado (funcionan con la ventana cerrada) ", 7, 0, 12, 234, 576, 96, 0);
    add(st, "Grabar / detener", 0, 0, 28, 262, 110, 20, 0);
    let h0 = add(hk, "", TAB, CLIENTEDGE, 142, 258, 138, 24, ID_HK_REC);
    add(st, "Pausar / reanudar", 0, 0, 306, 262, 130, 20, 0);
    let h1 = add(hk, "", TAB, CLIENTEDGE, 440, 258, 130, 24, ID_HK_PAUSE);
    add(st, "Captura de pantalla", 0, 0, 28, 296, 112, 20, 0);
    let h2 = add(hk, "", TAB, CLIENTEDGE, 142, 292, 138, 24, ID_HK_SHOT);
    add(st, "Captura de áreas", 0, 0, 306, 296, 130, 20, 0);
    let h3 = add(hk, "", TAB, CLIENTEDGE, 440, 292, 130, 24, ID_HK_REGION);

    // Grupo: opciones
    add(btn, " Opciones ", 7, 0, 12, 338, 576, 78, 0);
    let c_clip = add(btn, "Copiar capturas al portapapeles", 3 | TAB, 0, 28, 362, 260, 22, ID_CLIP);
    let c_sound = add(btn, "Sonido al terminar", 3 | TAB, 0, 306, 362, 264, 22, ID_SOUND);
    let c_tray = add(btn, "Cerrar/minimizar a la bandeja", 3 | TAB, 0, 28, 386, 260, 22, ID_TRAY);
    let c_hidden = add(btn, "Iniciar minimizado", 3 | TAB, 0, 306, 386, 264, 22, ID_HIDDEN);

    // Botones principales
    let b_rec = add(btn, "●  Grabar", 1 | TAB | GROUP, 0, 12, 428, 142, 40, ID_BTN_REC);
    let b_pause = add(btn, "❚❚  Pausar", TAB, 0, 160, 428, 136, 40, ID_BTN_PAUSE);
    add(btn, "Captura", TAB, 0, 302, 428, 136, 40, ID_BTN_SHOT);
    add(btn, "Captura de áreas", TAB, 0, 444, 428, 144, 40, ID_BTN_REGION);

    let c_status = add(st, "", 0, 0, 16, 480, 572, 58, ID_STATUS);

    // Contenido de los desplegables
    let fill = |c: HWND, items: &[String], sel: usize| {
        for it in items {
            let w = wide(it);
            send(c, CB_ADDSTRING_, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
        send(c, CB_SETCURSEL_, WPARAM(sel), LPARAM(0));
    };
    fill(
        c_mode,
        &["Pantalla completa".to_string(), "Áreas con el mouse (una o varias)".to_string()],
        cfg.rec_mode,
    );
    fill(c_res, &RESOLUTIONS.iter().map(|r| r.2.to_string()).collect::<Vec<_>>(), cfg.resolution);
    fill(c_fps, &FPS_OPTIONS.iter().map(|f| format!("{} fps", f)).collect::<Vec<_>>(), cfg.fps);
    fill(c_qual, &QUALITY_NAMES.iter().map(|q| q.to_string()).collect::<Vec<_>>(), cfg.quality);
    let mon_names: Vec<String> = if monitors.is_empty() {
        vec!["Pantalla principal".to_string()]
    } else {
        monitors.iter().map(|m| m.label.clone()).collect()
    };
    fill(c_mon, &mon_names, cfg.monitor.min(mon_names.len() - 1));
    fill(
        c_count,
        &COUNTDOWN_OPTIONS
            .iter()
            .map(|c| if *c == 0 { "Sin cuenta regresiva".to_string() } else { format!("{} segundos", c) })
            .collect::<Vec<_>>(),
        cfg.countdown,
    );

    // Valores guardados
    let set_chk = |c: HWND, on: bool| {
        send(c, BM_SETCHECK_, WPARAM(on as usize), LPARAM(0));
    };
    set_chk(c_cursor, cfg.cursor);
    set_chk(c_clip, cfg.clipboard);
    set_chk(c_sound, cfg.sound);
    set_chk(c_tray, cfg.close_to_tray);
    set_chk(c_hidden, cfg.start_hidden);
    let wf = wide(&cfg.folder);
    let _ = SetWindowTextW(c_folder, PCWSTR(wf.as_ptr()));
    let codes = [cfg.hk_record, cfg.hk_pause, cfg.hk_shot, cfg.hk_region];
    for (h, code) in [h0, h1, h2, h3].iter().zip(codes) {
        send(*h, HKM_SETHOTKEY_, WPARAM(code as usize), LPARAM(0));
    }

    App {
        hwnd,
        cfg,
        monitors,
        recs: Vec::new(),
        pending: Vec::new(),
        countdown_left: 0,
        font,
        dpi,
        ctls,
        loading: false,
        quitting: false,
        last_msg: String::new(),
        icon_idle,
        icon_big,
        icon_rec,
        c_res,
        c_fps,
        c_qual,
        c_mon,
        c_count,
        c_mode,
        c_cursor,
        c_folder,
        c_hk: [h0, h1, h2, h3],
        c_clip,
        c_sound,
        c_tray,
        c_hidden,
        c_info,
        b_rec,
        b_pause,
        c_status,
    }
}

unsafe fn resize_for_dpi(hwnd: HWND, dpi: u32, center: bool) {
    let mut r = RECT { left: 0, top: 0, right: scale(600, dpi), bottom: scale(588, dpi) };
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), dpi);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (x, y) = if center {
        (
            (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - h) / 2,
        )
    } else {
        (0, 0)
    };
    let flags = if center { SWP_NOZORDER } else { SWP_NOZORDER | SWP_NOMOVE };
    let _ = SetWindowPos(hwnd, None, x.max(0), y.max(0), w, h, flags);
}

/// Reposiciona los controles y recrea la fuente para el DPI indicado.
unsafe fn apply_layout(dpi: u32) {
    app(|a| {
        if a.dpi != dpi || a.font.is_invalid() {
            let _ = DeleteObject(a.font.into());
            a.font = make_font(dpi);
            a.dpi = dpi;
        }
        for c in &a.ctls {
            let [x, y, w, h] = c.base;
            let _ = SetWindowPos(
                c.hwnd,
                None,
                scale(x, dpi),
                scale(y, dpi),
                scale(w, dpi),
                scale(h, dpi),
                SWP_NOZORDER,
            );
            send(c.hwnd, WM_SETFONT_, WPARAM(a.font.0 as usize), LPARAM(1));
        }
    });
}

/// Carga el logo incrustado en el .exe (recurso 1) al tamaño de ícono grande o pequeño del sistema.
unsafe fn load_logo(hinst: HINSTANCE, big: bool) -> HICON {
    let (cx, cy) = if big {
        (GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON))
    } else {
        (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))
    };
    match LoadImageW(Some(hinst), PCWSTR(1usize as *const u16), IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR) {
        Ok(h) => HICON(h.0),
        Err(_) => make_icon(false),
    }
}

// ---- Íconos dibujados por código (sin archivos externos) ------------------------------------
unsafe fn make_icon(recording: bool) -> HICON {
    let size = 32;
    let screen = GetDC(None);
    let mem = CreateCompatibleDC(Some(screen));
    let color = CreateCompatibleBitmap(screen, size, size);
    let mask = CreateBitmap(size, size, 1, 1, None);

    // Máscara: blanco = transparente, negro = opaco.
    let old = SelectObject(mem, mask.into());
    let _ = PatBlt(mem, 0, 0, size, size, WHITENESS);
    let black = CreateSolidBrush(COLORREF(0));
    let old_b = SelectObject(mem, black.into());
    let old_p = SelectObject(mem, GetStockObject(NULL_PEN));
    let _ = Ellipse(mem, 1, 1, size - 1, size - 1);
    SelectObject(mem, old_b);
    SelectObject(mem, old_p);
    let _ = DeleteObject(black.into());

    // Color: círculo índigo (reposo) o rojo (grabando) con un punto blanco al centro.
    SelectObject(mem, color.into());
    let _ = PatBlt(mem, 0, 0, size, size, BLACKNESS);
    let rgb = if recording { COLORREF(0x002626DC) } else { COLORREF(0x00E5464F) };
    let fill = CreateSolidBrush(rgb);
    let white = CreateSolidBrush(COLORREF(0x00FFFFFF));
    let np = GetStockObject(NULL_PEN);
    let op = SelectObject(mem, np);
    let ob = SelectObject(mem, fill.into());
    let _ = Ellipse(mem, 1, 1, size - 1, size - 1);
    SelectObject(mem, white.into());
    if recording {
        let _ = Ellipse(mem, 10, 10, 22, 22);
    } else {
        let _ = Rectangle(mem, 9, 9, 23, 23);
    }
    SelectObject(mem, ob);
    SelectObject(mem, op);
    let _ = DeleteObject(fill.into());
    let _ = DeleteObject(white.into());
    SelectObject(mem, old);
    let _ = DeleteDC(mem);
    ReleaseDC(None, screen);

    let ii = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let icon = CreateIconIndirect(&ii).unwrap_or_default();
    let _ = DeleteObject(mask.into());
    let _ = DeleteObject(color.into());
    icon
}

// ---- Bandeja del sistema --------------------------------------------------------------------
unsafe fn tray_data(hwnd: HWND, icon: HICON, tip: &str) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    let t: Vec<u16> = tip.encode_utf16().take(120).collect();
    nid.szTip[..t.len()].copy_from_slice(&t);
    nid
}

unsafe fn add_tray(hwnd: HWND, icon: HICON, tip: &str) {
    let nid = tray_data(hwnd, icon, tip);
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn update_tray(recording: bool) {
    app(|a| {
        let nid = tray_data(
            a.hwnd,
            if recording { a.icon_rec } else { a.icon_idle },
            if recording { "Screen Mind — grabando" } else { "Screen Mind" },
        );
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        let icon = if recording { a.icon_rec } else { a.icon_idle };
        let big = if recording { a.icon_rec } else { a.icon_big };
        send(a.hwnd, WM_SETICON, WPARAM(0), LPARAM(icon.0 as isize));
        send(a.hwnd, WM_SETICON, WPARAM(1), LPARAM(big.0 as isize));
    });
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let recording = app(|a| !a.recs.is_empty()).unwrap_or(false);
    let Ok(menu) = CreatePopupMenu() else { return };
    let add = |id: usize, text: &str| {
        let w = wide(text);
        let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
    };
    add(TRAY_OPEN, "Abrir Screen Mind");
    add(TRAY_REC, if recording { "Detener grabación" } else { "Iniciar grabación" });
    add(TRAY_SHOT, "Captura de pantalla");
    add(TRAY_REGION, "Captura de áreas");
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    add(TRAY_EXIT, "Salir");
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, Some(0), hwnd, None);
    let _ = post(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
}

// ---- Lectura de la interfaz y atajos ---------------------------------------------------------
unsafe fn read_ui() {
    let changed = app(|a| {
        if a.loading {
            return false;
        }
        let sel = |c: HWND| send(c, CB_GETCURSEL_, WPARAM(0), LPARAM(0)).0.max(0) as usize;
        let chk = |c: HWND| send(c, BM_GETCHECK_, WPARAM(0), LPARAM(0)).0 == 1;
        a.cfg.resolution = sel(a.c_res).min(RESOLUTIONS.len() - 1);
        a.cfg.fps = sel(a.c_fps).min(FPS_OPTIONS.len() - 1);
        a.cfg.quality = sel(a.c_qual).min(QUALITY_BPP.len() - 1);
        a.cfg.monitor = sel(a.c_mon);
        a.cfg.countdown = sel(a.c_count).min(COUNTDOWN_OPTIONS.len() - 1);
        a.cfg.rec_mode = sel(a.c_mode).min(1);
        a.cfg.cursor = chk(a.c_cursor);
        a.cfg.clipboard = chk(a.c_clip);
        a.cfg.sound = chk(a.c_sound);
        a.cfg.close_to_tray = chk(a.c_tray);
        a.cfg.start_hidden = chk(a.c_hidden);
        let mut buf = [0u16; 520];
        let n = GetWindowTextW(a.c_folder, &mut buf) as usize;
        let folder = String::from_utf16_lossy(&buf[..n]).trim().to_string();
        if !folder.is_empty() {
            a.cfg.folder = folder;
        }
        let hk = |c: HWND| (send(c, HKM_GETHOTKEY_, WPARAM(0), LPARAM(0)).0 & 0xFFFF) as u16;
        a.cfg.hk_record = hk(a.c_hk[0]);
        a.cfg.hk_pause = hk(a.c_hk[1]);
        a.cfg.hk_shot = hk(a.c_hk[2]);
        a.cfg.hk_region = hk(a.c_hk[3]);
        a.cfg.save();
        true
    })
    .unwrap_or(false);
    if changed {
        register_hotkeys();
        refresh_info();
    }
}

unsafe fn register_hotkeys() {
    let msg = app(|a| {
        let list = [
            (HK_REC, a.cfg.hk_record, "grabar"),
            (HK_PAUSE, a.cfg.hk_pause, "pausar"),
            (HK_SHOT, a.cfg.hk_shot, "captura"),
            (HK_REGION, a.cfg.hk_region, "captura de áreas"),
        ];
        let mut failed: Vec<&str> = Vec::new();
        for (id, code, name) in list {
            let _ = UnregisterHotKey(Some(a.hwnd), id);
            let vk = (code & 0xFF) as u32;
            let m = (code >> 8) as u32;
            if vk == 0 {
                continue;
            }
            let mut mods = MOD_NOREPEAT.0;
            if m & 1 != 0 {
                mods |= MOD_SHIFT.0;
            }
            if m & 2 != 0 {
                mods |= MOD_CONTROL.0;
            }
            if m & 4 != 0 {
                mods |= MOD_ALT.0;
            }
            if RegisterHotKey(Some(a.hwnd), id, HOT_KEY_MODIFIERS(mods), vk).is_err() {
                failed.push(name);
            }
        }
        if failed.is_empty() {
            None
        } else {
            Some(format!("Atajo en uso por otro programa: {}. Elegí otra combinación.", failed.join(", ")))
        }
    })
    .flatten();
    if let Some(m) = msg {
        set_message(&m);
    }
}

// ---- Textos de estado -----------------------------------------------------------------------
unsafe fn set_message(text: &str) {
    // Depuración opcional: SCREEN_MIND_LOG=<archivo> guarda cada mensaje de estado.
    if let Some(p) = std::env::var_os("SCREEN_MIND_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{}", text);
        }
    }
    app(|a| {
        a.last_msg = text.to_string();
    });
    refresh_status();
}

fn refresh_info() {
    app(|a| {
        let br = a.cfg.bitrate() as f64;
        let (w, h) = a.cfg.out_size();
        let txt = format!(
            "Salida: {}×{} a {} fps · ≈ {:.1} Mbps · ≈ {:.0} MB por minuto",
            w,
            h,
            a.cfg.fps_value(),
            br / 1e6,
            br / 8.0 * 60.0 / 1e6
        );
        let wt = wide(&txt);
        unsafe {
            let _ = SetWindowTextW(a.c_info, PCWSTR(wt.as_ptr()));
        }
    });
}

unsafe fn memory_text() -> String {
    let mut c = PROCESS_MEMORY_COUNTERS_EX2::default();
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let ok = K32GetProcessMemoryInfo(
        GetCurrentProcess(),
        &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
        c.cb,
    )
    .as_bool();
    if ok {
        format!(
            "RAM de Screen Mind (como en el Administrador de tareas): {:.1} MB  ·  con librerías compartidas: {:.1} MB",
            c.PrivateWorkingSetSize as f64 / 1_048_576.0,
            c.WorkingSetSize as f64 / 1_048_576.0
        )
    } else {
        String::new()
    }
}

unsafe fn refresh_status() {
    app(|a| {
        let line1 = if let Some(r) = a.recs.first() {
            let secs = r.started.elapsed().as_secs();
            let size: u64 = a.recs.iter().flat_map(|r| r.paths.iter()).map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)).sum();
            let lost: u64 = a.recs.iter().map(|r| r.dropped.load(std::sync::atomic::Ordering::Relaxed)).sum();
            let written = r.frames.load(std::sync::atomic::Ordering::Relaxed);
            let state = if r.is_paused() { "❚❚ En pausa" } else { "● Grabando" };
            let n_files: usize = a.recs.iter().map(|r| r.paths.len()).sum();
            let what = if n_files > 1 {
                format!("{} áreas", n_files)
            } else {
                format!("{}×{}", r.out.0, r.out.1)
            };
            format!(
                "{}  {:02}:{:02}  ·  {} {} fps  ·  {} cuadros  ·  {:.1} MB{}",
                state,
                secs / 60,
                secs % 60,
                what,
                a.cfg.fps_value(),
                written,
                size as f64 / 1_048_576.0,
                if lost > 0 { format!("  ·  cuadros perdidos: {}", lost) } else { String::new() }
            )
        } else if a.countdown_left > 0 {
            format!("Empieza en {}…", a.countdown_left)
        } else {
            a.last_msg.clone()
        };
        let txt = format!("{}\r\n{}", line1, memory_text());
        let wt = wide(&txt);
        let _ = SetWindowTextW(a.c_status, PCWSTR(wt.as_ptr()));
    });
}

unsafe fn update_buttons() {
    app(|a| {
        let rec = !a.recs.is_empty();
        let _ = SetWindowTextW(a.b_rec, if rec { w!("■  Detener") } else { w!("●  Grabar") });
        let paused = a.recs.first().map(|r| r.is_paused()).unwrap_or(false);
        let _ = SetWindowTextW(a.b_pause, if paused { w!("▶  Reanudar") } else { w!("❚❚  Pausar") });
        let _ = EnableWindow(a.b_pause, rec);
        // Mientras se graba no se cambian los parámetros de video.
        for c in [a.c_res, a.c_fps, a.c_qual, a.c_mon, a.c_count, a.c_mode] {
            let _ = EnableWindow(c, !rec);
        }
    });
}

unsafe fn trim_memory() {
    let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
}

// ---- Grabación ------------------------------------------------------------------------------
unsafe fn toggle_record() {
    let (recording, counting, mode) =
        app(|a| (!a.recs.is_empty(), a.countdown_left > 0, a.cfg.rec_mode)).unwrap_or((false, false, 0));
    if recording {
        stop_record();
    } else if counting {
        // Cancelar cuenta regresiva.
        app(|a| {
            a.countdown_left = 0;
            let _ = KillTimer(Some(a.hwnd), TIMER_COUNTDOWN);
            a.last_msg = "Cuenta regresiva cancelada.".to_string();
        });
        refresh_status();
    } else if mode == 1 {
        // Primero se eligen las áreas con el mouse; al aceptar sigue la cuenta regresiva y la grabación.
        start_region(1);
    } else {
        app(|a| a.pending.clear());
        begin_record();
    }
}

/// Inicia la cuenta regresiva (si está configurada) o graba de inmediato.
unsafe fn begin_record() {
    let countdown = app(|a| COUNTDOWN_OPTIONS[a.cfg.countdown]).unwrap_or(0);
    if countdown > 0 {
        app(|a| {
            a.countdown_left = countdown;
            let _ = SetTimer(Some(a.hwnd), TIMER_COUNTDOWN, 1000, None);
        });
        refresh_status();
    } else {
        start_record();
    }
}

/// Convierte un área en coordenadas de pantalla virtual al monitor que más la contiene.
fn area_to_monitor(mons: &[crate::util::Monitor], r: RECT) -> Option<(crate::util::Monitor, RECT)> {
    let mut best: Option<(i64, crate::util::Monitor, RECT)> = None;
    for m in mons {
        let l = r.left.max(m.rect.left);
        let t = r.top.max(m.rect.top);
        let rr = r.right.min(m.rect.right);
        let b = r.bottom.min(m.rect.bottom);
        if rr - l < 16 || b - t < 16 {
            continue;
        }
        let area = (rr - l) as i64 * (b - t) as i64;
        if best.as_ref().map(|x| area > x.0).unwrap_or(true) {
            best = Some((
                area,
                m.clone(),
                RECT { left: l - m.rect.left, top: t - m.rect.top, right: rr - m.rect.left, bottom: b - m.rect.top },
            ));
        }
    }
    best.map(|(_, m, rc)| (m, rc))
}

unsafe fn start_record() {
    let Some((cfg, mons, pending)) = app(|a| (a.cfg.clone(), a.monitors.clone(), a.pending.clone())) else { return };
    app(|a| {
        a.countdown_left = 0;
        let _ = KillTimer(Some(a.hwnd), TIMER_COUNTDOWN);
    });
    let _ = std::fs::create_dir_all(&cfg.folder);
    let st = windows::Win32::System::SystemInformation::GetLocalTime();
    let base = timestamp_name("ScreenMind", "mp4", &st);
    let dir = cfg.folder.trim_end_matches('\\').to_string();

    // Trabajos por monitor: cada monitor se duplica una sola vez y escribe un archivo por área.
    let mut groups: Vec<(crate::util::Monitor, Vec<AreaSpec>)> = Vec::new();
    if cfg.rec_mode == 1 && !pending.is_empty() {
        let (bw, bh) = cfg.out_size();
        let total = pending.len();
        let mut n = 0;
        for r in &pending {
            if let Some((m, rc)) = area_to_monitor(&mons, *r) {
                n += 1;
                let (rw, rh) = ((rc.right - rc.left) as f64, (rc.bottom - rc.top) as f64);
                // Nunca se agranda un área: se reduce solo si supera la resolución elegida.
                let sc = (bw as f64 / rw).min(bh as f64 / rh).min(1.0);
                let w = (((rw * sc) as u32) & !1).max(2);
                let h = (((rh * sc) as u32) & !1).max(2);
                let name = if total > 1 { base.replace(".mp4", &format!("_area{}.mp4", n)) } else { base.clone() };
                let spec = AreaSpec {
                    region: Some(rc),
                    out_w: w,
                    out_h: h,
                    bitrate: cfg.bitrate_for(w, h),
                    path: format!("{}\\{}", dir, name),
                };
                match groups.iter_mut().find(|g| g.0.rect.left == m.rect.left && g.0.rect.top == m.rect.top) {
                    Some(g) => g.1.push(spec),
                    None => groups.push((m, vec![spec])),
                }
            }
        }
        if groups.is_empty() {
            set_message("Las áreas elegidas son demasiado pequeñas o están fuera de las pantallas.");
            return;
        }
    } else {
        let Some(mon) = ok_or_first(&mons, cfg.monitor) else {
            set_message("No se encontró ninguna pantalla para grabar.");
            return;
        };
        let (w, h) = cfg.out_size();
        let spec = AreaSpec { region: None, out_w: w, out_h: h, bitrate: cfg.bitrate(), path: format!("{}\\{}", dir, base) };
        groups.push((mon, vec![spec]));
    }

    let mut started: Vec<Recorder> = Vec::new();
    for (mon, areas) in groups {
        let settings = RecSettings { fps: cfg.fps_value(), cursor: cfg.cursor, monitor: mon, areas };
        match Recorder::start(settings) {
            Ok(r) => started.push(r),
            Err(e) => {
                for r in started {
                    let _ = r.stop();
                }
                set_message(&format!("No se pudo iniciar la grabación: {}", e));
                return;
            }
        }
    }
    app(|a| {
        a.recs = started;
        a.pending.clear();
    });
    update_buttons();
    update_tray(true);
    refresh_status();
}

unsafe fn stop_record() {
    let Some(recs) = app(|a| std::mem::take(&mut a.recs)) else { return };
    if recs.is_empty() {
        return;
    }
    let mut saved: Vec<(String, u64)> = Vec::new();
    let mut error: Option<String> = None;
    for rec in recs {
        let paths = rec.paths.clone();
        match rec.stop() {
            Ok(()) => {
                for path in paths {
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    saved.push((path, size));
                }
            }
            Err(e) => error = Some(format!("{}", e)),
        }
    }
    update_buttons();
    update_tray(false);
    let sound = app(|a| a.cfg.sound).unwrap_or(false);
    if let Some(e) = error {
        set_message(&format!("Error al guardar el video: {}", e));
    } else {
        let msg = if saved.len() == 1 {
            format!("Guardado: {} ({:.1} MB)", saved[0].0, saved[0].1 as f64 / 1_048_576.0)
        } else {
            let total: u64 = saved.iter().map(|s| s.1).sum();
            let dir = saved[0].0.rsplit_once('\\').map(|x| x.0).unwrap_or("").to_string();
            format!("Guardados {} videos en {} ({:.1} MB en total)", saved.len(), dir, total as f64 / 1_048_576.0)
        };
        set_message(&msg);
        if sound {
            let _ = MessageBeep(MB_ICONASTERISK);
        }
    }
    trim_memory();
}

unsafe fn toggle_pause() {
    let any = app(|a| {
        for r in &a.recs {
            let _ = r.toggle_pause();
        }
        !a.recs.is_empty()
    })
    .unwrap_or(false);
    if any {
        update_buttons();
        refresh_status();
    }
}

// ---- Capturas -------------------------------------------------------------------------------
fn save_in_background(hbm: HBITMAP, cfg: Config, hwnd: HWND, grab_ms: f64, suffix: String) {
    let raw = hbm.0 as isize;
    let hwnd_raw = hwnd.0 as isize;
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let hbm = HBITMAP(raw as *mut _);
        let _ = std::fs::create_dir_all(&cfg.folder);
        let st = windows::Win32::System::SystemInformation::GetLocalTime();
        let name = timestamp_name("ScreenMind", "png", &st).replace(".png", &format!("{}.png", suffix));
        let path = format!("{}\\{}", cfg.folder.trim_end_matches('\\'), name);
        let t = Instant::now();
        let r = screenshot::save_png(hbm, &path);
        let mut text = match r {
            Ok(()) => format!(
                "Captura guardada: {}  (capturada en {:.1} ms, guardada en {:.0} ms)",
                path,
                grab_ms,
                t.elapsed().as_secs_f64() * 1000.0
            ),
            Err(e) => format!("No se pudo guardar la captura: {}", e.message()),
        };
        if cfg.clipboard {
            match screenshot::copy_to_clipboard(HWND::default(), hbm) {
                Ok(()) => text.push_str(" · copiada al portapapeles"),
                Err(_) => text.push_str(" · no se pudo copiar al portapapeles"),
            }
        }
        let _ = DeleteObject(hbm.into());
        let boxed = Box::into_raw(Box::new(text));
        let hwnd = HWND(hwnd_raw as *mut _);
        let sound = if cfg.sound { 1 } else { 0 };
        if post(Some(hwnd), WM_SAVED, WPARAM(sound), LPARAM(boxed as isize)).is_err() {
            drop(Box::from_raw(boxed));
        }
        CoUninitialize();
    });
}

/// Oculta la ventana principal un instante para que no salga en la captura.
unsafe fn with_window_hidden<R>(f: impl FnOnce() -> R) -> R {
    let hwnd = app(|a| a.hwnd);
    let visible = hwnd.map(|h| IsWindowVisible(h).as_bool()).unwrap_or(false);
    if visible {
        let _ = ShowWindow(hwnd.unwrap(), SW_HIDE);
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let r = f();
    if visible {
        let _ = ShowWindow(hwnd.unwrap(), SW_SHOWNA);
    }
    r
}

unsafe fn take_screenshot() {
    let Some((cfg, mons, hwnd)) = app(|a| (a.cfg.clone(), a.monitors.clone(), a.hwnd)) else { return };
    let rect = match ok_or_first(&mons, cfg.monitor) {
        Some(m) => m.rect,
        None => RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        },
    };
    let t = Instant::now();
    let grabbed = with_window_hidden(|| {
        let t0 = Instant::now();
        let r = screenshot::grab(rect, cfg.cursor);
        (r, t0.elapsed().as_secs_f64() * 1000.0)
    });
    let _ = t;
    match grabbed {
        (Ok(bmp), ms) => save_in_background(bmp, cfg, hwnd, ms, String::new()),
        (Err(e), _) => set_message(&format!("No se pudo capturar la pantalla: {}", e.message())),
    }
}

// ---- Selección de áreas con el mouse (superposición) ---------------------------------------
/// Resultado que la superposición entrega a la ventana principal.
struct AreaResult {
    /// 0 = capturas de pantalla, 1 = grabación de video.
    purpose: u32,
    /// Capturas ya recortadas (HBITMAP como entero), solo para `purpose == 0`.
    bitmaps: Vec<isize>,
    /// Áreas en coordenadas absolutas de pantalla.
    rects: Vec<RECT>,
}

struct Overlay {
    hwnd: HWND,
    owner: HWND,
    orig: HBITMAP,
    dim: HBITMAP,
    w: i32,
    h: i32,
    vx: i32,
    vy: i32,
    purpose: u32,
    rects: Vec<RECT>,
    a: POINT,
    b: POINT,
    drag: bool,
}

unsafe fn start_region(purpose: u32) {
    if OVERLAY.with(|o| o.borrow().is_some()) {
        return;
    }
    let Some((owner, hinst)) = app(|a| (a.hwnd, GetModuleHandleW(None).unwrap_or_default())) else {
        return;
    };
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    let rect = RECT { left: vx, top: vy, right: vx + vw, bottom: vy + vh };
    let orig = with_window_hidden(|| screenshot::grab(rect, false));
    let Ok(orig) = orig else {
        set_message("No se pudo capturar la pantalla para elegir las áreas.");
        return;
    };

    // Versión oscurecida para el fondo de la selección.
    let screen = GetDC(None);
    let dim = CreateCompatibleBitmap(screen, vw, vh);
    let mem = CreateCompatibleDC(Some(screen));
    let src = CreateCompatibleDC(Some(screen));
    let o1 = SelectObject(mem, dim.into());
    let o2 = SelectObject(src, orig.into());
    let _ = BitBlt(mem, 0, 0, vw, vh, Some(src), 0, 0, SRCCOPY);
    let black = CreateCompatibleBitmap(screen, 1, 1);
    let bdc = CreateCompatibleDC(Some(screen));
    let o3 = SelectObject(bdc, black.into());
    let _ = PatBlt(bdc, 0, 0, 1, 1, BLACKNESS);
    let bf = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 120, AlphaFormat: 0 };
    let _ = AlphaBlend(mem, 0, 0, vw, vh, bdc, 0, 0, 1, 1, bf);
    SelectObject(bdc, o3);
    SelectObject(src, o2);
    SelectObject(mem, o1);
    let _ = DeleteObject(black.into());
    let _ = DeleteDC(bdc);
    let _ = DeleteDC(src);
    let _ = DeleteDC(mem);
    ReleaseDC(None, screen);

    let Ok(hwnd) = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        CLASS_OVERLAY,
        w!("Screen Mind - áreas"),
        WS_POPUP,
        vx,
        vy,
        vw,
        vh,
        None,
        None,
        Some(hinst.into()),
        None,
    ) else {
        let _ = DeleteObject(orig.into());
        let _ = DeleteObject(dim.into());
        return;
    };
    OVERLAY.with(|o| {
        *o.borrow_mut() = Some(Overlay {
            hwnd,
            owner,
            orig,
            dim,
            w: vw,
            h: vh,
            vx,
            vy,
            purpose,
            rects: Vec::new(),
            a: POINT::default(),
            b: POINT::default(),
            drag: false,
        })
    });
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetFocus(Some(hwnd));
}

fn overlay<R>(f: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    OVERLAY.with(|c| {
        let mut g = c.try_borrow_mut().ok()?;
        g.as_mut().map(f)
    })
}

fn norm_rect(a: POINT, b: POINT) -> RECT {
    RECT { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) }
}

/// Cierra la superposición. Con `deliver` entrega las áreas marcadas a la ventana principal.
unsafe fn close_overlay(deliver: bool) {
    let Some(Some(mut o)) = OVERLAY.with(|c| c.try_borrow_mut().ok().map(|mut g| g.take())) else { return };
    let _ = DestroyWindow(o.hwnd);
    // Si todavía hay un área arrastrándose, también cuenta.
    if o.drag {
        let r = norm_rect(o.a, o.b);
        if r.right - r.left >= 8 && r.bottom - r.top >= 8 {
            o.rects.push(r);
        }
    }
    let bounds = RECT { left: 0, top: 0, right: o.w, bottom: o.h };
    let rects: Vec<RECT> = o
        .rects
        .iter()
        .map(|r| RECT {
            left: r.left.max(bounds.left),
            top: r.top.max(bounds.top),
            right: r.right.min(bounds.right),
            bottom: r.bottom.min(bounds.bottom),
        })
        .filter(|r| r.right - r.left >= 8 && r.bottom - r.top >= 8)
        .collect();

    if deliver && !rects.is_empty() {
        let mut result = AreaResult { purpose: o.purpose, bitmaps: Vec::new(), rects: Vec::new() };
        for r in &rects {
            result.rects.push(RECT { left: r.left + o.vx, top: r.top + o.vy, right: r.right + o.vx, bottom: r.bottom + o.vy });
            if o.purpose == 0 {
                // Recorta cada área del bitmap original.
                let (rw, rh) = (r.right - r.left, r.bottom - r.top);
                let screen = GetDC(None);
                let out = CreateCompatibleBitmap(screen, rw, rh);
                let dst = CreateCompatibleDC(Some(screen));
                let src = CreateCompatibleDC(Some(screen));
                let o1 = SelectObject(dst, out.into());
                let o2 = SelectObject(src, o.orig.into());
                let _ = BitBlt(dst, 0, 0, rw, rh, Some(src), r.left, r.top, SRCCOPY);
                SelectObject(src, o2);
                SelectObject(dst, o1);
                let _ = DeleteDC(src);
                let _ = DeleteDC(dst);
                ReleaseDC(None, screen);
                result.bitmaps.push(out.0 as isize);
            }
        }
        let boxed = Box::into_raw(Box::new(result));
        if post(Some(o.owner), WM_AREAS_DONE, WPARAM(0), LPARAM(boxed as isize)).is_err() {
            let res = Box::from_raw(boxed);
            for b in &res.bitmaps {
                let _ = DeleteObject(HBITMAP(*b as *mut _).into());
            }
        }
    }
    let _ = DeleteObject(o.orig.into());
    let _ = DeleteObject(o.dim.into());
}

unsafe fn draw_area(buf: HDC, src: HDC, orig: HBITMAP, r: RECT, index: usize) {
    let (rw, rh) = (r.right - r.left, r.bottom - r.top);
    SelectObject(src, orig.into());
    let _ = BitBlt(buf, r.left, r.top, rw, rh, Some(src), r.left, r.top, SRCCOPY);
    let pen = CreatePen(PS_SOLID, 2, COLORREF(0x00E5464F));
    let op = SelectObject(buf, pen.into());
    let ob = SelectObject(buf, GetStockObject(NULL_BRUSH));
    let _ = Rectangle(buf, r.left, r.top, r.right + 1, r.bottom + 1);
    SelectObject(buf, ob);
    SelectObject(buf, op);
    let _ = DeleteObject(pen.into());
    let label = wide(&format!("{}  ·  {} × {}", index, rw, rh));
    SetBkMode(buf, TRANSPARENT);
    SetTextColor(buf, COLORREF(0x00FFFFFF));
    let ty = if r.top > 22 { r.top - 20 } else { r.top + 4 };
    let _ = TextOutW(buf, r.left + 4, ty, &label[..label.len() - 1]);
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pos = || POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            overlay(|o| {
                let buf = CreateCompatibleDC(Some(hdc));
                let bb = CreateCompatibleBitmap(hdc, o.w, o.h);
                let old = SelectObject(buf, bb.into());
                let src = CreateCompatibleDC(Some(hdc));
                let o1 = SelectObject(src, o.dim.into());
                let _ = BitBlt(buf, 0, 0, o.w, o.h, Some(src), 0, 0, SRCCOPY);
                let mut n = 0;
                for r in o.rects.clone() {
                    n += 1;
                    draw_area(buf, src, o.orig, r, n);
                }
                if o.drag {
                    draw_area(buf, src, o.orig, norm_rect(o.a, o.b), n + 1);
                }

                // Cartel de ayuda arriba, centrado en la pantalla principal.
                let hint = if o.purpose == 0 { "Captura" } else { "Grabación" };
                let text = wide(&format!(
                    "{}: arrastra para marcar un área (puedes marcar varias)  ·  Enter / doble clic = aceptar  ·  clic derecho = deshacer  ·  Esc = cancelar",
                    hint
                ));
                let cx = -o.vx + GetSystemMetrics(SM_CXSCREEN) / 2 - o.vx.min(0) * 0;
                let band = RECT { left: cx - 480, top: -o.vy + 14, right: cx + 480, bottom: -o.vy + 46 };
                let br = CreateSolidBrush(COLORREF(0x00241A14));
                FillRect(buf, &band, br);
                let _ = DeleteObject(br.into());
                SetBkMode(buf, TRANSPARENT);
                SetTextColor(buf, COLORREF(0x00FFFFFF));
                SetTextAlign(buf, TEXT_ALIGN_OPTIONS(6)); // TA_CENTER
                let _ = TextOutW(buf, cx, band.top + 8, &text[..text.len() - 1]);
                SetTextAlign(buf, TEXT_ALIGN_OPTIONS(0));

                SelectObject(src, o1);
                let _ = BitBlt(hdc, 0, 0, o.w, o.h, Some(buf), 0, 0, SRCCOPY);
                SelectObject(buf, old);
                let _ = DeleteObject(bb.into());
                let _ = DeleteDC(src);
                let _ = DeleteDC(buf);
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let p = pos();
            overlay(|o| {
                o.a = p;
                o.b = p;
                o.drag = true;
            });
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let p = pos();
            let dragging = overlay(|o| {
                if o.drag {
                    o.b = p;
                }
                o.drag
            })
            .unwrap_or(false);
            if dragging {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let p = pos();
            overlay(|o| {
                if o.drag {
                    o.drag = false;
                    o.b = p;
                    let r = norm_rect(o.a, o.b);
                    if r.right - r.left >= 8 && r.bottom - r.top >= 8 {
                        o.rects.push(r);
                    }
                }
            });
            let _ = ReleaseCapture();
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            close_overlay(true);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            // Deshace la última área; si no queda ninguna, cancela.
            let empty = overlay(|o| {
                if o.drag {
                    o.drag = false;
                    false
                } else {
                    o.rects.pop();
                    o.rects.is_empty()
                }
            })
            .unwrap_or(true);
            let _ = ReleaseCapture();
            if empty {
                close_overlay(false);
            } else {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            if vk == VK_ESCAPE.0 {
                close_overlay(false);
            } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                close_overlay(true);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---- Ventana principal ----------------------------------------------------------------------
unsafe fn browse_folder(owner: HWND) {
    let initial = app(|a| a.cfg.folder.clone()).unwrap_or_default();
    let Ok(dlg) = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) else {
        return;
    };
    if let Ok(opts) = dlg.GetOptions() {
        let _ = dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
    }
    let _ = std::fs::create_dir_all(&initial);
    let wi = wide(&initial);
    if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wi.as_ptr()), None) {
        let _ = dlg.SetFolder(&item);
    }
    if dlg.Show(Some(owner)).is_err() {
        return;
    }
    let Ok(item) = dlg.GetResult() else { return };
    let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else { return };
    let path = name.to_string().unwrap_or_default();
    CoTaskMemFree(Some(name.0 as *const _));
    if path.is_empty() {
        return;
    }
    let ctl = app(|a| {
        a.loading = true;
        a.c_folder
    });
    if let Some(c) = ctl {
        let wp = wide(&path);
        let _ = SetWindowTextW(c, PCWSTR(wp.as_ptr()));
    }
    app(|a| a.loading = false);
    read_ui();
}

unsafe fn open_folder() {
    let Some(folder) = app(|a| a.cfg.folder.clone()) else { return };
    let _ = std::fs::create_dir_all(&folder);
    let w = wide(&folder);
    ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
}

unsafe fn show_main(hwnd: HWND) {
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = ShowWindow(hwnd, SW_RESTORE);
    let _ = SetForegroundWindow(hwnd);
    refresh_status();
}

unsafe fn quit_app() {
    // Si se está grabando, cierra el MP4 antes de salir para no dejar el archivo roto.
    stop_record();
    app(|a| a.quitting = true);
    if let Some(h) = app(|a| a.hwnd) {
        let _ = DestroyWindow(h);
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = lo(wp.0) as i32;
            let code = hi(wp.0);
            match id {
                ID_BTN_REC if code == BN_CLICKED_ => toggle_record(),
                ID_BTN_PAUSE if code == BN_CLICKED_ => toggle_pause(),
                ID_BTN_SHOT if code == BN_CLICKED_ => take_screenshot(),
                ID_BTN_REGION if code == BN_CLICKED_ => start_region(0),
                ID_BROWSE if code == BN_CLICKED_ => browse_folder(hwnd),
                ID_OPEN if code == BN_CLICKED_ => open_folder(),
                ID_FOLDER if code == EN_CHANGE_ => read_ui(),
                ID_HK_REC..=ID_HK_REGION if code == EN_CHANGE_ => read_ui(),
                ID_RES | ID_FPS | ID_QUAL | ID_MON | ID_COUNT | ID_MODE if code == CBN_SELCHANGE_ => read_ui(),
                ID_CURSOR | ID_CLIP | ID_SOUND | ID_TRAY | ID_HIDDEN if code == BN_CLICKED_ => read_ui(),
                x if x as usize == TRAY_OPEN => show_main(hwnd),
                x if x as usize == TRAY_REC => toggle_record(),
                x if x as usize == TRAY_SHOT => take_screenshot(),
                x if x as usize == TRAY_REGION => start_region(0),
                x if x as usize == TRAY_EXIT => quit_app(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wp.0 as i32 {
                HK_REC => toggle_record(),
                HK_PAUSE => toggle_pause(),
                HK_SHOT => take_screenshot(),
                HK_REGION => start_region(0),
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wp.0 {
                TIMER_STATUS => {
                    let ended = app(|a| a.recs.iter().any(|r| r.is_finished())).unwrap_or(false);
                    if ended {
                        stop_record();
                    }
                    if IsWindowVisible(hwnd).as_bool() {
                        refresh_status();
                    }
                }
                TIMER_COUNTDOWN => {
                    let done = app(|a| {
                        if a.countdown_left > 0 {
                            a.countdown_left -= 1;
                        }
                        a.countdown_left == 0
                    })
                    .unwrap_or(true);
                    if done {
                        let _ = KillTimer(Some(hwnd), TIMER_COUNTDOWN);
                        start_record();
                    } else {
                        refresh_status();
                    }
                }
                TIMER_TRIM => {
                    // Devuelve a Windows las páginas que no se usan: mientras graba (para bajar el
                    // consumo visible) y cuando la app está oculta en la bandeja.
                    let recording = app(|a| !a.recs.is_empty()).unwrap_or(false);
                    if recording || !IsWindowVisible(hwnd).as_bool() {
                        trim_memory();
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SAVED => {
            let text = *Box::from_raw(lp.0 as *mut String);
            if wp.0 == 1 {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
            set_message(&text);
            LRESULT(0)
        }
        WM_AREAS_DONE => {
            let res = *Box::from_raw(lp.0 as *mut AreaResult);
            if res.purpose == 0 {
                if let Some(cfg) = app(|a| a.cfg.clone()) {
                    let many = res.bitmaps.len() > 1;
                    for (i, raw) in res.bitmaps.iter().enumerate() {
                        let suffix = if many { format!("_area{}", i + 1) } else { String::new() };
                        save_in_background(HBITMAP(*raw as *mut _), cfg.clone(), hwnd, 0.0, suffix);
                    }
                }
            } else {
                app(|a| a.pending = res.rects.clone());
                begin_record();
            }
            LRESULT(0)
        }
        WM_TRAY => {
            match (lp.0 & 0xFFFF) as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main(hwnd),
                WM_RBUTTONUP => show_tray_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_SHOW_FROM_OTHER => {
            show_main(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            if wp.0 as u32 == SIZE_MINIMIZED {
                let to_tray = app(|a| a.cfg.close_to_tray).unwrap_or(false);
                if to_tray {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    trim_memory();
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DPICHANGED => {
            let dpi = hi(wp.0).max(96);
            apply_layout(dpi);
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            // Fondo uniforme para etiquetas y casillas.
            let hdc = HDC(wp.0 as *mut _);
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetSysColorBrush(COLOR_BTNFACE).0 as isize)
        }
        WM_CLOSE => {
            let to_tray = app(|a| a.cfg.close_to_tray && !a.quitting).unwrap_or(false);
            if to_tray {
                let _ = ShowWindow(hwnd, SW_HIDE);
                trim_memory();
            } else {
                quit_app();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            for id in [HK_REC, HK_PAUSE, HK_SHOT, HK_REGION] {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
