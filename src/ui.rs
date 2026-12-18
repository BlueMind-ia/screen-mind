//! Interfaz propia (estilo oscuro con azul, como la web de blue_mind): todo se dibuja con GDI+/GDI
//! sobre una sola ventana, sin controles de Windows. Es muy liviana y permite idiomas y escritura
//! de derecha a izquierda (árabe).

use crate::config::*;
use crate::gfx::*;
use crate::lang::{self, tr, trf, T};
use crate::util::wide;
use crate::{app, App};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---- Identificadores de elementos -----------------------------------------------------------
pub const ID_RES: i32 = 101;
pub const ID_FPS: i32 = 102;
pub const ID_QUAL: i32 = 103;
pub const ID_MON: i32 = 104;
pub const ID_COUNT: i32 = 105;
pub const ID_CURSOR: i32 = 106;
pub const ID_PATH: i32 = 107;
pub const ID_BROWSE: i32 = 108;
pub const ID_OPEN: i32 = 109;
pub const ID_HK_REC: i32 = 110;
pub const ID_HK_PAUSE: i32 = 111;
pub const ID_HK_SHOT: i32 = 112;
pub const ID_HK_REGION: i32 = 113;
pub const ID_CLIP: i32 = 114;
pub const ID_SOUND: i32 = 115;
pub const ID_TRAY: i32 = 116;
pub const ID_HIDDEN: i32 = 117;
pub const ID_INFO: i32 = 118;
pub const ID_MODE: i32 = 119;
pub const ID_BTN_REC: i32 = 120;
pub const ID_BTN_PAUSE: i32 = 121;
pub const ID_BTN_SHOT: i32 = 122;
pub const ID_BTN_REGION: i32 = 123;
pub const ID_STATUS: i32 = 130;
pub const ID_DESK: i32 = 140;
pub const ID_MIC: i32 = 141;
pub const ID_MDESK: i32 = 142;
pub const ID_MMIC: i32 = 143;
pub const ID_LANG: i32 = 144;
pub const ID_HEAD: i32 = 145;

/// Tamaño lógico (a 96 DPI) del área de la ventana.
pub const LOGICAL_W: i32 = 1000;
pub const LOGICAL_H: i32 = 640;

// ---- Paleta (la misma de la web) --------------------------------------------------------------
const BG: Rgb = (1, 3, 10);
const CARD: Rgb = (8, 13, 32);
const PILL: Rgb = (13, 21, 50);
const BORDER: Rgb = (31, 40, 72);
const BORDER_HOT: Rgb = (60, 108, 220);
const TEXT: Rgb = (242, 246, 255);
const MUTED: Rgb = (134, 144, 176);
const BLUE: Rgb = (0, 87, 255);
const BLUE_GLOW: Rgb = (31, 109, 255);
const LIGHT: Rgb = (88, 183, 255);
const AMBER: Rgb = (255, 176, 32);
const RED: Rgb = (255, 59, 92);
const SWITCH_OFF: Rgb = (42, 54, 90);

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Head,
    Card,
    Pop,
    Toggle,
    Hint,
    Meter,
    Key,
    Path,
    Primary,
    Ghost,
    Lang,
    Info,
    Status,
}

pub struct Item {
    pub id: i32,
    pub kind: Kind,
    /// x, y, ancho, alto en píxeles lógicos.
    pub r: [i32; 4],
    pub text: String,
}

pub struct Fonts {
    body: HFONT,
    small: HFONT,
    title: HFONT,
    card: HFONT,
    btn: HFONT,
}

pub struct UiState {
    pub items: Vec<Item>,
    pub dpi: u32,
    pub rtl: bool,
    fonts: Fonts,
    logo: HICON,
    pub hover: i32,
    pub pressed: i32,
    /// Atajo que se está grabando (id del elemento) o 0.
    pub capturing: i32,
    pub tracking: bool,
    pub disp_desk: f32,
    pub disp_mic: f32,
}

fn sc(dpi: u32, v: i32) -> i32 {
    (v as i64 * dpi as i64 / 96) as i32
}

