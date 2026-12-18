//! Grabador de pantalla: Desktop Duplication (DXGI) -> Video Processor (GPU, BGRA->NV12 con
//! escalado) -> codificador H.264 por hardware de Media Foundation -> MP4.
//!
//! Todo el procesamiento de video ocurre en la GPU; la CPU solo coordina los fotogramas.

use crate::audio::{AudioMix, RATE};
use crate::util::Monitor;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const RING: usize = 4;

#[derive(Clone)]
pub struct AreaSpec {
    /// Área a grabar, relativa al monitor. `None` = pantalla completa.
    pub region: Option<RECT>,
    pub out_w: u32,
    pub out_h: u32,
    pub bitrate: u32,
    pub path: String,
}

/// Una grabación = un monitor duplicado una sola vez + uno o más archivos (uno por área).
#[derive(Clone)]
pub struct RecSettings {
    pub fps: u32,
    pub cursor: bool,
    pub monitor: Monitor,
    pub areas: Vec<AreaSpec>,
    pub audio_desktop: bool,
    pub audio_mic: bool,
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    pub frames: Arc<AtomicU64>,
    pub dropped: Arc<AtomicU64>,
    handle: Option<JoinHandle<std::result::Result<(), String>>>,
    pub paths: Vec<String>,
    pub out: (u32, u32),
    pub started: Instant,
}

impl Recorder {
    /// Inicia la grabación. Devuelve error legible si algo de la inicialización falla.
    pub fn start(s: RecSettings) -> std::result::Result<Recorder, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        let frames = Arc::new(AtomicU64::new(0));
        let dropped = Arc::new(AtomicU64::new(0));
        let (tx, rx) = mpsc::channel::<std::result::Result<(), String>>();
        let paths: Vec<String> = s.areas.iter().map(|a| a.path.clone()).collect();
        let out = s.areas.first().map(|a| (a.out_w, a.out_h)).unwrap_or((0, 0));

        let (st, pa, fr, dr) = (stop.clone(), pause.clone(), frames.clone(), dropped.clone());
        let handle = std::thread::Builder::new()
            .name("screen-mind-rec".into())
            .spawn(move || thread_main(s, st, pa, fr, dr, tx))
            .map_err(|e| e.to_string())?;

        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(())) => Ok(Recorder {
                stop,
                pause,
                frames,
                dropped,
                handle: Some(handle),
                paths,
                out,
                started: Instant::now(),
            }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => Err("El codificador tardó demasiado en iniciar.".to_string()),
        }
    }

    pub fn toggle_pause(&self) -> bool {
        let new = !self.pause.load(Ordering::SeqCst);
        self.pause.store(new, Ordering::SeqCst);
        new
    }

    /// `true` si el hilo de grabación terminó por su cuenta (por ejemplo, por un error).
    pub fn is_finished(&self) -> bool {
        self.handle.as_ref().map(|h| h.is_finished()).unwrap_or(true)
    }

    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::SeqCst)
    }

    /// Detiene, cierra los MP4 y espera a que el hilo termine.
    pub fn stop(mut self) -> std::result::Result<(), String> {
        self.stop.store(true, Ordering::SeqCst);
        match self.handle.take() {
            Some(h) => h.join().unwrap_or_else(|_| Err("El hilo de grabación falló.".into())),
            None => Ok(()),
        }
    }
}

fn thread_main(
    s: RecSettings,
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    dropped: Arc<AtomicU64>,
    tx: mpsc::Sender<std::result::Result<(), String>>,
) -> std::result::Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
    }
    let result = (|| -> std::result::Result<(), String> {
        let mut pipe = match unsafe { Pipeline::new(&s) } {
            Ok(p) => {
                let _ = tx.send(Ok(()));
                p
            }
            Err(e) => {
                let path = s.areas.first().map(|a| a.path.as_str()).unwrap_or("");
                let msg = format!("{} (0x{:08X}) · archivo: {}", e.message(), e.code().0 as u32, path);
                let _ = tx.send(Err(msg.clone()));
                return Err(msg);
            }
        };
        let run = unsafe { pipe.run(&s, &stop, &pause, &frames, &dropped) };
        let mut fin: std::result::Result<(), String> = Ok(());
        for sink in &pipe.sinks {
            if let Err(e) = unsafe { sink.writer.Finalize() } {
                fin = Err(format!("No se pudo cerrar el MP4: {}", e.message()));
            }
        }
        run.map_err(|e| format!("{} (0x{:08X})", e.message(), e.code().0 as u32))?;
        fin
    })();
    unsafe {
        let _ = MFShutdown();
        CoUninitialize();
    }
    result
}

