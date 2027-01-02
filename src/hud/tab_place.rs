//! The Place tab: where the overlay sits, in three steps. 1 the layout
//! (vertical, horizontal, split); 2 where, on a picture of the screen drawn
//! to its real shape, with your overlay on it to drag (or a circle to click);
//! 3 the sections' order, a list to drag. Fine tuning and the extra panels
//! sit below.

use super::*;
use std::sync::Mutex;

/// One item in the order list: a section (GROUPS index), the frame time
/// graph, or Game settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Sec {
    G(u8),
    Graph,
    Game,
}

/// The order list as the overlay draws it: the sections in their order, the
/// graph after the section it follows, Game settings after its own.
pub(super) fn sec_list(st: &Settings) -> Vec<Sec> {
    let mut v: Vec<Sec> = Vec::new();
    let graph_after = st.ftg_slot.clamp(0, 6); // 0 first, g + 1 after g
    let game_after = st.gs_slot.clamp(0, 7); // 0 first, g + 1 after g, 7 last
    if graph_after == 0 {
        v.push(Sec::Graph);
    }
    if game_after == 0 {
        v.push(Sec::Game);
    }
    for &g in &st.sec_order {
        // Cooling joined System in 1.0.5: its old place only carries what follows it
        if g != 4 {
            v.push(Sec::G(g));
        }
        if graph_after == g as i32 + 1 {
            v.push(Sec::Graph);
        }
        if game_after == g as i32 + 1 {
            v.push(Sec::Game);
        }
    }
    if game_after == 7 {
        v.push(Sec::Game);
    }
    v
}

/// Settings from an order list: the sections' order, and what the graph and
/// Game settings follow.
pub(super) fn apply_list(s: &mut Settings, list: &[Sec]) {
    let mut groups: Vec<u8> = list.iter().filter_map(|x| if let Sec::G(g) = x { Some(*g) } else { None }).collect();
    // (Cooling, no longer listed, keeps a place at the end)
    if !groups.contains(&4) {
        groups.push(4);
    }
    if groups.len() == 6 {
        s.sec_order.copy_from_slice(&groups);
    }
    let after = |who: Sec| -> i32 {
        let at = list.iter().position(|x| *x == who).unwrap_or(0);
        list[..at].iter().rev().find_map(|x| if let Sec::G(g) = x { Some(*g as i32 + 1) } else { None }).unwrap_or(0)
    };
    s.ftg_slot = after(Sec::Graph);
    s.gs_slot = if list.last() == Some(&Sec::Game) { 7 } else { after(Sec::Game) };
    // (the frame panel's old place, kept for older versions)
    s.frame_slot = (s.sec_order.iter().position(|&g| g == 0).unwrap_or(0) as i32).min(5);
}

const SEC_NAMES: [&str; 6] = ["FRAME TIMING", "GPU", "CPU", "SYSTEM", "COOLING", "SSD"];

fn sec_name(x: Sec) -> &'static str {
    match x {
        Sec::G(g) => SEC_NAMES[(g as usize).min(5)],
        Sec::Graph => "FRAME TIME GRAPH",
        Sec::Game => "GAME SETTINGS",
    }
}

/// A dashed outline.
fn dashed(p: &mut P, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
    let (dl, gl): (f64, f64) = (6.0, 4.0);
    let mut t = 0.0;
    while t < w {
        let l = dl.min(w - t);
        p.fill(x + t, y, l, 1.0, rgb);
        p.fill(x + t, y + h - 1.0, l, 1.0, rgb);
        t += dl + gl;
    }
    let mut t = 0.0;
    while t < h {
        let l = dl.min(h - t);
        p.fill(x, y + t, 1.0, l, rgb);
        p.fill(x + w - 1.0, y + t, 1.0, l, rgb);
        t += dl + gl;
    }
}

/// The grip: two columns of three small dots.
fn grip(p: &mut P, x: f64, y: f64, h: f64, rgb: u32) {
    for c in 0..2 {
        for r in 0..3 {
            p.fill(x + c as f64 * 5.0, y + h / 2.0 - 6.0 + r as f64 * 5.0, 2.5, 2.5, rgb);
        }
    }
}

/// Something being dragged: the overlay (0), a section's chip in Split (1,
/// its GROUPS index or 6 for Game settings) or a row of the order list (2).
/// Positions in window pixels.
#[derive(Clone, Copy)]
pub(super) struct PDrag {
    pub what: u8,
    pub id: u8,
    pub x0: i32,
    pub y0: i32,
    pub x: i32,
    pub y: i32,
}

impl PDrag {
    pub fn moved(&self) -> bool {
        (self.x - self.x0).abs() + (self.y - self.y0).abs() > 5
    }
}

pub(super) static PDRAG: Mutex<Option<PDrag>> = Mutex::new(None);

/// Drawing mid-drag: 0 everything; 1 the still picture (without what
/// moves); 2 only what moves, over that picture.
static MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// The still picture of the window kept when a drag began: (width, height, pixels).
static BACKDROP: Mutex<Option<(i32, i32, Vec<u32>)>> = Mutex::new(None);

static TIMES: Mutex<String> = Mutex::new(String::new());

/// (testing: where a drag frame's time went)
pub(super) fn timing() -> String {
    TIMES.lock().unwrap().clone()
}

