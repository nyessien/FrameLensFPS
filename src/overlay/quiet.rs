//! The small views and the pace line.

use super::*;

/// The quiet mode picture: the small FPS (unless it's off) with any problem
/// on the same line beside it, on the side away from the screen's edge.
pub(super) fn quiet_picture(st: &Settings, s: &Snap, small: bool) -> Option<Canvas> {
    let k = little_k(st);
    let px = |v: f64| (v * k).round() as i32;
    let (problem, warn_dot) = TRACK.lock().unwrap().as_ref()
        .map_or((None, false), |t| (t.problem.as_ref().map(|p| p.0.clone()), t.warn_dot));
    let fps = if small { s.fs.as_ref().map(|f| format!("{:.0}", f.fps)) } else { None };
    if fps.is_none() && problem.is_none() {
        return None;
    }
    let h = px(30.0);
    let gap = px(10.0);
    // the FPS: 20% bigger than 1.74's, with its dot
    let tp = px(20.5);
    let d = px(8.0);
    let fps_w = fps.as_ref().map_or(0, |t| d + px(6.0) + fig_w("quiet fps", t, Face::OBold, tp) + px(4.0));
    // SMALL FPS AND UTIL: ten thin GPU bars and a CPU line beside the number,
    // together no taller than its digits
    let util = small && st.game_mode == 3 && fps.is_some();
    let (bw, bg) = (px(4.0).max(2), px(3.0).max(1));
    let util_w = if util { px(8.0) + 10 * bw + 9 * bg + px(2.0) } else { 0 };
    let fps_w = fps_w + util_w;
    // the card: one slim line, the problem's name, its figure and a short note
    let (tp1, vp, np) = (px(9.5), px(14.0), px(10.0));
    let card_w = problem.as_ref().map_or(0, |p| {
        px(12.0) + draw::measure(&p.title, Face::OBold, tp1).0 + px(9.0) + fig_w(&p.title, &p.value, Face::OMono, vp)
            + px(9.0) + draw::measure(&p.note, Face::OMedium, np).0 + px(12.0)
    });
    let w = fps_w + card_w + if fps_w > 0 && card_w > 0 { gap } else { 0 };
    let mut cv = Canvas::new(w.max(1), h);
    // overlay on the right: the card opens to the left of the FPS; otherwise to the right
    let spot = if st.split { st.split_at[0] } else { st.place };
    let right = small || spot % 3 == 2;
    let (fx, cx) = if right { (w - fps_w, 0) } else { (0, if fps_w > 0 { fps_w + gap } else { 0 }) };
    if let Some(t) = &fps {
        let stut_recent = s.fs.as_ref().and_then(|f| f.stutter_ago).map_or(false, |a| a < 5.0);
        let lv = problem.as_ref().map_or(if stut_recent || warn_dot { 1 } else { 0 }, |p| p.level);
        let dot = level_rgb(lv, st);
        cv.round_rect(fx, (h - d) / 2, d, d, d as f32 / 2.0, dot, 0.95);
        cv.text_a(fx + d + px(6.0), 0, fps_w - util_w - d - px(6.0), h, t, Face::OBold, tp, 0xFFFFFF, LEFT, 0.9, true);
        if util {
            let f = s.fs.as_ref();
            let gpu_t = s.r.gpu_util.unwrap_or(0.0).clamp(0.0, 100.0);
            let cpu_t = s.r.cpu_util.unwrap_or(0.0).clamp(0.0, 100.0);
            let busiest_t = s.r.cpu_max.unwrap_or(cpu_t).clamp(0.0, 100.0);
            // they glide to each new reading (see util_eased)
            let (gpu, cpu, busiest) = util_eased(gpu_t, cpu_t, busiest_t);
            // green fully GPU bound, amber when the CPU holds it back, blue
            // capped, cyan in between: as the bottleneck reading says, and
            // only with no reading does a GPU near full count as bound
            let bound = f.and_then(bound_of);
            let col = match bound.as_deref() {
                Some("CAPPED") => 0x4FC3F7,
                Some("CPU BOUND") => AMBER,
                Some("GPU BOUND") => GOOD,
                None if gpu_t >= 95.0 => GOOD,
                _ => 0x5FD3F3,
            };
            // as tall as the digits: about 0.7 of the font's size, centred on the line
            let cap = ((tp as f64) * 0.70).round() as i32;
            let top = (h - cap) / 2;
            let cpu_h = px(2.0).max(1);
            let gap = px(2.5).max(1);
            let bar_h = (cap - cpu_h - gap).max(3);
            let mut x = fx + fps_w - util_w + px(8.0);
            let x0 = x;
            for i in 0..10 {
                // a soft shadow so the bars read on any scene, the empty bar,
                // then its lit part: whole bars, and the one the level is in
                // filled part way from the bottom
                let r = (bw as f32 / 3.0).max(1.0);
                cv.round_rect(x, top + 1, bw, bar_h, r, 0x000000, 0.45);
                cv.round_rect(x, top, bw, bar_h, r, 0xFFFFFF, 0.16);
                let fill = (gpu / 10.0 - i as f64).clamp(0.0, 1.0);
                let lh = ((bar_h as f64) * fill).round() as i32;
                if lh > 0 {
                    cv.round_rect(x, top + bar_h - lh, bw, lh, r.min(lh as f32 / 2.0), col, 1.0);
                }
                x += bw + bg;
            }
            let lw = 10 * bw + 9 * bg;
            let cy = top + bar_h + gap;
            let tone = |v: f64| if v >= 90.0 { RED } else if v >= 70.0 { AMBER } else { 0x5FD3F3 };
            cv.fill(x0, cy + 1, lw, cpu_h, 0x000000, 0.45);
            cv.fill(x0, cy, lw, cpu_h, 0xFFFFFF, 0.16);
            cv.fill(x0, cy, ((lw as f64) * cpu / 100.0).round() as i32, cpu_h, tone(cpu), 1.0);
            // the busiest thread: a small mark, often the real limit
            let mx = x0 + ((lw as f64) * busiest / 100.0).round() as i32 - px(0.75);
            cv.fill(mx.min(x0 + lw - px(1.5).max(1)), cy - px(1.5), px(1.5).max(1), cpu_h + px(3.0), tone(busiest), 1.0);
        }
    }
    if let Some(p) = &problem {
        let col = level_rgb(p.level, st);
        let mut card = Canvas::new(card_w, h);
        little_panel(&mut card, st, k, col);
        let mut x = px(12.0);
        let tw = draw::measure(&p.title, Face::OBold, tp1).0;
        card.text(x, 0, tw + px(2.0), h, &p.title, Face::OBold, tp1, col, LEFT);
        x += tw + px(9.0);
        let vw = fig_w(&p.title, &p.value, Face::OMono, vp);
        card.text(x, 0, vw + px(2.0), h, &p.value, Face::OMono, vp, 0xFFFFFF, LEFT);
        x += vw + px(9.0);
        card.text(x, 0, card_w - x, h, &p.note, Face::OMedium, np, HEAD, LEFT);
        cv.draw_canvas(&card, cx, 0);
    }
    Some(cv)
}

