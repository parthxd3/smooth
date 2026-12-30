//! Films of the screen, and the last seconds of it kept in memory.
//!
//! The pictures never leave the graphics card: Windows hands over what is on the screen, the card turns it into the
//! colours of a film and its encoder makes H.264 of it. Only the finished stream comes to us. One encoder serves the
//! film that is being made and the seconds that are kept. A screen that stands still is encoded once a second.
//! All of it lives while something is recorded, and not a moment longer.
use crate::image::Pixels;
use crate::Post;
use smooth_core::clip::{bitrate, film_size, header, Chunk, Ring, Track, BLOCK, RATE, SECOND};
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub monitor: isize,
    pub fps: u32,
    /// The short side of the film; 0 for that of the screen.
    pub height: u32,
    /// 0 small, 1 good, 2 best.
    pub quality: u8,
    /// What the computer plays, and the microphone.
    pub sound: bool,
    pub mic: bool,
    pub cursor: bool,
}
#[derive(Debug)]
pub enum Cmd {
    /// Write a film from now on.
    Record(PathBuf),
    StopRecord,
    /// Keep the last seconds; 0 for no longer.
    Keep(u32),
    SaveKept(PathBuf),
    Mic(bool),
    End,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A film is there. `true`: out of the last seconds.
    Saved(PathBuf, bool),
    /// This one could not be written.
    NotSaved(PathBuf, String),
    /// It is all over, and why.
    Failed(String),
}

/// Something is being recorded or kept. Letting go of it ends that, and waits until the film is whole.
pub struct Recorder {
    tx: Sender<Cmd>,
    wake: Arc<Wake>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Recorder {
    pub fn start(setup: Setup, post: Post<Event>) -> Recorder {
        let (tx, rx) = channel();
        let wake = Arc::new(Wake::new());
        let bell = wake.clone();
        let run = move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| work(&setup, &rx, &bell, &post)) {
                post(Event::Failed(e.message()));
            }
            let _ = MFShutdown();
        };
        let thread = std::thread::Builder::new().name("record".into()).stack_size(512 * 1024).spawn(run).ok();
        Recorder { tx, wake, thread }
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
        self.wake.ring();
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        self.send(Cmd::End);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What the thread sleeps on.
struct Wake(HANDLE);
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}
impl Wake {
    fn new() -> Wake {
        Wake(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default())
    }
    fn ring(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }
    fn wait(&self, ms: u32) {
        unsafe { WaitForSingleObject(self.0, ms) };
    }
}
impl Drop for Wake {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The clock of the pictures and the sound, in 100 ns.
fn clock() -> i64 {
    let (mut c, mut f) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (c as i128 * SECOND as i128 / f.max(1) as i128) as i64
}

/// The graphics card, apart from the one the interface draws with, so that neither waits for the other.
fn device(video: bool) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut d, mut c) = (None, None);
    let flags = if video { D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT } else { D3D11_CREATE_DEVICE_BGRA_SUPPORT };
    unsafe {
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c))?;
        let (d, c) = (d.ok_or(E_POINTER)?, c.ok_or(E_POINTER)?);
        // The encoder uses it from threads of its own.
        let _ = d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        Ok((d, c))
    }
}

