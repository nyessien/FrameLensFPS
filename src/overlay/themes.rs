//! The themed styles: their panels, fonts and text.

use super::*;

/// How much bigger or smaller a theme font draws than the normal one.
pub(super) fn theme_font_scale(f: u8) -> f32 {
    use draw::*;
    match f {
        TF_ORBITRON => 0.86,
        TF_BANGERS => 1.18,
        TF_STENCIL => 1.06,
        TF_RAJDHANI => 1.18,
        TF_AUDIOWIDE => 0.86,
        TF_MANROPE => 0.96,
        _ => 1.0,
    }
}

/// The panel number for a themed section (theme and section packed in).
pub(super) fn theme_panel(t: u8, g: usize) -> u8 {
    20 + t * 8 + g.min(7) as u8
}

pub(super) fn theme_of_panel(panel: u8) -> Option<(u8, usize)> {
    (panel >= 20).then(|| ((panel - 20) / 8, ((panel - 20) % 8) as usize))
}

/// A themed section's panel. `lvl` is its worst alert; `aux` the bubble's
/// diameter and capsule height (Glass bubble's frame section).
pub(super) fn theme_panel_paint(cv: &mut Canvas, t: u8, g: usize, x: i32, y: i32, w: i32, h: i32, k: f64, alpha: f32, lvl: u8, _aux: (i32, i32)) {
    let px = |v: f64| ((v * k).round() as i32).max(1);
    let a = alpha.max(0.55);
    match t {
        0 => {
            // sci-fi: cut corners, a glowing outline and scan lines
            let cut = px(12.0) as f32;
            let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
            let shape = [(x0 + cut, y0), (x1, y0), (x1, y1 - cut), (x1 - cut, y1), (x0, y1), (x0, y0 + cut)];
            cv.fill_poly(&shape, 0x04141E, a);
            let mut yy = y + px(2.0);
            while yy < y + h - px(2.0) {
                cv.fill(x + px(3.0), yy, w - px(6.0), 1, 0x3EF2FF, 0.05);
                yy += px(3.0).max(2);
            }
            let mut o: Vec<(f32, f32)> = shape.iter().map(|p| (p.0.clamp(x0 + 0.5, x1 - 0.5), p.1.clamp(y0 + 0.5, y1 - 0.5))).collect();
            o.push(o[0]);
            cv.polyline(&o, 3.0 * k as f32, 0x3EF2FF, 0.18);
            cv.polyline(&o, 1.2 * k as f32, 0x3EF2FF, 0.85);
        }
        4 => {
            // military: see-through olive, a faint grid and corner brackets
            cv.fill(x, y, w, h, 0x0C160A, a.max(0.7));
            let step = px(12.0).max(6);
            let mut gx = x + step;
            while gx < x + w {
                cv.fill(gx, y, 1, h, 0x9DFF8A, 0.06);
                gx += step;
            }
            let mut gy = y + step;
            while gy < y + h {
                cv.fill(x, gy, w, 1, 0x9DFF8A, 0.06);
                gy += step;
            }
            let (l, t2, c) = (px(12.0), px(2.0), 0x9DFF8A);
            for (cx0, cy0, sx, sy) in [(x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)] {
                let hx = if sx > 0 { cx0 } else { cx0 - l };
                let vy = if sy > 0 { cy0 } else { cy0 - l };
                cv.fill(hx, if sy > 0 { cy0 } else { cy0 - t2 }, l, t2, c, 1.0);
                cv.fill(if sx > 0 { cx0 } else { cx0 - t2 }, vy, t2, l, c, 1.0);
            }
        }
        T_MONO => {
            // mono: dark glass
            cv.round_rect(x, y, w, h, px(6.0) as f32, 0x000000, a.max(0.72));
        }
        T_COLUMNS => {
            // columns: a dark slate with a faint top edge
            let r = px(6.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x0C0F13, a.max(0.82));
            cv.fill(x + px(4.0), y, w - px(8.0), 1, 0xFFFFFF, 0.07);
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (1.5 * k as f32).max(1.0), if lvl == 2 { 0xFF6B6B } else { 0xFFB74D }, 0.9);
            }
        }
        T_PAPER => {
            // paper: a soft shadow, then the warm off-white card
            let r = px(8.0) as f32;
            let o = px(2.0);
            cv.round_rect(x + o / 2, y + o, w, h, r, 0x000000, 0.28);
            cv.round_rect(x, y, w, h, r, 0xF4EFE6, a.max(0.97));
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (1.5 * k as f32).max(1.0), if lvl == 2 { 0xB3261E } else { 0xB35C00 }, 0.9);
            }
        }
        T_SECTOR => {
            // live timing: a dark slate with a red bar down the left
            let r = px(4.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x15151E, a.max(0.9));
            cv.fill(x, y + px(3.0), px(3.0), h - px(6.0), 0xE10600, 1.0);
            cv.fill(x + px(3.0), y, w - px(6.0), 1, 0xFFFFFF, 0.08);
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (1.5 * k as f32).max(1.0), if lvl == 2 { 0xFF3B3B } else { 0xFFB020 }, 0.9);
            }
        }
        T_ALINE => {
            // one line in your accent and a shadow fading out to the right
            cv.fade_h(x, y, w, h, 0x000000, (alpha * 0.55).clamp(0.2, 0.5), 0.0);
            let c = match lvl { 2 => 0xFF6B6B, 1 => 0xFFB74D, _ => crate::settings::get().accent() };
            cv.fill(x, y, px(3.0), h, c, 1.0);
        }
        T_COMIC => {
            // an ink-bordered panel with a hard shadow and yellow halftone dots
            let o = px(4.0);
            let (pw, ph) = (w - o, h - o);
            cv.fill(x + o, y + o, pw, ph, 0x111111, 1.0);
            cv.fill(x, y, pw, ph, 0xFFFBE6, a.max(0.97));
            let (step, d) = (px(8.0).max(4), px(2.6).max(2));
            let mut yy = y + px(4.0);
            let mut row = 0;
            while yy < y + ph - px(4.0) {
                let mut xx = x + px(4.0) + if row % 2 == 1 { step / 2 } else { 0 };
                while xx < x + pw - px(4.0) {
                    cv.round_rect(xx, yy, d, d, d as f32 / 2.0, 0xFFD93B, 0.55);
                    xx += step;
                }
                yy += step;
                row += 1;
            }
            let bw = px(3.0).max(2);
            let c = match lvl { 2 => 0xC0141C, 1 => 0xD35400, _ => 0x111111 };
            cv.fill(x, y, pw, bw, c, 1.0);
            cv.fill(x, y + ph - bw, pw, bw, c, 1.0);
            cv.fill(x, y, bw, ph, c, 1.0);
            cv.fill(x + pw - bw, y, bw, ph, c, 1.0);
        }
        T_RALLY => {
            // a white livery: blue and orange stripes across the top, or along
            // the bottom when it's a slim compact line
            let r = px(4.0) as f32;
            cv.round_rect(x, y, w, h, r, 0xF4F1EA, a.max(0.96));
            let (x0, y0) = (x as f32, y as f32);
            if h < px(60.0) {
                // slim: the stripes run along the bottom edge
                let sh = px(3.0);
                let ww = w as f32;
                let yb = (y + h - sh) as f32;
                let (yb2, s2) = ((y + h) as f32, sh as f32);
                cv.fill_poly(&[(x0 + px(2.0) as f32, yb), (x0 + ww * 0.4, yb), (x0 + ww * 0.4 - s2, yb2), (x0 + px(2.0) as f32, yb2)], 0x0D47A1, 1.0);
                cv.fill_poly(&[(x0 + ww * 0.43, yb), (x0 + ww - px(2.0) as f32, yb), (x0 + ww - px(2.0) as f32, yb2), (x0 + ww * 0.43 - s2, yb2)], 0xFF6F00, 1.0);
            } else {
                let sh = px(7.0) as f32;
                let ww = w as f32;
                cv.fill_poly(&[(x0 + px(1.0) as f32, y0), (x0 + ww * 0.4, y0), (x0 + ww * 0.4 - sh, y0 + sh), (x0 + px(1.0) as f32, y0 + sh)], 0x0D47A1, 1.0);
                cv.fill_poly(&[(x0 + ww * 0.46, y0), (x0 + ww - px(1.0) as f32, y0), (x0 + ww - px(1.0) as f32, y0 + sh), (x0 + ww * 0.46 - sh, y0 + sh)], 0xFF6F00, 1.0);
            }
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (2.0 * k as f32).max(1.0), if lvl == 2 { 0xC62828 } else { 0xC25400 }, 0.9);
            }
        }
        T_RAIN => {
            // cool clear glass, rain drops and a couple of streaks running down
            let r = px(10.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x0E151D, (a * 0.75).max(0.45));
            cv.round_rect(x, y, w, h, r, 0x9FB4CA, 0.12);
            let mut seed = (w as u32).wrapping_mul(2654435761) ^ (h as u32).wrapping_mul(40503) ^ (g as u32 * 977) ^ 0x5EED;
            let mut rnd = |m: i32| {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                ((seed >> 8) % m.max(1) as u32) as i32
            };
            let m = px(6.0);
            // streaks: a fading trail ending in a drop
            for _ in 0..((w * h) / (px(110.0) * px(110.0)).max(1)).clamp(1, 6) {
                let sx = x + m + rnd(w - 2 * m);
                let len = (px(22.0) + rnd(px(40.0))).min(h / 2);
                let sy = y + m + rnd((h - len - 2 * m).max(1));
                cv.fade(sx, sy, px(1.5).max(1), len, 0xFFFFFF, 0.0, 0.30, true);
                let dr = px(2.5);
                cv.round_rect(sx - dr / 2, sy + len - dr / 2, dr * 2 - dr / 2, dr * 2, dr as f32, 0xFFFFFF, 0.28);
            }
            // drops, each with a bright glint
            let n = ((w * h) / (px(24.0) * px(24.0)).max(1)).clamp(5, 70);
            for _ in 0..n {
                let dx = x + m + rnd(w - 2 * m);
                let dy = y + m + rnd(h - 2 * m);
                let d = px(1.5) + rnd(px(3.0));
                cv.round_rect(dx, dy, d, d, d as f32 / 2.0, 0xFFFFFF, 0.16);
                cv.fill(dx + d / 4, dy + d / 4, (d / 3).max(1), (d / 3).max(1), 0xFFFFFF, 0.5);
            }
            cv.round_frame(x, y, w, h, r, (k as f32).max(1.0), 0xDCEBFA, 0.35);
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (2.0 * k as f32).max(1.0), if lvl == 2 { 0xFF5A7A } else { 0xFFC24D }, 0.9);
            }
        }
        T_STARSHIP => {
            // steel console panel with an angled corner, an amber top bar and status lights
            let cut = px(12.0) as f32;
            let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
            let shape = [(x0, y0), (x1, y0), (x1, y1), (x0 + cut, y1), (x0, y1 - cut)];
            cv.fill_poly(&shape, 0x14171C, a.max(0.88));
            cv.fade(x, y, w, h / 2, 0x2E343E, 0.55, 0.0, true);
            let bar = px(3.0);
            let lights = px(26.0);
            cv.fill(x, y, w - lights, bar, if lvl == 2 { 0xFF4D4D } else { 0xFFB347 }, 1.0);
            let sq = px(4.0);
            for (i, c) in [0xFFB347u32, 0x5FD3F3, 0x5FD3F3].iter().enumerate() {
                let on = lvl == 0 || i == 0;
                cv.fill(x + w - px(6.0) - i as i32 * px(7.0), y, sq, sq, if on { *c } else { 0xFF4D4D }, 1.0);
            }
            cv.fill(x, y + bar + px(6.0), px(2.0), (h - bar - px(6.0) - cut as i32).max(0), 0xFFB347, 0.55);
            cv.fill(x + w - 1, y + bar, 1, h - bar, 0x3A414C, 1.0);
            cv.polyline(&[(x0 + 0.5, y1 - cut), (x0 + cut, y1 - 0.5), (x1, y1 - 0.5)], 1.0, 0x3A414C, 1.0);
        }
        _ => {
            // galaxy: deep space, a purple and teal nebula, stars and a soft violet edge
            let r = px(12.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x0B0420, a.max(0.86));
            let (fx, fy, fw, fh) = (x as f32, y as f32, w as f32, h as f32);
            blob(cv, fx + fw * 0.28, fy + fh * 0.55, fw * 0.27, fh * 0.42, 0x7A3CFF, 0.38);
            blob(cv, fx + fw * 0.72, fy + fh * 0.45, fw * 0.24, fh * 0.40, 0x1FB5A8, 0.30);
            if lvl > 0 {
                blob(cv, fx + fw * 0.5, fy + fh * 0.5, fw * 0.35, fh * 0.45, if lvl == 2 { 0xFF3B8A } else { 0xFFB020 }, 0.30);
            }
            let mut seed = (w as u32).wrapping_mul(2654435761) ^ (h as u32).wrapping_mul(40503) ^ (g as u32 * 977);
            let n = ((w * h) / (px(22.0) * px(22.0)).max(1)).clamp(6, 90);
            let m = px(5.0);
            for _ in 0..n {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let sx = x + m + ((seed >> 8) % (w - 2 * m).max(1) as u32) as i32;
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let sy = y + m + ((seed >> 8) % (h - 2 * m).max(1) as u32) as i32;
                let big = (seed >> 3) % 7 == 0;
                let bright = 0.35 + ((seed >> 12) % 60) as f32 / 100.0;
                let sz = if big { px(2.0) } else { 1 };
                cv.fill(sx, sy, sz, sz, 0xFFFFFF, bright);
            }
            cv.round_frame(x, y, w, h, r, (k as f32).max(1.0), 0xA58CFF, 0.65);
        }
    }
}