pub(super) fn draw_pace(st: &Settings, show: bool, fresh: bool) {
    static BLUR: Mutex<Option<bool>> = Mutex::new(None);
    let h = PACE_WIN.load(Ordering::Relaxed) as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        if !show || !st.pace_on {
            if IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
            return;
        }
        if !fresh && IsWindowVisible(h) != 0 {
            return;
        }
    }
    let g = PACE.lock().unwrap();
    let Some(p) = g.as_ref() else { return };
    let k = pace_k(st);
    let px = |v: f64| (v * k).round() as i32;
    let pf = |v: f64| (v * k) as f32;
    let (w, hh) = (px(560.0), px(236.0));
    let mut cv = Canvas::new(w, hh);
    let (bg_a, blur) = match st.background { 2 => (0.96, false), 1 => (0.40, false), _ => (0.62, true) };
    cv.round_rect(0, 0, w, hh, px(12.0) as f32, 0x0A0D12, bg_a);
    let acc = st.accent();
    // heading
    cv.fill(px(12.0), px(11.0), px(3.0), px(13.0), acc, 1.0);
    cv.text(px(21.0), px(8.0), px(160.0), px(18.0), "FRAME PACING", Face::OBold, px(11.5), 0xE6EDF3, LEFT);
    let span = st.pace_mins.clamp(1, 5) as f64 * 60.0;
    let mins = format!("last {} min", st.pace_mins);
    cv.text(px(128.0), px(9.0), px(100.0), px(18.0), &mins, Face::OMedium, px(10.5), DIM, LEFT);
    // key: shown, real (with frame generation), GPU / CPU bound
    let cur = p.s.back();
    let mut kx = w - px(12.0);
    let keys: Vec<(String, u32)> = {
        let mut v = vec![("CPU bound".to_string(), AMBER), ("GPU bound".to_string(), 0x5FD3F3)];
        if p.fg {
            v.push((format!("real {:.0}", cur.map_or(0.0, |c| c.real)), AMBER));
        }
        v.push((format!("{} {:.0}", if p.fg { "shown" } else { "FPS" }, cur.map_or(0.0, |c| c.shown)), acc));
        v
    };
    for (i, (t, c)) in keys.iter().enumerate() {
        let tw = draw::measure(t, Face::OSemi, px(10.0)).0;
        kx -= tw;
        cv.text(kx, px(9.0), tw + px(2.0), px(18.0), t, Face::OSemi, px(10.0), if i < 2 { 0x8B98A5 } else { *c }, LEFT);
        kx -= px(6.0);
        if i < 2 {
            cv.fill(kx - px(9.0), px(13.0), px(9.0), px(9.0), *c, if i == 0 { 0.6 } else { 0.4 });
        } else {
            cv.fill(kx - px(10.0), px(17.0), px(10.0), px(2.0), *c, 1.0);
        }
        kx -= px(22.0);
    }
    // lanes
    let (x0, iw) = (px(12.0), w - px(12.0) - px(44.0));
    let (y1, l1) = (px(32.0), px(92.0));
    let (y2, l2) = (y1 + l1 + px(6.0), px(40.0));
    let (y3, l3) = (y2 + l2 + px(6.0), px(36.0));
    let xs = |at: Instant| -> f32 { (x0 + iw) as f32 - (at.elapsed().as_secs_f64() / span * iw as f64) as f32 };
    let lane_bg = |cv: &mut Canvas, y: i32, l: i32| cv.fill(x0, y, iw, l, 0xFFFFFF, 0.03);
    lane_bg(&mut cv, y1, l1);
    lane_bg(&mut cv, y2, l2);
    lane_bg(&mut cv, y3, l3);
    // what holds the game back, behind the FPS line
    let mut prev: Option<(f32, u8)> = None;
    for sm in p.s.iter() {
        let x = xs(sm.at);
        if let Some((px0, b)) = prev {
            if b > 0 && x > x0 as f32 {
                let a = px0.max(x0 as f32);
                let (c, al) = if b == 1 { (0x5FD3F3, 0.10) } else { (AMBER, 0.22) };
                cv.fill(a as i32, y1, ((x - a).ceil() as i32).max(1), l1, c, al);
            }
        }
        prev = Some((x, sm.bound));
    }
    // scales
    let top_fps = p.s.iter().map(|x| x.shown).fold(60.0f32, f32::max);
    let top_fps = ((top_fps / 60.0).ceil() * 60.0).max(60.0);
    for i in 1..3 {
        let yy = y1 + l1 - (l1 as f32 * i as f32 / 3.0) as i32;
        cv.fill(x0, yy, iw, 1, 0xFFFFFF, 0.05);
        cv.text(x0 + iw + px(6.0), yy - px(7.0), px(40.0), px(14.0), &format!("{:.0}", top_fps * i as f32 / 3.0), Face::OMono, px(9.0), 0x5C6775, LEFT);
    }
    cv.text(x0 + iw + px(6.0), y1 - px(3.0), px(40.0), px(14.0), &format!("{top_fps:.0}"), Face::OMono, px(9.0), 0x5C6775, LEFT);
    let line = |cv: &mut Canvas, f: &dyn Fn(&PaceSample) -> f32, y: i32, l: i32, top: f32, c: u32, wd: f64| {
        let pts: Vec<(f32, f32)> = p.s.iter().filter(|s| f(s).is_finite()).map(|s| (xs(s.at), y as f32 + l as f32 - (f(s) / top).clamp(0.0, 1.0) * l as f32))
            .filter(|(x, _)| *x >= x0 as f32).collect();
        if pts.len() >= 2 {
            cv.polyline(&pts, pf(wd), c, 1.0);
        }
    };
    line(&mut cv, &|s| s.shown, y1, l1, top_fps, acc, 1.7);
    if p.fg {
        line(&mut cv, &|s| s.real, y1, l1, top_fps, AMBER, 1.5);
    }
    // the real frames' time (up = slower), with the screen's refresh as a guide
    let top_ft = p.s.iter().map(|x| x.ft).filter(|v| v.is_finite()).fold(25.0f32, f32::max).min(100.0);
    let top_ft = ((top_ft / 25.0).ceil() * 25.0).max(25.0);
    line(&mut cv, &|s| s.ft, y2, l2, top_ft, 0xFF8A65, 1.4);
    cv.text(px(18.0), y2 + px(2.0), px(120.0), px(14.0), "FRAME TIME", Face::OBold, px(9.5), 0xFF8A65, LEFT);
    cv.text(x0 + iw + px(6.0), y2 - px(3.0), px(44.0), px(14.0), &format!("{top_ft:.0}"), Face::OMono, px(9.0), 0x5C6775, LEFT);
    cv.text(x0 + iw + px(6.0), y2 + l2 - px(11.0), px(44.0), px(14.0), "0 ms", Face::OMono, px(9.0), 0x5C6775, LEFT);
    // PC latency (Reflex games, or PresentMon's own estimate)
    let has_lat = p.s.iter().any(|s| s.lat.is_finite());
    cv.text(px(18.0), y3 + px(2.0), px(120.0), px(14.0), "PC LATENCY", Face::OBold, px(9.5), 0x64D2FF, LEFT);
    if has_lat {
        let top_l = p.s.iter().map(|x| x.lat).filter(|v| v.is_finite()).fold(40.0f32, f32::max).min(300.0);
        let top_l = ((top_l / 40.0).ceil() * 40.0).max(40.0);
        line(&mut cv, &|s| s.lat, y3, l3, top_l, 0x64D2FF, 1.4);
        cv.text(x0 + iw + px(6.0), y3 - px(3.0), px(44.0), px(14.0), &format!("{top_l:.0}"), Face::OMono, px(9.0), 0x5C6775, LEFT);
        cv.text(x0 + iw + px(6.0), y3 + l3 - px(11.0), px(44.0), px(14.0), "0 ms", Face::OMono, px(9.0), 0x5C6775, LEFT);
    } else {
        cv.text(x0, y3, iw, l3, "this game doesn't report latency", Face::OMedium, px(10.0), 0x5C6775, CENTRE);
    }
    // stutters: a line through all three, a small tag with the likely cause
    // (newest first; a tag that would sit on another goes a row lower, or waits)
    let mut taken: Vec<(i32, i32, i32)> = Vec::new(); // (row, left, right)
    for (at, ms, cause) in p.stut.iter().rev() {
        let x = xs(*at);
        if x < x0 as f32 {
            continue;
        }
        // in the cause's own colour
        let ci = crate::clues::cause_ix(*cause);
        let col = crate::clues::CAUSE_RGB[ci];
        let mut yy = y1;
        while yy < y3 + l3 {
            cv.fill(x as i32, yy, px(1.0).max(1), px(3.0), col, 0.75);
            yy += px(6.0);
        }
        let t = format!("{} \u{b7} {:.0} ms", crate::clues::CAUSE_TAGS[ci], ms);
        let tw = draw::measure(&t, Face::OSemi, px(9.0)).0 + px(12.0);
        let tx = if x as i32 + px(4.0) + tw < x0 + iw { x as i32 + px(4.0) } else { x as i32 - px(4.0) - tw };
        let Some(row) = (0..2).find(|r| !taken.iter().any(|(tr, l, rr)| tr == r && tx < *rr + px(4.0) && tx + tw + px(4.0) > *l)) else { continue };
        taken.push((row, tx, tx + tw));
        let ty = y1 + px(4.0) + row * px(19.0);
        cv.round_rect(tx, ty, tw, px(15.0), px(7.0) as f32, 0x14181E, 0.92);
        cv.round_rect(tx, ty, tw, px(15.0), px(7.0) as f32, col, 0.20);
        cv.text(tx + px(6.0), ty, tw, px(15.0), &t, Face::OSemi, px(9.0), col, LEFT);
    }
    // time marks
    let marks = 4;
    for i in 0..=marks {
        let x = x0 + (iw as f64 * i as f64 / marks as f64) as i32;
        cv.fill(x, y1, 1, y3 + l3 - y1, 0xFFFFFF, 0.05);
        let left = span * (marks - i) as f64 / marks as f64;
        let t = if i == marks { "NOW".to_string() } else if left >= 60.0 && (left / 60.0).fract() == 0.0 { format!("{:.0}:00", left / 60.0) } else { format!("{}:{:02}", (left as i64) / 60, (left as i64) % 60) };
        let al = if i == 0 { LEFT } else if i == marks { RIGHT } else { CENTRE };
        let bx = if i == 0 { x } else if i == marks { x - px(60.0) } else { x - px(30.0) };
        cv.text(bx, y3 + l3 + px(2.0), px(60.0), px(14.0), &t, Face::OMono, px(9.0), 0x5C6775, al);
    }
    drop(g);
    unsafe {
        let (x, y) = place_xy(st, st.pace_spot.clamp(0, 8), w, hh);
        draw::present_layered(h, &cv, x, y);
        let _ = &BLUR;
        blur_once(h, 2, blur);
        if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