unsafe fn font(dpi: u32, pt10: i32, weight: i32) -> HFONT {
    CreateFontW(
        -(pt10 * dpi as i32 / 720),
        0,
        0,
        0,
        weight,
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

unsafe fn make_fonts(dpi: u32) -> Fonts {
    Fonts {
        body: font(dpi, 100, 400),
        small: font(dpi, 85, 400),
        title: font(dpi, 170, 700),
        card: font(dpi, 105, 600),
        btn: font(dpi, 105, 600),
    }
}

unsafe fn load_logo(px: i32) -> HICON {
    let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    match LoadImageW(Some(hinst), PCWSTR(1usize as *const u16), IMAGE_ICON, px, px, LR_DEFAULTCOLOR) {
        Ok(h) => HICON(h.0),
        Err(_) => HICON::default(),
    }
}

impl UiState {
    pub unsafe fn new(dpi: u32) -> UiState {
        UiState {
            items: Vec::new(),
            dpi,
            rtl: lang::is_rtl(),
            fonts: make_fonts(dpi),
            logo: load_logo(sc(dpi, 40)),
            hover: 0,
            pressed: 0,
            capturing: 0,
            tracking: false,
            disp_desk: 0.0,
            disp_mic: 0.0,
        }
    }

    /// Recrea fuentes y logo para un nuevo DPI.
    pub unsafe fn set_dpi(&mut self, dpi: u32) {
        let f = &self.fonts;
        for h in [f.body, f.small, f.title, f.card, f.btn] {
            let _ = DeleteObject(h.into());
        }
        if !self.logo.is_invalid() {
            let _ = DestroyIcon(self.logo);
        }
        self.fonts = make_fonts(dpi);
        self.logo = load_logo(sc(dpi, 40));
        self.dpi = dpi;
    }
}

/// Arma la lista de elementos con los textos del idioma actual.
pub fn build_items() -> Vec<Item> {
    let mut v: Vec<Item> = Vec::new();
    let mut add = |id: i32, kind: Kind, r: [i32; 4], text: &str| v.push(Item { id, kind, r, text: text.to_string() });

    add(ID_HEAD, Kind::Head, [20, 10, 600, 46], "");
    add(ID_LANG, Kind::Lang, [850, 16, 130, 34], "");

    // Video
    add(0, Kind::Card, [20, 68, 470, 262], tr(T::CardVideo));
    add(ID_RES, Kind::Pop, [36, 108, 211, 48], tr(T::Resolution));
    add(ID_FPS, Kind::Pop, [263, 108, 211, 48], tr(T::Fps));
    add(ID_QUAL, Kind::Pop, [36, 164, 211, 48], tr(T::Quality));
    add(ID_MON, Kind::Pop, [263, 164, 211, 48], tr(T::Display));
    add(ID_MODE, Kind::Pop, [36, 220, 211, 48], tr(T::WhatRec));
    add(ID_COUNT, Kind::Pop, [263, 220, 211, 48], tr(T::Countdown));
    add(ID_CURSOR, Kind::Toggle, [36, 280, 438, 24], tr(T::Cursor));
    add(ID_INFO, Kind::Info, [36, 308, 438, 18], "");

    // Audio
    add(0, Kind::Card, [20, 342, 470, 150], tr(T::CardAudio));
    add(ID_DESK, Kind::Toggle, [36, 380, 438, 24], tr(T::DeskAudio));
    add(0, Kind::Hint, [36, 404, 438, 14], tr(T::DeskHint));
    add(ID_MDESK, Kind::Meter, [36, 421, 438, 8], "");
    add(ID_MIC, Kind::Toggle, [36, 430, 438, 24], tr(T::Mic));
    add(0, Kind::Hint, [36, 454, 438, 14], tr(T::MicHint));
    add(ID_MMIC, Kind::Meter, [36, 471, 438, 8], "");

    // Carpeta
    add(0, Kind::Card, [510, 68, 470, 88], tr(T::CardFolder));
    add(ID_PATH, Kind::Path, [526, 108, 246, 32], "");
    add(ID_BROWSE, Kind::Ghost, [780, 108, 100, 32], tr(T::Browse));
    add(ID_OPEN, Kind::Ghost, [888, 108, 76, 32], tr(T::Open));

    // Atajos
    add(0, Kind::Card, [510, 168, 470, 128], tr(T::CardKeys));
    add(ID_HK_REC, Kind::Key, [526, 212, 211, 32], tr(T::HkRecord));
    add(ID_HK_PAUSE, Kind::Key, [753, 212, 211, 32], tr(T::HkPause));
    add(ID_HK_SHOT, Kind::Key, [526, 252, 211, 32], tr(T::HkShot));
    add(ID_HK_REGION, Kind::Key, [753, 252, 211, 32], tr(T::HkRegion));

    // Opciones
    add(0, Kind::Card, [510, 308, 470, 184], tr(T::CardOptions));
    add(ID_CLIP, Kind::Toggle, [526, 352, 438, 28], tr(T::OptClip));
    add(ID_SOUND, Kind::Toggle, [526, 388, 438, 28], tr(T::OptSound));
    add(ID_TRAY, Kind::Toggle, [526, 424, 438, 28], tr(T::OptTray));
    add(ID_HIDDEN, Kind::Toggle, [526, 460, 438, 28], tr(T::OptHidden));

    // Botones
    add(ID_BTN_REC, Kind::Primary, [20, 506, 330, 48], "");
    add(ID_BTN_PAUSE, Kind::Ghost, [362, 506, 200, 48], "");
    add(ID_BTN_SHOT, Kind::Ghost, [574, 506, 190, 48], tr(T::BtnShot));
    add(ID_BTN_REGION, Kind::Ghost, [776, 506, 204, 48], tr(T::BtnAreas));

    // Estado
    add(ID_STATUS, Kind::Status, [20, 566, 960, 60], "");
    v
}

// ---- Geometría --------------------------------------------------------------------------------
fn rect_of(u: &UiState, r: [i32; 4]) -> RECT {
    let x = if u.rtl { LOGICAL_W - r[0] - r[2] } else { r[0] };
    let d = u.dpi;
    RECT { left: sc(d, x), top: sc(d, r[1]), right: sc(d, x + r[2]), bottom: sc(d, r[1] + r[3]) }
}

/// Zona que responde al mouse (en un desplegable, solo la "píldora", no la etiqueta).
fn hit_rect(u: &UiState, it: &Item) -> RECT {
    let mut r = it.r;
    if it.kind == Kind::Pop {
        r[1] += 16;
        r[3] = 32;
    }
    rect_of(u, r)
}

fn interactive(k: Kind) -> bool {
    matches!(k, Kind::Pop | Kind::Toggle | Kind::Key | Kind::Path | Kind::Primary | Kind::Ghost | Kind::Lang)
}

fn enabled(a: &App, id: i32) -> bool {
    let rec = !a.recs.is_empty();
    match id {
        ID_RES | ID_FPS | ID_QUAL | ID_MON | ID_MODE | ID_COUNT | ID_DESK | ID_MIC => !rec,
        ID_BTN_PAUSE => rec,
        _ => true,
    }
}

fn hit(a: &App, x: i32, y: i32) -> i32 {
    for it in a.ui.items.iter().rev() {
        if !interactive(it.kind) || it.id == 0 {
            continue;
        }
        let r = hit_rect(&a.ui, it);
        if x >= r.left && x < r.right && y >= r.top && y < r.bottom && enabled(a, it.id) {
            return it.id;
        }
    }
    0
}

pub fn window_size(dpi: u32) -> (i32, i32) {
    (sc(dpi, LOGICAL_W), sc(dpi, LOGICAL_H))
}

// ---- Valores de los desplegables ---------------------------------------------------------------
fn pop_choices(a: &App, id: i32) -> (Vec<String>, usize) {
    let c = &a.cfg;
    match id {
        ID_RES => (RESOLUTIONS.iter().map(|r| r.2.to_string()).collect(), c.resolution),
        ID_FPS => (FPS_OPTIONS.iter().map(|f| format!("{} fps", f)).collect(), c.fps),
        ID_QUAL => (vec![tr(T::QLow).into(), tr(T::QMed).into(), tr(T::QHigh).into(), tr(T::QMax).into()], c.quality),
        ID_MON => {
            let v: Vec<String> = if a.monitors.is_empty() {
                vec![tr(T::MainDisplay).to_string()]
            } else {
                a.monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| trf(T::DisplayN, &[(i + 1).to_string(), m.label.clone()]))
                    .collect()
            };
            let sel = c.monitor.min(v.len() - 1);
            (v, sel)
        }
        ID_MODE => (vec![tr(T::ModeFull).into(), tr(T::ModeAreas).into()], c.rec_mode),
        ID_COUNT => (
            COUNTDOWN_OPTIONS
                .iter()
                .map(|s| if *s == 0 { tr(T::NoCountdown).to_string() } else { trf(T::Seconds, &[s.to_string()]) })
                .collect(),
            c.countdown,
        ),
        ID_LANG => (lang::LANG_NAMES.iter().map(|s| s.to_string()).collect(), c.lang),
        _ => (Vec::new(), 0),
    }
}

fn set_choice(a: &mut App, id: i32, i: usize) {
    let c = &mut a.cfg;
    match id {
        ID_RES => c.resolution = i.min(RESOLUTIONS.len() - 1),
        ID_FPS => c.fps = i.min(FPS_OPTIONS.len() - 1),
        ID_QUAL => c.quality = i.min(QUALITY_BPP.len() - 1),
        ID_MON => c.monitor = i,
        ID_MODE => c.rec_mode = i.min(1),
        ID_COUNT => c.countdown = i.min(COUNTDOWN_OPTIONS.len() - 1),
        ID_LANG => c.lang = i.min(lang::LANG_COUNT - 1),
        _ => {}
    }
}

fn toggle_slot(c: &mut Config, id: i32) -> Option<&mut bool> {
    match id {
        ID_CURSOR => Some(&mut c.cursor),
        ID_CLIP => Some(&mut c.clipboard),
        ID_SOUND => Some(&mut c.sound),
        ID_TRAY => Some(&mut c.close_to_tray),
        ID_HIDDEN => Some(&mut c.start_hidden),
        ID_DESK => Some(&mut c.audio_desktop),
        ID_MIC => Some(&mut c.audio_mic),
        _ => None,
    }
}

fn toggle_value(c: &Config, id: i32) -> bool {
    match id {
        ID_CURSOR => c.cursor,
        ID_CLIP => c.clipboard,
        ID_SOUND => c.sound,
        ID_TRAY => c.close_to_tray,
        ID_HIDDEN => c.start_hidden,
        ID_DESK => c.audio_desktop,
        ID_MIC => c.audio_mic,
        _ => false,
    }
}

fn hk_code(c: &Config, id: i32) -> u16 {
    match id {
        ID_HK_REC => c.hk_record,
        ID_HK_PAUSE => c.hk_pause,
        ID_HK_SHOT => c.hk_shot,
        _ => c.hk_region,
    }
}

unsafe fn key_name(vk: u32) -> String {
    match vk {
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).unwrap_or('?').to_string(),
        _ => {
            let sc = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
            let ext = if (0x21..=0x2E).contains(&vk) { 1 << 24 } else { 0 };
            let mut buf = [0u16; 64];
            let n = GetKeyNameTextW(((sc << 16) | ext) as i32, &mut buf);
            if n > 0 {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                format!("#{}", vk)
            }
        }
    }
}

