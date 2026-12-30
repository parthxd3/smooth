//! Where the islands go: side by side, the whole row in the middle of the screen.

use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x -= gap + p.w;
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Where a new widget of that size goes on the desktop: down the right side, then in columns to the left of
/// it, at the first place where nothing is yet. With a full desktop it is the first place of all.
pub fn free_place(taken: &[Rect], size: (f32, f32), area: Rect) -> (f32, f32) {
    const GAP: f32 = 16.0;
    let apart = |a: Rect, b: &Rect| a.x >= b.right() + GAP - 0.5 || b.x >= a.right() + GAP - 0.5 || a.y >= b.bottom() + GAP - 0.5 || b.y >= a.bottom() + GAP - 0.5;
    let first = (area.right() - size.0, area.y);
    let mut x = first.0;
    while x >= area.x {
        // Under each widget of this column is the next place to try.
        let mut tops: Vec<f32> = taken.iter().filter(|t| t.x < x + size.0 + GAP && t.right() + GAP > x).map(|t| t.bottom() + GAP).collect();
        tops.push(area.y);
        tops.sort_by(f32::total_cmp);
        for y in tops {
            let here = rect(x, y, size.0, size.1);
            if here.bottom() <= area.bottom() && taken.iter().all(|t| apart(here, t)) {
                return (x.round(), y.round());
            }
        }
        // As far to the left as the widest of what is in the way here.
        x = taken.iter().filter(|t| t.x < x + size.0 + GAP && t.right() + GAP > x).map(|t| t.x).fold(x, f32::min) - size.0 - GAP;
    }
    (first.0.max(area.x).round(), first.1.round())
}
/// The first line of what a command said that says something, without what cannot be shown, and no longer than `most` letters.
pub fn first_line(said: &str, most: usize) -> String {
    let line = said.lines().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("");
    let clean: String = line.chars().filter(|c| !c.is_control()).collect();
    if clean.chars().count() <= most {
        clean
    } else {
        clean.chars().take(most.saturating_sub(1)).collect::<String>().trim_end().to_string() + "…"
    }
}
/// Which remembered place each open window gets: the windows of an app take its places in the order they are
/// listed, and what was not open then, or is one too many now, stays where it is. Returns window and place.
pub fn places_again(saved: &[String], open: &[(isize, String)]) -> Vec<(isize, usize)> {
    let mut used = vec![false; saved.len()];
    let mut out = vec![];
    for (window, app) in open {
        if let Some(k) = (0..saved.len()).find(|k| !used[*k] && saved[*k] == *app) {
            used[k] = true;
            out.push((*window, k));
        }
    }
    out
}
/// Which corner of a screen of this size a point is in, if any: 0 top left, 1 top right, 2 bottom left, 3 bottom right.
pub fn corner_at(x: f32, y: f32, w: f32, h: f32) -> Option<usize> {
    const NEAR: f32 = 2.0;
    let (left, right, top, bottom) = (x < NEAR, x >= w - NEAR, y < NEAR, y >= h - NEAR);
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(0),
        (_, true, true, _) => Some(1),
        (true, _, _, true) => Some(2),
        (_, true, _, true) => Some(3),
        _ => None,
    }
}
/// Widgets are put down on a grid, so that their edges meet without measuring by eye.
pub fn on_grid(at: (f32, f32)) -> (f32, f32) {
    const GRID: f32 = 8.0;
    ((at.0 / GRID).round() * GRID, (at.1 / GRID).round() * GRID)
}
/// A widget dropped half off the screen comes back onto it, as far as it fits.
pub fn keep_on(at: (f32, f32), size: (f32, f32), area: Rect) -> (f32, f32) {
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    (within(at.0, area.x, area.right() - size.0), within(at.1, area.y, area.bottom() - size.1))
}