/// A themed section's text: the theme's font and colours.
pub(super) fn theme_text(cv: &mut Canvas, t: u8, x: i32, y: i32, w: i32, h: i32, s: &str, face: Face, px: i32, rgb: u32, align: u8) {
    let th = theme(t);
    let k = THEME_K.with(|c| c.get());
    let chip = rgb == CHIP_LIGHT || rgb == CHIP_DARK;
    let brand = false;
    let is_label = rgb == DIM || rgb == HEAD || rgb == NA || chip || brand;
    let is_tag = rgb == TAG_GOLD && is_fg_tag(s);
    let big = !is_label && !is_tag && px as f64 >= 24.0 * k;
    let font = if rgb == HEAD || chip || brand { th.head } else if is_label || is_tag { th.label } else if big { th.big } else { th.num };
    let colour = if brand { rgb } else if rgb == CHIP_LIGHT { 0xF6F0E0 } else if rgb == CHIP_DARK { 0x07090C }
                 else if rgb == RED { if CB_NOW.with(|c| c.get()) { CB_CRIT } else { th.crit } }
                 else if rgb == AMBER { if CB_NOW.with(|c| c.get()) { CB_WARN } else { th.warn } } else if rgb == HEAD { th.head_rgb }
                 else if is_label { th.label_rgb } else if is_tag { th.tag_fg } else if big { th.fps_rgb } else { th.num_rgb };
    // Use my font for figures: readings and names in the overlay font; the
    // headings and the FPS keep the style's own
    let mine = MINE_NOW.with(|c| c.get()) && !big && rgb != HEAD && !chip && !brand;
    // Mono: every word and figure in the fixed width font (Use my font for
    // figures still brings yours in for the readings and names)
    let f = if mine { face } else if t == T_MONO { Face::OMono } else { Face::T(font) };
    let mine = mine || t == T_MONO;
    let mut p2 = if mine { px } else { ((px as f32) * theme_font_scale(font)).round() as i32 };
    let tw0 = draw::measure(s, f, p2).0;
    if tw0 > w && tw0 > 0 {
        p2 = ((p2 as f32) * (w as f32 / tw0 as f32)).floor().max(6.0) as i32;
    }
    let (tw, tht) = draw::measure(s, f, p2);
    let mut colour = colour;
    if let Some((cell, ink)) = sector_cell(rgb) {
        // sector colours: the figure on a coloured cell, like live timing
        let pad = (4.0 * k) as i32;
        let bx = match align { draw::RIGHT => x + w - tw, draw::CENTRE => x + (w - tw) / 2, _ => x } - pad;
        let ch = (tht as f32 * 0.92) as i32 + pad;
        cv.round_rect(bx, y + (h - ch) / 2, tw + 2 * pad, ch, (3.0 * k) as f32, cell, 0.95);
        colour = ink;
    }
    if is_tag && th.tag_bg != 0 {
        // the frame generation tag on its own little badge
        let bh = (tht as f32 * 0.95) as i32;
        let bx = match align { draw::RIGHT => x + w - tw, draw::CENTRE => x + (w - tw) / 2, _ => x } - (3.0 * k) as i32;
        let by = y + (h - bh) / 2;
        let bw = tw + (6.0 * k) as i32;
        if matches!(t, T_GALAXY | T_RAIN) {
            cv.round_rect(bx - (2.0 * k) as i32, by, bw + (4.0 * k) as i32, bh, bh as f32 / 2.0, th.tag_bg, 0.95);
        } else {
            cv.round_rect(bx, by, bw, bh, (3.0 * k) as f32, th.tag_bg, 1.0);
        }
    }
    let tx = match align { draw::RIGHT => x + w - tw, draw::CENTRE => x + (w - tw) / 2, _ => x };
    if t == T_COMIC && rgb == HEAD && !chip {
        // a black caption box behind each heading
        let bh = (tht as f32 * 1.05) as i32;
        cv.fill(tx - (4.0 * k) as i32, y + (h - bh) / 2, tw + (8.0 * k) as i32, bh, 0x111111, 1.0);
    }
    if big && t == T_COMIC {
        // the FPS with a hard ink shadow
        let o = ((p2 as f32) / 16.0).round().max(1.0) as i32;
        cv.text_a(x + o, y + o, w, h, s, f, p2, 0x111111, align, 1.0, false);
    }
    if big && t == T_GALAXY {
        // a glow like a distant sun
        let o = ((p2 as f32) / 22.0).round().max(1.0) as i32;
        for (dx, dy) in [(-o, 0), (o, 0), (0, -o), (0, o)] {
            cv.text_a(x + dx, y + dy, w, h, s, f, p2, 0xB48CFF, align, 0.30, false);
        }
    }
    cv.text_a(x, y, w, h, s, f, p2, colour, align, 1.0, (th.shadow || super::BARE_NOW.with(|v| v.get())) && !is_tag && !chip);
}