fn hk_text(code: u16) -> String {
    if code & 0xFF == 0 {
        return "—".to_string();
    }
    let m = code >> 8;
    let mut parts: Vec<String> = Vec::new();
    if m & 2 != 0 {
        parts.push("Ctrl".into());
    }
    if m & 4 != 0 {
        parts.push("Alt".into());
    }
    if m & 1 != 0 {
        parts.push("Shift".into());
    }
    parts.push(unsafe { key_name((code & 0xFF) as u32) });
    parts.join(" + ")
}

// ---- Dibujo -------------------------------------------------------------------------------------
fn intersects(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

unsafe fn draw_all(hdc: HDC, a: &App, rc: RECT) {
    let g = Gfx::new(hdc, rc.left, rc.top);
    let u = &a.ui;
    let d = u.dpi;
    g.fill_rect(rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, BG);
    // Resplandor azul de fondo, como en la web.
    g.fill_ellipse(sc(d, 120), sc(d, -260), sc(d, 760), sc(d, 360), argb(BLUE, 22));
    g.fill_ellipse(sc(d, 300), sc(d, -200), sc(d, 400), sc(d, 240), argb(LIGHT, 14));

    for it in &u.items {
        let r = rect_of(u, it.r);
        let glow_margin = sc(d, 16);
        let area = RECT { left: r.left - glow_margin, top: r.top - glow_margin, right: r.right + glow_margin, bottom: r.bottom + glow_margin };
        if !intersects(&area, &rc) {
            continue;
        }
        draw_item(&g, a, it, r);
    }
}

fn start_flags(rtl: bool) -> DRAW_TEXT_FORMAT {
    let base = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
    if rtl {
        base | DT_RIGHT | DT_RTLREADING
    } else {
        base | DT_LEFT
    }
}

fn center_flags(rtl: bool) -> DRAW_TEXT_FORMAT {
    let base = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | DT_CENTER;
    if rtl {
        base | DT_RTLREADING
    } else {
        base
    }
}

unsafe fn draw_item(g: &Gfx, a: &App, it: &Item, r: RECT) {
    let u = &a.ui;
    let d = u.dpi;
    let s = |v: i32| sc(d, v);
    let rtl = u.rtl;
    let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    let hot = u.hover == it.id && it.id != 0;
    let down = u.pressed == it.id && it.id != 0;
    let on = enabled(a, it.id);
    let f = &u.fonts;

    match it.kind {
        Kind::Head => {
            let logo = s(40);
            let lx = if rtl { x + w - logo } else { x };
            if !u.logo.is_invalid() {
                g.icon(u.logo, lx, y + s(2), logo);
            }
            let tx = if rtl { x } else { x + logo + s(12) };
            let tw = w - logo - s(12);
            let tr1 = RECT { left: tx, top: y, right: tx + tw, bottom: y + s(26) };
            g.text(tr1, "Screen Mind", f.title, TEXT, start_flags(rtl));
            let tr2 = RECT { left: tx, top: y + s(26), right: tx + tw, bottom: y + s(44) };
            g.text(tr2, tr(T::Tagline), f.small, MUTED, start_flags(rtl));
        }
        Kind::Card => {
            g.fill_round(x, y, w, h, s(18), argb(CARD, 255));
            g.stroke_round(x, y, w, h, s(18), argb(BORDER, 255), 1.0);
            // Brillo fino arriba, como el borde interior de las tarjetas de la web.
            g.fill_round(x + s(18), y + 1, w - s(36), 1, 1, argb((255, 255, 255), 26));
            let bar_x = if rtl { x + w - s(16) - s(3) } else { x + s(16) };
            g.fill_round(bar_x, y + s(16), s(3), s(14), s(2), argb(BLUE_GLOW, 255));
            let tx = if rtl { x + s(16) } else { x + s(28) };
            let tw = w - s(44);
            let tr = RECT { left: tx, top: y + s(12), right: tx + tw - if rtl { s(12) } else { 0 }, bottom: y + s(34) };
            g.text(tr, &it.text, f.card, TEXT, start_flags(rtl));
        }
        Kind::Pop => {
            let lr = RECT { left: x, top: y, right: x + w, bottom: y + s(14) };
            g.text(lr, &it.text, f.small, MUTED, start_flags(rtl));
            let (px, py, pw, ph) = (x, y + s(16), w, s(32));
            let border = if hot && on { BORDER_HOT } else { BORDER };
            g.fill_round(px, py, pw, ph, ph / 2, argb(PILL, if on { 255 } else { 150 }));
            g.stroke_round(px, py, pw, ph, ph / 2, argb(border, 255), 1.0);
            let (choices, sel) = pop_choices(a, it.id);
            let val = choices.get(sel).cloned().unwrap_or_default();
            let pad = s(14);
            let chev = s(26);
            let vr = if rtl {
                RECT { left: px + chev, top: py, right: px + pw - pad, bottom: py + ph }
            } else {
                RECT { left: px + pad, top: py, right: px + pw - chev, bottom: py + ph }
            };
            g.text(vr, &val, f.body, if on { TEXT } else { MUTED }, start_flags(rtl));
            let cr_ = if rtl {
                RECT { left: px + s(6), top: py, right: px + s(26), bottom: py + ph }
            } else {
                RECT { left: px + pw - s(26), top: py, right: px + pw - s(6), bottom: py + ph }
            };
            g.text(cr_, "▾", f.body, LIGHT, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX);
        }
        Kind::Lang => {
            let border = if hot { BORDER_HOT } else { BORDER };
            g.fill_round(x, y, w, h, h / 2, argb(PILL, 255));
            g.stroke_round(x, y, w, h, h / 2, argb(border, 255), 1.0);
            let name = lang::LANG_NAMES[a.cfg.lang.min(lang::LANG_COUNT - 1)];
            let tr_ = RECT { left: x + s(14), top: y, right: x + w - s(30), bottom: y + h };
            g.text(tr_, name, f.body, TEXT, center_flags(rtl));
            let cr_ = RECT { left: x + w - s(28), top: y, right: x + w - s(8), bottom: y + h };
            g.text(cr_, "▾", f.body, LIGHT, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX);
        }
        Kind::Toggle => {
            let sw_w = s(44);
            let sw_h = s(24);
            let sw_x = if rtl { x } else { x + w - sw_w };
            let sw_y = y + (h - sw_h) / 2;
            let val = toggle_value(&a.cfg, it.id);
            let lr = if rtl {
                RECT { left: x + sw_w + s(10), top: y, right: x + w, bottom: y + h }
            } else {
                RECT { left: x, top: y, right: x + w - sw_w - s(10), bottom: y + h }
            };
            g.text(lr, &it.text, f.body, if on { TEXT } else { MUTED }, start_flags(rtl));
            if val && on {
                g.glow(sw_x, sw_y, sw_w, sw_h, sw_h / 2, BLUE_GLOW, s(5));
            }
            let track = if val { BLUE } else { SWITCH_OFF };
            g.fill_round(sw_x, sw_y, sw_w, sw_h, sw_h / 2, argb(track, if on { 255 } else { 130 }));
            if hot && on {
                g.stroke_round(sw_x, sw_y, sw_w, sw_h, sw_h / 2, argb(LIGHT, 120), 1.0);
            }
            let knob = sw_h - s(6);
            let kx = if val != rtl { sw_x + sw_w - knob - s(3) } else { sw_x + s(3) };
            g.fill_ellipse(kx, sw_y + s(3), knob, knob, argb((255, 255, 255), if on { 255 } else { 190 }));
        }
        Kind::Hint | Kind::Info => {
            let text = if it.kind == Kind::Info { a.info.as_str() } else { it.text.as_str() };
            g.text(r, text, f.small, MUTED, start_flags(rtl));
        }
        Kind::Meter => {
            let (lvl, active) = if it.id == ID_MDESK { (u.disp_desk, a.cfg.audio_desktop) } else { (u.disp_mic, a.cfg.audio_mic) };
            g.fill_round(x, y, w, h, h / 2, argb(PILL, 255));
            if active && lvl > 0.01 {
                let fw = ((w as f32) * lvl.clamp(0.0, 1.0)) as i32;
                let fw = fw.max(h);
                let col = if lvl > 0.92 { RED } else if lvl > 0.75 { AMBER } else { BLUE_GLOW };
                g.fill_round(if rtl { x + w - fw } else { x }, y, fw, h, h / 2, argb(col, 255));
            }
        }
        Kind::Key => {
            let cap_w = s(88);
            let cap_x = if rtl { x } else { x + w - cap_w };
            let lr = if rtl {
                RECT { left: x + cap_w + s(8), top: y, right: x + w, bottom: y + h }
            } else {
                RECT { left: x, top: y, right: x + w - cap_w - s(8), bottom: y + h }
            };
            g.text(lr, &it.text, f.small, MUTED, start_flags(rtl));
            let capturing = u.capturing == it.id;
            let border = if capturing { AMBER } else if hot { BORDER_HOT } else { BORDER };
            g.fill_round(cap_x, y, cap_w, h, h / 2, argb(PILL, 255));
            g.stroke_round(cap_x, y, cap_w, h, h / 2, argb(border, 255), if capturing { 1.5 } else { 1.0 });
            let label = if capturing { tr(T::PressKeys).to_string() } else { hk_text(hk_code(&a.cfg, it.id)) };
            let cr_ = RECT { left: cap_x + s(4), top: y, right: cap_x + cap_w - s(4), bottom: y + h };
            g.text(cr_, &label, f.small, if capturing { AMBER } else { TEXT }, center_flags(rtl));
        }
        Kind::Path => {
            let border = if hot { BORDER_HOT } else { BORDER };
            g.fill_round(x, y, w, h, h / 2, argb(PILL, 255));
            g.stroke_round(x, y, w, h, h / 2, argb(border, 255), 1.0);
            let tr_ = RECT { left: x + s(14), top: y, right: x + w - s(14), bottom: y + h };
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_PATH_ELLIPSIS | DT_LEFT;
            g.text(tr_, &a.cfg.folder, f.small, TEXT, flags);
        }
        Kind::Primary => {
            let recording = !a.recs.is_empty();
            let counting = a.countdown_left > 0;
            let col = if recording { RED } else { BLUE };
            g.glow(x, y, w, h, h / 2, if recording { RED } else { BLUE_GLOW }, s(10));
            g.fill_round(x, y, w, h, h / 2, argb(col, 255));
            if hot {
                g.fill_round(x, y, w, h, h / 2, argb((255, 255, 255), 28));
            }
            if down {
                g.fill_round(x, y, w, h, h / 2, argb((0, 0, 0), 50));
            }
            g.fill_round(x + s(20), y + 1, w - s(40), 1, 1, argb((255, 255, 255), 70));
            let label = if recording {
                format!("■   {}", tr(T::BtnStop))
            } else if counting {
                format!("✕   {}", a.countdown_left)
            } else {
                format!("●   {}", tr(T::BtnRec))
            };
            g.text(r, &label, f.btn, (255, 255, 255), center_flags(rtl));
        }
        Kind::Ghost => {
            let border = if hot && on { BORDER_HOT } else { BORDER };
            g.fill_round(x, y, w, h, h / 2, argb(if hot && on { PILL } else { CARD }, 255));
            g.stroke_round(x, y, w, h, h / 2, argb(border, 255), 1.0);
            if down && on {
                g.fill_round(x, y, w, h, h / 2, argb(BLUE, 40));
            }
            let label = if it.id == ID_BTN_PAUSE {
                let paused = a.recs.first().map(|r| r.is_paused()).unwrap_or(false);
                if paused {
                    format!("▶   {}", tr(T::BtnResume))
                } else {
                    format!("❚❚   {}", tr(T::BtnPause))
                }
            } else {
                it.text.clone()
            };
            g.text(r, &label, f.btn, if on { TEXT } else { MUTED }, center_flags(rtl));
        }
        Kind::Status => {
            g.fill_round(x, y, w, h, s(18), argb(CARD, 255));
            g.stroke_round(x, y, w, h, s(18), argb(BORDER, 255), 1.0);
            let dot = if a.recs.is_empty() { SWITCH_OFF } else { RED };
            let dx = if rtl { x + w - s(28) } else { x + s(16) };
            if !a.recs.is_empty() {
                g.glow(dx, y + s(15), s(10), s(10), s(5), RED, s(5));
            }
            g.fill_ellipse(dx, y + s(15), s(10), s(10), argb(dot, 255));
            let (l, rr) = if rtl { (x + s(16), x + w - s(44)) } else { (x + s(40), x + w - s(16)) };
            let l1 = RECT { left: l, top: y + s(8), right: rr, bottom: y + s(32) };
            g.text(l1, &a.status1, f.body, TEXT, start_flags(rtl));
            let l2 = RECT { left: l, top: y + s(33), right: rr, bottom: y + s(52) };
            g.text(l2, &a.status2, f.small, MUTED, start_flags(rtl));
        }
    }
}

/// WM_PAINT: dibuja en un búfer del tamaño de la zona sucia y lo copia de una vez (sin parpadeo).
pub unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let rc = ps.rcPaint;
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    if w > 0 && h > 0 {
        let mem = CreateCompatibleDC(Some(hdc));
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mem, bmp.into());
        let ok = app(|a| draw_all(mem, a, rc)).is_some();
        if !ok {
            let br = CreateSolidBrush(cr(BG));
            let full = RECT { left: 0, top: 0, right: w, bottom: h };
            FillRect(mem, &full, br);
            let _ = DeleteObject(br.into());
        }
        let _ = BitBlt(hdc, rc.left, rc.top, w, h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
    }
    let _ = EndPaint(hwnd, &ps);
}