/// What is on one screen, picture by picture, only when something changed.
struct Source {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    winrt: IDirect3DDevice,
    size: windows::Graphics::SizeInt32,
    gone: Arc<AtomicBool>,
}
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
impl Source {
    fn new(d: &ID3D11Device, monitor: isize, cursor: bool, fps: u32, wake: &Arc<Wake>) -> Result<Source> {
        unsafe {
            let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&d.cast::<IDXGIDevice>()?)?.cast()?;
            let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(HMONITOR(monitor as _))?;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, FORMAT, 3, size)?;
            let bell = wake.clone();
            pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                bell.ring();
                Ok(())
            }))?;
            let gone = Arc::new(AtomicBool::new(false));
            let (bell, flag) = (wake.clone(), gone.clone());
            item.Closed(&TypedEventHandler::new(move |_, _| {
                flag.store(true, Relaxed);
                bell.ring();
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            let _ = session.SetIsCursorCaptureEnabled(cursor);
            // Newer versions of Windows only: no yellow frame, and no pictures that would be thrown away.
            let _ = session.SetIsBorderRequired(false);
            if fps > 0 {
                let _ = session.SetMinUpdateInterval(TimeSpan { Duration: SECOND / fps as i64 / 2 });
            }
            session.StartCapture()?;
            Ok(Source { pool, session, winrt, size, gone })
        }
    }
    /// The newest picture, if there is a new one.
    fn next(&self) -> Option<Direct3D11CaptureFrame> {
        let mut last: Option<Direct3D11CaptureFrame> = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            if let Some(old) = last.replace(f) {
                let _ = old.Close();
            }
        }
        last
    }
    /// The screen has another size now.
    fn resize(&mut self, size: windows::Graphics::SizeInt32) -> Result<()> {
        self.size = size;
        self.pool.Recreate(&self.winrt, FORMAT, 3, size)
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
fn texture(f: &Direct3D11CaptureFrame) -> Result<ID3D11Texture2D> {
    unsafe { f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface() }
}

/// Turns what the screen shows into the size and the colours of the film, on the card.
struct Painter {
    device: ID3D11VideoDevice,
    ctx: ID3D11VideoContext1,
    all: ID3D11VideoProcessorEnumerator,
    vp: ID3D11VideoProcessor,
}
impl Painter {
    fn new(d: &ID3D11Device, c: &ID3D11DeviceContext, from: (u32, u32), to: (u32, u32), fps: u32) -> Result<Painter> {
        unsafe {
            let (device, ctx): (ID3D11VideoDevice, ID3D11VideoContext1) = (d.cast()?, c.cast()?);
            let rate = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
            let what = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: from.0,
                InputHeight: from.1,
                OutputFrameRate: rate,
                OutputWidth: to.0,
                OutputHeight: to.1,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let all = device.CreateVideoProcessorEnumerator(&what)?;
            let vp = device.CreateVideoProcessor(&all, 0)?;
            ctx.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            ctx.VideoProcessorSetOutputColorSpace1(&vp, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            ctx.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
            // Whole, with black beside it if the screen was turned meanwhile.
            let k = (to.0 as f32 / from.0 as f32).min(to.1 as f32 / from.1 as f32);
            let (w, h) = ((from.0 as f32 * k).round() as i32, (from.1 as f32 * k).round() as i32);
            let (x, y) = ((to.0 as i32 - w) / 2, (to.1 as i32 - h) / 2);
            ctx.VideoProcessorSetStreamDestRect(&vp, 0, true, Some(&RECT { left: x, top: y, right: x + w, bottom: y + h }));
            Ok(Painter { device, ctx, all, vp })
        }
    }
    fn paint(&self, from: &ID3D11Texture2D, to: &IMFSample) -> Result<()> {
        unsafe {
            let b: IMFDXGIBuffer = to.GetBufferByIndex(0)?.cast()?;
            let (mut t, slice) = (None::<ID3D11Texture2D>, b.GetSubresourceIndex()?);
            b.GetResource(&ID3D11Texture2D::IID, &mut t as *mut _ as _)?;
            let t = t.ok_or(E_POINTER)?;
            let mut out = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            if slice > 0 {
                out.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
                out.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 };
            }
            let (mut target, mut source) = (None, None);
            self.device.CreateVideoProcessorOutputView(&t, &self.all, &out, Some(&mut target))?;
            let view = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
            self.device.CreateVideoProcessorInputView(from, &self.all, &view, Some(&mut source))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(source), ..Default::default() };
            let done = self.ctx.VideoProcessorBlt(&self.vp, target.as_ref().ok_or(E_POINTER)?, 0, std::slice::from_ref(&stream));
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done
        }
    }
}

/// What a film is made of, enough to write one.
#[derive(Clone, Debug)]
struct Film {
    w: u32,
    h: u32,
    fps: u32,
    rate: u32,
    header: Vec<u8>,
}
fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}
impl Film {
    fn media(&self, kind: &GUID) -> Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, kind)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, pair(self.w, self.h))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, pair(self.fps, 1))?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            if *kind == MFVideoFormat_H264 {
                t.SetUINT32(&MF_MT_AVG_BITRATE, self.rate)?;
                t.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
                if !self.header.is_empty() {
                    t.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &self.header)?;
                }
            }
            Ok(t)
        }
    }
}

