//! Devices shared by the whole process, and surfaces to paint on.
use crate::painter::{Painter, Shared};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::core::*;
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::UI::Composition::*;
use windows_numerics::{Matrix3x2, Vector2};

pub struct Gfx {
    pub compositor: Compositor,
    pub factory: ID2D1Factory1,
    device: RefCell<ID2D1Device>,
    d3d: RefCell<ID3D11Device>,
    surfaces: CompositionGraphicsDevice,
    pub shared: Rc<Shared>,
    /// Bumped when the graphics device is replaced; every surface must be painted again.
    generation: Cell<u64>,
}

/// Painting happens on the processor: a page is a few milliseconds of work, once, and every
/// movement after that belongs to the system compositor. A device on the graphics card paints no
/// faster and costs some 80 MB of driver memory, a dozen threads, and on laptops an awake card.
fn d3d_device() -> Result<ID3D11Device> {
    unsafe {
        let mut dev = None;
        let mut last = Error::empty();
        for kind in [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] {
            match D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None) {
                Ok(()) => break,
                Err(e) => last = e,
            }
        }
        dev.ok_or(last)
    }
}

impl Gfx {
    /// The calling thread needs a dispatcher queue.
    pub fn new() -> Result<Rc<Gfx>> {
        unsafe {
            let compositor = Compositor::new()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d3d = d3d_device()?;
            let device = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let surfaces = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&device)?;
            Ok(Rc::new(Gfx { compositor, shared: Rc::new(Shared::new(&factory)?), factory, device: RefCell::new(device), d3d: RefCell::new(d3d), surfaces, generation: Cell::new(1) }))
        }
    }
    /// Only what is needed to measure text.
    pub fn fonts() -> Result<Shared> {
        unsafe { Shared::new(&D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?) }
    }
    pub fn generation(&self) -> u64 {
        self.generation.get()
    }
    /// Call when the display changes or painting fails. Returns true when everything must be repainted.
    pub fn recover(&self) -> bool {
        unsafe {
            if self.d3d.borrow().GetDeviceRemovedReason().is_ok() {
                return false;
            }
            let made = (|| -> Result<()> {
                let d3d = d3d_device()?;
                let device = self.factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
                self.surfaces.cast::<ICompositionGraphicsDeviceInterop>()?.SetRenderingDevice(&device)?;
                *self.d3d.borrow_mut() = d3d;
                *self.device.borrow_mut() = device;
                Ok(())
            })();
            if made.is_ok() {
                self.generation.set(self.generation.get() + 1);
            }
            made.is_ok()
        }
    }
    /// Give back memory kept for speed; called when nothing is open.
    pub fn trim(&self) {
        unsafe {
            self.device.borrow().ClearResources(0);
            if let Ok(d) = self.d3d.borrow().cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
    pub fn layer(self: &Rc<Self>) -> Result<Layer> {
        Ok(Layer {
            visual: self.compositor.CreateSpriteVisual()?,
            brush: self.compositor.CreateSurfaceBrush()?,
            gfx: self.clone(),
            surface: RefCell::new(None),
            size: Cell::new((0, 0)),
            painted: Cell::new(0),
        })
    }
    /// A surface for a whole ordinary window.
    pub fn pane(self: &Rc<Self>, win: isize, size: (u32, u32)) -> Result<Pane> {
        let size = (size.0.max(1), size.1.max(1));
        Ok(Pane { gfx: self.clone(), win, chain: self.chain(win, size)?, size, painted: 0, slide: (0, 0) })
    }
    fn chain(&self, win: isize, size: (u32, u32)) -> Result<IDXGISwapChain1> {
        unsafe {
            let d3d = self.d3d.borrow();
            let factory: IDXGIFactory2 = d3d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let how = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                // One buffer that keeps what is in it.
                BufferCount: 1,
                Scaling: DXGI_SCALING_NONE,
                SwapEffect: DXGI_SWAP_EFFECT_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let win = HWND(win as _);
            // Only some kinds may be left as they are while a window grows.
            let chain = factory
                .CreateSwapChainForHwnd(&*d3d, win, &how, None, None)
                .or_else(|_| factory.CreateSwapChainForHwnd(&*d3d, win, &DXGI_SWAP_CHAIN_DESC1 { Scaling: DXGI_SCALING_STRETCH, ..how }, None, None))?;
            // Alt+Enter belongs to the programs in the terminal.
            let _ = factory.MakeWindowAssociation(win, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            Ok(chain)
        }
    }
    /// Paint into memory instead of on screen. Pixels are premultiplied BGRA.
    pub fn offscreen(&self, w: u32, h: u32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<Vec<u8>> {
        unsafe {
            let dc = self.device.borrow().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let mut props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let size = D2D_SIZE_U { width: w, height: h };
            let target = dc.CreateBitmap(size, None, 0, &props)?;
            props.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let read = dc.CreateBitmap(size, None, 0, &props)?;
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.Clear(None);
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 };
            draw(&mut Painter::new(&dc, self, base, scale, (w as f32 / scale, h as f32 / scale)));
            dc.EndDraw(None, None)?;
            read.CopyFromBitmap(None, &target, None)?;
            let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                out.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), w as usize * 4));
            }
            read.Unmap()?;
            Ok(out)
        }
    }
}

