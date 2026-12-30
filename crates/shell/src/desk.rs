//! The desktop: widgets that lie on it, under every window, on the main screen. They are ordinary views on
//! ordinary glass in a pair of windows of their own, so that the windows of programs cover them.
use crate::acts::At;
use crate::app::App;
use crate::layout::STRIP;
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::Ctx;
use crate::views;
use crate::win::{self, Button, Ev};
use smooth_compose::parts::Lens;
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer};
use smooth_core::config::{Edge, Gadget, Placed};
use smooth_core::layout::{free_place, keep_on};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::util::Monitor;
use std::rc::Rc;
use std::time::Instant;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// How far the pointer goes before a click becomes a move.
const DRAG: f32 = 5.0;
/// How far from the edges a new widget is put.
const EDGE: f32 = 24.0;

/// Where widgets can be on a screen: all of it but the strip of the bar.
pub fn area(st: &State, ctx: Ctx) -> Rect {
    match st.cfg.bar.edge {
        Edge::Bottom => rect(0.0, 0.0, ctx.w, ctx.h - STRIP),
        Edge::Top => rect(0.0, STRIP, ctx.w, ctx.h - STRIP),
    }
}

/// The screen a widget is on: the one it names, or the main one when that is gone.
pub fn screen_of(p: &Placed, screens: usize) -> usize {
    if p.screen < screens {
        p.screen
    } else {
        0
    }
}

/// A widget under the pointer's button.
pub struct Grab {
    gadget: Gadget,
    place: Option<Place>,
    button: Button,
    /// Where the pointer went down, and where the widget was then.
    from: (f32, f32),
    was: (f32, f32),
    moved: bool,
}

pub struct Desk {
    pub m: Monitor,
    /// Which of the screens this is; widgets say which one they are on.
    pub index: usize,
    scale: f32,
    ctx: Ctx,
    show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    style: GlassStyle,
    wall: Option<Layer>,
    lens: Lens,
    cards: Vec<(Gadget, Surface)>,
    leaving: Vec<Surface>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    bounds: (i32, i32, i32, i32),
    /// One that follows the pointer, and where it is now.
    held: Option<(Gadget, f32, f32)>,
}