/// Tells the thread that the encoder wants something.
#[implement(IMFAsyncCallback)]
struct Bell {
    from: IMFMediaEventGenerator,
    tx: Sender<u32>,
    wake: Arc<Wake>,
}
impl IMFAsyncCallback_Impl for Bell_Impl {
    fn GetParameters(&self, _: *mut u32, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Invoke(&self, r: Ref<IMFAsyncResult>) -> Result<()> {
        unsafe {
            // Fails once the encoder is shut down, and then nobody asks again.
            let e = self.from.EndGetEvent(r.as_ref())?;
            let _ = self.tx.send(e.GetType()?);
            self.wake.ring();
            let me: IMFAsyncCallback = self.to_interface();
            self.from.BeginGetEvent(&me, None)
        }
    }
}

/// The encoder of the graphics card.
struct Encoder {
    mft: IMFTransform,
    codec: Option<ICodecAPI>,
    events: Receiver<u32>,
    /// How many pictures it would take now.
    wants: u32,
    pictures: IMFVideoSampleAllocatorEx,
    _manager: IMFDXGIDeviceManager,
}
impl Encoder {
    fn new(d: &ID3D11Device, film: &Film, wake: &Arc<Wake>) -> Result<Encoder> {
        unsafe {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_POINTER)?;
            manager.ResetDevice(d, token)?;
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or(E_POINTER)?;
            let luid = d.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?.AdapterLuid;
            a.SetBlob(&MFT_ENUM_ADAPTER_LUID, std::slice::from_raw_parts(&luid as *const _ as *const u8, size_of::<LUID>()))?;
            let out = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
            let (mut list, mut n) = (std::ptr::null_mut(), 0);
            MFTEnum2(MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER, None, Some(&out), &a, &mut list, &mut n)?;
            let found: Vec<IMFActivate> = (0..n as usize).filter_map(|i| (*list.add(i)).take()).collect();
            CoTaskMemFree(Some(list as _));
            let mut why = Error::new(MF_E_TOPO_CODEC_NOT_FOUND, "This graphics card has no encoder for films");
            for f in found {
                match Self::with(&f, &manager, film, wake) {
                    Ok(e) => return Ok(e),
                    Err(e) => {
                        let _ = f.ShutdownObject();
                        why = e;
                    }
                }
            }
            Err(why)
        }
    }
    unsafe fn with(f: &IMFActivate, manager: &IMFDXGIDeviceManager, film: &Film, wake: &Arc<Wake>) -> Result<Encoder> {
        unsafe {
            let mft: IMFTransform = f.ActivateObject()?;
            mft.GetAttributes()?.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            let codec = mft.cast::<ICodecAPI>().ok();
            // Whatever an encoder does not know, it leaves out.
            let set = |what: &GUID, v: VARIANT| {
                if let Some(c) = &codec {
                    let _ = c.SetValue(what, &v);
                }
            };
            set(&CODECAPI_AVEncCommonRateControlMode, VARIANT::from(eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32));
            set(&CODECAPI_AVEncCommonMeanBitRate, VARIANT::from(film.rate));
            set(&CODECAPI_AVEncCommonMaxBitRate, VARIANT::from(film.rate / 2 * 3));
            set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));
            set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(film.fps * 2));
            set(&CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            mft.SetOutputType(0, &film.media(&MFVideoFormat_H264)?, 0)?;
            let nv12 = film.media(&MFVideoFormat_NV12)?;
            mft.SetInputType(0, &nv12, 0)?;

            let mut pictures = None::<IMFVideoSampleAllocatorEx>;
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut pictures as *mut _ as _)?;
            let pictures = pictures.ok_or(E_POINTER)?;
            pictures.SetDirectXManager(manager)?;
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.ok_or(E_POINTER)?;
            a.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32)?;
            a.SetUINT32(&MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT.0 as u32)?;
            pictures.InitializeSampleAllocatorEx(2, 8, &a, &nv12)?;

            let (tx, events) = channel();
            let from: IMFMediaEventGenerator = mft.cast()?;
            let bell: IMFAsyncCallback = Bell { from: from.clone(), tx, wake: wake.clone() }.into();
            from.BeginGetEvent(&bell, None)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Encoder { mft, codec, events, wants: 0, pictures, _manager: manager.clone() })
        }
    }
    fn whole_picture(&self) {
        if let Some(c) = &self.codec {
            let _ = unsafe { c.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32)) };
        }
    }
    fn give(&mut self, s: &IMFSample, t: i64, fps: u32) -> Result<()> {
        unsafe {
            s.SetSampleTime(t)?;
            s.SetSampleDuration(SECOND / fps as i64)?;
            self.mft.ProcessInput(0, s, 0)?;
        }
        self.wants -= 1;
        Ok(())
    }
    /// One finished picture.
    fn take(&self) -> Result<Option<Chunk>> {
        unsafe {
            let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
            let mut status = 0;
            let done = self.mft.ProcessOutput(0, &mut out, &mut status);
            let [mut o] = out;
            let sample = ManuallyDrop::take(&mut o.pSample);
            ManuallyDrop::drop(&mut o.pEvents);
            match done {
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.mft.SetOutputType(0, &self.mft.GetOutputAvailableType(0, 0)?, 0)?;
                    return Ok(None);
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                r => r?,
            }
            let Some(s) = sample else { return Ok(None) };
            let key = s.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            let b = s.ConvertToContiguousBuffer()?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut n))?;
            let data = Arc::from(std::slice::from_raw_parts(p, n as usize));
            b.Unlock()?;
            Ok(Some(Chunk { t: s.GetSampleTime()?, key, data }))
        }
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            if let Ok(s) = self.mft.cast::<IMFShutdown>() {
                let _ = s.Shutdown();
            }
        }
    }
}