/// Salida de video de un área: procesador de video (escala + NV12) y archivo MP4.
struct Sink {
    video_ctx: ID3D11VideoContext,
    vp: ID3D11VideoProcessor,
    in_view: ID3D11VideoProcessorInputView,
    out_views: Vec<ID3D11VideoProcessorOutputView>,
    nv12: Vec<ID3D11Texture2D>,
    writer: IMFSinkWriter,
    stream: u32,
    astream: Option<u32>,
    out_w: u32,
    out_h: u32,
    ring_idx: usize,
    last_ts: i64,
}

struct Pipeline {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    output1: IDXGIOutput1,
    dup: IDXGIOutputDuplication,
    desk: ID3D11Texture2D,
    cur: ID3D11Texture2D,
    sinks: Vec<Sink>,
    audio: Option<AudioMix>,
    mon_rect: RECT,
}

unsafe fn find_output(mon: &Monitor) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
    let adapter = factory.EnumAdapters1(mon.adapter)?;
    let output = adapter.EnumOutputs(mon.output)?;
    Ok((adapter, output.cast::<IDXGIOutput1>()?))
}

unsafe fn make_tex(
    device: &ID3D11Device,
    w: u32,
    h: u32,
    format: DXGI_FORMAT,
    bind: u32,
    misc: u32,
) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        CPUAccessFlags: 0,
        MiscFlags: misc,
    };
    let mut tex = None;
    device.CreateTexture2D(&desc, None, Some(&mut tex))?;
    tex.ok_or_else(|| Error::from(E_FAIL))
}

fn step<T>(r: Result<T>, name: &str) -> Result<T> {
    r.map_err(|e| Error::new(e.code(), format!("[{}] {}", name, e.message())))
}

fn pack(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | lo as u64
}

impl Sink {
    unsafe fn new(
        device: &ID3D11Device,
        ctx: &ID3D11DeviceContext,
        manager: &IMFDXGIDeviceManager,
        fps: u32,
        src_w: u32,
        src_h: u32,
        cur: &ID3D11Texture2D,
        a: &AreaSpec,
        audio: bool,
    ) -> Result<Sink> {
        let reg = a.region.unwrap_or(RECT { left: 0, top: 0, right: src_w as i32, bottom: src_h as i32 });
        let reg_w = ((reg.right - reg.left).max(2)) as u32;
        let reg_h = ((reg.bottom - reg.top).max(2)) as u32;

        // Procesador de video (escala + convierte a NV12 en la GPU).
        let video_device: ID3D11VideoDevice = device.cast()?;
        let video_ctx: ID3D11VideoContext = ctx.cast()?;
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: DXGI_RATIONAL { Numerator: fps, Denominator: 1 },
            InputWidth: src_w,
            InputHeight: src_h,
            OutputFrameRate: DXGI_RATIONAL { Numerator: fps, Denominator: 1 },
            OutputWidth: a.out_w,
            OutputHeight: a.out_h,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        let enumerator = step(video_device.CreateVideoProcessorEnumerator(&content), "VideoProcessorEnumerator")?;
        let vp = step(video_device.CreateVideoProcessor(&enumerator, 0), "VideoProcessor")?;

        let mut in_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC::default();
        in_desc.ViewDimension = D3D11_VPIV_DIMENSION_TEXTURE2D;
        in_desc.Anonymous.Texture2D = D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 };
        let mut in_view = None;
        video_device.CreateVideoProcessorInputView(cur, &enumerator, &in_desc, Some(&mut in_view))?;
        let in_view = in_view.ok_or_else(|| Error::from(E_FAIL))?;