/// What an ordinary window shows. What was painted stays, so only what changed has to be painted again.
pub struct Pane {
    gfx: Rc<Gfx>,
    win: isize,
    chain: IDXGISwapChain1,
    size: (u32, u32),
    painted: u64,
    slide: (i32, i32),
}
impl Pane {
    /// Whether everything has to be painted: at first, after a new size, and when the device was replaced.
    pub fn fresh(&self) -> bool {
        self.painted != self.gfx.generation()
    }
    /// Take the size the window has now, in pixels.
    pub fn fit(&mut self, w: u32, h: u32) -> Result<()> {
        let size = (w.max(1), h.max(1));
        if size != self.size {
            unsafe { self.chain.ResizeBuffers(1, size.0, size.1, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))? };
            (self.size, self.painted) = (size, 0);
        }
        Ok(())
    }
    /// Before the next painting, what is there moves by so many pixels. What it uncovers has to be painted.
    pub fn slide(&mut self, by: (i32, i32)) {
        self.slide = (self.slide.0 + by.0, self.slide.1 + by.1);
    }
    /// What was painted, that much further. A picture can not be copied onto itself, so it takes a way round.
    unsafe fn move_on(&self, dc: &ID2D1DeviceContext, target: &ID2D1Bitmap1, (dx, dy): (i32, i32)) -> Result<()> {
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let (cw, ch) = (w - dx.abs(), h - dy.abs());
        if (dx, dy) == (0, 0) || cw <= 0 || ch <= 0 {
            return Ok(());
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: target.GetPixelFormat(), dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let aside = dc.CreateBitmap(D2D_SIZE_U { width: cw as u32, height: ch as u32 }, None, 0, &props)?;
            let from = D2D_RECT_U { left: (-dx).max(0) as u32, top: (-dy).max(0) as u32, right: ((-dx).max(0) + cw) as u32, bottom: ((-dy).max(0) + ch) as u32 };
            aside.CopyFromBitmap(None, target, Some(&from))?;
            target.CopyFromBitmap(Some(&D2D_POINT_2U { x: dx.max(0) as u32, y: dy.max(0) as u32 }), &aside, None)
        }
    }
    /// Paint the parts in `only`, in pixels, or everything if there are none.
    pub fn paint(&mut self, scale: f32, only: &[(i32, i32, i32, i32)], draw: impl FnOnce(&mut Painter)) -> Result<()> {
        unsafe {
            if self.gfx.recover() || (self.painted != 0 && self.fresh()) {
                self.chain = self.gfx.chain(self.win, self.size)?;
                self.painted = 0;
            }
            let dc = self.gfx.device.borrow().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() };
            let target = dc.CreateBitmapFromDxgiSurface(&self.chain.GetBuffer::<IDXGISurface>(0)?, Some(&props))?;
            let slid = std::mem::take(&mut self.slide);
            if !only.is_empty() {
                self.move_on(&dc, &target, slid)?;
            }
            dc.SetTarget(&target);
            dc.BeginDraw();
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 };
            draw(&mut Painter::new(&dc, &self.gfx, base, scale, (self.size.0 as f32 / scale, self.size.1 as f32 / scale)));
            dc.EndDraw(None, None)?;
            let (w, h) = (self.size.0 as i32, self.size.1 as i32);
            let mut parts: Vec<RECT> =
                only.iter().map(|r| RECT { left: r.0.clamp(0, w), top: r.1.clamp(0, h), right: r.2.clamp(0, w), bottom: r.3.clamp(0, h) }).filter(|r| r.right > r.left && r.bottom > r.top).collect();
            if self.fresh() || slid != (0, 0) {
                parts.clear();
            }
            let what = DXGI_PRESENT_PARAMETERS { DirtyRectsCount: parts.len() as u32, pDirtyRects: if parts.is_empty() { std::ptr::null_mut() } else { parts.as_mut_ptr() }, ..Default::default() };
            self.chain.Present1(0, DXGI_PRESENT(0), &what).ok()?;
            self.painted = self.gfx.generation();
            Ok(())
        }
    }
}