// ---- Invalidación ------------------------------------------------------------------------------
pub unsafe fn invalidate_id(hwnd: HWND, id: i32) {
    let rc = app(|a| {
        a.ui.items.iter().find(|i| i.id == id && i.id != 0).map(|it| {
            let r = rect_of(&a.ui, it.r);
            let m = sc(a.ui.dpi, 16);
            RECT { left: r.left - m, top: r.top - m, right: r.right + m, bottom: r.bottom + m }
        })
    })
    .flatten();
    if let Some(r) = rc {
        let _ = InvalidateRect(Some(hwnd), Some(&r), false);
    }
}

pub unsafe fn invalidate_all(hwnd: HWND) {
    let _ = InvalidateRect(Some(hwnd), None, false);
}

pub unsafe fn invalidate_status(hwnd: HWND) {
    invalidate_id(hwnd, ID_STATUS);
    invalidate_id(hwnd, ID_BTN_REC);
    invalidate_id(hwnd, ID_BTN_PAUSE);
}

// ---- Mouse y teclado ---------------------------------------------------------------------------
fn xy(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32)
}

pub unsafe fn on_mouse_move(hwnd: HWND, lp: LPARAM) {
    let (x, y) = xy(lp);
    let (old, new, track) = app(|a| {
        let new = hit(a, x, y);
        let old = a.ui.hover;
        a.ui.hover = new;
        let t = !a.ui.tracking;
        a.ui.tracking = true;
        (old, new, t)
    })
    .unwrap_or((0, 0, false));
    if track {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        let _ = TrackMouseEvent(&mut tme);
    }
    if old != new {
        invalidate_id(hwnd, old);
        invalidate_id(hwnd, new);
    }
}