        let mut nv12 = Vec::new();
        let mut out_views = Vec::new();
        for _ in 0..RING {
            let t = make_tex(
                device,
                a.out_w,
                a.out_h,
                DXGI_FORMAT_NV12,
                (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                0,
            )?;
            let mut od = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC::default();
            od.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2D;
            od.Anonymous.Texture2D = D3D11_TEX2D_VPOV { MipSlice: 0 };
            let mut ov = None;
            video_device.CreateVideoProcessorOutputView(&t, &enumerator, &od, Some(&mut ov))?;
            out_views.push(ov.ok_or_else(|| Error::from(E_FAIL))?);
            nv12.push(t);
        }

        // Espacios de color: entrada RGB completo, salida YCbCr BT.709 (16-235).
        let cs_in = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 };
        let cs_out = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: (1 << 2) | (1 << 4) };
        video_ctx.VideoProcessorSetStreamColorSpace(&vp, 0, &cs_in);
        video_ctx.VideoProcessorSetOutputColorSpace(&vp, &cs_out);
        let black = D3D11_VIDEO_COLOR {
            Anonymous: D3D11_VIDEO_COLOR_0 {
                RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 },
            },
        };
        video_ctx.VideoProcessorSetOutputBackgroundColor(&vp, false, &black);

        // Encaje con barras negras si la relación de aspecto no coincide.
        let scale = (a.out_w as f64 / reg_w as f64).min(a.out_h as f64 / reg_h as f64);
        let dw = (((reg_w as f64 * scale) as u32) & !1).min(a.out_w).max(2);
        let dh = (((reg_h as f64 * scale) as u32) & !1).min(a.out_h).max(2);
        let dx = ((a.out_w - dw) / 2) as i32 & !1;
        let dy = ((a.out_h - dh) / 2) as i32 & !1;
        let dst_rect = RECT { left: dx, top: dy, right: dx + dw as i32, bottom: dy + dh as i32 };
        video_ctx.VideoProcessorSetStreamSourceRect(&vp, 0, true, Some(&reg));
        video_ctx.VideoProcessorSetStreamDestRect(&vp, 0, true, Some(&dst_rect));
        let full = RECT { left: 0, top: 0, right: a.out_w as i32, bottom: a.out_h as i32 };
        video_ctx.VideoProcessorSetOutputTargetRect(&vp, true, Some(&full));

        // Media Foundation: escritor MP4 con codificador H.264 por hardware.
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 4)?;
        let attrs = attrs.ok_or_else(|| Error::from(E_FAIL))?;
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        attrs.SetUINT32(&MF_LOW_LATENCY, 1)?;
        attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, manager)?;

        let wpath = crate::util::wide(&a.path);
        let writer = step(MFCreateSinkWriterFromURL(PCWSTR(wpath.as_ptr()), None, &attrs), "SinkWriter (crear MP4)")?;

        let out_type = MFCreateMediaType()?;
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        out_type.SetUINT32(&MF_MT_AVG_BITRATE, a.bitrate)?;
        out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack(a.out_w, a.out_h))?;
        out_type.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1))?;
        out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, 100)?; // High
        out_type.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        out_type.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        out_type.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        let stream = step(writer.AddStream(&out_type), "AddStream H264")?;

        let in_type = MFCreateMediaType()?;
        in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack(a.out_w, a.out_h))?;
        in_type.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1))?;
        in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        in_type.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        in_type.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        in_type.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        step(writer.SetInputMediaType(stream, &in_type, None), "SetInputMediaType NV12")?;

        // Audio: PCM 16 bits estéreo a 48 kHz -> AAC de 192 kbps.
        let astream = if audio {
            let ao = MFCreateMediaType()?;
            ao.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            ao.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            ao.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            ao.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            ao.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            ao.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
            ao.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 1)?;
            ao.SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)?;
            ao.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            let st = step(writer.AddStream(&ao), "AddStream AAC")?;
            let ai = MFCreateMediaType()?;
            ai.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            ai.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            ai.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            ai.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            ai.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            ai.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            ai.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)?;
            step(writer.SetInputMediaType(st, &ai, None), "SetInputMediaType PCM")?;
            Some(st)
        } else {
            None
        };
        step(writer.BeginWriting(), "BeginWriting")?;

        Ok(Sink {
            video_ctx,
            vp,
            in_view,
            out_views,
            nv12,
            writer,
            stream,
            astream,
            out_w: a.out_w,
            out_h: a.out_h,
            ring_idx: 0,
            last_ts: -1,
        })
    }

    /// Entrega audio PCM ya mezclado al MP4 (se codifica a AAC).
    unsafe fn push_audio(&self, ts_100ns: i64, dur_100ns: i64, pcm: &[u8]) -> Result<()> {
        let Some(st) = self.astream else { return Ok(()) };
        let buffer = MFCreateMemoryBuffer(pcm.len() as u32)?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        buffer.Lock(&mut ptr, None, None)?;
        std::ptr::copy_nonoverlapping(pcm.as_ptr(), ptr, pcm.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(pcm.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(ts_100ns)?;
        sample.SetSampleDuration(dur_100ns)?;
        self.writer.WriteSample(st, &sample)
    }

    /// GPU: BGRA (tamaño nativo) -> NV12 (tamaño de salida) y entrega la muestra al MP4.
    unsafe fn push(&mut self, ts_100ns: i64, dur_100ns: i64) -> Result<()> {
        let idx = self.ring_idx % RING;
        self.ring_idx += 1;
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            OutputIndex: 0,
            InputFrameOrField: 0,
            PastFrames: 0,
            FutureFrames: 0,
            ppPastSurfaces: std::ptr::null_mut(),
            pInputSurface: ManuallyDrop::new(Some(self.in_view.clone())),
            ppFutureSurfaces: std::ptr::null_mut(),
            ppPastSurfacesRight: std::ptr::null_mut(),
            pInputSurfaceRight: ManuallyDrop::new(None),
            ppFutureSurfacesRight: std::ptr::null_mut(),
        };
        let blt = self
            .video_ctx
            .VideoProcessorBlt(&self.vp, &self.out_views[idx], 0, std::slice::from_ref(&stream));
        ManuallyDrop::drop(&mut stream.pInputSurface);
        blt?;

        // La textura NV12 se comparte con el codificador sin copiarla.
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &self.nv12[idx], 0, false)?;
        buffer.SetCurrentLength(self.out_w * self.out_h * 3 / 2)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        let mut ts = ts_100ns;
        if ts <= self.last_ts {
            ts = self.last_ts + 1;
        }
        self.last_ts = ts;
        sample.SetSampleTime(ts)?;
        sample.SetSampleDuration(dur_100ns)?;
        self.writer.WriteSample(self.stream, &sample)
    }
}