pub(super) fn mode() -> u8 {
    MODE.load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn set_mode(m: u8) {
    MODE.store(m, std::sync::atomic::Ordering::Relaxed);
}

/// Something is being dragged (past the few pixels that make it a drag).
pub(super) fn dragging() -> bool {
    PDRAG.lock().unwrap().map_or(false, |d| d.moved())
}

pub(super) fn keep_backdrop(cv: &Canvas) {
    *BACKDROP.lock().unwrap() = Some((cv.w, cv.h, cv.px.clone()));
}

pub(super) fn drop_backdrop() {
    *BACKDROP.lock().unwrap() = None;
    DIRTY.lock().unwrap().clear();
    set_mode(0);
}

/// The areas drawn over the still picture last time (window pixels): only
/// these are put back before the next move, not the whole window.
static DIRTY: Mutex<Vec<(i32, i32, i32, i32)>> = Mutex::new(Vec::new());

/// Note an area drawn over the still picture (in tab units).
fn dirty(p: &P, x: f64, y: f64, w: f64, h: f64) {
    let k = p.k;
    DIRTY.lock().unwrap().push((((x - 4.0) * k).floor() as i32, ((y - 4.0) * k).floor() as i32,
                                ((w + 8.0) * k).ceil() as i32, ((h + 8.0) * k).ceil() as i32));
}

/// The kept picture back into the window's canvas: only where things moved
/// last time (all of it for a new canvas). False: none kept, or another size.
pub(super) fn paint_backdrop(cv: &mut Canvas, fresh: bool) -> bool {
    let g = BACKDROP.lock().unwrap();
    let Some((w, h, px)) = g.as_ref() else { return false };
    if *w != cv.w || *h != cv.h || px.len() != cv.px.len() {
        return false;
    }
    let mut d = DIRTY.lock().unwrap();
    if fresh {
        cv.px.copy_from_slice(px);
    } else {
        for &(x, y, rw, rh) in d.iter() {
            let (x0, x1) = (x.max(0), (x + rw).min(*w));
            if x1 <= x0 {
                continue;
            }
            for yy in y.max(0)..(y + rh).min(*h) {
                let a = (yy * w + x0) as usize;
                let b = (yy * w + x1) as usize;
                cv.px[a..b].copy_from_slice(&px[a..b]);
            }
        }
    }
    d.clear();
    true
}

/// Where things were drawn last: the spots' centres, the order rows (top,
/// height), the window's scale and the screen picture.
#[derive(Default)]
struct Geom {
    spots: [(f64, f64); 9],
    rows: Vec<(f64, f64)>,
    k: f64,
    /// the screen picture (x, y, w, h): its nine zones are the drop targets
    pic: (f64, f64, f64, f64),
}

impl Geom {
    fn zone(&self, x: f64, y: f64) -> i32 {
        zone_of(self.pic, x, y)
    }
}

/// The zone (spot) a point is in: the picture in thirds, so anywhere near
/// counts; outside the picture, the nearest zone.
fn zone_of(pic: (f64, f64, f64, f64), x: f64, y: f64) -> i32 {
    let (px, py, pw, ph) = pic;
    let c = (((x - px) / (pw / 3.0).max(1.0)).floor() as i32).clamp(0, 2);
    let r = (((y - py) / (ph / 3.0).max(1.0)).floor() as i32).clamp(0, 2);
    r * 3 + c
}

static GEOM: Mutex<Option<Geom>> = Mutex::new(None);
/// Fine tuning open or closed: open to start, then as you left it (an app
/// setting, not a game profile's).
pub(super) fn toggle_fine() {
    let was = settings::TAB_EDITS.swap(false, std::sync::atomic::Ordering::Relaxed);
    settings::update(|s| s.place_fine = !s.place_fine);
    settings::TAB_EDITS.store(was, std::sync::atomic::Ordering::Relaxed);
}

/// What a click picked on the picture, for the arrow keys: the overlay (0)
/// or a Split chip (1, its id).
static SEL: Mutex<Option<(u8, u8)>> = Mutex::new(None);

/// A click on the overlay or a chip (no drag): select it for the arrow keys.
pub(super) fn select(d: PDrag) {
    if d.what < 2 {
        *SEL.lock().unwrap() = Some((d.what, d.id));
    }
}

pub(super) fn deselect() -> bool {
    SEL.lock().unwrap().take().is_some()
}

/// One spot left, right, up or down from another (staying on the screen).
fn moved_spot(v: i32, dx: i32, dy: i32) -> i32 {
    let (c, r) = ((v % 3 + dx).clamp(0, 2), (v / 3 + dy).clamp(0, 2));
    r * 3 + c
}

/// The arrow keys: what's selected one spot left, right, up or down.
pub(super) fn step(dx: i32, dy: i32) -> bool {
    let Some((what, id)) = *SEL.lock().unwrap() else { return false };
    match (what, id) {
        (0, _) => settings::update(|s| s.place = moved_spot(s.place.clamp(0, 8), dx, dy)),
        (_, 6) => settings::update(|s| s.gs_spot = moved_spot(s.gs_spot.clamp(0, 8), dx, dy)),
        (_, i) => settings::update(|s| {
            let g = (i as usize).min(5);
            s.split_at[g] = moved_spot(s.split_at[g].clamp(0, 8), dx, dy);
        }),
    }
    true
}

/// A drag let go: the overlay or a section to the zone it was dropped in, a
/// row to where it was dropped.
pub(super) fn drop_drag(d: PDrag) {
    let g = GEOM.lock().unwrap();
    let Some(g) = g.as_ref() else { return };
    let (x, y) = (d.x as f64 / g.k, d.y as f64 / g.k);
    match d.what {
        0 | 1 => {
            let spot = g.zone(x, y);
            *SEL.lock().unwrap() = Some((d.what, d.id));
            match (d.what, d.id) {
                (0, _) => settings::update(|s| s.place = spot),
                (_, 6) => settings::update(|s| s.gs_spot = spot),
                (_, id) => settings::update(|s| s.split_at[(id as usize).min(5)] = spot),
            }
        }
        _ => {
            let from = d.id as usize;
            // the drop: before the first row whose middle is below the mouse
            let to = g.rows.iter().enumerate().filter(|(i, _)| *i != from)
                .filter(|(_, r)| r.0 + r.1 / 2.0 < y).count();
            settings::update(|s| {
                let mut list = sec_list(s);
                if from < list.len() {
                    let item = list.remove(from);
                    list.insert(to.min(list.len()), item);
                    apply_list(s, &list);
                }
            });
        }
    }
}

thread_local! {
    /// The overlay drawn for the screen picture: (when, key, picture width, parts).
    static PICS: std::cell::RefCell<Option<(std::time::Instant, String, i32, std::rc::Rc<Vec<(i32, Canvas)>>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The overlay's parts for the picture, at the screen's own proportion
/// (redrawn each second, or when the settings change).
fn pics(st: &Settings, f: f64, pw: i32) -> std::rc::Rc<Vec<(i32, Canvas)>> {
    let key = format!("{}|{}|{}|{:?}|{:?}|{}|{}|{}|{}|{}|{}", st.place, st.split, st.horizontal, st.split_at, st.sec_order,
                      st.gs_slot, st.gs_spot, st.style_all, st.scale, st.ftg_slot, st.gs_show);
    PICS.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((t, k, w, v)) = c.as_ref() {
            // (kept as it is through a drag)
            if *k == key && *w == pw && (t.elapsed().as_millis() < 1000 || dragging()) {
                return v.clone();
            }
        }
        let parts: Vec<(i32, Canvas)> = crate::overlay::preview_parts(st).into_iter()
            .filter(|(_, c)| c.w >= 4 && c.h >= 4)
            .map(|(s, c)| (s, c.scaled(((c.w as f64 * f) as i32).max(2), ((c.h as f64 * f) as i32).max(2))))
            .collect();
        let v = std::rc::Rc::new(parts);
        *c = Some((std::time::Instant::now(), key, pw, v.clone()));
        v
    })
}

pub(super) fn tab_place(p: &mut P, st: &Settings, ed: &Editing) {
    let _ = ed;
    let drag = *PDRAG.lock().unwrap();
    let k = p.k;
    // (mid-drag: 1 draws the still parts, 2 only what moves)
    let md = mode();
    let still = md != 2;
    let moving = md != 1;
    let tt = std::time::Instant::now();
    let mut times = String::new();
    let mark = |n: &str, times: &mut String| times.push_str(&format!("{n} {:.2} ", tt.elapsed().as_secs_f64() * 1000.0));
    let mut geom = Geom { k, ..Default::default() };
    // ---- 2 · where: the screen, to its real shape ----
    let scrs = crate::overlay::screens();
    let cur = crate::overlay::chosen_screen(st).min(scrs.len().saturating_sub(1));
    let (sw, sh) = match scrs.get(cur) {
        Some((_, r)) => (((r.right - r.left).max(1)) as f64, ((r.bottom - r.top).max(1)) as f64),
        None => unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) },
    };
    // (screens come in real pixels: FrameLens follows each screen's own
    // scaling; the overlay on the chosen screen is drawn at that screen's)
    let d = crate::overlay::screen_scale(st);
    if still {
        p.text(32.0, 112.0, 60.0, 18.0, "2 \u{b7} WHERE", Face::Bold, 12.0, lime(), LEFT);
        let hint = if st.split { "Drag each section to its spot, or pick one and click a circle" } else { "Drag the overlay to a spot, or click a circle" };
        p.text(112.0, 112.0, 520.0, 18.0, hint, Face::Medium, 12.0, MUTED, LEFT);
    }
    // the room for it: as big as fits without stretching (16:9, 21:9, 32:9,
    // 4:3 or a screen on its side)
    let (ax, ay, aw, ah) = (32.0, 146.0, 1052.0, 640.0);
    let sc = ((aw - 20.0) / sw).min((ah - 20.0) / sh);
    let (pw, ph) = (sw * sc, sh * sc);
    let (px, py) = (ax + (aw - pw) / 2.0, ay + 10.0);
    if still {
    p.fill(px - 10.0, py - 10.0, pw + 20.0, ph + 20.0, 0x1A2028);
    p.scene(px, py, pw, ph);
    // the screen it's on, on the picture's top edge
    let which = if cur == 0 { "MAIN SCREEN".to_string() } else { format!("SCREEN {}", cur + 1) };
    let label = format!("{which} \u{b7} {:.0} \u{d7} {:.0}", sw, sh);
    let lw = p.width(&label, Face::Bold, 11.5) + 24.0;
    let (tx, ty) = (px + pw / 2.0 - lw / 2.0, py - 22.0);
    p.fill(tx, ty, lw, 24.0, lime());
    p.text(tx, ty, lw, 24.0, &label, Face::Bold, 11.5, ink(), CENTRE);
    let n = scrs.len() as i32;
    if n > 1 {
        p.button(tx - 30.0, ty, 26.0, 24.0, "\u{2039}", false, 13.0, Act::ShowScreen((cur as i32 - 1).rem_euclid(n)));
        p.button(tx + lw + 4.0, ty, 26.0, 24.0, "\u{203a}", false, 13.0, Act::ShowScreen((cur as i32 + 1).rem_euclid(n)));
        if cur > 0 {
            let mut bx = tx + lw + 40.0;
            for (i, nm) in ["AS SET", "LARGER", "LARGEST"].iter().enumerate() {
                let bw = p.width(nm, Face::Semi, 10.0) + 14.0;
                p.button(bx, ty, bw, 24.0, nm, st.show_size == i as i32, 10.0, Act::ShowSize(i as i32));
                bx += bw + 4.0;
            }
        }
    }
    }
    // the nine spots
    let pad = 14.0;
    let (cw, chh) = ((pw - 2.0 * pad) / 3.0, (ph - 2.0 * pad) / 3.0);
    for i in 0..9 {
        let (c, r) = ((i % 3) as f64, (i / 3) as f64);
        let (x0, y0) = (px + pad + c * cw, py + pad + r * chh);
        let cx = match i % 3 { 0 => x0 + 24.0, 1 => x0 + cw / 2.0, _ => x0 + cw - 24.0 };
        let cy = match i / 3 { 0 => y0 + 24.0, 1 => y0 + chh / 2.0, _ => y0 + chh - 24.0 };
        geom.spots[i] = (cx, cy);
    }
    geom.pic = (px, py, pw, ph);
    mark("geom", &mut times);
    // the spot a drag would land on: the zone the mouse is in
    let near = drag.filter(|d| d.what < 2 && d.moved()).map(|d| geom.zone(d.x as f64 / k, d.y as f64 / k) as usize);
    // what's at each spot (Split: the sections there)
    let gs_any = st.gs_on.iter().any(|o| *o) && st.gs_show;
    let used: Vec<bool> = (0..9).map(|i| if st.split {
        (0..6).any(|g| st.split_at[g] == i as i32) || (gs_any && st.gs_spot == i as i32)
    } else { st.place == i as i32 }).collect();
    // while dragging: the nine zones, named, the one under the mouse lit
    // (the dim zones go in the still picture once; each move only lights one)
    if let Some(hot) = near {
        for i in 0..9usize {
            let lit = i == hot && md == 2;
            if !(if md == 2 { lit } else { true }) {
                continue;
            }
            let (zx, zy) = (px + (i % 3) as f64 * pw / 3.0, py + (i / 3) as f64 * ph / 3.0);
            let (zw, zh) = (pw / 3.0, ph / 3.0);
            if lit {
                // (an outline, no wash: cheap to draw on every move)
                p.outline(zx + 3.0, zy + 3.0, zw - 6.0, zh - 6.0, 3.0, lime());
                dirty(p, zx, zy, zw, 8.0);
                dirty(p, zx, zy + zh - 8.0, zw, 8.0);
                dirty(p, zx, zy, 8.0, zh);
                dirty(p, zx + zw - 8.0, zy, 8.0, zh);
            } else {
                p.fill_a(zx + 3.0, zy + 3.0, zw - 6.0, zh - 6.0, INK, 0.25);
                dashed(p, zx + 3.0, zy + 3.0, zw - 6.0, zh - 6.0, 0x8C96A0);
            }
            let name = PLACES[i].to_uppercase();
            let nw = p.width(&name, Face::Bold, 10.5) + 14.0;
            let (lx, ly) = (zx + zw / 2.0 - nw / 2.0, zy + zh / 2.0 - 10.0);
            if lit {
                dirty(p, lx, ly, nw, 20.0);
            }
            p.fill_a(lx, ly, nw, 20.0, if lit { lime() } else { INK }, if lit { 1.0 } else { 0.7 });
            p.text(lx, ly, nw, 20.0, &name, Face::Bold, 10.5, if lit { ink() } else { TEXT }, CENTRE);
        }
    }
    mark("zones", &mut times);
    let f = p.s(pw) as f64 / sw.max(1.0);
    if !st.split {
        // your overlay, drawn as it is, at its spot (or under the mouse)
        let list = pics(st, f, p.s(pw));
        if let Some((spot, c)) = list.first() {
            let spot = (*spot).clamp(0, 8);
            let m = (st.gap.max(0) as f64 * d * f).round() as i32;
            let (pxs, pys, pws, phs) = (p.s(px), p.s(py), p.s(pw), p.s(ph));
            let at = |sp: i32| -> (i32, i32) {
                (match sp % 3 { 0 => m, 1 => (pws - c.w) / 2, _ => pws - c.w - m },
                 match sp / 3 { 0 => m, 1 => (phs - c.h) / 2, _ => phs - c.h - m })
            };
            let (mut ox, mut oy) = at(spot);
            let dragging = drag.filter(|d| d.what == 0 && d.moved());
            // (mid-drag the overlay is what moves: drawn over the still picture)
            let draw_it = if dragging.is_some() { moving } else { still };
            if let Some(dg) = dragging.filter(|_| draw_it) {
                // exactly where it will land: a dashed outline at that spot
                if let Some(hot) = near {
                    let (lx, ly) = at(hot as i32);
                    let (fx, fy, fw, fh) = ((pxs + lx) as f64 / k, (pys + ly) as f64 / k, c.w as f64 / k, c.h as f64 / k);
                    dashed(p, fx - 2.0, fy - 2.0, fw + 4.0, fh + 4.0, lime());
                    dashed(p, fx - 1.0, fy - 1.0, fw + 2.0, fh + 2.0, lime());
                    dirty(p, fx - 2.0, fy - 2.0, fw + 4.0, fh + 4.0);
                }
                ox += dg.x - dg.x0;
                oy += dg.y - dg.y0;
            }
            if let Some(dg) = dragging.filter(|_| !draw_it) {
                ox += dg.x - dg.x0;
                oy += dg.y - dg.y0;
            }
            let (lx, ly, lw2, lh) = ((pxs + ox) as f64 / k, (pys + oy) as f64 / k, c.w as f64 / k, c.h as f64 / k);
            if draw_it {
            p.cv.draw_canvas(c, pxs + ox, pys + oy);
            p.outline(lx - 2.0, ly - 2.0, lw2 + 4.0, lh + 4.0, 2.0, lime());
            let selected = *SEL.lock().unwrap() == Some((0, 0));
            let t = match (dragging, near) {
                (Some(_), Some(h)) => format!("LANDS: {}", PLACES[h].to_uppercase()),
                _ if selected => "SELECTED \u{b7} ARROW KEYS MOVE IT".to_string(),
                _ => "DRAG TO MOVE".to_string(),
            };
            let tw = p.width(&t, Face::Bold, 10.0) + 12.0;
            let tyy = if ly + lh + 30.0 > py + ph { ly - 24.0 } else { ly + lh + 6.0 };
            let txx = (lx + lw2 - tw).max(px + 4.0);
            p.fill(txx, tyy, tw, 18.0, lime());
            p.text(txx, tyy, tw, 18.0, &t, Face::Bold, 10.0, ink(), CENTRE);
            if dragging.is_some() {
                dirty(p, lx - 2.0, ly - 2.0, lw2 + 4.0, lh + 4.0);
                dirty(p, txx, tyy, tw, 18.0);
            }
            }
            p.hit(lx, ly, lw2, lh, Act::PlaceDrag(0, 0));
        }
    } else {
        // Split: each section a chip at its spot, stacked in the list's order
        let sel = SEL.lock().unwrap().filter(|s| s.0 == 1).map(|s| s.1 as usize)
            .unwrap_or(SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed));
        let mut stack = [0usize; 9];
        let mut chips: Vec<(u8, i32)> = st.sec_order.iter().filter(|&&g| g != 4).map(|&g| (g, st.split_at[g as usize].clamp(0, 8))).collect();
        if gs_any {
            chips.push((6, st.gs_spot.clamp(0, 8)));
        }
        for (id, spot) in chips {
            let s = spot as usize;
            let name = if id == 6 { "GAME SETTINGS" } else { SEC_NAMES[id as usize] };
            let w = p.width(name, Face::Bold, 11.0) + 40.0;
            let h = 26.0;
            let (c, r) = (s % 3, s / 3);
            let (x0, y0) = (px + pad + c as f64 * cw, py + pad + r as f64 * chh);
            let j = stack[s] as f64;
            stack[s] += 1;
            // (beside the spot's circle, so the circle stays clear)
            let mut x = match c { 0 => x0 + 44.0, 1 => x0 + cw / 2.0 + 20.0, _ => x0 + cw - w - 44.0 };
            let mut y = match r { 0 => y0 + 8.0 + j * 30.0, 1 => y0 + (chh - h) / 2.0 + j * 30.0, _ => y0 + chh - h - 8.0 - j * 30.0 };
            let dragging = drag.filter(|d| d.what == 1 && d.id == id && d.moved());
            if let Some(dg) = dragging {
                x += (dg.x - dg.x0) as f64 / k;
                y += (dg.y - dg.y0) as f64 / k;
            }
            if !(if dragging.is_some() { moving } else { still }) {
                continue;
            }
            let game = id == 6;
            let on = sel == id as usize || dragging.is_some();
            let (bg, fg) = if game { (tab_sensors::GS_COLOUR, ink()) } else if on { (lime(), ink()) } else { (0x0C1016, TEXT) };
            p.fill(x, y, w, h, bg);
            p.border(x, y, w, h, if game { tab_sensors::GS_COLOUR } else { lime() });
            if game && on {
                p.outline(x - 2.0, y - 2.0, w + 4.0, h + 4.0, 2.0, lime());
            }
            grip(p, x + 10.0, y, h, fg);
            p.text(x + 24.0, y, w - 30.0, h, name, Face::Bold, 11.0, fg, LEFT);
            if dragging.is_some() {
                dirty(p, x - 2.0, y - 2.0, w + 4.0, h + 4.0);
            }
            p.hit(x, y, w, h, Act::PlaceDrag(1, id));
            if let (Some(_), Some(hot)) = (dragging, near) {
                let t = format!("LANDS: {}", PLACES[hot].to_uppercase());
                let tw = p.width(&t, Face::Bold, 10.0) + 12.0;
                p.fill(x, y + h + 4.0, tw, 18.0, lime());
                p.text(x, y + h + 4.0, tw, 18.0, &t, Face::Bold, 10.0, ink(), CENTRE);
                dirty(p, x, y + h + 4.0, tw, 18.0);
            }
        }
    }
    mark("overlay", &mut times);
    // the nine spots, on top of the overlay and chips so they never hide; a
    // spot in use shows a filled dot. Each one can always be clicked
    // (mid-drag they're in the still picture: each move redraws only those
    // under something drawn this move)
    let drawn: Vec<(i32, i32, i32, i32)> = if md == 2 { DIRTY.lock().unwrap().clone() } else { Vec::new() };
    let covered = |cx: f64, cy: f64| {
        let (x0, y0, x1, y1) = (((cx - 13.0) * k) as i32, ((cy - 13.0) * k) as i32, ((cx + 13.0) * k) as i32, ((cy + 13.0) * k) as i32);
        drawn.iter().any(|&(x, y, w, h)| x < x1 && x + w > x0 && y < y1 && y + h > y0)
    };
    for i in (0..9).filter(|&i| md != 2 || covered(geom.spots[i].0, geom.spots[i].1)) {
        let (cx, cy) = geom.spots[i];
        let kk = p.k;
        if md == 2 {
            dirty(p, cx - 13.0, cy - 13.0, 26.0, 26.0);
        }
        p.cv.round_rect(((cx - 13.0) * kk) as i32, ((cy - 13.0) * kk) as i32, (26.0 * kk) as i32, (26.0 * kk) as i32,
                        (13.0 * kk) as f32, INK, 0.6);
        let col = if used[i] { lime() } else { 0xFFFFFF };
        p.cv.ring((cx * kk) as f32, (cy * kk) as f32, (9.0 * kk) as f32, (2.0 * kk) as f32, 1.0, col, 0, 0.0);
        if used[i] {
            p.cv.round_rect(((cx - 4.5) * kk) as i32, ((cy - 4.5) * kk) as i32, (9.0 * kk) as i32, (9.0 * kk) as i32,
                            (4.5 * kk) as f32, lime(), 1.0);
        }
        p.hit(cx - 16.0, cy - 16.0, 32.0, 32.0, Act::Place(i as i32));
    }
    mark("circles", &mut times);
    if md == 2 {
        *TIMES.lock().unwrap() = times.clone();
    }
    if !still {
        // mid-drag of a row: only it and where it would go
        if let Some(dg) = drag.filter(|d| d.what == 2 && d.moved()) {
            let g = GEOM.lock().unwrap();
            if let Some(g) = g.as_ref() {
                let list = sec_list(st);
                let (rx, rw) = (1108.0, 460.0);
                let rh = g.rows.first().map_or(30.0, |r| r.1);
                let y0 = g.rows.first().map_or(0.0, |r| r.0);
                let yy = dg.y as f64 / k;
                let sl = (0..list.len()).filter(|&i| i != dg.id as usize)
                    .filter(|&i| g.rows.get(i).map_or(false, |r| r.0 + r.1 / 2.0 < yy)).count();
                p.fill(rx, y0 + sl as f64 * (rh + 4.0) - 3.0, rw, 2.0, lime());
                dirty(p, rx, y0 + sl as f64 * (rh + 4.0) - 3.0, rw, 2.0);
                let item = list[(dg.id as usize).min(list.len() - 1)];
                let ry = y0 + dg.id as f64 * (rh + 4.0) + (dg.y - dg.y0) as f64 / k;
                p.fill(rx - 6.0, ry, rw, rh, 0x141C0F);
                p.border(rx - 6.0, ry, rw, rh, lime());
                dirty(p, rx - 6.0, ry, rw, rh);
                grip(p, rx + 6.0, ry, rh, lime());
                p.text(rx + 26.0, ry, rw - 200.0, rh, sec_name(item), Face::Semi, 13.0, lime(), LEFT);
            }
        }
        return;
    }
    // fine tune: the distance from the edge and a nudge, behind one button
    let fy = py + ph + 22.0;
    let open = settings::get_normal().place_fine;
    let ft = format!("{} PX FROM THE EDGE \u{b7} NUDGE {}, {} {}", st.gap, st.nudge_x, st.nudge_y, if open { "\u{2039}" } else { "\u{203a}" });
    let fw = p.width(&ft, Face::Bold, 12.0) + 40.0;
    let lab_w = p.width("FINE TUNE", Face::Semi, 12.0) + 12.0;
    let fx = ax + aw / 2.0 - (fw + lab_w) / 2.0;
    p.text(fx, fy, lab_w, 28.0, "FINE TUNE", Face::Semi, 12.0, MUTED, LEFT);
    p.button(fx + lab_w, fy, fw, 28.0, &ft, open, 11.0, Act::FineTune);
    let mut by = fy + 40.0;
    if open {
        p.fill(ax, by, aw, 46.0, CARD);
        p.border(ax, by, aw, 46.0, LINE);
        p.text(ax + 16.0, by, 110.0, 46.0, "From the edge", Face::Semi, 12.0, MUTED, LEFT);
        p.slider(ax + 124.0, by + 21.0, 300.0, st.gap.min(300), 0, 300, Slider::Gap);
        p.text(ax + 436.0, by, 70.0, 46.0, &format!("{} px", st.gap), Face::Mono, 12.0, lime(), LEFT);
        let nx = ax + 540.0;
        p.text(nx, by, 60.0, 46.0, "Nudge", Face::Semi, 12.0, MUTED, LEFT);
        p.text(nx + 54.0, by, 60.0, 46.0, &format!("X {:+}", st.nudge_x), Face::Mono, 12.0, TEXT, RIGHT);
        p.text(nx + 194.0, by, 60.0, 46.0, &format!("Y {:+}", st.nudge_y), Face::Mono, 12.0, TEXT, RIGHT);
        let arrows: [(&str, i32, i32, f64); 4] = [("L", -2, 0, 120.0), ("R", 2, 0, 154.0), ("U", 0, -2, 260.0), ("D", 0, 2, 294.0)];
        for (dn, dx, dy, ox) in arrows {
            let (bx, byy) = (nx + ox, by + 9.0);
            p.border(bx, byy, 28.0, 28.0, LINE2);
            let (cx2, cy2) = (bx + 14.0, byy + 14.0);
            let tri: Vec<(f64, f64)> = match dn {
                "L" => vec![(cx2 + 4.0, cy2 - 6.0), (cx2 - 5.0, cy2), (cx2 + 4.0, cy2 + 6.0)],
                "R" => vec![(cx2 - 4.0, cy2 - 6.0), (cx2 + 5.0, cy2), (cx2 - 4.0, cy2 + 6.0)],
                "U" => vec![(cx2 - 6.0, cy2 + 4.0), (cx2, cy2 - 5.0), (cx2 + 6.0, cy2 + 4.0)],
                _ => vec![(cx2 - 6.0, cy2 - 4.0), (cx2, cy2 + 5.0), (cx2 + 6.0, cy2 - 4.0)],
            };
            let kk = p.k;
            let t: Vec<(f32, f32)> = tri.iter().map(|(a, b)| ((a * kk) as f32, (b * kk) as f32)).collect();
            p.cv.fill_poly(&t, TEXT, 1.0);
            p.hit(bx, byy, 28.0, 28.0, Act::Nudge(dx, dy));
        }
        if st.nudge_x == 0 && st.nudge_y == 0 {
            p.off = Some("Nothing to reset: the overlay isn't nudged".into());
        }
        p.button(nx + 340.0, by + 9.0, 70.0, 28.0, "RESET", false, 10.5, Act::Nudge(-st.nudge_x, -st.nudge_y));
        p.off = None;
        by += 58.0;
    }
    if cur > 0 {
        p.text(ax, by, aw, 20.0, &format!("The overlay shows on screen {}, so the game screen stays clear.", cur + 1),
               Face::Medium, 12.0, FAINT, CENTRE);
    }

    // ---- 1 · layout ----
    let (rx, rw) = (1108.0, 460.0);
    p.text(rx, 112.0, 200.0, 18.0, "1 \u{b7} LAYOUT", Face::Bold, 12.0, lime(), LEFT);
    let lay = if st.split { 2 } else if st.horizontal { 1 } else { 0 };
    let cwid = (rw - 16.0) / 3.0;
    for (i, (name, sub)) in [("VERTICAL", "One panel, down"), ("HORIZONTAL", "One slim line"), ("SPLIT", "Sections apart")].iter().enumerate() {
        let (x, y, h) = (rx + i as f64 * (cwid + 8.0), 136.0, 100.0);
        let on = lay == i;
        p.fill(x, y, cwid, h, if on { 0x11180D } else { CARD });
        p.outline(x, y, cwid, h, if on { 2.0 } else { 1.0 }, if on { lime() } else { LINE2 });
        let (gx, gy, gw, gh) = (x + 10.0, y + 10.0, cwid - 20.0, 44.0);
        p.fill(gx, gy, gw, gh, 0x1A2635);
        let g = 0x8C96A0;
        match i {
            0 => p.fill(gx + gw - 24.0, gy + 6.0, 16.0, gh - 12.0, g),
            1 => p.fill(gx + 6.0, gy + 6.0, gw - 12.0, 8.0, g),
            _ => {
                p.fill(gx + 6.0, gy + 6.0, 16.0, 12.0, g);
                p.fill(gx + gw - 22.0, gy + 6.0, 16.0, 18.0, g);
                p.fill(gx + gw - 30.0, gy + gh - 14.0, 24.0, 8.0, g);
            }
        }
        p.text(x, y + 58.0, cwid, 20.0, name, Face::Bold, 12.5, if on { lime() } else { TEXT }, CENTRE);
        p.text(x, y + 76.0, cwid, 16.0, sub, Face::Medium, 11.0, MUTED, CENTRE);
        p.hit(x, y, cwid, h, Act::Layout(i as u8));
    }
    let mut y = 248.0;
    {
        // Split: each section's own panel, down or across (always in place,
        // greyed for the other layouts, so nothing under it moves)
        if !st.split {
            p.off = Some("Down or across is for SPLIT, where each section has its own panel".into());
        }
        p.text(rx, y, 120.0, 28.0, "EACH SECTION", Face::Semi, 11.0, if st.split { MUTED } else { FAINT }, LEFT);
        let hw = (rw - 120.0 - 6.0) / 2.0;
        p.button(rx + 120.0, y, hw, 28.0, "DOWN", st.split && !st.horizontal, 11.0, Act::Horizontal(false));
        p.button(rx + 126.0 + hw, y, hw, 28.0, "ACROSS", st.split && st.horizontal, 11.0, Act::Horizontal(true));
        p.off = None;
        y += 40.0;
    }

    // ---- 3 · order ----
    p.text(rx, y, 200.0, 18.0, "3 \u{b7} ORDER", Face::Bold, 12.0, lime(), LEFT);
    p.text(rx + 82.0, y, 260.0, 18.0, if st.split { "Within each spot, top to bottom" } else { "Drag to move a section" },
           Face::Medium, 12.0, MUTED, LEFT);
    let list = sec_list(st);
    let changed = list != sec_list(&Settings::default());
    if !changed {
        p.off = Some("The sections are already in their usual order".into());
    }
    p.button(rx + rw - 64.0, y - 4.0, 64.0, 22.0, "RESET", false, 10.0, Act::ResetSecOrder);
    p.off = None;
    y += 24.0;
    let rh = 30.0;
    let ftg_on = st.ftg_on && st.on[settings::metric("ft")];
    let anything = |g: u8| (0..settings::METRICS.len()).any(|i| settings::METRICS[i].group == g as usize && st.on[i]);
    let drag_row = drag.filter(|d| d.what == 2 && d.moved());
    // where a dragged row would go
    let slot = drag_row.map(|dg| {
        let yy = dg.y as f64 / k;
        (0..list.len()).filter(|&i| i != dg.id as usize).filter(|&i| y + i as f64 * (rh + 4.0) + rh / 2.0 < yy).count()
    });
    for (i, item) in list.iter().enumerate() {
        let ry = y + i as f64 * (rh + 4.0);
        geom.rows.push((ry, rh));
        if drag_row.map_or(false, |dg| dg.id as usize == i) {
            continue;
        }
        let gs_hidden = *item == Sec::Game && st.gs_on.iter().any(|o| *o) && !st.gs_show;
        let shown = match item {
            Sec::G(g) => anything(*g),
            Sec::Graph => ftg_on,
            Sec::Game => st.gs_on.iter().any(|o| *o) && st.gs_show,
        };
        let right = match item {
            _ if gs_hidden => "hidden \u{b7} SHOW \u{203a}".to_string(),
            _ if !shown => "nothing ticked".to_string(),
            Sec::G(g) if st.split => PLACES[st.split_at[*g as usize].clamp(0, 8) as usize].to_string(),
            Sec::Game if st.split => PLACES[st.gs_spot.clamp(0, 8) as usize].to_string(),
            Sec::Graph => "follows the section above".to_string(),
            _ => String::new(),
        };
        let game = *item == Sec::Game;
        p.fill(rx, ry, rw, rh, 0x0B1016);
        p.border(rx, ry, rw, rh, LINE2);
        grip(p, rx + 12.0, ry, rh, FAINT);
        let col = if !shown { FAINT } else if game { tab_sensors::GS_COLOUR } else { TEXT };
        p.text(rx + 32.0, ry, rw - 200.0, rh, sec_name(*item), Face::Semi, 13.0, col, LEFT);
        p.text(rx + rw - 180.0, ry, 168.0, rh, &right, Face::Medium, 11.5, if gs_hidden { lime() } else if shown { MUTED } else { FAINT }, RIGHT);
        p.hit(rx, ry, rw, rh, Act::PlaceDrag(2, i as u8));
        if gs_hidden {
            // hidden with its key: a click shows it again
            p.hit(rx + rw - 140.0, ry, 140.0, rh, Act::GsShow);
        }
    }
    // the row being dragged, under the mouse, and where it would go
    if let (Some(dg), Some(sl)) = (drag_row.filter(|_| moving), slot) {
        let item = list[(dg.id as usize).min(list.len() - 1)];
        let gy = y + sl as f64 * (rh + 4.0) - 3.0;
        p.fill(rx, gy, rw, 2.0, lime());
        let yy = y + dg.id as f64 * (rh + 4.0) + (dg.y - dg.y0) as f64 / k;
        p.fill(rx - 6.0, yy, rw, rh, 0x141C0F);
        p.border(rx - 6.0, yy, rw, rh, lime());
        grip(p, rx + 6.0, yy, rh, lime());
        p.text(rx + 26.0, yy, rw - 200.0, rh, sec_name(item), Face::Semi, 13.0, lime(), LEFT);
    }
    y += list.len() as f64 * (rh + 4.0) + 8.0;
    // horizontal: where the FPS sits among the frame figures
    {
        let horiz = !st.combined_now();
        if !horiz {
            p.off = Some("Vertical keeps the FPS at the top of its part: this is for the horizontal line".into());
        }
        p.text(rx, y, 150.0, 28.0, "FPS BESIDE FIGURES", Face::Semi, 11.0, if horiz { MUTED } else { FAINT }, LEFT);
        let w3 = (rw - 150.0 - 12.0) / 3.0;
        for (i, l) in ["LEFT", "MIDDLE", "RIGHT"].iter().enumerate() {
            p.button(rx + 150.0 + i as f64 * (w3 + 6.0), y, w3, 28.0, l, st.fps_pos == i as i32, 11.0, Act::FpsPos(i as i32));
        }
        p.off = None;
        y += 40.0;
    }

    // ---- extra panels ----
    y += 6.0;
    p.text(rx, y, 200.0, 18.0, "EXTRA PANELS", Face::Bold, 12.0, lime(), LEFT);
    y += 24.0;
    let row = |p: &mut P, y: f64, name: &str| {
        p.fill(rx, y, rw, 34.0, CARD);
        p.border(rx, y, rw, 34.0, LINE2);
        p.text(rx + 12.0, y, 140.0, 34.0, name, Face::Bold, 12.0, TEXT, LEFT);
    };
    let off = |p: &mut P, y: f64, where_: &str| {
        let t = format!("off \u{b7} TICK IN SENSORS, {where_} \u{203a}");
        p.text(rx + 150.0, y, rw - 162.0, 34.0, &t, Face::Semi, 11.0, lime(), RIGHT);
        p.hit(rx + 150.0, y, rw - 150.0, 34.0, Act::Tab(0));
    };
    let spot_step = |p: &mut P, x: f64, y: f64, w: f64, v: i32, a: fn(i32) -> Act| {
        p.button(x, y + 5.0, 24.0, 24.0, "\u{2039}", false, 12.0, a((v + 8) % 9));
        p.text(x + 26.0, y, w - 52.0, 34.0, &PLACES[v.clamp(0, 8) as usize].to_uppercase(), Face::Semi, 11.0, lime(), CENTRE);
        p.button(x + w - 24.0, y + 5.0, 24.0, 24.0, "\u{203a}", false, 12.0, a((v + 1) % 9));
    };
    row(p, y, "CPU THREADS");
    let thr = st.thr_panel && st.on[settings::metric("cpu")];
    if !thr {
        off(p, y, "CPU");
    } else if !st.horizontal {
        p.text(rx + 150.0, y, rw - 162.0, 34.0, "in the CPU part (vertical)", Face::Medium, 11.5, MUTED, RIGHT);
    } else {
        p.button(rx + 150.0, y + 5.0, 86.0, 24.0, if st.thr_across { "ACROSS" } else { "DOWN" }, false, 10.5, Act::ThrAcross(!st.thr_across));
        spot_step(p, rx + 244.0, y, rw - 256.0, st.thr_spot, Act::ThrSpot);
    }
    y += 40.0;
    row(p, y, "FRAME PACING");
    if !st.pace_on {
        off(p, y, "FRAME TIME");
    } else {
        let sizes = ["SMALL", "NORMAL", "LARGE", "XL"];
        let si = st.pace_size.clamp(0, 3);
        p.button(rx + 150.0, y + 5.0, 86.0, 24.0, sizes[si as usize], false, 10.5, Act::PaceSize((si + 1) % 4));
        spot_step(p, rx + 244.0, y, rw - 256.0, st.pace_spot, Act::PaceSpot);
    }
    *GEOM.lock().unwrap() = Some(geom);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_list_round_trip() {
        let mut s = Settings::default();
        s.ftg_slot = 3; // after CPU
        s.gs_slot = 7;
        let l = sec_list(&s);
        // (Cooling, group 4, is part of System now and has no place of its own)
        assert_eq!(l, vec![Sec::G(0), Sec::G(1), Sec::G(2), Sec::Graph, Sec::G(3), Sec::G(5), Sec::Game]);
        // Game settings dragged to after GPU, SSD to first
        let mut l2 = l.clone();
        let g = l2.remove(6);
        l2.insert(2, g);
        let c = l2.remove(6);
        l2.insert(0, c);
        apply_list(&mut s, &l2);
        assert_eq!(s.sec_order[0], 5);
        assert_eq!(s.gs_slot, 2);
        assert_eq!(s.ftg_slot, 3);
        assert_eq!(sec_list(&s), l2);
        // the graph first
        let mut l3 = sec_list(&s);
        let gr = l3.iter().position(|x| *x == Sec::Graph).unwrap();
        let x = l3.remove(gr);
        l3.insert(0, x);
        apply_list(&mut s, &l3);
        assert_eq!(s.ftg_slot, 0);
        assert_eq!(sec_list(&s), l3);
    }

    #[test]
    fn zones_and_keys() {
        // a picture at 100, 100, 900 × 300: thirds of 300 × 100
        let pic = (100.0, 100.0, 900.0, 300.0);
        assert_eq!(zone_of(pic, 120.0, 110.0), 0);
        assert_eq!(zone_of(pic, 550.0, 250.0), 4);
        assert_eq!(zone_of(pic, 990.0, 390.0), 8);
        // anywhere in a third counts, even far from its circle
        assert_eq!(zone_of(pic, 690.0, 199.0), 1);
        // outside the picture: the nearest zone
        assert_eq!(zone_of(pic, 50.0, 500.0), 6);
        assert_eq!(moved_spot(2, 1, 0), 2);
        assert_eq!(moved_spot(2, -1, 0), 1);
        assert_eq!(moved_spot(2, 0, 1), 5);
        assert_eq!(moved_spot(7, 0, 1), 7);
    }
}