pub unsafe fn on_mouse_leave(hwnd: HWND) {
    let old = app(|a| {
        a.ui.tracking = false;
        std::mem::replace(&mut a.ui.hover, 0)
    })
    .unwrap_or(0);
    invalidate_id(hwnd, old);
}

pub unsafe fn on_set_cursor() -> bool {
    let hov = app(|a| a.ui.hover != 0).unwrap_or(false);
    let id = if hov { IDC_HAND } else { IDC_ARROW };
    if let Ok(c) = LoadCursorW(None, id) {
        SetCursor(Some(c));
    }
    true
}

pub unsafe fn on_lbutton_down(hwnd: HWND, lp: LPARAM) {
    let (x, y) = xy(lp);
    let (id, cancel) = app(|a| {
        let id = hit(a, x, y);
        a.ui.pressed = id;
        let cancel = a.ui.capturing != 0 && a.ui.capturing != id;
        (id, cancel)
    })
    .unwrap_or((0, false));
    if cancel {
        end_capture(hwnd);
    }
    if id != 0 {
        let _ = SetCapture(hwnd);
        invalidate_id(hwnd, id);
    }
}

pub unsafe fn on_lbutton_up(hwnd: HWND, lp: LPARAM) {
    let (x, y) = xy(lp);
    let (pressed, now) = app(|a| {
        let p = std::mem::replace(&mut a.ui.pressed, 0);
        (p, hit(a, x, y))
    })
    .unwrap_or((0, 0));
    let _ = ReleaseCapture();
    invalidate_id(hwnd, pressed);
    if pressed != 0 && pressed == now {
        activate(hwnd, pressed);
    }
}

