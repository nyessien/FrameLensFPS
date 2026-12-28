//! The themed styles: their panels, fonts and text.

use super::*;

/// How much bigger or smaller a theme font draws than the normal one.
pub(super) fn theme_font_scale(f: u8, label: bool) -> f32 {
    use draw::*;
    match f {
        TF_ORBITRON => 0.86,
        TF_PRESSSTART => if label { 0.62 } else { 0.66 },
        TF_CREEPSTER | TF_BANGERS => 1.18,
        TF_VT323 => if label { 1.2 } else { 1.35 },
        TF_STENCIL => 1.06,
        TF_ELITE => if label { 0.9 } else { 1.0 },
        TF_RAJDHANI => 1.18,
        TF_BOWLBY => 0.84,
        TF_AUDIOWIDE => 0.86,
        TF_MANROPE => 0.96,
        // E-ink: 15% bigger than other styles at the same SIZE, so it doesn't drown in the paper
        TF_EINK_SEMI | TF_EINK_BOLD => 1.10,
        TF_SERIF => 1.15,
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
pub(super) fn theme_panel_paint(cv: &mut Canvas, t: u8, g: usize, x: i32, y: i32, w: i32, h: i32, k: f64, alpha: f32, lvl: u8, aux: (i32, i32)) {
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
        1 => {
            // horror: near black red, blood running down from the top edge
            cv.round_rect(x, y, w, h, px(3.0) as f32, 0x140405, a.max(0.88));
            cv.fill(x, y, w, px(3.0), 0x5A060B, 1.0);
            let mut seed = (w as u32).wrapping_mul(2654435761) ^ (g as u32 * 977);
            let mut dx = x + px(10.0);
            while dx < x + w - px(8.0) {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let len = px(4.0 + ((seed >> 16) % 12) as f64);
                let dw = px(2.0 + ((seed >> 8) % 3) as f64);
                cv.fill(dx, y + px(2.0), dw, len, 0x5A060B, 1.0);
                cv.round_rect(dx - px(1.0), y + len, dw + px(2.0), dw + px(2.0), (dw + px(2.0)) as f32 / 2.0, 0x5A060B, 1.0);
                dx += px(14.0 + ((seed >> 4) % 30) as f64);
            }
            cv.fill(x, y + h - 1, w, 1, 0x3A0B0E, 1.0);
        }
        2 => {
            // cartoon: a bright card per section, thick outline and a hard shadow
            let colours = [0xFFD93D, 0x7FDBFF, 0xB8F28C, 0xFFB3D9, 0xC9B6FF, 0xFFC48A];
            let s = px(4.0);
            let r = px(14.0) as f32;
            cv.round_rect(x + s, y + s, w - s, h - s, r, 0x14121F, 1.0);
            cv.round_rect(x, y, w - s, h - s, r, 0x14121F, 1.0);
            let b = px(3.0);
            cv.round_rect(x + b, y + b, w - s - 2 * b, h - s - 2 * b, (r - b as f32).max(2.0), colours[g % 6], 1.0);
        }
        3 => {
            // retro arcade: black with a chunky white pixel border
            cv.fill(x, y, w, h, 0x000000, a.max(0.92));
            let b = px(3.0);
            cv.fill(x + b, y, w - 2 * b, b, 0xFFFFFF, 1.0);
            cv.fill(x + b, y + h - b, w - 2 * b, b, 0xFFFFFF, 1.0);
            cv.fill(x, y + b, b, h - 2 * b, 0xFFFFFF, 1.0);
            cv.fill(x + w - b, y + b, b, h - 2 * b, 0xFFFFFF, 1.0);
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
        T_GLASS_BUBBLE if g == 0 && aux.0 > 0 => {
            // the FPS bubble, and a capsule for the rest beside it
            let pad = px(theme(t).pad);
            let d = aux.0;
            glass_piece(cv, x + pad, y + (h - d) / 2, d, d, d as f32 / 2.0, k, false, alpha, lvl);
            if aux.1 > 0 {
                let cx0 = x + pad + d + px(6.0) - px(2.0);
                let ch = aux.1;
                glass_piece(cv, cx0, y + (h - ch) / 2, x + w - pad + px(2.0) - cx0, ch, (ch as f32 / 2.0).min(px(22.0) as f32), k, false, alpha, lvl);
            }
        }
        T_GLASS | T_GLASS_COMPACT | T_GLASS_BUBBLE => {
            let s = px(2.0);
            let (pw, ph) = (w - 2 * s, h - 2 * s);
            // a capsule when it's one line, a rounded card when it's taller
            let r = (ph.min(pw) as f32 / 2.0).min(px(22.0) as f32);
            glass_piece(cv, x + s, y + s, pw, ph, r, k, false, alpha, lvl);
        }
        T_WHEEL => {
            // a steering wheel's screen: black glass in a grey rim
            let r = px(12.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x05070A, a.max(0.92));
            cv.fade(x, y, w, h / 2, 0x1B222B, 0.6, 0.0, true);
            cv.round_frame(x, y, w, h, r, (2.0 * k as f32).max(1.0), match lvl { 2 => 0xFF5252, 1 => 0xFFB74D, _ => 0x2E3844 }, 1.0);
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
        T_SLATE => {
            // a charcoal card with a thin accent line on top
            let r = px(6.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x1D2228, a.max(0.86));
            cv.fill(x + px(2.0), y, w - px(4.0), px(3.0), crate::settings::get().accent(), 1.0);
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (1.5 * k as f32).max(1.0), if lvl == 2 { 0xFF5A5A } else { 0xFFB74D }, 0.9);
            }
        }
        T_ALINE => {
            // one line in your accent and a shadow fading out to the right
            cv.fade_h(x, y, w, h, 0x000000, (alpha * 0.55).clamp(0.2, 0.5), 0.0);
            let c = match lvl { 2 => 0xFF6B6B, 1 => 0xFFB74D, _ => crate::settings::get().accent() };
            cv.fill(x, y, px(3.0), h, c, 1.0);
        }
        T_MOON => {
            // lunar grey, a regolith strip at the bottom and a small moon in the corner
            let r = px(3.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x2E3034, a.max(0.88));
            cv.fade(x, y, w, h / 2, 0x45474C, 0.6, 0.0, true);
            cv.fill(x, y + h - px(3.0), w, px(3.0), 0x8C8E90, 1.0);
            if h > px(50.0) {
                let d = px(7.0);
                cv.round_rect(x + w - px(5.0) - d, y + px(4.0), d, d, d as f32 / 2.0, 0xD9D9D4, 0.95);
                cv.round_rect(x + w - px(5.0) - d + px(2.0), y + px(5.0), px(2.0), px(2.0), px(1.0) as f32, 0xB5B5AE, 1.0);
            }
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (1.5 * k as f32).max(1.0), if lvl == 2 { 0xFF6E5E } else { 0xF2C14E }, 0.9);
            }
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
        T_LENS => {
            // a thick drop of glass per section (in the one vertical panel too)
            for (py, ph) in comb_parts(w, h) {
                lens_drop(cv, x, y + py, w, ph, k, a, lvl);
            }
        }
        T_STAINED => {
            // dark lead, and a coloured pane per section
            const PANES: [u32; 6] = [0xA82832, 0xC8961E, 0x1E5AA0, 0x287846, 0x6E3C9C, 0x1E8C8C];
            let r = px(8.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x141414, a.max(0.9));
            let l = px(3.0);
            let parts = comb_parts(w, h);
            let n = parts.len();
            for (i, (py, ph)) in parts.into_iter().enumerate() {
                let top = if i == 0 { l } else { 0 };
                let bot = if i + 1 == n { l } else { 0 };
                let (px0, py0, pw, phh) = (x + l, y + py + top, w - 2 * l, ph - top - bot);
                let c = PANES[(g + i) % PANES.len()];
                cv.round_rect(px0, py0, pw, phh, (r - l as f32).max(1.0), c, 0.78);
                cv.fade(px0, py0, pw, phh / 2, 0xFFFFFF, 0.12, 0.0, true);
            }
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (2.0 * k as f32).max(1.0), if lvl == 2 { 0xFF3B3B } else { 0xFFB020 }, 0.95);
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
        T_NIGHT => {
            // black, a yellow stripe at the bottom and a glowing headlight
            let r = px(4.0) as f32;
            cv.round_rect(x, y, w, h, r, 0x0A0B10, a.max(0.9));
            cv.fade(x, y + h / 2, w, h / 2, 0x161924, 0.0, 0.8, true);
            let c = match lvl { 2 => 0xFF5A5A, 1 => 0xFFB74D, _ => 0xFFE24A };
            cv.fill(x, y + h - px(3.0), w, px(3.0), c, 1.0);
            if h > px(50.0) {
                let (lw, lh) = (px(16.0), px(5.0));
                let (lx, ly) = (x + w - px(6.0) - lw, y + px(4.0));
                cv.round_rect(lx - px(4.0), ly - px(3.0), lw + px(8.0), lh + px(6.0), (lh as f32 + px(6.0) as f32) / 2.0, 0xFFE24A, 0.18);
                cv.round_rect(lx, ly, lw, lh, lh as f32 / 2.0, 0xFFE24A, 1.0);
            }
        }
        T_EINK => {
            // off-white paper; solid is full paper, glass and clear let the game through
            // (clear keeps the tint a little stronger so black text stays readable)
            let r = px(3.0) as f32;
            let pa = if alpha >= 0.94 { 0.98 } else { alpha.clamp(0.62, 0.92) };
            cv.round_rect(x, y, w, h, r, 0xE9E7DF, pa);
            cv.fill(x + px(2.0), y + h - px(1.0), w - px(4.0), px(1.0), 0xBDBAB0, pa);
            if lvl > 0 {
                cv.round_frame(x, y, w, h, r, (2.0 * k as f32).max(1.0), if lvl == 2 { 0xB3261E } else { 0x9A5600 }, 0.9);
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
        T_FORGE => forge_plate(cv, x, y, w, h, k, a, lvl),
        T_KENTE | T_ADIRE | T_BOGOLAN => textile_panel(cv, t, x, y, w, h, k, a, lvl),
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
    let mut font = font;
    // the pixel font has no minus sign: use its hyphen
    let fixed;
    let s = if font == draw::TF_PRESSSTART && s.contains('\u{2212}') {
        fixed = s.replace('\u{2212}', "-");
        fixed.as_str()
    } else {
        s
    };
    // the pixel font is only sharp at multiples of 8 px (smaller loses rows of
    // pixels); when it won't fit even at 8 px the theme's label font takes over
    if font == draw::TF_PRESSSTART {
        let p8 = ((((px as f32) * theme_font_scale(font, is_label || is_tag)).round() as i32 + 3) / 8 * 8).max(8);
        if draw::measure(s, Face::T(font), p8).0 > w {
            font = th.label;
        }
    }
    // Use my font for figures: readings and names in the overlay font; the
    // headings and the FPS keep the style's own
    let mine = MINE_NOW.with(|c| c.get()) && !big && rgb != HEAD && !chip && !brand;
    let f = if mine { face } else { Face::T(font) };
    let pixel = !mine && font == draw::TF_PRESSSTART;
    let mut p2 = if mine { px } else { ((px as f32) * theme_font_scale(font, is_label || is_tag)).round() as i32 };
    if pixel {
        p2 = ((p2 + 3) / 8 * 8).max(8);
    }
    let tw0 = draw::measure(s, f, p2).0;
    if tw0 > w && tw0 > 0 {
        p2 = ((p2 as f32) * (w as f32 / tw0 as f32)).floor().max(6.0) as i32;
        if pixel {
            p2 = (p2 / 8 * 8).max(8);
        }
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
        if is_glass(t) || matches!(t, T_GALAXY | T_LENS | T_RAIN) {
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
    cv.text_a(x, y, w, h, s, f, p2, colour, align, 1.0, th.shadow && !is_tag && !chip);
}

/// Forgeplate: a worn bronze plate with two clipped corners, a brushed grain,
/// a lit top edge, brass rivets, and a hazard stripe when it's critical.
fn forge_plate(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, k: f64, a: f32, lvl: u8) {
    let px = |v: f64| ((v * k).round() as i32).max(1);
    if w < 4 || h < 4 {
        return;
    }
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    let c = (px(9.0) as f32).min(h as f32 / 3.0);
    // the plate's left and right edges at a height (the clipped corners)
    let lx = |yy: f32| if yy < y0 + c { x0 + (c - (yy - y0)) } else { x0 };
    let rx = |yy: f32| if yy > y1 - c { x1 - (yy - (y1 - c)) } else { x1 };
    let alpha = a.max(0.9);
    // light bronze at the top to dark at the bottom, in bands
    let (top, bot) = (0x5B4630u32, 0x2A2017u32);
    let bands = 14;
    for i in 0..bands {
        let (ya, yb) = (y0 + h as f32 * i as f32 / bands as f32, y0 + h as f32 * (i + 1) as f32 / bands as f32);
        let f = i as f32 / (bands - 1) as f32;
        let mix = |sh: u32| {
            let (p, q) = (((top >> sh) & 255) as f32, ((bot >> sh) & 255) as f32);
            ((p + (q - p) * f).round() as u32) << sh
        };
        let col = mix(16) | mix(8) | mix(0);
        cv.fill_poly(&[(lx(ya), ya), (rx(ya), ya), (rx(yb), yb), (lx(yb), yb)], col, alpha);
    }
    // brushed metal: faint fine lines across
    let step = px(3.0).max(2);
    let mut yy = y + step;
    while yy < y + h - 1 {
        let (l, r) = (lx(yy as f32).ceil() as i32, rx(yy as f32).floor() as i32);
        if r > l {
            cv.fill(l, yy, r - l, 1, if (yy / step) % 2 == 0 { 0xFFFFFF } else { 0x000000 }, 0.045);
        }
        yy += step;
    }
    // the lit top edge and the shadowed bottom
    cv.fill((x0 + c) as i32, y, (w as f32 - c) as i32, 1, 0xFFDCAA, 0.32);
    cv.fill(x, y + h - 1, (w as f32 - c) as i32, 1, 0x000000, 0.5);
    cv.polyline(&[(x0 + c, y0 + 0.5), (x1 - 0.5, y0 + 0.5), (x1 - 0.5, y1 - c), (x1 - c, y1 - 0.5), (x0 + 0.5, y1 - 0.5), (x0 + 0.5, y0 + c), (x0 + c, y0 + 0.5)], 1.0, 0x140E09, 0.9);
    // brass rivets in the corners (not on a slim line)
    if h > px(44.0) && w > px(60.0) {
        let d = px(4.0);
        let m = px(6.0);
        for (rx0, ry0) in [(x + w - m - d, y + m), (x + m, y + h - m - d), (x + m + c as i32 / 2, y + m + c as i32 / 2 - d / 2), (x + w - m - d - c as i32 / 2, y + h - m - d - c as i32 / 2 + d / 2)] {
            cv.round_rect(rx0, ry0, d, d, d as f32 / 2.0, 0x2A1D12, 0.9);
            cv.round_rect(rx0, ry0, d - 1, d - 1, (d - 1) as f32 / 2.0, 0xC9A46A, 1.0);
        }
    }
    if lvl == 2 {
        // a hazard stripe across the top
        let bh = px(5.0) as f32;
        let sw = px(7.0) as f32;
        let (ax, bx) = (x0 + c, x1 - 1.0);
        let mut sx = ax;
        let mut i = 0;
        while sx < bx {
            let col = if i % 2 == 0 { 0xD39A3A } else { 0x1C140D };
            let cl = |v: f32| v.clamp(ax, bx);
            cv.fill_poly(&[(cl(sx), y0 + 1.0), (cl(sx + sw), y0 + 1.0), (cl(sx + sw - bh), y0 + 1.0 + bh), (cl(sx - bh), y0 + 1.0 + bh)], col, 0.95);
            sx += sw;
            i += 1;
        }
    }
    if lvl > 0 {
        let col = if lvl == 2 { 0xFF7A3A } else { 0xFFC857 };
        cv.polyline(&[(x0 + c, y0 + 0.5), (x1 - 0.5, y0 + 0.5), (x1 - 0.5, y1 - c), (x1 - c, y1 - 0.5), (x0 + 0.5, y1 - 0.5), (x0 + 0.5, y0 + c), (x0 + c, y0 + 0.5)], (1.5 * k as f32).max(1.0), col, 0.9);
    }
}

/// A rectangle, cut short where it would pass `xmax`.
fn fill_to(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, xmax: i32, rgb: u32, a: f32) {
    let w = w.min(xmax - x);
    if w > 0 && h > 0 {
        cv.fill(x, y, w, h, rgb, a);
    }
}

/// The textile styles: a plain dark plate with the cloth's pattern as a band
/// along the top and a narrow strip down the left (a slim line: a thin band
/// along the bottom). The readings sit on the plain part.
fn textile_panel(cv: &mut Canvas, t: u8, x: i32, y: i32, w: i32, h: i32, k: f64, a: f32, lvl: u8) {
    let px = |v: f64| ((v * k).round() as i32).max(1);
    let bg = match t { T_KENTE => 0x15110A, T_ADIRE => 0x121B2F, _ => 0x2A1A10 };
    cv.fill(x, y, w, h, bg, a.max(0.9));
    if h < px(60.0) {
        let bh = px(4.0);
        textile_band(cv, t, x, y + h - bh, w, bh, k);
    } else {
        let bh = px(10.0);
        textile_band(cv, t, x, y, w, bh, k);
        textile_strip(cv, t, x, y + bh, px(6.0), h - bh, k);
    }
    if lvl > 0 {
        let col = match (t, lvl) {
            (T_KENTE, 2) => 0xFF6A5A, (T_ADIRE, 2) => 0xF49A8C, (_, 2) => 0xEF7D5E,
            (T_KENTE, _) => 0xFFC857, (T_ADIRE, _) => 0xF2C879, _ => 0xF0B860,
        };
        cv.round_frame(x, y, w, h, 0.0, (2.0 * k as f32).max(1.0), col, 0.95);
    }
}

/// The cloth's pattern across a band.
fn textile_band(cv: &mut Canvas, t: u8, x: i32, y: i32, w: i32, bh: i32, k: f64) {
    let xe = x + w;
    let one = ((k).round() as i32).max(1);
    match t {
        T_KENTE => {
            // woven blocks: gold with red stripes and a black block, then green with a gold block
            let tw = (bh * 2).max(4);
            let mut tx = x;
            let mut i = 0;
            while tx < xe {
                if i % 2 == 0 {
                    fill_to(cv, tx, y, tw, bh, xe, 0xE8B21E, 1.0);
                    fill_to(cv, tx, y + bh / 5, tw, (bh / 8).max(1), xe, 0xB3261E, 1.0);
                    fill_to(cv, tx, y + bh - bh / 5 - (bh / 8).max(1), tw, (bh / 8).max(1), xe, 0xB3261E, 1.0);
                    fill_to(cv, tx + tw / 4, y + bh * 2 / 5, tw / 2, (bh / 5).max(1), xe, 0x111111, 1.0);
                } else {
                    fill_to(cv, tx, y, tw, bh, xe, 0x127A3E, 1.0);
                    fill_to(cv, tx + tw / 4, y + bh / 4, tw / 2, bh / 2, xe, 0xE8B21E, 1.0);
                    fill_to(cv, tx + tw * 3 / 8, y + bh / 4, tw / 4, bh / 2, xe, 0xB3261E, 1.0);
                }
                tx += tw;
                i += 1;
            }
            cv.fill(x, y + bh, w, one, 0x111111, 1.0);
        }
        T_ADIRE => {
            // indigo with pale rings and zigzags
            cv.fill(x, y, w, bh, 0x1B2A4A, 1.0);
            let tw = (bh as f32 * 1.7) as i32;
            let mut tx = x + one;
            let mut i = 0;
            while tx + tw <= xe {
                let (cx, cy) = (tx as f32 + tw as f32 / 2.0, y as f32 + bh as f32 / 2.0);
                if i % 2 == 0 {
                    let d = (bh as f32 * 0.72).max(3.0);
                    cv.round_frame((cx - d / 2.0) as i32, (cy - d / 2.0) as i32, d as i32, d as i32, d / 2.0, (k as f32).max(1.0), 0xC9D6EC, 0.85);
                    cv.fill(cx as i32, cy as i32, one, one, 0xC9D6EC, 0.9);
                } else {
                    let amp = bh as f32 * 0.26;
                    let n = 4;
                    let pts: Vec<(f32, f32)> = (0..=n).map(|j| (tx as f32 + tw as f32 * j as f32 / n as f32, cy + if j % 2 == 0 { -amp } else { amp })).collect();
                    cv.polyline(&pts, (k as f32).max(1.0), 0xC9D6EC, 0.85);
                }
                tx += tw;
                i += 1;
            }
            cv.fill(x, y + bh, w, one, 0xC9D6EC, 0.35);
        }
        _ => {
            // bogolan: mud brown, a cream line, then triangles and dots in a row
            cv.fill(x, y, w, bh, 0x3A2416, 1.0);
            cv.fill(x, y, w, one, 0xE9DCC3, 0.9);
            let tw = (bh as f32 * 1.3) as i32;
            let mut tx = x + one;
            let mut i = 0;
            while tx + tw <= xe {
                let (x0, y0) = (tx as f32, y as f32 + bh as f32 * 0.25);
                if i % 2 == 0 {
                    let tw2 = tw as f32 * 0.7;
                    cv.fill_poly(&[(x0 + tw as f32 * 0.15, y0), (x0 + tw as f32 * 0.15 + tw2, y0), (x0 + tw as f32 / 2.0, y0 + bh as f32 * 0.55)], 0xE9DCC3, 0.9);
                } else {
                    let d = (bh as f32 * 0.22).max(2.0) as i32;
                    let cy = y + bh / 2 - d / 2;
                    cv.round_rect(tx + tw / 4 - d / 2, cy, d, d, d as f32 / 2.0, 0xE9DCC3, 0.9);
                    cv.round_rect(tx + tw * 3 / 4 - d / 2, cy, d, d, d as f32 / 2.0, 0xE9DCC3, 0.9);
                }
                tx += tw;
                i += 1;
            }
            cv.fill(x, y + bh - one, w, one, 0xE9DCC3, 0.5);
        }
    }
}

/// The cloth's pattern down a narrow strip.
fn textile_strip(cv: &mut Canvas, t: u8, x: i32, y: i32, sw: i32, h: i32, k: f64) {
    if h <= 0 {
        return;
    }
    let ye = y + h;
    let one = ((k).round() as i32).max(1);
    let cut = |cv: &mut Canvas, yy: i32, hh: i32, rgb: u32| {
        let hh = hh.min(ye - yy);
        if hh > 0 {
            cv.fill(x, yy, sw, hh, rgb, 1.0);
        }
    };
    match t {
        T_KENTE => {
            let bhh = (sw * 2).max(3);
            let cols = [0xE8B21Eu32, 0x127A3E, 0xE8B21E, 0xB3261E, 0x127A3E, 0x111111];
            let mut yy = y;
            let mut i = 0;
            while yy < ye {
                cut(cv, yy, bhh, cols[i % cols.len()]);
                yy += bhh;
                i += 1;
            }
            cv.fill(x + sw, y, one, h, 0x111111, 1.0);
        }
        T_ADIRE => {
            cv.fill(x, y, sw, h, 0x1B2A4A, 1.0);
            let d = (sw as f32 * 0.8).max(3.0);
            let gap = (sw as f32 * 2.6) as i32;
            let mut yy = y + gap / 3;
            while yy + d as i32 <= ye {
                cv.round_frame(x + ((sw as f32 - d) / 2.0) as i32, yy, d as i32, d as i32, d / 2.0, (k as f32 * 0.8).max(1.0), 0xC9D6EC, 0.8);
                yy += gap;
            }
            cv.fill(x + sw, y, one, h, 0xC9D6EC, 0.3);
        }
        _ => {
            cv.fill(x, y, sw, h, 0x3A2416, 1.0);
            let gap = (sw as f32 * 1.4).max(4.0) as i32;
            let mut yy = y + gap / 2;
            let mut i = 0;
            while yy < ye - one {
                if i % 3 == 2 {
                    let d = (sw / 3).max(2);
                    cv.round_rect(x + (sw - d) / 2, yy - d / 2, d, d, d as f32 / 2.0, 0xE9DCC3, 0.9);
                } else {
                    cv.fill(x + sw / 5, yy, sw * 3 / 5, one.max(sw / 6), 0xE9DCC3, 0.85);
                }
                yy += gap;
                i += 1;
            }
            cv.fill(x + sw, y, one, h, 0xE9DCC3, 0.4);
        }
    }
}