/// A piece of painted content: one visual, one surface.
pub struct Layer {
    pub visual: SpriteVisual,
    brush: CompositionSurfaceBrush,
    gfx: Rc<Gfx>,
    surface: RefCell<Option<CompositionDrawingSurface>>,
    size: Cell<(i32, i32)>,
    painted: Cell<u64>,
}

impl Layer {
    /// Paint `w`×`h` DIPs at `scale`. The surface is reused while the size stays the same.
    pub fn paint(&self, w: f32, h: f32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let px = ((w * scale).ceil().max(1.0) as i32, (h * scale).ceil().max(1.0) as i32);
        unsafe {
            let mut slot = self.surface.borrow_mut();
            if slot.is_none() {
                let s = self.gfx.surfaces.CreateDrawingSurface(Size { Width: px.0 as f32, Height: px.1 as f32 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
                self.brush.SetSurface(&s)?;
                self.brush.SetStretch(CompositionStretch::None)?;
                self.brush.SetHorizontalAlignmentRatio(0.0)?;
                self.brush.SetVerticalAlignmentRatio(0.0)?;
                self.visual.SetBrush(&self.brush)?;
                *slot = Some(s);
                self.size.set(px);
            }
            let interop: ICompositionDrawingSurfaceInterop = slot.as_ref().unwrap().cast()?;
            if self.size.get() != px {
                interop.Resize(windows::Win32::Foundation::SIZE { cx: px.0, cy: px.1 })?;
                self.size.set(px);
            }
            self.visual.SetSize(Vector2 { X: px.0 as f32, Y: px.1 as f32 })?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: at.x as f32, M32: at.y as f32 };
            dc.SetTransform(&base);
            dc.Clear(None);
            draw(&mut Painter::new(&dc, &self.gfx, base, scale, (w, h)));
            interop.EndDraw()?;
            self.painted.set(self.gfx.generation());
            Ok(())
        }
    }
    /// Pixels that scale with the visual, for things that get magnified.
    pub fn stretch(&self) -> Result<()> {
        self.brush.SetStretch(CompositionStretch::Fill)
    }
    /// The device was replaced since this was painted.
    pub fn stale(&self) -> bool {
        self.painted.get() != self.gfx.generation()
    }
    pub fn brush(&self) -> &CompositionSurfaceBrush {
        &self.brush
    }
}
