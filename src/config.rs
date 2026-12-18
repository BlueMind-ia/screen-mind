//! Configuración persistente (archivo INI simple, sin dependencias).

use std::fs;
use std::path::PathBuf;

/// Resoluciones de salida (ancho, alto, etiqueta).
pub const RESOLUTIONS: [(u32, u32, &str); 4] = [
    (1280, 720, "720p (HD ready)"),
    (1920, 1080, "1080p (Full HD)"),
    (2560, 1440, "1440p (2K)"),
    (3840, 2160, "2160p (4K)"),
];

pub const FPS_OPTIONS: [u32; 3] = [24, 30, 60];

/// Bits por píxel por fotograma para cada nivel de calidad.
pub const QUALITY_BPP: [f64; 4] = [0.05, 0.08, 0.12, 0.20];

pub const COUNTDOWN_OPTIONS: [u32; 4] = [0, 3, 5, 10];

/// Atajo de teclado codificado como HKM: byte bajo = tecla virtual,
/// byte alto = modificadores (1 = Shift, 2 = Ctrl, 4 = Alt).
pub type HotkeyCode = u16;

/// Modificador Ctrl en el formato HKM.
pub const HK_CTRL: u16 = 2;

pub const VK_F7: u16 = 0x76;
pub const VK_F8: u16 = 0x77;
pub const VK_F9: u16 = 0x78;
pub const VK_F10: u16 = 0x79;

#[derive(Clone, Debug)]
pub struct Config {
    pub resolution: usize,
    pub fps: usize,
    pub quality: usize,
    pub monitor: usize,
    pub countdown: usize,
    /// 0 = pantalla completa, 1 = áreas elegidas con el mouse.
    pub rec_mode: usize,
    /// Idioma de la interfaz (índice de `lang::LANG_NAMES`).
    pub lang: usize,
    pub audio_desktop: bool,
    pub audio_mic: bool,
    pub folder: String,
    pub cursor: bool,
    pub clipboard: bool,
    pub sound: bool,
    pub close_to_tray: bool,
    pub start_hidden: bool,
    pub hk_record: HotkeyCode,
    pub hk_pause: HotkeyCode,
    pub hk_shot: HotkeyCode,
    pub hk_region: HotkeyCode,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            resolution: 1,
            fps: 1,
            quality: 1,
            monitor: 0,
            countdown: 0,
            rec_mode: 0,
            lang: crate::lang::detect(),
            audio_desktop: true,
            audio_mic: false,
            folder: default_folder(),
            cursor: true,
            clipboard: false,
            sound: true,
            close_to_tray: true,
            start_hidden: false,
            hk_record: VK_F9 | (HK_CTRL << 8),
            hk_pause: VK_F10 | (HK_CTRL << 8),
            hk_shot: VK_F8 | (HK_CTRL << 8),
            hk_region: VK_F7 | (HK_CTRL << 8),
        }
    }
}

fn default_folder() -> String {
    let base = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".to_string());
    format!("{}\\Videos\\Screen Mind", base)
}

pub fn config_path() -> PathBuf {
    // Permite usar un archivo de configuración propio (modo portable / pruebas).
    if let Ok(custom) = std::env::var("SCREEN_MIND_CONFIG") {
        if !custom.is_empty() {
            return PathBuf::from(custom);
        }
    }
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("ScreenMind").join("config.ini")
}

impl Config {
    pub fn load() -> Config {
        let mut c = Config::default();
        let Ok(text) = fs::read_to_string(config_path()) else {
            return c;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let num = v.parse::<usize>().ok();
            let flag = matches!(v, "1" | "true");
            match k {
                "resolution" => set_idx(&mut c.resolution, num, RESOLUTIONS.len()),
                "fps" => set_idx(&mut c.fps, num, FPS_OPTIONS.len()),
                "quality" => set_idx(&mut c.quality, num, QUALITY_BPP.len()),
                "monitor" => set_idx(&mut c.monitor, num, 16),
                "countdown" => set_idx(&mut c.countdown, num, COUNTDOWN_OPTIONS.len()),
                "rec_mode" => set_idx(&mut c.rec_mode, num, 2),
                "lang" => set_idx(&mut c.lang, num, crate::lang::LANG_COUNT),
                "audio_desktop" => c.audio_desktop = flag,
                "audio_mic" => c.audio_mic = flag,
                "folder" if !v.is_empty() => c.folder = v.to_string(),
                "cursor" => c.cursor = flag,
                "clipboard" => c.clipboard = flag,
                "sound" => c.sound = flag,
                "close_to_tray" => c.close_to_tray = flag,
                "start_hidden" => c.start_hidden = flag,
                "hk_record" => set_hk(&mut c.hk_record, v),
                "hk_pause" => set_hk(&mut c.hk_pause, v),
                "hk_shot" => set_hk(&mut c.hk_shot, v),
                "hk_region" => set_hk(&mut c.hk_region, v),
                _ => {}
            }
        }
        c
    }

    pub fn save(&self) {
        let path = config_path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let b = |x: bool| if x { 1 } else { 0 };
        let text = format!(
            "resolution={}\nfps={}\nquality={}\nmonitor={}\ncountdown={}\nrec_mode={}\nlang={}\naudio_desktop={}\naudio_mic={}\nfolder={}\ncursor={}\nclipboard={}\nsound={}\nclose_to_tray={}\nstart_hidden={}\nhk_record={}\nhk_pause={}\nhk_shot={}\nhk_region={}\n",
            self.resolution,
            self.fps,
            self.quality,
            self.monitor,
            self.countdown,
            self.rec_mode,
            self.lang,
            b(self.audio_desktop),
            b(self.audio_mic),
            self.folder,
            b(self.cursor),
            b(self.clipboard),
            b(self.sound),
            b(self.close_to_tray),
            b(self.start_hidden),
            self.hk_record,
            self.hk_pause,
            self.hk_shot,
            self.hk_region,
        );
        let _ = fs::write(path, text);
    }

    pub fn out_size(&self) -> (u32, u32) {
        let (w, h, _) = RESOLUTIONS[self.resolution];
        (w, h)
    }

    pub fn fps_value(&self) -> u32 {
        FPS_OPTIONS[self.fps]
    }

    /// Bitrate objetivo en bits por segundo, según resolución, fps y calidad.
    pub fn bitrate(&self) -> u32 {
        let (w, h) = self.out_size();
        self.bitrate_for(w, h)
    }

    /// Bitrate para un tamaño de salida concreto (por ejemplo, el de un área elegida).
    pub fn bitrate_for(&self, w: u32, h: u32) -> u32 {
        let bps = QUALITY_BPP[self.quality] * (w as f64) * (h as f64) * (self.fps_value() as f64);
        bps.clamp(1_000_000.0, 80_000_000.0) as u32
    }
}

fn set_idx(slot: &mut usize, value: Option<usize>, len: usize) {
    if let Some(v) = value {
        if v < len {
            *slot = v;
        }
    }
}

fn set_hk(slot: &mut HotkeyCode, v: &str) {
    if let Ok(n) = v.parse::<u16>() {
        *slot = n;
    }
}

/// Nombre de archivo con fecha y hora local, sin dependencias externas.
pub fn timestamp_name(prefix: &str, ext: &str, st: &windows::Win32::Foundation::SYSTEMTIME) -> String {
    format!(
        "{}_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.{}",
        prefix, st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, ext
    )
}
