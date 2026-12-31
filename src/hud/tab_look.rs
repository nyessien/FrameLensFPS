//! The Look tab: style, colour, text and size, panel.

use super::*;

pub(super) fn tab_look(p: &mut P, st: &Settings) {
    let hit0 = p.hits.len();
    let lw = 1036.0;
    let (sx, sw_) = (1088.0, 480.0);
    let comb = st.combined_now();
    let mixing = st.mix && !comb;
    // which styles are in use: what applies depends on them
    let used: Vec<i32> = if mixing { st.style_sec.to_vec() } else { vec![st.style_all] };
    let themed: Vec<i32> = used.iter().cloned().filter(|&v| crate::overlay::theme_of_style(v).is_some()).collect();
    let any_plain = used.iter().any(|&v| crate::overlay::theme_of_style(v).is_none());
    let group_head = |p: &mut P, x: f64, y: f64, t: &str| p.text(x, y, 300.0, 16.0, t, Face::Bold, 11.0, lime(), LEFT);

    prof_mark("styles");
    // ---- STYLE ----
    group_head(p, 32.0, 106.0, "STYLE");
    let cur_style = if mixing { st.style_sec[0] } else { st.style_all };
    let in_use: Vec<usize> = used.iter().map(|&v| settings::group_of_style(v)).collect();
    let all_i = settings::STYLE_GROUPS.len();
    // the group last picked (kept in the settings), else the group of the
    // style in use
    let grp = if (0..=all_i as i32).contains(&st.style_group) { st.style_group as usize } else { in_use.first().copied().unwrap_or(all_i) };
    let _ = cur_style;
    let list: Vec<i32> = if grp >= all_i { settings::shown_styles() } else { settings::STYLE_GROUPS[grp].1.to_vec() };
    let per_row = 8;
    let (tile_h, row_h) = (58.0, 64.0);
    let rows = (list.len() + per_row - 1) / per_row;
    let card_y = 126.0;
    let tiles_y = card_y + 50.0;
    let foot_y = tiles_y + rows as f64 * row_h + 2.0;
    let card_h = foot_y + 40.0 - card_y;
    p.fill(32.0, card_y, lw, card_h, CARD);
    p.border(32.0, card_y, lw, card_h, LINE);
    let gw = 100.0;
    for (i, (name, _)) in settings::STYLE_GROUPS.iter().enumerate() {
        let gx = 46.0 + i as f64 * (gw + 6.0);
        p.button(gx, card_y + 12.0, gw, 28.0, name, grp == i, 11.0, Act::StyleGroup(i));
        if in_use.contains(&i) {
            p.fill(gx + gw - 10.0, card_y + 16.0, 6.0, 6.0, if grp == i { ink() } else { lime() });
        }
    }
    p.button(32.0 + lw - 14.0 - gw, card_y + 12.0, gw, 28.0, "ALL", grp == all_i, 11.0, Act::StyleGroup(all_i));
    let tw_ = (lw - 28.0 - 8.0 * (per_row as f64 - 1.0)) / per_row as f64;
    for (n, &sv) in list.iter().enumerate() {
        let sv = sv as usize;
        let (col, row) = (n % per_row, n / per_row);
        let x = 46.0 + col as f64 * (tw_ + 8.0);
        let y = tiles_y + row as f64 * row_h;
        let chosen = !mixing && st.style_all == sv as i32;
        p.fill(x, y, tw_, tile_h, 0x0C1117);
        p.border(x, y, tw_, tile_h, if chosen { lime() } else { LINE2 });
        if crate::overlay::theme_of_style(sv as i32).is_some() {
            p.fill(x + 6.0, y + 6.0, tw_ - 12.0, 32.0, 0x1C2733);
            let k = p.k;
            let (tw, th) = (((tw_ - 58.0) * k) as i32, (26.0 * k) as i32);
            THEME_SAMPLES.with(|m| {
                let mut m = m.borrow_mut();
                let cv = m.entry((sv as u8, tw, th)).or_insert_with(|| crate::overlay::theme_sample(crate::overlay::theme_of_style(sv as i32).unwrap_or(0), tw, th, k));
                p.cv.draw_canvas(cv, ((x + 26.0) * k) as i32, ((y + 9.0) * k) as i32);
            });
        } else {
            mini_style(p, x + 6.0, y + 6.0, tw_ - 12.0, 32.0, sv);
        }
        let letter = settings::style_letter(sv as i32);
        p.fill(x + 6.0, y + 6.0, 16.0, 16.0, if chosen { lime() } else { 0x2A3440 });
        p.text(x + 6.0, y + 6.0, 16.0, 16.0, &letter, Face::Bold, 10.0, if chosen { ink() } else { TEXT }, CENTRE);
        p.text(x + 4.0, y + 39.0, tw_ - 8.0, 16.0, &STYLES[sv].to_uppercase(), Face::Bold, 10.0, if chosen { lime() } else { TEXT }, CENTRE);
        p.hit(x, y, tw_, tile_h, Act::StyleAll(sv as i32));
    }
    // the line under the tiles: one short hint, and (horizontal only) Compact and mixing
    if comb {
        p.text(46.0, foot_y, lw - 28.0, 30.0, "Vertical: everything in one panel, in this style. Horizontal (Place tab) is one slim line, with a style per section if you like. Amber and red: see App settings, Alerts.",
               Face::Medium, 11.5, FAINT, LEFT);
    } else {
        p.text(46.0, foot_y, 560.0, 30.0, "Horizontal: one slim line across the screen. Glass pill keeps its own pill.", Face::Medium, 11.5, FAINT, LEFT);
        p.button(32.0 + lw - 14.0 - 286.0, foot_y + 1.0, 116.0, 28.0, "ONE STYLE", !st.mix, 11.0, Act::Mix(false));
        p.button(32.0 + lw - 14.0 - 164.0, foot_y + 1.0, 164.0, 28.0, "MIX BY SECTION", st.mix, 11.0, Act::Mix(true));
    }
    let mut y = card_y + card_h + 10.0;
    // a style per section (mixing only)
    if mixing {
        let ps_y = y;
    let ps_row = 31.0;
    p.card(32.0, ps_y, lw, 5.0 * ps_row + 10.0, 0x0C1117, LINE);
    // (Cooling joined System in 1.0.5: no row of its own)
    let sections = ["FRAME", "GPU", "CPU", "SYSTEM", "", "SSD"];
    let step = 27.0;
    let first_bx = 32.0 + lw - 16.0 - 150.0 - list.len() as f64 * step;
    for (g, name) in sections.iter().enumerate() {
        if comb {
            break;
        }
        if name.is_empty() {
            continue;
        }
        let y = ps_y + 5.0 + (if g > 4 { g - 1 } else { g }) as f64 * ps_row;
        let title = if matches!(g, 0 | 3 | 4) { name.to_string() } else { crate::overlay::group_title(g, st).to_uppercase() };
        p.text(48.0, y, first_bx - 60.0, ps_row, &title, Face::Semi, 12.5, if st.mix { TEXT } else { FAINT }, LEFT);
        for (n, &s) in list.iter().enumerate() {
            let bx = first_bx + n as f64 * step;
            let on = st.mix && st.style_sec[g] == s;
            let letter = settings::style_letter(s);
            let by = y + (ps_row - 24.0) / 2.0;
            if on {
                p.fill(bx, by, 24.0, 24.0, lime());
                p.text(bx, by, 24.0, 24.0, &letter, Face::Mono, 11.5, ink(), CENTRE);
            } else {
                p.border(bx, by, 24.0, 24.0, if s >= 9 { 0x3A4656 } else { LINE2 });
                p.text(bx, by, 24.0, 24.0, &letter, Face::Mono, 11.5, if st.mix { MUTED } else { FAINT }, CENTRE);
            }
            p.hit(bx, by, 24.0, 24.0, Act::StyleSec(g, s));
        }
        let chosen = STYLES[st.style_of(g) as usize].to_uppercase();
        p.text(32.0 + lw - 150.0, y, 134.0, ps_row, &chosen, Face::Semi, 11.5, MUTED, RIGHT);
        if g < 5 {
            p.fill(48.0, y + ps_row - 1.0, lw - 32.0, 1.0, LINE3);
        }
    }

        y = ps_y + 5.0 * ps_row + 20.0;
    }

    prof_mark("colour");
    // ---- COLOUR and TEXT AND SIZE, side by side ----
    let hw = (lw - 12.0) / 2.0;
    let (cx, tx) = (32.0, 32.0 + hw + 12.0);
    group_head(p, cx, y, "COLOUR");
    group_head(p, tx, y, "TEXT AND SIZE");
    let cy = y + 20.0;
    let edge_lines = any_plain;
    let ch: f64 = if edge_lines { 164.0 } else { 124.0 };
    let has_note = !themed.is_empty();
    let th_ = if has_note { 232.0 } else { 180.0 };
    let bh = ch.max(th_);
    p.fill(cx, cy, hw, bh, CARD);
    p.border(cx, cy, hw, bh, LINE);
    let (an, _) = settings::ACCENTS[(st.accent.max(0) as usize).min(settings::ACCENTS.len() - 1)];
    p.heading(cx + 14.0, cy + 12.0, &format!("ACCENT \u{b7} {}", an.to_uppercase()));
    for (i, (_, c)) in settings::ACCENTS.iter().enumerate() {
        let x = cx + 14.0 + i as f64 * 26.0;
        if st.accent == i as i32 {
            p.fill(x - 2.0, cy + 32.0, 26.0, 26.0, TEXT);
            p.fill(x, cy + 34.0, 22.0, 22.0, BG);
        }
        p.fill(x + 2.0, cy + 36.0, 18.0, 18.0, *c);
        p.hit(x - 2.0, cy + 32.0, 26.0, 26.0, Act::Accent(i as i32));
    }
    let row = |p: &mut P, x: f64, y: f64, t: &str| p.text(x, y, 140.0, 28.0, t, Face::Semi, 10.5, MUTED, LEFT);
    row(p, cx + 14.0, cy + 72.0, "NUMBERS");
    p.button(cx + 124.0, cy + 72.0, 96.0, 28.0, "ACCENT", st.hud_colours, 11.0, Act::Hud(true));
    p.button(cx + 224.0, cy + 72.0, 116.0, 28.0, "PER SENSOR", !st.hud_colours, 11.0, Act::Hud(false));
    p.tick(cx + 356.0, cy + 79.0, 14.0, st.cb_safe);
    p.text(cx + 376.0, cy + 72.0, hw - 390.0, 28.0, "Colour-blind safe", Face::Semi, 11.5, if st.cb_safe { TEXT } else { MUTED }, LEFT);
    p.hit(cx + 350.0, cy + 72.0, hw - 360.0, 28.0, Act::CbSafe(!st.cb_safe));
    if edge_lines {
        // only styles with accent lines down their sides
        row(p, cx + 14.0, cy + 112.0, "ACCENT LINES");
        for (j, l) in ["LEFT", "BOTH SIDES", "NONE"].iter().enumerate() {
            let bw = [70.0, 104.0, 70.0][j];
            let bx = cx + 124.0 + [0.0, 74.0, 182.0][j];
            p.button(bx, cy + 112.0, bw, 28.0, l, st.edge_lines == j as i32, 10.5, Act::EdgeLines(j as i32));
        }
    }
    // text and size
    p.fill(tx, cy, hw, bh, CARD);
    p.border(tx, cy, hw, bh, LINE);
    p.heading(tx + 14.0, cy + 12.0, "OVERLAY FONT");
    let n = settings::FONTS.len() as i32;
    let cur = st.font.clamp(0, n - 1);
    let (label, name) = settings::FONTS[cur as usize];
    let fw = hw - 28.0;
    let fxx = tx + 14.0;
    // themed styles use their own fonts: say so, unless Use my font brings it in
    let only_theme = !any_plain && !st.font_figures;
    let fcol = if only_theme { FAINT } else { TEXT };
    if only_theme {
        p.off = Some("This style draws its own fonts: tick Use my font for figures to bring yours in".into());
    }
    p.button(fxx, cy + 32.0, 30.0, 32.0, "<", false, 13.0, Act::Font((cur + n - 1) % n));
    p.fill(fxx + 34.0, cy + 32.0, fw - 68.0, 32.0, 0x0C1117);
    p.border(fxx + 34.0, cy + 32.0, fw - 68.0, 32.0, LINE2);
    p.text(fxx + 44.0, cy + 32.0, fw - 220.0, 32.0, label, Face::Semi, 12.0, fcol, LEFT);
    if draw::font_installed(name) {
        p.text(fxx + fw - 160.0, cy + 32.0, 120.0, 32.0, "144 FPS", Face::OMono, 16.0, if only_theme { FAINT } else { lime() }, RIGHT);
    } else {
        p.text(fxx + fw - 190.0, cy + 32.0, 150.0, 32.0, "not installed", Face::Medium, 12.0, AMBER, RIGHT);
    }
    p.hit(fxx + 34.0, cy + 32.0, fw - 68.0, 32.0, Act::Font((cur + 1) % n));
    p.button(fxx + fw - 30.0, cy + 32.0, 30.0, 32.0, ">", false, 13.0, Act::Font((cur + 1) % n));
    p.off = None;
    let mut ty = cy + 72.0;
    if has_note {
        let who = if themed.len() == 1 && !mixing { format!("{} has its own fonts", STYLES[themed[0] as usize]) }
                  else { "Themed sections have their own fonts".to_string() };
        let tail = if st.font_figures { ": yours is used for the figures." } else { ": tick below to use yours." };
        p.text(fxx, ty, fw, 18.0, &format!("{who}{tail}"), Face::Medium, 11.5, AMBER, LEFT);
        ty += 24.0;
        p.tick(fxx, ty + 2.0, 14.0, st.font_figures);
        p.text(fxx + 22.0, ty - 2.0, fw - 22.0, 22.0, "Use my font for figures", Face::Semi, 12.5, TEXT, LEFT);
        p.text(fxx + 22.0, ty + 16.0, fw - 22.0, 18.0, "Headings and FPS keep the style's font.", Face::Medium, 11.0, FAINT, LEFT);
        p.hit(fxx - 4.0, ty - 4.0, fw, 40.0, Act::FontFigures);
        ty += 44.0;
    }
    // size and FPS size, side by side
    let sl_w = (fw - 16.0) / 2.0;
    for (i, (t, v, lo, hi, sl)) in [("SIZE", st.scale, 60, 250, Slider::Size), ("FPS SIZE", st.fps_size, 75, 300, Slider::FpsSize)].into_iter().enumerate() {
        let x = fxx + i as f64 * (sl_w + 16.0);
        p.text(x, ty, sl_w, 18.0, t, Face::Semi, 10.5, MUTED, LEFT);
        p.text(x, ty, sl_w, 18.0, &format!("{v}%"), Face::Mono, 11.5, lime(), RIGHT);
        p.slider(x, ty + 30.0, sl_w, v, lo, hi, sl);
    }
    // units (was its own page in App settings): the superscript button shows what it does
    let uy = ty + 54.0;
    p.fill(fxx, uy - 8.0, fw, 1.0, 0x161C24);
    p.text(fxx, uy, 100.0, 28.0, "UNITS", Face::Semi, 10.5, MUTED, LEFT);
    // (°C and °F share the row, so the panel stays as tall as before and the
    // preview never covers it)
    let tbw = 46.0;
    let ubw = ((fw - 100.0 - 6.0 - 14.0 - 2.0 * tbw - 4.0) / 2.0).min(170.0);
    p.button(fxx + 100.0, uy, ubw, 28.0, "NORMAL \u{b7} 7.0 ms", !st.units_sup, 10.5, Act::UnitsSup(false));
    let bx = fxx + 106.0 + ubw;
    p.button(bx, uy, ubw, 28.0, "", st.units_sup, 10.5, Act::UnitsSup(true));
    let ink_c = if st.units_sup { ink() } else { TEXT };
    let ulw = p.width("SUPERSCRIPT \u{b7} 7.0", Face::Bold, 10.5);
    let uuw = p.width("ms", Face::Bold, 7.0);
    let usx = bx + (ubw - ulw - uuw - 2.0) / 2.0;
    p.text(usx, uy, ulw + 2.0, 28.0, "SUPERSCRIPT \u{b7} 7.0", Face::Bold, 10.5, ink_c, LEFT);
    p.text(usx + ulw + 2.0, uy - 4.0, uuw + 2.0, 28.0, "ms", Face::Bold, 7.0, ink_c, LEFT);
    // temperatures in °C or °F: everywhere (kept in °C, so alert limits stay put)
    let tx0 = bx + ubw + 14.0;
    p.button(tx0, uy, tbw, 28.0, "\u{b0}C", !st.temp_f, 11.0, Act::TempF(false));
    p.button(tx0 + tbw + 4.0, uy, tbw, 28.0, "\u{b0}F", st.temp_f, 11.0, Act::TempF(true));

    prof_mark("panel");
    // ---- PANEL, in the side column: only what applies ----
    group_head(p, sx, 106.0, "PANEL");
    let mut py = 126.0;
    let edge_row = st.style_all == 5;
    let rows_n = if st.background == 2 { 4.0 } else { 5.0 } + if edge_row { 1.0 } else { 0.0 };
    let pch = 16.0 + rows_n * 50.0;
    p.fill(sx, py, sw_, pch, CARD);
    p.border(sx, py, sw_, pch, LINE);
    py += 12.0;
    // each choice as wide as its words (cells hug what they hold)
    let seg = |p: &mut P, y: f64, title: &str, opts: &[(&str, bool, Act)]| {
        p.text(sx + 14.0, y, 150.0, 34.0, title, Face::Semi, 10.5, MUTED, LEFT);
        let mut bx = sx + 150.0;
        for (l, on, act) in opts.iter() {
            let bw = p.width(l, Face::Bold, 10.5) + 24.0;
            p.button(bx, y + 2.0, bw, 30.0, l, *on, 10.5, act.clone());
            bx += bw + 6.0;
        }
    };
    seg(p, py, "BACKGROUND", &[("GLASS", st.background == 0, Act::Bg(0)), ("CLEAR", st.background == 1, Act::Bg(1)), ("SOLID", st.background == 2, Act::Bg(2))]);
    py += 50.0;
    if st.background != 2 {
        // tint only matters for glass and clear
        p.text(sx + 14.0, py, 150.0, 34.0, "TINT", Face::Semi, 10.5, MUTED, LEFT);
        p.text(sx + sw_ - 70.0, py, 56.0, 34.0, &format!("{}%", st.tint), Face::Mono, 11.5, lime(), RIGHT);
        p.slider(sx + 150.0, py + 17.0, sw_ - 240.0, st.tint, 0, 100, Slider::Tint);
        py += 50.0;
    }
    // Glass pill is its own slim pill: its names stay on or off
    if comb || (!st.mix && st.style_all == 0) {
        seg(p, py, "SHOW NAMES", &[("ON", st.names, Act::NamesSet(true)), ("OFF", !st.names, Act::NamesSet(false))]);
    } else {
        // the slim line: a small name over each figure, before it, only where
        // two could be confused, or none
        seg(p, py, "NAMES", &[("ABOVE", st.cnames == 2, Act::CNames(2)), ("BEFORE", st.cnames == 3, Act::CNames(3)),
                               ("WHERE NEEDED", st.cnames == 1, Act::CNames(1)), ("OFF", st.cnames == 0, Act::CNames(0))]);
    }
    py += 50.0;
    seg(p, py, "GAME NAME", &[("SHOW", st.game_name, Act::GameName(true)), ("HIDE", !st.game_name, Act::GameName(false))]);
    py += 50.0;
    seg(p, py, "HARDWARE NAMES", &[("FULL", st.hw_names == 0, Act::HwNames(0)), ("SHORT", st.hw_names == 1, Act::HwNames(1)), ("GPU/CPU", st.hw_names == 2, Act::HwNames(2))]);
    py += 50.0;
    // No panel: a soft shadow or a thin outline round the text
    if edge_row {
        seg(p, py, "TEXT EDGE", &[("SHADOW", !st.outline, Act::Outline(false)), ("OUTLINE", st.outline, Act::Outline(true))]);
        py += 50.0;
    }
    p.text(sx, py + 8.0, sw_, 36.0, "Frame panel order and FPS beside the other figures are on the Place tab.", Face::Medium, 11.0, FAINT, LEFT);

    prof_mark("preview_start");
    // ---- PREVIEW: a strip along the bottom, a fifth of the tab ----
    let big = LOOK_BIG.load(std::sync::atomic::Ordering::Relaxed);
    let (vx, vy, vw, vh) = if big {
        p.hits.truncate(hit0);
        p.fill(0.0, 101.0, 1600.0, 900.0, BG);
        (32.0, 116.0, 1536.0, 800.0)
    } else {
        // straight under the controls, using the rest of the tab (never less
        // than a fifth of it)
        let top = (cy + bh + 14.0).max(py + 50.0).min(752.0);
        (32.0, top, 1536.0, (916.0 - top).max(164.0))
    };
    p.scene(vx, vy, vw, vh);
    p.text(vx + 12.0, vy + 6.0, 200.0, 18.0, "PREVIEW", Face::Bold, 10.5, 0xFFFFFF, LEFT);
    p.button(vx + vw - 104.0, vy + 8.0, 92.0, 24.0, if big { "CLOSE (ESC)" } else { "ENLARGE" }, big, 10.0, Act::LookBig);
    let k = p.k;
    let (ax, ay, aw, ah) = (p.s(vx), p.s(vy), p.s(vw), p.s(vh));
    let mut strip = draw::Canvas::new(aw, ah);
    let ov = crate::overlay::preview(st);
    prof_mark("preview_built");
    let m = (14.0 * k) as i32;
    if comb {
        // vertical: the panel at true size on the right (its top, when it's taller
        // than the strip) and the compact line on the left
        let px_ = aw - ov.w - m - (110.0 * k) as i32;
        strip.draw_canvas(&ov, px_, (36.0 * k) as i32);
        if !big {
            // the compact line in the room to the left of the panel
            let mut st2 = st.clone();
            st2.horizontal = true;
            st2.compact = true;
            st2.mix = false;
            let line = crate::overlay::preview(&st2);
            let room = (px_ - 2 * m).max(0);
            let mut clip = draw::Canvas::new(room.max(1), line.h.max(1));
            clip.draw_canvas(&line, 0, 0);
            strip.draw_canvas(&clip, m, ah - line.h - m);
        }
    } else {
        strip.draw_canvas(&ov, m, (36.0 * k) as i32);
    }
    p.cv.draw_canvas(&strip, ax, ay);
    if !big && comb {
        // the panel fades out at the strip's bottom edge
        p.cv.fade(ax + aw - ov.w - m - (110.0 * k) as i32, ay + ah - (26.0 * k) as i32, ov.w, (26.0 * k) as i32, 0x20262C, 0.0, 0.85, true);
    }
}