unsafe fn end_capture(hwnd: HWND) {
    let id = app(|a| std::mem::replace(&mut a.ui.capturing, 0)).unwrap_or(0);
    if id != 0 {
        crate::register_hotkeys();
        invalidate_id(hwnd, id);
    }
}

/// Teclas mientras se graba un atajo. Devuelve `true` si la tecla fue consumida.
pub unsafe fn on_key(hwnd: HWND, vk: u32) -> bool {
    let cap = app(|a| a.ui.capturing).unwrap_or(0);
    if cap == 0 {
        return false;
    }
    if vk == VK_ESCAPE.0 as u32 {
        end_capture(hwnd);
        return true;
    }
    // Teclas modificadoras solas: se espera la tecla principal.
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5 | 0x5B | 0x5C) {
        return true;
    }
    let down = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
    let mut mods = 0u16;
    if down(VK_SHIFT) {
        mods |= 1;
    }
    if down(VK_CONTROL) {
        mods |= 2;
    }
    if down(VK_MENU) {
        mods |= 4;
    }
    let is_fkey = (0x70..=0x87).contains(&vk);
    let code: u16 = if vk == VK_BACK.0 as u32 || vk == VK_DELETE.0 as u32 {
        0
    } else if mods == 0 && !is_fkey {
        return true; // las teclas sueltas romperían la escritura normal
    } else {
        (vk as u16 & 0xFF) | (mods << 8)
    };
    app(|a| {
        match cap {
            ID_HK_REC => a.cfg.hk_record = code,
            ID_HK_PAUSE => a.cfg.hk_pause = code,
            ID_HK_SHOT => a.cfg.hk_shot = code,
            _ => a.cfg.hk_region = code,
        }
        a.cfg.save();
    });
    end_capture(hwnd);
    true
}