/// A film on its way to the disk.
struct Mp4 {
    writer: IMFSinkWriter,
    video: u32,
    sound: Option<u32>,
    /// When it begins.
    base: Option<i64>,
    /// How long a picture stays is only known when the next one comes.
    held: Option<Chunk>,
}
impl Mp4 {
    fn new(path: &Path, film: &Film, sound: bool) -> Result<Mp4> {
        unsafe {
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
            }
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.ok_or(E_POINTER)?;
            a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &a)?;
            let t = film.media(&MFVideoFormat_H264)?;
            let video = writer.AddStream(&t)?;
            writer.SetInputMediaType(video, &t, None)?;
            let sound = if sound { Some(Self::add_sound(&writer)?) } else { None };
            writer.BeginWriting()?;
            Ok(Mp4 { writer, video, sound, base: None, held: None })
        }
    }
    unsafe fn add_sound(w: &IMFSinkWriter) -> Result<u32> {
        unsafe {
            let kind = |sub: &GUID, bytes: u32, block: u32| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
                t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block)?;
                Ok(t)
            };
            let n = w.AddStream(&kind(&MFAudioFormat_AAC, 24_000, 1)?)?;
            w.SetInputMediaType(n, &kind(&MFAudioFormat_PCM, RATE as u32 * 4, 4)?, None)?;
            Ok(n)
        }
    }
    fn write(&self, stream: u32, data: &[u8], t: i64, len: i64, key: bool) -> Result<()> {
        unsafe {
            let b = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            b.Unlock()?;
            b.SetCurrentLength(data.len() as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&b)?;
            s.SetSampleTime(t)?;
            s.SetSampleDuration(len)?;
            if key {
                s.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            }
            self.writer.WriteSample(stream, &s)
        }
    }
    fn video(&mut self, c: Chunk) -> Result<()> {
        let base = *self.base.get_or_insert(c.t);
        if let Some(h) = self.held.replace(c.clone()) {
            self.write(self.video, &h.data, h.t - base, c.t - h.t, h.key)?;
        }
        Ok(())
    }
    fn sound(&mut self, c: &Chunk) -> Result<()> {
        let (Some(stream), Some(base)) = (self.sound, self.base) else { return Ok(()) };
        // A piece that began before the film gives only its end.
        let cut = (((base - c.t).max(0) * RATE + SECOND - 1) / SECOND) as usize;
        if cut >= BLOCK {
            return Ok(());
        }
        let quiet;
        let data: &[u8] = if c.data.is_empty() {
            quiet = [0u8; BLOCK * 4];
            &quiet
        } else {
            &c.data
        };
        let frames = (BLOCK - cut) as i64;
        self.write(stream, &data[cut * 4..], (c.t - base).max(0), frames * SECOND / RATE, true)
    }
    fn finish(mut self, end: i64) -> Result<()> {
        let Some(h) = self.held.take() else { return Err(Error::new(E_ABORT, "Nothing was recorded")) };
        let base = self.base.unwrap_or(h.t);
        self.write(self.video, &h.data, h.t - base, (end - h.t).max(SECOND / 240), h.key)?;
        unsafe { self.writer.Finalize() }
    }
}
/// The last seconds as a film. Pictures and sound go in side by side, as they came.
fn save(path: &Path, film: &Film, video: Vec<Chunk>, sound: Vec<Chunk>, with_sound: bool, end: i64) -> Result<()> {
    let mut m = Mp4::new(path, film, with_sound)?;
    let mut s = sound.into_iter().peekable();
    for v in video {
        let t = v.t;
        m.video(v)?;
        while let Some(c) = s.next_if(|c| c.t <= t) {
            m.sound(&c)?;
        }
    }
    s.try_for_each(|c| m.sound(&c))?;
    m.finish(end)
}

/// A screen that stands still is encoded this often, so that the seconds that are kept move on.
const STILL: i64 = SECOND;
/// A picture that stands on its own at least this often: that is where a film can begin.
const WHOLE: i64 = 2 * SECOND;