impl Desk {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor, index: usize) -> Result<Desk> {
        let (show, input) = win::desk_pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, index, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, index: usize, show: isize, input: isize) -> Result<Desk> {
        let scale = m.scale * st.cfg.general.size.factor();
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let d = Desk {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            index,
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            root,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            wall: None,
            lens: Lens::new(gfx)?,
            cards: vec![],
            leaving: vec![],
            region: vec![],
            bounds: (0, 0, 1, 1),
            held: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(d)
    }
    fn shadow(st: &State) -> f32 {
        st.cfg.look.shadows.factor() * if st.pal.dark { 0.8 } else { 0.45 }
    }
    pub fn windows(&self) -> [isize; 2] {
        [self.show, self.input]
    }
    /// Pixels of the desktop as units of the interface on this screen.
    pub fn point(&self, sx: i32, sy: i32) -> (f32, f32) {
        ((sx - self.m.x) as f32 / self.scale, (sy - self.m.y) as f32 / self.scale)
    }

    /// Glass made as on the bar: of the wallpaper, of what is behind it, or plain.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>) -> Result<()> {
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => Backdrop::Live,
        };
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, Self::shadow(st))?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for (_, s) in &mut self.cards {
            s.redo(&cx, &self.style)?;
        }
        Ok(())
    }

    /// Where each widget is, as the settings have it, kept on the screen.
    fn places(&self, st: &State, screens: usize) -> Vec<(Gadget, Rect)> {
        let sh = &self.gfx.shared;
        let area = area(st, self.ctx);
        let place = |p: &Placed| {
            let size = views::size(st, sh, self.ctx, &What::Desk(p.gadget));
            let at = match self.held {
                Some((g, x, y)) if g == p.gadget => (x, y),
                _ => keep_on((p.x, p.y), size, area),
            };
            (p.gadget, rect(at.0, at.1, size.0, size.1))
        };
        st.cfg.desk.widgets.iter().filter(|p| screen_of(p, screens) == self.index).map(place).collect()
    }

    /// Bring the desktop in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, dirty: u32, screens: usize) -> Result<()> {
        // Most of what happens is none of the desktop's business: a pointer over the bar, a window that opens.
        let wanted: Vec<&Placed> = st.cfg.desk.widgets.iter().filter(|p| screen_of(p, screens) == self.index).collect();
        let mine = wanted.iter().fold(views::topic::DESK, |t, p| t | views::desk::topics(p.gadget));
        let same = self.cards.len() == wanted.len() && wanted.iter().all(|p| self.cards.iter().any(|c| c.0 == p.gadget));
        if dirty & mine == 0 && same && self.held.is_none() {
            return Ok(());
        }
        let places = self.places(st, screens);
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let whole = (self.m.w as f32, self.m.h as f32);
        let mut n = 0;
        while n < self.cards.len() {
            if places.iter().any(|p| p.0 == self.cards[n].0) {
                n += 1;
            } else {
                let (_, s) = self.cards.remove(n);
                s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                self.leaving.push(s);
            }
        }
        for (g, r) in &places {
            let what = What::Desk(*g);
            match self.cards.iter_mut().find(|c| c.0 == *g) {
                // Under the pointer it is where the pointer is, at once.
                Some((_, s)) => s.update(&cx, &what, *r, dirty, if self.held.is_some_and(|h| h.0 == *g) { None } else { motion.panel() })?,
                None => {
                    let s = Surface::new(&cx, &self.style, whole, &what, *r, (0.5, 0.5))?;
                    self.root.Children()?.InsertAtTop(&s.glass.root)?;
                    s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover())?;
                    self.cards.push((*g, s));
                }
            }
        }
        self.mask();
        Ok(())
    }
    /// Take clicks exactly where there is a widget; the rest belongs to the icons of the desktop.
    fn mask(&mut self) {
        let k = self.scale;
        let v: Vec<_> = self
            .cards
            .iter()
            .map(|(_, s)| {
                let r = px(s.rect, k);
                (r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&s.what, s.rect.h) * k) as i32)
            })
            .collect();
        if v != self.region {
            let bounds = smooth_core::layout::input_bounds(&v, self.m.w, self.m.h);
            if bounds != self.bounds {
                win::place(self.input, self.m.x + bounds.0, self.m.y + bounds.1, bounds.2, bounds.3);
                self.bounds = bounds;
            }
            win::region(self.input, (bounds.0, bounds.1), &v);
            self.region = v;
        }
    }
    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        for s in self.cards.iter_mut().map(|c| &mut c.1).chain(&mut self.leaving) {
            if let Some(t) = s.tick(now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        let root = &self.root;
        self.leaving.retain(|s| {
            let keep = s.glass.leaving();
            if !keep {
                let _ = root.Children().and_then(|k| k.Remove(&s.glass.root));
            }
            keep
        });
        next
    }
    /// The widget at a point, and the place of it that can be clicked.
    pub fn hit(&self, x: f32, y: f32) -> Option<(Gadget, Option<Place>)> {
        self.cards.iter().rev().find_map(|(g, s)| {
            let (lx, ly) = s.local(x, y)?;
            Some((*g, s.page.hit(lx, ly)))
        })
    }
    fn rect(&self, g: Gadget) -> Option<Rect> {
        self.cards.iter().find(|c| c.0 == g).map(|c| c.1.rect)
    }
    fn act(&self, g: Gadget, p: Place) -> Option<Act> {
        let s = &self.cards.iter().find(|c| c.0 == g)?.1;
        Some(s.page.spot(p)?.act.clone())
    }
    /// Give way a little under the finger.
    fn press(&self, g: Gadget, down: bool, motion: Motion) {
        if let Some((_, s)) = self.cards.iter().find(|c| c.0 == g) {
            let _ = s.glass.press(down && !motion.reduced, if down { motion.feedback() } else { motion.bounce() });
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

impl App {
    /// Have a desktop of widgets on each screen exactly while there are some to show there.
    pub fn desk_wanted(&mut self) {
        let n = self.screens.len();
        let wanted = |k: usize| self.st.cfg.desk.widgets.iter().any(|p| screen_of(p, n) == k);
        let before = self.desk.len();
        let keep: Vec<bool> = self.desk.iter().map(|d| d.index < n && wanted(d.index)).collect();
        let mut keep = keep.into_iter();
        self.desk.retain(|_| keep.next().unwrap_or(false));
        if self.desk.len() != before {
            self.desk_grab = None;
        }
        for k in 0..n {
            if !wanted(k) || self.desk.iter().any(|d| d.index == k) {
                continue;
            }
            let m = self.screens[k].m.clone();
            let Ok(mut d) = Desk::new(&self.gfx, &self.st, &m, k) else { continue };
            let (solid, wall) = (self.solid(), self.walls.get(&m.id).filter(|_| self.wallpaper_glass()).cloned());
            let _ = d.restyle(&self.st, self.motion, solid, wall.as_ref());
            self.desk.push(d);
        }
    }
    /// Windows came and went: the widgets stay right over the desktop, also when it is in front of all windows.
    pub fn desk_order(&mut self) {
        if self.desk.is_empty() {
            return;
        }
        for d in &self.desk {
            win::lower(&d.windows());
        }
        // Windows says who is in front before it has put the windows in their new order.
        self.after(crate::app::Tick::Desk, 150);
    }
    /// Does the desktop show this one?
    pub fn on_desk(&self, g: Gadget) -> bool {
        !self.desk.is_empty() && self.st.cfg.desk.widgets.iter().any(|p| p.gadget == g)
    }

    /// Put a widget on the desktop where there is room, or take it away. A new one goes to the screen the pointer is on.
    pub fn gadget(&mut self, g: Gadget) {
        if self.st.cfg.desk.widgets.iter().any(|p| p.gadget == g) {
            return self.set(move |c| c.desk.widgets.retain(|p| p.gadget != g));
        }
        let here = self.here();
        let n = self.screens.len();
        let screen = self.screens.iter().position(|s| s.m.id == here).unwrap_or(0);
        let Some(ctx) = self.screens.get(screen).map(|s| s.ctx) else { return };
        let (x, y) = self.room_for(g, screen, ctx, n);
        self.set(move |c| c.desk.widgets.push(Placed { gadget: g, x, y, screen }));
    }
    fn room_for(&self, g: Gadget, screen: usize, ctx: Ctx, n: usize) -> (f32, f32) {
        let size = |g: Gadget| views::size(&self.st, &self.gfx.shared, ctx, &What::Desk(g));
        let all = area(&self.st, ctx);
        let there = self.st.cfg.desk.widgets.iter().filter(|p| screen_of(p, n) == screen && p.gadget != g);
        let taken: Vec<Rect> = there
            .map(|p| {
                let s = size(p.gadget);
                let at = keep_on((p.x, p.y), s, all);
                rect(at.0, at.1, s.0, s.1)
            })
            .collect();
        free_place(&taken, size(g), all.inset(EDGE, EDGE))
    }
    /// Send a widget to the next screen, to a free place there.
    pub fn gadget_to_next_screen(&mut self, g: Gadget) {
        let n = self.screens.len();
        let Some(now) = self.st.cfg.desk.widgets.iter().find(|p| p.gadget == g).map(|p| screen_of(p, n)) else { return };
        if n < 2 {
            return;
        }
        let screen = (now + 1) % n;
        let (x, y) = self.room_for(g, screen, self.screens[screen].ctx, n);
        self.set(move |c| {
            if let Some(p) = c.desk.widgets.iter_mut().find(|p| p.gadget == g) {
                (p.x, p.y, p.screen) = (x, y, screen);
            }
        });
    }

    /// Something happened to one of the windows the widgets take clicks with.
    pub fn desk_input(&mut self, k: usize, e: Ev) {
        let n = self.screens.len();
        let Some(d) = self.desk.get_mut(k) else { return };
        match e {
            Ev::Press(h, button, sx, sy) => {
                if self.shown.menu.is_some() {
                    // The menu was in the way: this click only closes it.
                    return self.close_menu();
                }
                let (x, y) = d.point(sx, sy);
                let Some((gadget, place)) = d.hit(x, y) else { return };
                let Some(r) = d.rect(gadget) else { return };
                win::capture(Some(h));
                d.press(gadget, true, self.motion);
                self.desk_grab = Some(Grab { gadget, place, button, from: (x, y), was: (r.x, r.y), moved: false });
            }
            Ev::Move(_, sx, sy) => {
                let Some(grab) = self.desk_grab.as_mut().filter(|g| g.button == Button::Left) else { return };
                let (x, y) = d.point(sx, sy);
                if !grab.moved && (x - grab.from.0).hypot(y - grab.from.1) < DRAG {
                    return;
                }
                if !grab.moved {
                    grab.moved = true;
                    d.press(grab.gadget, false, self.motion);
                }
                d.held = Some((grab.gadget, grab.was.0 + x - grab.from.0, grab.was.1 + y - grab.from.1));
                let _ = d.refresh(&self.st, self.motion, 0, n);
            }
            Ev::Release(_, button, sx, sy) => {
                let Some(grab) = self.desk_grab.take() else { return };
                win::capture(None);
                d.press(grab.gadget, false, self.motion);
                let held = d.held.take();
                let (x, y) = d.point(sx, sy);
                let (g, monitor) = (grab.gadget, d.m.id);
                if grab.button != button {
                    self.dirty |= views::topic::DESK;
                } else if let Some((_, nx, ny)) = held {
                    // Where it was let go is where it lives, on a grid so that they line up; `refresh` keeps it on the screen.
                    let (nx, ny) = smooth_core::layout::on_grid((nx, ny));
                    self.set(move |c| {
                        if let Some(p) = c.desk.widgets.iter_mut().find(|p| p.gadget == g) {
                            (p.x, p.y) = (nx, ny);
                        }
                    });
                    self.dirty |= views::topic::DESK;
                } else if button == Button::Right {
                    self.open_menu(What::Menu(Menu::Desk(g)), monitor, x, y);
                } else if button == Button::Left && d.hit(x, y) == Some((g, grab.place)) {
                    let from = d.rect(g).unwrap_or_default();
                    if let Some(act) = grab.place.and_then(|p| d.act(g, p)) {
                        self.act(act, At { monitor, slot: Slot::Pop, from, x, y });
                    }
                }
            }
            _ => {}
        }
    }
    /// The pointer was taken away in the middle of a move: the widget goes back.
    pub fn desk_let_go(&mut self) {
        if self.desk_grab.take().is_some() {
            for d in &mut self.desk {
                d.held = None;
            }
            self.dirty |= views::topic::DESK;
        }
    }
}
