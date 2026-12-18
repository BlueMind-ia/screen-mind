//! Captura de audio con WASAPI: audio del escritorio (loopback) y micrófono.
//!
//! Todo se convierte a PCM 16 bits, estéreo, 48 kHz (lo hace Windows con AUTOCONVERTPCM), se mezcla
//! y se entrega al codificador AAC. También mide el volumen en vivo para los indicadores.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub const RATE: u32 = 48_000;

/// Último nivel de pico medido (0..=1000) del micrófono y del audio del escritorio.
pub static MIC_LEVEL: AtomicU32 = AtomicU32::new(0);
pub static DESK_LEVEL: AtomicU32 = AtomicU32::new(0);

pub struct Capture {
    client: IAudioClient,
    cap: IAudioCaptureClient,
    /// Muestras entrelazadas (L, R, L, R…) pendientes de usar.
    queue: VecDeque<i16>,
}

impl Capture {
    /// Abre el dispositivo predeterminado: `loopback = true` captura lo que suena en la PC.
    pub unsafe fn open(loopback: bool) -> Result<Capture> {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = en.GetDefaultAudioEndpoint(if loopback { eRender } else { eCapture }, eConsole)?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if loopback {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &fmt, None)?;
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok(Capture { client, cap, queue: VecDeque::new() })
    }

    /// Pasa a la cola todo lo que Windows tiene listo. Devuelve el pico (0.0..=1.0) de lo leído.
    pub unsafe fn pump(&mut self) -> f32 {
        let mut peak = 0i32;
        loop {
            let n = self.cap.GetNextPacketSize().unwrap_or(0);
            if n == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            if self.cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                break;
            }
            let count = frames as usize * 2;
            if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                self.queue.extend(std::iter::repeat(0i16).take(count));
            } else {
                let s = std::slice::from_raw_parts(data as *const i16, count);
                for &v in s {
                    peak = peak.max((v as i32).abs());
                }
                self.queue.extend(s.iter().copied());
            }
            let _ = self.cap.ReleaseBuffer(frames);
        }
        peak as f32 / 32768.0
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Toma exactamente `frames` cuadros (estéreo). Si faltan datos rellena con silencio;
    /// si hay demasiado atraso acumulado, descarta lo más viejo para no desfasar el audio.
    pub fn take(&mut self, frames: usize, out: &mut Vec<i32>) {
        let want = frames * 2;
        let keep = want + (RATE as usize / 10) * 2; // hasta 100 ms de margen
        while self.queue.len() > keep {
            self.queue.pop_front();
        }
        for i in 0..want {
            let v = self.queue.pop_front().unwrap_or(0) as i32;
            if i < out.len() {
                out[i] += v;
            } else {
                out.push(v);
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Mezcla el audio del escritorio y el micrófono con el reloj de la grabación.
pub struct AudioMix {
    desk: Option<Capture>,
    mic: Option<Capture>,
    written: u64,
}

impl AudioMix {
    pub unsafe fn open(desk: bool, mic: bool) -> Result<AudioMix> {
        let d = if desk { Some(step(Capture::open(true), "WASAPI desktop")?) } else { None };
        let m = if mic { Some(step(Capture::open(false), "WASAPI mic")?) } else { None };
        Ok(AudioMix { desk: d, mic: m, written: 0 })
    }

    fn levels(&mut self) {
        unsafe {
            if let Some(d) = self.desk.as_mut() {
                let p = d.pump();
                DESK_LEVEL.store((p * 1000.0) as u32, Ordering::Relaxed);
            }
            if let Some(m) = self.mic.as_mut() {
                let p = m.pump();
                MIC_LEVEL.store((p * 1000.0) as u32, Ordering::Relaxed);
            }
        }
    }

    /// Mientras la grabación está en pausa: mantiene el medidor y descarta el audio.
    pub fn discard(&mut self) {
        self.levels();
        if let Some(d) = self.desk.as_mut() {
            d.clear();
        }
        if let Some(m) = self.mic.as_mut() {
            m.clear();
        }
    }

    /// Devuelve `(cuadro inicial, PCM 16 bits estéreo)` para ponerse al día con `target_frames`.
    pub fn pump(&mut self, target_frames: u64) -> Option<(u64, Vec<u8>)> {
        self.levels();
        if target_frames < self.written + 480 {
            return None; // menos de 10 ms: se acumula para la próxima vuelta
        }
        let n = ((target_frames - self.written) as usize).min(RATE as usize);
        let mut mix: Vec<i32> = vec![0; n * 2];
        if let Some(d) = self.desk.as_mut() {
            d.take(n, &mut mix);
        }
        if let Some(m) = self.mic.as_mut() {
            m.take(n, &mut mix);
        }
        let mut bytes = Vec::with_capacity(n * 4);
        for v in mix {
            bytes.extend_from_slice(&(v.clamp(-32768, 32767) as i16).to_le_bytes());
        }
        let start = self.written;
        self.written += n as u64;
        Some((start, bytes))
    }
}

fn step<T>(r: Result<T>, name: &str) -> Result<T> {
    r.map_err(|e| Error::new(e.code(), format!("[{}] {}", name, e.message())))
}

/// Medidor de volumen en vivo (hilo propio) para probar el micrófono antes de grabar.
pub struct Meter {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    pub desk: bool,
    pub mic: bool,
}

impl Meter {
    pub fn start(desk: bool, mic: bool) -> Meter {
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let handle = std::thread::Builder::new()
            .name("screen-mind-meter".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let mut d = if desk { Capture::open(true).ok() } else { None };
                let mut m = if mic { Capture::open(false).ok() } else { None };
                while !st.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(30));
                    if let Some(c) = d.as_mut() {
                        let p = c.pump();
                        c.clear();
                        DESK_LEVEL.store((p * 1000.0) as u32, Ordering::Relaxed);
                    }
                    if let Some(c) = m.as_mut() {
                        let p = c.pump();
                        c.clear();
                        MIC_LEVEL.store((p * 1000.0) as u32, Ordering::Relaxed);
                    }
                }
                drop(d);
                drop(m);
                DESK_LEVEL.store(0, Ordering::Relaxed);
                MIC_LEVEL.store(0, Ordering::Relaxed);
                CoUninitialize();
            })
            .ok();
        Meter { stop, handle, desk, mic }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