fn work(setup: &Setup, cmds: &Receiver<Cmd>, wake: &Arc<Wake>, post: &Post<Event>) -> Result<()> {
    let fps = setup.fps.clamp(15, 144);
    let (d, c) = device(true)?;
    // A game must not leave the film without pictures.
    if let Ok(x) = d.cast::<IDXGIDevice>() {
        let _ = unsafe { x.SetGPUThreadPriority(2) };
    }
    let mut source = Source::new(&d, setup.monitor, setup.cursor, fps, wake)?;
    let size = |s: &Source| (s.size.Width.max(2) as u32, s.size.Height.max(2) as u32);
    let (w, h) = size(&source);
    let (w, h) = film_size(w, h, setup.height);
    let mut film = Film { w, h, fps, rate: bitrate(w, h, fps, setup.quality), header: vec![] };
    let mut painter = Painter::new(&d, &c, size(&source), (w, h), fps)?;
    let mut encoder = Encoder::new(&d, &film, wake)?;

    let mic = Arc::new(AtomicBool::new(setup.mic));
    let over = Arc::new(AtomicBool::new(false));
    // A film always has a track for sound: the microphone may be switched on later.
    let (tx, sound) = channel();
    let ears = {
        let (mic, over, played) = (mic.clone(), over.clone(), setup.sound);
        std::thread::Builder::new().name("record sound".into()).stack_size(256 * 1024).spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            listen(played, &mic, &over, &tx);
        })
    };

    let mut ring = Ring::new(0);
    let mut mp4: Option<(Mp4, PathBuf)> = None;
    let mut asked: Option<PathBuf> = None;
    let step = SECOND / fps as i64;
    let (mut due, mut last_t, mut last_key) = (0i64, 0i64, 0i64);
    let mut pending: Option<Direct3D11CaptureFrame> = None;
    let mut last: Option<IMFSample> = None;
    let finish = |m: Option<(Mp4, PathBuf)>| {
        if let Some((m, path)) = m {
            match m.finish(clock()) {
                Ok(()) => post(Event::Saved(path, false)),
                Err(e) => {
                    let _ = std::fs::remove_file(&path);
                    post(Event::NotSaved(path, e.message()));
                }
            }
        }
    };
    let mut run = || -> Result<()> {
        loop {
            let now = clock();
            let idle = if pending.is_some() { due - now } else { last_t + STILL - now };
            wake.wait((idle / 10_000).clamp(1, 1000) as u32);
            while let Ok(c) = cmds.try_recv() {
                match c {
                    Cmd::Record(p) => {
                        asked = Some(p);
                        last_key = 0;
                    }
                    Cmd::StopRecord => {
                        asked = None;
                        finish(mp4.take());
                    }
                    Cmd::Keep(s) => {
                        ring.span = s as i64 * SECOND;
                        if s == 0 {
                            ring.clear();
                        }
                    }
                    Cmd::SaveKept(path) => {
                        let ((v, s), film, post, end) = (ring.clip(), film.clone(), post.clone(), clock());
                        crate::util::thread("replay", move || unsafe {
                            let r = MFStartup(MF_VERSION, MFSTARTUP_LITE).and_then(|_| save(&path, &film, v, s, true, end));
                            let _ = MFShutdown();
                            post(match r {
                                Ok(()) => Event::Saved(path, true),
                                Err(e) => {
                                    let _ = std::fs::remove_file(&path);
                                    Event::NotSaved(path, e.message())
                                }
                            });
                        });
                    }
                    Cmd::Mic(on) => mic.store(on, Relaxed),
                    Cmd::End => return Ok(()),
                }
            }
            if source.gone.load(Relaxed) {
                return Err(Error::new(E_ABORT, "The screen is gone"));
            }
            while let Ok(e) = encoder.events.try_recv() {
                if e == METransformNeedInput.0 as u32 {
                    encoder.wants += 1;
                } else if e == METransformHaveOutput.0 as u32 {
                    let Some(c) = encoder.take()? else { continue };
                    if film.header.is_empty() {
                        film.header = header(&c.data).unwrap_or_default();
                    }
                    if c.key {
                        if let Some(p) = asked.take() {
                            match Mp4::new(&p, &film, true) {
                                Ok(m) => mp4 = Some((m, p)),
                                Err(e) => post(Event::NotSaved(p, e.message())),
                            }
                        }
                    }
                    if let Some(Err(e)) = mp4.as_mut().map(|m| m.0.video(c.clone())) {
                        // The disk is full, most likely. What is there is kept.
                        eprintln!("recording: {e}");
                        finish(mp4.take());
                    }
                    if ring.span > 0 {
                        ring.video(c);
                    }
                }
            }
            for s in sound.try_iter() {
                if let Some(m) = &mut mp4 {
                    let _ = m.0.sound(&s);
                }
                if ring.span > 0 {
                    ring.sound(s);
                }
            }
            if let Some(f) = source.next() {
                if let Some(old) = pending.replace(f) {
                    let _ = old.Close();
                }
            }
            if encoder.wants == 0 {
                continue;
            }
            let now = clock();
            // Pictures come with the screen, not with the film: one that is a little early is the right one.
            if pending.is_some() && now >= due - step / 4 {
                let Some(f) = pending.take() else { continue };
                let shown = f.ContentSize()?;
                if shown != source.size && shown.Width > 0 && shown.Height > 0 {
                    drop(f);
                    source.resize(shown)?;
                    painter = Painter::new(&d, &c, size(&source), (w, h), fps)?;
                    continue;
                }
                // None free: the encoder is behind, and this picture is left out.
                let Ok(s) = (unsafe { encoder.pictures.AllocateSample() }) else { continue };
                painter.paint(&texture(&f)?, &s)?;
                let t = f.SystemRelativeTime()?.Duration.max(last_t + 1);
                let _ = f.Close();
                if t - last_key >= WHOLE {
                    encoder.whole_picture();
                    last_key = t;
                }
                encoder.give(&s, t, fps)?;
                (last, last_t) = (Some(s), t);
                due = if now - due > 4 * step { now + step } else { due + step };
            } else if pending.is_none() && now - last_t >= STILL {
                let Some(s) = &last else { continue };
                if now - last_key >= WHOLE {
                    encoder.whole_picture();
                    last_key = now;
                }
                encoder.give(s, now, fps)?;
                last_t = now;
            }
        }
    };
    let r = run();
    over.store(true, Relaxed);
    finish(mp4.take());
    if let Ok(e) = ears {
        let _ = e.join();
    }
    r
}