impl Pipeline {
    unsafe fn new(s: &RecSettings) -> Result<Pipeline> {
        let (adapter, output1) = step(find_output(&s.monitor), "monitor")?;
        let src_w = s.monitor.width() as u32;
        let src_h = s.monitor.height() as u32;

        // Dispositivo D3D11 en la misma GPU que el monitor.
        let mut device = None;
        let mut ctx = None;
        step(D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        ), "D3D11CreateDevice")?;
        let device = device.ok_or_else(|| Error::from(E_FAIL))?;
        let ctx = ctx.ok_or_else(|| Error::from(E_FAIL))?;
        if let Ok(mt) = device.cast::<ID3D11Multithread>() {
            let _ = mt.SetMultithreadProtected(true);
        }

        let dup = step(output1.DuplicateOutput(&device), "DuplicateOutput")?;

        let desk = make_tex(&device, src_w, src_h, DXGI_FORMAT_B8G8R8A8_UNORM, 0, 0)?;
        let cur = make_tex(
            &device,
            src_w,
            src_h,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            D3D11_RESOURCE_MISC_GDI_COMPATIBLE.0 as u32,
        )?;

        let mut token = 0u32;
        let mut manager = None;
        step(MFCreateDXGIDeviceManager(&mut token, &mut manager), "MFDeviceManager")?;
        let manager = manager.ok_or_else(|| Error::from(E_FAIL))?;
        manager.ResetDevice(&device, token)?;

        let want_audio = s.audio_desktop || s.audio_mic;
        let mut sinks = Vec::new();
        for a in &s.areas {
            sinks.push(Sink::new(&device, &ctx, &manager, s.fps, src_w, src_h, &cur, a, want_audio)?);
        }
        let audio = if want_audio { Some(AudioMix::open(s.audio_desktop, s.audio_mic)?) } else { None };