// ---- Acciones ----------------------------------------------------------------------------------
unsafe fn popup(hwnd: HWND, anchor: RECT, choices: &[String], sel: usize, rtl: bool) -> Option<usize> {
    let menu = CreatePopupMenu().ok()?;
    for (i, c) in choices.iter().enumerate() {
        let w = wide(c);
        let flags = if i == sel { MF_STRING | MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, flags, 1000 + i, PCWSTR(w.as_ptr()));
    }
    let mut pt = POINT { x: if rtl { anchor.right } else { anchor.left }, y: anchor.bottom + 4 };
    let _ = ClientToScreen(hwnd, &mut pt);
    let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_TOPALIGN;
    flags |= if rtl { TPM_RIGHTALIGN | TPM_LAYOUTRTL } else { TPM_LEFTALIGN };
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, flags, pt.x, pt.y, Some(0), hwnd, None).0;
    let _ = DestroyMenu(menu);
    if cmd >= 1000 {
        Some((cmd - 1000) as usize)
    } else {
        None
    }
}

unsafe fn activate(hwnd: HWND, id: i32) {
    match id {
        ID_RES | ID_FPS | ID_QUAL | ID_MON | ID_MODE | ID_COUNT | ID_LANG => {
            let Some((choices, sel, anchor, rtl)) = app(|a| {
                let (c, s) = pop_choices(a, id);
                let it = a.ui.items.iter().find(|i| i.id == id).unwrap();
                (c, s, hit_rect(&a.ui, it), a.ui.rtl)
            }) else {
                return;
            };
            if let Some(i) = popup(hwnd, anchor, &choices, sel, rtl) {
                if id == ID_LANG {
                    set_language(hwnd, i);
                } else {
                    app(|a| {
                        set_choice(a, id, i);
                        a.cfg.save();
                    });
                    crate::refresh_info();
                    invalidate_id(hwnd, id);
                }
            }
        }
        ID_CURSOR | ID_CLIP | ID_SOUND | ID_TRAY | ID_HIDDEN | ID_DESK | ID_MIC => {
            app(|a| {
                if let Some(v) = toggle_slot(&mut a.cfg, id) {
                    *v = !*v;
                }
                a.cfg.save();
            });
            invalidate_id(hwnd, id);
            if id == ID_DESK || id == ID_MIC {
                crate::sync_meter();
            }
        }
        ID_HK_REC | ID_HK_PAUSE | ID_HK_SHOT | ID_HK_REGION => {
            // Se liberan los atajos globales para poder oír la combinación nueva.
            crate::unregister_hotkeys();
            app(|a| a.ui.capturing = id);
            invalidate_id(hwnd, id);
            let _ = SetFocus(Some(hwnd));
        }
        ID_PATH | ID_BROWSE => crate::browse_folder(hwnd),
        ID_OPEN => crate::open_folder(),
        ID_BTN_REC => crate::toggle_record(),
        ID_BTN_PAUSE => crate::toggle_pause(),
        ID_BTN_SHOT => crate::take_screenshot(),
        ID_BTN_REGION => crate::start_region(0),
        _ => {}
    }
}