/// A device that plays or a microphone, in the shape films have: Windows converts it.
struct Ear {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    id: String,
    track: Track,
}
fn usual(e: &IMMDeviceEnumerator, mic: bool) -> Result<(IMMDevice, String)> {
    unsafe {
        let d = e.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, if mic { eCommunications } else { eMultimedia })?;
        let id = crate::util::take(d.GetId()?);
        Ok((d, id))
    }
}
impl Ear {
    fn open(e: &IMMDeviceEnumerator, mic: bool) -> Result<Ear> {
        unsafe {
            let (d, id) = usual(e, mic)?;
            let client: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if mic { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 5_000_000, 0, &f, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Ear { client, capture, id, track: Track::default() })
        }
    }
    /// Everything that came since the last time, put where it belongs after `zero`.
    fn hear(&mut self, zero: i64) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags, mut at) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                self.capture.GetBuffer(&mut p, &mut n, &mut flags, None, Some(&mut at))?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !p.is_null() && at > 0 {
                    let s = std::slice::from_raw_parts(p as *const i16, n as usize * 2);
                    self.track.put((at as i64 - zero) * RATE / SECOND, s);
                }
                self.capture.ReleaseBuffer(n)?;
            }
            Ok(())
        }
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// Everything that is heard, mixed, in pieces of 50 ms. The microphone is only opened while it is wanted.
fn listen(played: bool, mic: &AtomicBool, over: &AtomicBool, to: &Sender<Chunk>) {
    let Ok(e) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else { return };
    let zero = clock();
    let mut ears: [Option<Ear>; 2] = [None, None];
    let mut looked = Instant::now() - Duration::from_secs(10);
    // The first frame that has not been sent yet.
    let mut at = 0i64;
    while !over.load(Relaxed) {
        // Has another device become the usual one? A second is soon enough.
        let look = looked.elapsed() > Duration::from_secs(1);
        for (is_mic, ear) in [false, true].into_iter().zip(&mut ears) {
            let wanted = if is_mic { mic.load(Relaxed) } else { played };
            if !wanted {
                *ear = None;
                continue;
            }
            if look && ear.as_ref().is_some_and(|x| usual(&e, is_mic).is_ok_and(|u| u.1 != x.id)) {
                *ear = None;
            }
            if ear.is_none() && look {
                *ear = Ear::open(&e, is_mic).ok();
                if let Some(x) = ear {
                    // Its first frame is the one that is mixed next.
                    x.track.skip_to(at);
                }
            }
            if ear.as_mut().is_some_and(|x| x.hear(zero).is_err()) {
                *ear = None;
            }
        }
        if look {
            looked = Instant::now();
        }
        // A tenth of a second behind, so that slow devices are heard too.
        let ready = (clock() - zero) * RATE / SECOND - RATE / 10;
        while at + BLOCK as i64 <= ready {
            let mut out = [0i16; BLOCK * 2];
            for x in ears.iter_mut().flatten() {
                x.track.mix(&mut out);
            }
            let data: Arc<[u8]> = if out.iter().all(|s| *s == 0) { Arc::from([]) } else { out.iter().flat_map(|s| s.to_le_bytes()).collect() };
            if to.send(Chunk { t: zero + at * SECOND / RATE, key: true, data }).is_err() {
                return;
            }
            at += BLOCK as i64;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One picture of a screen, as it is now.
pub fn picture(monitor: isize) -> Result<Pixels> {
    let wake = Arc::new(Wake::new());
    let (d, c) = device(false)?;
    let s = Source::new(&d, monitor, false, 0, &wake)?;
    let end = Instant::now() + Duration::from_secs(2);
    let f = loop {
        if let Some(f) = s.next() {
            break f;
        }
        if Instant::now() > end {
            return Err(Error::new(E_ABORT, "The screen gives no picture"));
        }
        wake.wait(100);
    };
    unsafe {
        let from = texture(&f)?;
        let mut t = D3D11_TEXTURE2D_DESC::default();
        from.GetDesc(&mut t);
        (t.Usage, t.BindFlags, t.CPUAccessFlags, t.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
        let mut copy = None;
        d.CreateTexture2D(&t, None, Some(&mut copy))?;
        let copy = copy.ok_or(E_POINTER)?;
        c.CopyResource(&copy, &from);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        c.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut bgra = Vec::with_capacity((t.Width * t.Height * 4) as usize);
        for y in 0..t.Height as usize {
            bgra.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), t.Width as usize * 4));
        }
        c.Unmap(&copy, 0);
        bgra.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        Ok(Pixels { w: t.Width, h: t.Height, bgra })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// A small window that takes nothing from anybody, painted in one colour with a bar that moves, for as long as `on`.
    fn moving(on: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || unsafe {
            let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 40, 40, 200, 200, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let (back, bar) = (CreateSolidBrush(COLORREF(0x0040_80C0)), CreateSolidBrush(COLORREF(0x00FF_FFFF)));
            let mut n = 0;
            while on.load(Relaxed) {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                let dc = GetDC(Some(h));
                FillRect(dc, &RECT { left: 0, top: 0, right: 200, bottom: 160 }, back);
                FillRect(dc, &RECT { left: 0, top: 160, right: 200, bottom: 200 }, back);
                FillRect(dc, &RECT { left: n % 180, top: 165, right: n % 180 + 20, bottom: 195 }, bar);
                ReleaseDC(Some(h), dc);
                n += 3;
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = DestroyWindow(h);
        })
    }
    fn cpu() -> f64 {
        let (mut a, mut b, mut k, mut u) = Default::default();
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap() };
        let s = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
        s(k) + s(u)
    }
    struct Seen {
        size: (u32, u32),
        times: Vec<i64>,
        /// Red, green and blue in the middle of the test window, halfway through.
        colour: [u8; 3],
        sound: i64,
    }
    /// Read a film back the way a player does.
    fn play(path: &Path, screen: (i32, i32)) -> Result<Seen> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.unwrap();
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(path), &a)?;
            let (v, s) = (MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32);
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            r.SetCurrentMediaType(v, None, &t)?;
            let size = r.GetCurrentMediaType(v)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as u32, size as u32);
            let mut seen = Seen { size: (w, h), times: vec![], colour: [0; 3], sound: 0 };
            let next = |stream: u32| -> Result<Option<(i64, IMFSample)>> {
                loop {
                    let (mut flags, mut t, mut s) = (0, 0, None);
                    r.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut t), Some(&mut s))?;
                    if let Some(s) = s {
                        return Ok(Some((t, s)));
                    }
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return Ok(None);
                    }
                }
            };
            while let Some((t, s)) = next(v)? {
                seen.times.push(t);
                if seen.times.len() == 30 {
                    let b = s.ConvertToContiguousBuffer()?;
                    let mut p = std::ptr::null_mut();
                    b.Lock(&mut p, None, None)?;
                    let (x, y) = (140 * w as i32 / screen.0, 100 * h as i32 / screen.1);
                    let q = p.offset((y * w as i32 * 4 + x * 4) as isize);
                    seen.colour = [*q.add(2), *q.add(1), *q];
                    b.Unlock()?;
                }
            }
            while let Some((t, _)) = next(s)? {
                seen.sound = t;
            }
            Ok(seen)
        }
    }
    fn main_screen() -> crate::util::Monitor {
        crate::util::monitors().into_iter().find(|m| m.primary).unwrap()
    }

    /// Records the real screen for some seconds: `cargo test --release -p smooth-platform films -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn films_and_the_last_seconds_can_be_played() {
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
        }
        let m = main_screen();
        let dir = std::env::temp_dir().join(format!("smooth-film-{}", std::process::id()));
        let on = Arc::new(AtomicBool::new(true));
        let mover = moving(on.clone());
        std::thread::sleep(Duration::from_millis(300));
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let post: Post<Event> = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        let before = cpu();
        std::thread::sleep(Duration::from_secs(2));
        let base = (cpu() - before) / 2.0;
        let r = Recorder::start(Setup { monitor: m.id, fps: 60, height: 1080, quality: 1, sound: true, mic: false, cursor: true }, post);
        r.send(Cmd::Keep(3));
        std::thread::sleep(Duration::from_secs(1));
        let (began, spent) = (Instant::now(), cpu());
        r.send(Cmd::Record(dir.join("film.mp4")));
        std::thread::sleep(Duration::from_secs(8));
        let load = (cpu() - spent) / began.elapsed().as_secs_f64() - base;
        r.send(Cmd::StopRecord);
        let film = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        r.send(Cmd::SaveKept(dir.join("kept.mp4")));
        let kept = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        println!("{film:?}\n{kept:?}\nprocessor while recording: {:.1} % of one core", load * 100.0);
        let end = Instant::now();
        drop(r);
        println!("over after {:?}", end.elapsed());
        on.store(false, Relaxed);
        mover.join().unwrap();
        let mut all = vec![];
        for name in ["film.mp4", "kept.mp4"] {
            let bytes = std::fs::metadata(dir.join(name)).map_or(0, |m| m.len());
            let s = play(&dir.join(name), (m.w, m.h));
            if let Ok(s) = &s {
                let gaps: Vec<i64> = s.times.windows(2).map(|w| w[1] - w[0]).collect();
                println!(
                    "{name}: {bytes} bytes, {:?}, {} pictures, {:.2} s, longest gap {} ms, sound {:.2} s, colour {:?}",
                    s.size,
                    s.times.len(),
                    *s.times.last().unwrap_or(&0) as f64 / 1e7,
                    gaps.iter().max().unwrap_or(&0) / 10_000,
                    s.sound as f64 / 1e7,
                    s.colour
                );
            }
            all.push(s);
        }
        let _ = std::fs::remove_dir_all(&dir);
        for (s, long) in all.into_iter().zip([7.0..9.0, 2.9..6.0]) {
            let s = s.unwrap();
            let len = *s.times.last().unwrap() as f64 / 1e7;
            assert!(long.contains(&len), "{len}");
            assert!((s.sound as f64 / 1e7 - len).abs() < 0.4, "the sound ends elsewhere: {}", s.sound);
            assert!(s.times.len() as f64 / len > 50.0);
            for (got, want) in s.colour.into_iter().zip([0xC0u8, 0x80, 0x40]) {
                assert!(got.abs_diff(want) < 10, "{:?}", s.colour);
            }
        }
    }
    /// What it costs to leave the replay on while nothing much happens.
    #[test]
    #[ignore]
    fn the_replay_costs_next_to_nothing() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let memory = || unsafe {
            use windows::Win32::System::ProcessStatus::*;
            let mut c = PROCESS_MEMORY_COUNTERS::default();
            GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).unwrap();
            c.PagefileUsage as f64 / 1048576.0
        };
        let was = memory();
        let r = Recorder::start(Setup { monitor: main_screen().id, fps: 60, height: 0, quality: 1, sound: true, mic: false, cursor: true }, Arc::new(|e| println!("{e:?}")));
        r.send(Cmd::Keep(30));
        std::thread::sleep(Duration::from_secs(3));
        let (t, c, m) = (Instant::now(), cpu(), memory());
        std::thread::sleep(Duration::from_secs(20));
        let load = (cpu() - c) / t.elapsed().as_secs_f64();
        println!("replay: {:.1} % of one core, {was:.0} MB before, {m:.0} MB with it, {:.0} MB after 20 s", load * 100.0, memory());
        drop(r);
        std::thread::sleep(Duration::from_millis(500));
        println!("{:.0} MB once it is off", memory());
        assert!(load < 0.25);
    }
    #[test]
    #[ignore]
    fn a_picture_of_the_screen() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let t = Instant::now();
        let p = picture(main_screen().id).unwrap();
        println!("{p:?} after {:?}", t.elapsed());
        assert_eq!(p.bgra.len(), (p.w * p.h * 4) as usize);
        assert!(p.bgra.iter().step_by(997).any(|b| *b > 0 && *b < 255));
    }
}