        Ok(Pipeline { device, ctx, output1, dup, desk, cur, sinks, audio, mon_rect: s.monitor.rect })
    }

    unsafe fn run(
        &mut self,
        s: &RecSettings,
        stop: &AtomicBool,
        pause: &AtomicBool,
        frames: &AtomicU64,
        dropped: &AtomicU64,
    ) -> Result<()> {
        let timer = CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            0x1F0003, // TIMER_ALL_ACCESS
        )?;

        let interval = Duration::from_nanos(1_000_000_000 / s.fps as u64);
        let start = Instant::now();
        let mut next = start;
        let mut paused_total = Duration::ZERO;
        let mut pause_started: Option<Instant> = None;
        let mut have_frame = false;
        let mut cursor_cache: (isize, i32, i32) = (0, 0, 0);

        while !stop.load(Ordering::Relaxed) {
            if pause.load(Ordering::Relaxed) {
                if pause_started.is_none() {
                    pause_started = Some(Instant::now());
                }
                if let Some(au) = self.audio.as_mut() {
                    au.discard();
                }
                std::thread::sleep(Duration::from_millis(20));
                continue;
            } else if let Some(p) = pause_started.take() {
                paused_total += p.elapsed();
                next = Instant::now();
            }

            let now = Instant::now();
            if next > now {
                let wait = next - now;
                let due: i64 = -((wait.as_nanos() / 100) as i64);
                SetWaitableTimer(timer, &due, 0, None, None, false)?;
                WaitForSingleObject(timer, 200);
            }

            // Audio: se pone al día con el reloj de la grabación (sin contar las pausas).
            if self.audio.is_some() {
                let el = Instant::now().saturating_duration_since(start) - paused_total;
                let target = (el.as_nanos() * RATE as u128 / 1_000_000_000) as u64;
                if let Some((first, pcm)) = self.audio.as_mut().and_then(|au| au.pump(target)) {
                    let ts = (first as u128 * 10_000_000 / RATE as u128) as i64;
                    let dur = ((pcm.len() as u128 / 4) * 10_000_000 / RATE as u128) as i64;
                    for sink in self.sinks.iter() {
                        sink.push_audio(ts, dur, &pcm)?;
                    }
                }
            }

            // Cuadro nuevo del escritorio (si lo hay).
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            let timeout = if have_frame { 0 } else { 500 };
            match self.dup.AcquireNextFrame(timeout, &mut info, &mut res) {
                Ok(()) => {
                    if let Some(r) = res {
                        if let Ok(tex) = r.cast::<ID3D11Texture2D>() {
                            if info.LastPresentTime != 0 || !have_frame {
                                self.ctx.CopyResource(&self.desk, &tex);
                                have_frame = true;
                            }
                        }
                    }
                    let _ = self.dup.ReleaseFrame();
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => {
                    // Cambio de escritorio (UAC, bloqueo, resolución): reintenta duplicar.
                    let mut ok = false;
                    for _ in 0..50 {
                        std::thread::sleep(Duration::from_millis(100));
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Ok(d) = self.output1.DuplicateOutput(&self.device) {
                            self.dup = d;
                            ok = true;
                            break;
                        }
                    }
                    if !ok {
                        return Err(Error::from(DXGI_ERROR_ACCESS_LOST));
                    }
                    next = Instant::now();
                    continue;
                }
                Err(e) => return Err(e),
            }
            if !have_frame {
                continue;
            }

            // Escritorio limpio + cursor dibujado encima (una sola vez para todas las áreas).
            self.ctx.CopyResource(&self.cur, &self.desk);
            if s.cursor {
                self.draw_cursor(&mut cursor_cache);
            }

            let elapsed = Instant::now().saturating_duration_since(start) - paused_total;
            let ts = (elapsed.as_nanos() / 100) as i64;
            let dur = (interval.as_nanos() / 100) as i64;
            for sink in self.sinks.iter_mut() {
                sink.push(ts, dur)?;
            }
            frames.fetch_add(1, Ordering::Relaxed);

            next += interval;
            let now = Instant::now();
            if now > next + interval * 4 {
                // El sistema no da abasto: descarta el atraso en lugar de acumularlo.
                let lost = (now - next).as_nanos() / interval.as_nanos().max(1);
                dropped.fetch_add(lost as u64, Ordering::Relaxed);
                next = now;
            }
        }
        let _ = CloseHandle(timer);
        Ok(())
    }

    unsafe fn draw_cursor(&self, cache: &mut (isize, i32, i32)) {
        let mut ci = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut ci).is_err() || ci.flags.0 & CURSOR_SHOWING.0 == 0 {
            return;
        }
        let key = ci.hCursor.0 as isize;
        if cache.0 != key {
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
            *cache = (key, hx, hy);
        }
        let x = ci.ptScreenPos.x - self.mon_rect.left - cache.1;
        let y = ci.ptScreenPos.y - self.mon_rect.top - cache.2;
        if let Ok(surface) = self.cur.cast::<IDXGISurface1>() {
            if let Ok(hdc) = surface.GetDC(false) {
                let _ = DrawIconEx(hdc, x, y, ci.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
                let _ = surface.ReleaseDC(None);
            }
        }
    }
}