/// Cambia el idioma de toda la interfaz (incluido el sentido de lectura del árabe).
pub unsafe fn set_language(hwnd: HWND, idx: usize) {
    lang::set(idx);
    app(|a| {
        a.cfg.lang = idx;
        a.cfg.save();
        a.ui.rtl = lang::is_rtl();
        a.ui.items = build_items();
        a.last_msg = tr(T::Ready).to_string();
    });
    crate::refresh_info();
    crate::refresh_status();
    crate::update_tray(app(|a| !a.recs.is_empty()).unwrap_or(false));
    invalidate_all(hwnd);
}

/// Refresca los medidores con una caída suave (como los de macOS).
pub unsafe fn on_meter_tick(hwnd: HWND) {
    use crate::audio::{DESK_LEVEL, MIC_LEVEL};
    use std::sync::atomic::Ordering;
    let map = |v: u32| -> f32 {
        let p = (v as f32 / 1000.0).max(0.0001);
        ((20.0 * p.log10() + 54.0) / 54.0).clamp(0.0, 1.0)
    };
    let (dd, dm) = (map(DESK_LEVEL.load(Ordering::Relaxed)), map(MIC_LEVEL.load(Ordering::Relaxed)));
    let (cd, cm) = app(|a| {
        let ch_d = {
            let n = dd.max(a.ui.disp_desk * 0.82);
            let c = (n - a.ui.disp_desk).abs() > 0.004;
            a.ui.disp_desk = if n < 0.01 { 0.0 } else { n };
            c
        };
        let ch_m = {
            let n = dm.max(a.ui.disp_mic * 0.82);
            let c = (n - a.ui.disp_mic).abs() > 0.004;
            a.ui.disp_mic = if n < 0.01 { 0.0 } else { n };
            c
        };
        (ch_d, ch_m)
    })
    .unwrap_or((false, false));
    if cd {
        invalidate_id(hwnd, ID_MDESK);
    }
    if cm {
        invalidate_id(hwnd, ID_MMIC);
    }
}