/// A place on the screen a window can be sent to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snap {
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    ThirdLeft,
    ThirdMiddle,
    ThirdRight,
    TwoThirdsLeft,
    TwoThirdsRight,
    Centre,
}
impl Snap {
    /// The ones Win+Alt and a digit lead to, from 1 to 9 and then 0. The halves have Win and an arrow already.
    pub const KEYS: [Snap; 10] =
        [Snap::ThirdLeft, Snap::ThirdMiddle, Snap::ThirdRight, Snap::TopLeft, Snap::TopRight, Snap::BottomLeft, Snap::BottomRight, Snap::TwoThirdsLeft, Snap::TwoThirdsRight, Snap::Centre];
}
/// Which sides of a window follow the pointer: -1 the left or upper one, 1 the right or lower one, 0 neither.
pub type Grip = (i8, i8);
/// The sides next to that point. In the very middle it is the nearest corner.
pub fn grip(r: Rect, (x, y): (f32, f32)) -> Grip {
    let third = |p: f32, from: f32, len: f32| {
        if p < from + len / 3.0 {
            -1
        } else if p > from + len * 2.0 / 3.0 {
            1
        } else {
            0
        }
    };
    let half = |p: f32, from: f32, len: f32| if p < from + len / 2.0 { -1 } else { 1 };
    match (third(x, r.x, r.w), third(y, r.y, r.h)) {
        (0, 0) => (half(x, r.x, r.w), half(y, r.y, r.h)),
        g => g,
    }
}
/// The window after the pointer has gone that far. The sides across from the ones that move stay where they are.
pub fn pull(r: Rect, g: Grip, (dx, dy): (f32, f32), least: (f32, f32)) -> Rect {
    let one = |from: f32, len: f32, side: i8, d: f32, least: f32| {
        // One that is smaller already may stay so.
        let least = least.min(len);
        match side {
            0 => (from, len),
            1 => (from, (len + d).max(least)),
            _ => {
                let new = (len - d).max(least);
                (from + len - new, new)
            }
        }
    };
    let ((x, w), (y, h)) = (one(r.x, r.w, g.0, dx, least.0), one(r.y, r.h, g.1, dy, least.1));
    rect(x, y, w, h)
}
/// Where a window goes that is let go of at the edge of a screen: a half, or all of it at the top.
pub fn at_the_edge(screen: Rect, (x, y): (f32, f32)) -> Option<Option<Snap>> {
    const NEAR: f32 = 3.0;
    if y < screen.y + NEAR {
        Some(None)
    } else if x < screen.x + NEAR {
        Some(Some(Snap::Left))
    } else if x >= screen.right() - NEAR {
        Some(Some(Snap::Right))
    } else {
        None
    }
}
/// The part of `work` that place takes. The parts of a row or column meet without a gap and fill it, whatever is left over by the division.
pub fn snap(work: Rect, s: Snap) -> Rect {
    // From `a` to `b` of `n` equal parts of a length.
    let part = |from: f32, len: f32, a: f32, b: f32, n: f32| {
        let (x0, x1) = ((from + len * a / n).round(), (from + len * b / n).round());
        (x0, x1 - x0)
    };
    let (x, w) = match s {
        Snap::Left | Snap::TopLeft | Snap::BottomLeft => part(work.x, work.w, 0.0, 1.0, 2.0),
        Snap::Right | Snap::TopRight | Snap::BottomRight => part(work.x, work.w, 1.0, 2.0, 2.0),
        Snap::ThirdLeft => part(work.x, work.w, 0.0, 1.0, 3.0),
        Snap::ThirdMiddle => part(work.x, work.w, 1.0, 2.0, 3.0),
        Snap::ThirdRight => part(work.x, work.w, 2.0, 3.0, 3.0),
        Snap::TwoThirdsLeft => part(work.x, work.w, 0.0, 2.0, 3.0),
        Snap::TwoThirdsRight => part(work.x, work.w, 1.0, 3.0, 3.0),
        Snap::Centre => part(work.x, work.w, 1.0, 5.0, 6.0),
    };
    let (y, h) = match s {
        Snap::TopLeft | Snap::TopRight => part(work.y, work.h, 0.0, 1.0, 2.0),
        Snap::BottomLeft | Snap::BottomRight => part(work.y, work.h, 1.0, 2.0, 2.0),
        Snap::Centre => part(work.y, work.h, 1.0, 9.0, 10.0),
        _ => (work.y, work.h),
    };
    rect(x, y, w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_is_pulled_by_what_is_next_to_the_pointer() {
        let r = rect(100.0, 100.0, 300.0, 300.0);
        assert_eq!(grip(r, (110.0, 390.0)), (-1, 1));
        assert_eq!(grip(r, (250.0, 110.0)), (0, -1));
        assert_eq!(grip(r, (390.0, 250.0)), (1, 0));
        // The middle has no side of its own.
        assert_eq!(grip(r, (240.0, 260.0)), (-1, 1));
        let least = (180.0, 90.0);
        assert_eq!(pull(r, (1, 1), (50.0, -20.0), least), rect(100.0, 100.0, 350.0, 280.0));
        assert_eq!(pull(r, (-1, 0), (50.0, 70.0), least), rect(150.0, 100.0, 250.0, 300.0));
        // Too far: the side across stays where it is.
        assert_eq!(pull(r, (-1, -1), (900.0, 900.0), least), rect(220.0, 310.0, 180.0, 90.0));
        assert_eq!(pull(rect(0.0, 0.0, 50.0, 40.0), (1, 1), (-30.0, 10.0), least), rect(0.0, 0.0, 50.0, 50.0));
    }
    #[test]
    fn edges_of_the_screen_take_a_window() {
        let s = rect(1920.0, 0.0, 1920.0, 1080.0);
        assert_eq!(at_the_edge(s, (2500.0, 0.0)), Some(None));
        assert_eq!(at_the_edge(s, (1921.0, 500.0)), Some(Some(Snap::Left)));
        assert_eq!(at_the_edge(s, (3839.0, 500.0)), Some(Some(Snap::Right)));
        assert_eq!(at_the_edge(s, (2500.0, 1079.0)), None);
    }
    #[test]
    fn widgets_find_a_free_place_on_the_desktop() {
        let area = rect(24.0, 24.0, 1872.0, 960.0);
        let size = (300.0, 200.0);
        let mut taken: Vec<Rect> = vec![];
        let mut seen = vec![];
        for _ in 0..9 {
            let (x, y) = free_place(&taken, size, area);
            let here = rect(x, y, size.0, size.1);
            assert!(here.x >= area.x && here.right() <= area.right() && here.y >= area.y && here.bottom() <= area.bottom(), "{here:?}");
            assert!(taken.iter().all(|t| here.x >= t.right() + 15.0 || t.x >= here.right() + 15.0 || here.y >= t.bottom() + 15.0 || t.y >= here.bottom() + 15.0), "{here:?} over {taken:?}");
            taken.push(here);
            seen.push((x, y));
        }
        // Four fit under each other, then the next column begins.
        assert_eq!(&seen[..5], [(1596.0, 24.0), (1596.0, 240.0), (1596.0, 456.0), (1596.0, 672.0), (1280.0, 24.0)]);
        // A gap that somebody left is used again.
        taken.remove(1);
        assert_eq!(free_place(&taken, size, area), (1596.0, 240.0));
        // Something wide on the right pushes the next column further.
        assert_eq!(free_place(&[rect(1300.0, 24.0, 596.0, 960.0)], size, area), (984.0, 24.0));
        // Nowhere to go: the first place, on the screen whatever happens.
        assert_eq!(free_place(&[area], size, area), (1596.0, 24.0));
        assert_eq!(free_place(&[], (4000.0, 200.0), area), (24.0, 24.0));
    }
    #[test]
    fn a_command_says_one_line() {
        assert_eq!(first_line("\r\n  12 °C \r\nand more\r\n", 60), "12 °C");
        assert_eq!(first_line("", 60), "");
        assert_eq!(first_line("a\u{7}b\tc", 60), "abc");
        assert_eq!(first_line("one two three four", 8), "one two…");
    }
    #[test]
    fn windows_get_their_places_back() {
        let saved: Vec<String> = ["edit", "browser", "edit", "mail"].map(String::from).to_vec();
        let open = [(10, "browser".to_string()), (11, "edit".to_string()), (12, "term".to_string()), (13, "edit".to_string()), (14, "edit".to_string())];
        // The third editor was not there when the places were remembered, and the mail is closed.
        assert_eq!(places_again(&saved, &open), [(10, 1), (11, 0), (13, 2)]);
        assert!(places_again(&[], &open).is_empty());
    }
    #[test]
    fn the_corners_of_a_screen() {
        let at = |x, y| corner_at(x, y, 1920.0, 1080.0);
        assert_eq!([at(0.0, 0.0), at(1919.0, 1.0), at(1.0, 1079.0), at(1919.5, 1079.5)], [Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!([at(960.0, 0.0), at(0.0, 500.0), at(3.0, 3.0), at(1916.0, 1079.0)], [None; 4]);
    }
    #[test]
    fn widgets_are_put_down_on_a_grid() {
        assert_eq!(on_grid((101.0, 203.9)), (104.0, 200.0));
        assert_eq!(on_grid((-3.0, 4.0)), (0.0, 8.0));
        assert_eq!(on_grid((640.0, 16.0)), (640.0, 16.0));
    }
    #[test]
    fn a_widget_stays_on_the_screen() {
        let area = rect(0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(keep_on((100.4, 200.6), (300.0, 200.0), area), (100.0, 201.0));
        assert_eq!(keep_on((-50.0, 2000.0), (300.0, 200.0), area), (0.0, 880.0));
        assert_eq!(keep_on((1800.0, -9.0), (300.0, 200.0), area), (1620.0, 0.0));
        // Larger than the screen: its top left corner is what stays.
        assert_eq!(keep_on((500.0, 500.0), (3000.0, 200.0), area), (0.0, 500.0));
    }
    #[test]
    fn snapped_windows_fill_the_screen_between_them() {
        // A width that neither two nor three divide, beside a bar at the bottom.
        let work = rect(1920.0, 0.0, 2561.0, 1391.0);
        for row in [&[Snap::Left, Snap::Right][..], &[Snap::ThirdLeft, Snap::ThirdMiddle, Snap::ThirdRight], &[Snap::TwoThirdsLeft, Snap::ThirdRight], &[Snap::ThirdLeft, Snap::TwoThirdsRight]] {
            let parts: Vec<Rect> = row.iter().map(|s| snap(work, *s)).collect();
            assert_eq!(parts[0].x, work.x);
            assert_eq!(parts.last().unwrap().right(), work.right());
            assert!(parts.windows(2).all(|p| p[0].right() == p[1].x), "{row:?}");
            assert!(parts.iter().all(|p| p.y == work.y && p.h == work.h));
        }
        let (a, b) = (snap(work, Snap::TopRight), snap(work, Snap::BottomRight));
        assert_eq!((a.y, a.bottom(), b.bottom(), a.x, a.right()), (0.0, b.y, 1391.0, snap(work, Snap::Right).x, work.right()));
        let c = snap(work, Snap::Centre);
        assert!(c.x > work.x && c.right() < work.right() && c.y > work.y && c.bottom() < work.bottom());
        assert_eq!(Snap::KEYS.len(), 10);
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
