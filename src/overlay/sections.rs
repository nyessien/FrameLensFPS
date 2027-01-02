//! Building each section of the panel: readings, cards and the frame time graph.

use super::*;

pub(super) fn section(c: &Ctx, g: usize, items: &[usize], horizontal: bool) -> Block {
    FIG_G.with(|v| v.set(g));
    CB_NOW.with(|v| v.set(c.st.cb_safe));
    MINE_NOW.with(|v| v.set(c.st.font_figures));
    let style = c.st.style_of(g);
    let compact = compact_of(c.st, g);
    METER_NOW.with(|v| v.set(style == STYLE_METER));
    let b = section_in(c, g, items, horizontal, style, compact);
    METER_NOW.with(|v| v.set(false));
    b
}

fn section_in(c: &Ctx, g: usize, items: &[usize], horizontal: bool, style: i32, compact: bool) -> Block {
    let Some(t) = theme_of_style(style) else {
        if !compact {
            return section_base(c, g, items, horizontal);
        }
        // compact: laid out like the Glass pill on that style's panel
        let mut st2 = c.st.clone();
        st2.mix = false;
        st2.style_all = 0;
        let c2 = Ctx { k: c.k, st: &st2, s: c.s, graph: c.graph, hist: c.hist };
        COMPACT_NOW.with(|v| v.set(true));
        let mut b = section_base(&c2, g, items, true);
        COMPACT_NOW.with(|v| v.set(false));
        b.panel = panel_of(style);
        // the accent line follows the Look tab (left, both sides or none),
        // as on every other panel
        b.edge = c.st.accent();
        b.lvl = items.iter().filter_map(|&i| c.s.levels.get(METRICS[i].key)).cloned().max().unwrap_or(0);
        return b;
    };
    // lay it out as the List style (compact as the Glass pill)
    let mut st2 = c.st.clone();
    st2.mix = false;
    st2.style_all = if compact { 0 } else { 1 };
    // figures in one colour, so only real alerts come out amber or red
    st2.hud_colours = true;
    let c2 = Ctx { k: c.k, st: &st2, s: c.s, graph: c.graph, hist: c.hist };
    // the combined panel: every style the same size
    let combined = c.st.combined_now();
    COMPACT_NOW.with(|v| v.set(compact));
    SECTOR_NOW.with(|v| v.set(t == T_SECTOR));
    let mut b = measuring_as(Some(t), c.k, || section_base(&c2, g, items, horizontal));
    SECTOR_NOW.with(|v| v.set(false));
    COMPACT_NOW.with(|v| v.set(false));
    let th = theme(t);
    // chips (frame generation, bottleneck): a filled box with dark text after it
    for i in 0..b.ops.len().saturating_sub(1) {
        let is_chip = matches!((&b.ops[i], &b.ops[i + 1]), (Op::Fill { .. }, Op::Text { rgb, .. }) if *rgb == CHIP_INK);
        if !is_chip {
            continue;
        }
        let fg = matches!(&b.ops[i + 1], Op::Text { s, .. } if is_fg_tag(s));
        let bg = if fg && th.tag_bg != 0 { th.tag_bg } else if fg { th.tag_fg } else { th.head_rgb };
        let lum = ((bg >> 16) & 255) * 3 + ((bg >> 8) & 255) * 6 + (bg & 255);
        if let Op::Fill { rgb, a, .. } = &mut b.ops[i] {
            *rgb = bg;
            *a = 1.0;
        }
        if let Op::Text { rgb, .. } = &mut b.ops[i + 1] {
            *rgb = if lum > 1100 { CHIP_DARK } else { CHIP_LIGHT };
        }
    }
    // the combined panel: one padding for every style, so they're the same size
    // the slim line: thin, only room for the style's decoration
    let pad = c.px(if combined { 5.0 } else if compact { THIN_PAD } else { th.pad });
    shift_ops(&mut b.ops, pad, pad);
    b.w += pad * 2;
    b.h += pad * 2;
    b.panel = theme_panel(t, g);
    b.edge = 0;
    // the worst alert in the section: glass takes on its colour
    b.lvl = items.iter().filter_map(|&i| c.s.levels.get(METRICS[i].key)).cloned().max().unwrap_or(0);
    b
}

pub(super) fn section_base_at(c: &Ctx, g: usize, items: &[usize], horizontal: bool) -> Block {
    FIG_G.with(|v| v.set(g));
    let st = c.st;
    let s = c.s;
    let style = st.style_of(g);
    let mut ops = Vec::new();
    let pad = c.px(10.0);
    LAT_STAR.with(|v| v.set(s.fs.as_ref().map_or(false, |f| f.lat_src == 2)));
    let label = |i: usize| -> String {
        // latency: "Latency" from Reflex, "Latency*" from PresentMon
        if METRICS[i].key == "lat" && LAT_STAR.with(|c| c.get()) { format!("{}*", METRICS[i].short) } else { short_label(i) }
    };
    let key = |i: usize| METRICS[i].key;
    let val = |i: usize| shown_with(key(i), s, st);
    let col = |i: usize| colour_of(key(i), &val(i), s, st);
    let names = st.names;
    let heading = if g == 0 { String::new() } else { group_title(g, st).to_uppercase() };
    let head_px = c.px(11.0);
    let lab_px = c.px(13.0);
    let val_px = c.px(15.0);
    let big_px = c.px(34.0);
    let fs = s.fs.as_ref();
    let frame = g == 0;
    let has_fps = items.iter().any(|&i| key(i) == "fps");
    // the frame time bar was removed in 1.48 (the frame time graph took its place)
    // the frame time number can be turned off while the graph stays
    let items: Vec<usize> = items.iter().cloned().filter(|&i| !(key(i) == "ft" && !st.ft_number)).collect();
    let edge = if style == 5 { 0 } else { c.st.accent() };
    // in one-line layouts the FPS goes first, in the middle or last
    let items: Vec<usize> = if style == 0 || horizontal {
        let mut v: Vec<usize> = items.iter().cloned().filter(|&i| key(i) != "fps").collect();
        if let Some(f) = items.iter().cloned().find(|&i| key(i) == "fps") {
            let at = match st.fps_pos { 1 => v.len() / 2, 2 => v.len(), _ => 0 };
            v.insert(at, f);
        }
        v
    } else {
        items
    };

    // extra frame figures: frame generation
    let fg_tag = if fg_tag_wanted(st, fs.is_some()) { fs.and_then(fg_text) } else { None };
    let real = if frame && st.real_fps { fs.and_then(|f| f.rendered).map(|r| format!("{r:.0}")) } else { None };

    if style == 0 {
        // ---- A: a pill of values only (also the slim line every style goes
        // into across the top, named as the Look tab says) ----
        // names: -1 the Glass pill itself, 0 off, 1 where needed, 2 above, 3 before, 4 below
        let cmode = if COMPACT_NOW.with(|v| v.get()) { st.cnames } else { -1 };
        let above = cmode == 2;
        let below = cmode == 4;
        let stacked = above || below;
        let mut x = c.px(14.0);
        let h = c.px(if stacked { 42.0 } else { 34.0 });
        let show_head = if cmode >= 0 { cmode != 0 } else { names };
        if !heading.is_empty() && show_head {
            let (w, _) = draw::measure(&heading, Face::OBold, head_px);
            x += brand_name_ops(&mut ops, c, x, 0, w, h, &heading, head_px, brand_head(g));
            x += w + c.px(10.0);
        }
        // where needed: only figures that share a unit with another in the section
        let units: Vec<String> = items.iter().map(|&i| unit_of(&val(i))).collect();
        let shared = |n: usize| !units[n].is_empty() && units.iter().filter(|u| **u == units[n]).count() > 1;
        let small_px = c.px(9.5);
        // a small name over (or under) each figure
        let (ny, nh) = if below { (h - c.px(16.0), c.px(12.0)) } else { (c.px(5.0), c.px(12.0)) };
        let (vy, vh) = if above { (c.px(16.0), h - c.px(19.0)) } else if below { (c.px(3.0), h - c.px(19.0)) } else { (0, h) };
        for (n, &i) in items.iter().enumerate() {
            if n > 0 {
                x += c.px(12.0);
            }
            let big = key(i) == "fps";
            let px = if big { c.px(20.0 * st.fps_size as f64 / 100.0) } else { c.px(14.0) };
            let nm: Option<String> = match cmode {
                // the Glass pill: the frame figures have no heading to go by,
                // so each is named (FPS stays big and plain)
                // (and the FPS says FPS before it, as every other style does)
                -1 if frame && names => compact_name(key(i)).map(|v| v.to_string()).or_else(|| Some(if big { "FPS".to_string() } else { tiny_name(i) })),
                -1 => compact_name(key(i)).map(|v| v.to_string()),
                0 => None,
                1 => compact_name(key(i)).map(|v| v.to_string()).or_else(|| (shared(n) && !big).then(|| tiny_name(i))),
                _ => Some(if big { "FPS".to_string() } else { tiny_name(i) }),
            };
            let w = slot_w(i, &val(i), Face::OMono, px, st);
            if stacked && !big {
                // a small name over (or under) the figure
                let nm = nm.unwrap_or_default();
                let nw = draw::measure(&nm, Face::OBold, small_px).0 + c.px(2.0);
                let cw = nw.max(w);
                ops.push(text_op(x, ny, nw, nh, &nm, Face::OBold, small_px, HEAD, LEFT));
                ops.push(text_op(x, vy, w, vh, &val(i), Face::OMono, px, col(i), LEFT));
                if METER_NOW.with(|v| v.get()) {
                    let by = if below { vy + vh - c.px(1.0) } else { h - c.px(5.0) };
                    meter_ops(&mut ops, key(i), s, x, by, w, c.px(2.0).max(1), col(i));
                }
                x += cw;
            } else {
                if let Some(nm) = nm.as_ref() {
                    // a little room to spare, so a name is never cut short ("STUTTE...")
                    let nw = draw::measure(nm, Face::OBold, head_px).0 + c.px(3.0);
                    ops.push(text_op(x, 0, nw, h, nm, Face::OBold, head_px, HEAD, LEFT));
                    x += nw + c.px(4.0);
                }
                // the figure straight after its name; the room kept for longer
                // figures goes after it, not between the name and the figure
                ops.push(text_op(x, 0, w, h, &val(i), Face::OMono, px, col(i), LEFT));
                // Meter: its bar along the bottom of the figure
                if METER_NOW.with(|v| v.get()) {
                    meter_ops(&mut ops, key(i), s, x, h - c.px(6.0), w, c.px(2.0).max(1), col(i));
                }
                x += w;
            }
            // with frame generation and REAL ticked: the game's own frame rate,
            // after a thin divider ("150 | 50"), or named REAL when names are on
            if let Some(rv) = real.as_ref().filter(|_| big) {
                let rw = draw::measure(&digit_shape(rv), Face::OMono, px).0;
                if cmode <= 0 {
                    x += c.px(7.0);
                    ops.push(Op::Fill { x, y: h / 2 - px * 2 / 5, w: c.px(1.5).max(1), h: px * 4 / 5, rgb: HEAD, a: 0.7 });
                    x += c.px(1.5).max(1) + c.px(7.0);
                    ops.push(text_op(x, 0, rw, h, rv, Face::OMono, px, col(i), LEFT));
                    x += rw;
                } else {
                    x += c.px(12.0);
                    let rpx = c.px(14.0);
                    let rw = draw::measure(&digit_shape(rv), Face::OMono, rpx).0;
                    if stacked {
                        let nw = draw::measure("REAL", Face::OBold, small_px).0;
                        ops.push(text_op(x, ny, nw, nh, "REAL", Face::OBold, small_px, HEAD, LEFT));
                        ops.push(text_op(x, vy, rw, vh, rv, Face::OMono, rpx, 0x4FC3F7, LEFT));
                        x += nw.max(rw);
                    } else {
                        let (nw, _) = draw::measure("REAL", Face::OBold, head_px);
                        ops.push(text_op(x, 0, nw, h, "REAL", Face::OBold, head_px, HEAD, LEFT));
                        x += nw + c.px(6.0);
                        ops.push(text_op(x, 0, rw, h, rv, Face::OMono, rpx, 0x4FC3F7, LEFT));
                        x += rw;
                    }
                }
            }
        }
        if let Some(t) = fg_tag.as_ref().filter(|_| frame && has_fps) {
            let (w, _) = draw::measure(t, Face::OBold, head_px);
            x += c.px(10.0);
            ops.push(text_op(x, 0, w, h, t, Face::OBold, head_px, 0xFFD54F, LEFT));
            x += w;
        }
        let w = x + c.px(14.0);
        return Block { w, h, ops, panel: 2, edge: 0, lvl: 0, aux: (0, 0) };
    }

    if horizontal {
        // ---- one line across the screen ----
        // the slim line: names as the Look tab says
        let cmode = if COMPACT_NOW.with(|v| v.get()) { st.cnames } else { -1 };
        let above = cmode == 2;
        let below = cmode == 4;
        let line_h = if frame && has_fps { c.px(40.0 * (st.fps_size as f64 / 100.0).max(1.0)) } else { c.px(28.0) };
        let line_h = if above || below { line_h.max(c.px(38.0)) } else { line_h };
        let units: Vec<String> = items.iter().map(|&i| unit_of(&val(i))).collect();
        let shared = |n: usize| !units[n].is_empty() && units.iter().filter(|u| **u == units[n]).count() > 1;
        let mut x = pad + c.px(4.0);
        if !heading.is_empty() && cmode != 0 {
            let (w, _) = draw::measure(&heading, Face::OBold, head_px);
            x += brand_name_ops(&mut ops, c, x, pad, w, line_h, &heading, head_px, brand_head(g));
            x += w + c.px(10.0);
        }
        for (n, &i) in items.iter().enumerate() {
            if n > 0 {
                x += c.px(14.0);
            }
            let big = key(i) == "fps";
            let shadow_names = match cmode {
                -1 => names,
                0 => false,
                1 => compact_name(key(i)).is_some() || (shared(n) && !big),
                2 | 4 => big,
                _ => true,
            };
            // above or below: a small name over or under the figure (its column as wide as the wider)
            let top_name = ((above || below) && !big).then(|| tiny_name(i));
            let top_w = top_name.as_ref().map_or(0, |t| draw::measure(t, Face::OBold, c.px(9.5)).0);
            if let Some(t) = top_name.as_ref() {
                let ty = if below { pad + line_h - c.px(12.0) } else { pad + c.px(1.0) };
                ops.push(text_op(x, ty, top_w, c.px(11.0), t, Face::OBold, c.px(9.5), HEAD, LEFT));
            }
            let x_col = x;
            if shadow_names {
                let lw = draw::measure(&label(i), Face::OSemi, lab_px).0 + c.px(3.0);
                ops.push(text_op(x, pad, lw, line_h, &label(i), Face::OSemi, lab_px, DIM, LEFT));
                x += lw + c.px(4.0);
            }
            match style {
                _ => {
                    let px = if big { ((big_px as f64) * st.fps_size as f64 / 100.0) as i32 } else { val_px };
                    let vw = slot_w(i, &val(i), Face::OMono, px, st);
                    if top_name.is_some() {
                        let vy = if below { pad } else { pad + c.px(12.0) };
                        ops.push(text_op(x, vy, vw.max(top_w), line_h - c.px(12.0), &val(i), Face::OMono, px, col(i), LEFT));
                        x += vw.max(top_w);
                    } else {
                        // straight after its name (room for longer figures after it)
                        ops.push(text_op(x, pad, vw, line_h, &val(i), Face::OMono, px, col(i), LEFT));
                        x += vw;
                    }
                }
            }
            let _ = x_col;
            if big {
                if let Some(t) = &fg_tag {
                    let (w, _) = draw::measure(t, Face::OBold, head_px);
                    x += c.px(8.0);
                    ops.push(Op::Fill { x, y: pad + line_h / 2 - c.px(8.0), w: w + c.px(10.0), h: c.px(16.0), rgb: 0xFFD54F, a: 1.0 });
                    ops.push(text_op(x + c.px(5.0), pad + line_h / 2 - c.px(8.0), w, c.px(16.0), t, Face::OBold, head_px, 0x07090C, LEFT));
                    x += w + c.px(10.0);
                }
                if let Some(rv) = &real {
                    x += c.px(10.0);
                    let lw = draw::measure("REAL", Face::OSemi, c.px(11.0)).0;
                    ops.push(text_op(x, pad, lw, line_h, "REAL", Face::OSemi, c.px(11.0), DIM, LEFT));
                    x += lw + c.px(4.0);
                    let vw = draw::measure("000", Face::OMono, val_px).0;
                    ops.push(text_op(x, pad, vw, line_h, rv, Face::OMono, val_px, 0x4FC3F7, LEFT));
                    x += vw;
                }
            }
        }
        return Block { w: x + pad, h: line_h + 2 * pad, ops, panel: panel_of(style), edge, lvl: 0, aux: (0, 0) };
    }

    // ---- vertical: label left, value right ----
    // as wide as the contents need (no fixed minimum, so no empty space)
    let mut w = VMIN.with(|v| v.get());
    let mut y = pad;
    let has = |k: &str| items.iter().any(|&i| key(i) == k);
    if !heading.is_empty() {
        let (hw0, _) = draw::measure(&heading, Face::OBold, head_px);
        let shift = brand_name_ops(&mut ops, c, pad + c.px(4.0), y, hw0, c.px(18.0), &heading, head_px, brand_head(g));
        let hw = hw0 + shift;
        w = w.max(hw + 2 * pad + c.px(6.0));
        if has("limit") {
            // why the GPU isn't boosting higher, as a tag beside its name
            let t = format!("LIMIT \u{b7} {}", shown("limit", s));
            let cl = colour_of("limit", &shown("limit", s), s, st);
            let (tw, _) = draw::measure(&t, Face::OBold, c.px(10.0));
            let x = pad + c.px(4.0) + hw + c.px(10.0);
            ops.push(Op::Fill { x, y: y + c.px(1.0), w: tw + c.px(10.0), h: 1, rgb: cl, a: 1.0 });
            ops.push(Op::Fill { x, y: y + c.px(15.0), w: tw + c.px(10.0), h: 1, rgb: cl, a: 1.0 });
            ops.push(Op::Fill { x, y: y + c.px(1.0), w: 1, h: c.px(14.0), rgb: cl, a: 1.0 });
            ops.push(Op::Fill { x: x + tw + c.px(10.0), y: y + c.px(1.0), w: 1, h: c.px(15.0), rgb: cl, a: 1.0 });
            ops.push(text_op(x + c.px(5.0), y + c.px(1.0), tw, c.px(14.0), &t, Face::OBold, c.px(10.0), cl, LEFT));
            w = w.max(x + tw + c.px(10.0) + pad);
        }
        y += c.px(18.0);
    }
    let fps_on = has("fps");
    let mut items: Vec<usize> = items.iter().cloned()
        .filter(|&i| !(key(i) == "limit" && !heading.is_empty())
                // the vertical panel lists the bottleneck and session time beside the FPS
                && !(key(i) == "bottleneck" && fps_on && !st.combined_now())
                && !(key(i) == "session" && !(st.combined_now() && fps_on))
                && !(key(i) == "cpu" && st.cpu_threads))
        .collect();
    // words after numbers (rings and bars first)
    items.sort_by_key(|&i| settings::is_text(key(i)));
    let inner_x = pad + c.px(4.0);
    let inner_w = |w: i32| w - inner_x - pad;
    // FPS first, big, with the other frame figures beside it in columns,
    // centred on the number. Its size and side (left of the figures, between
    // them or right of them) come from the Look tab.
    let fps_px = ((big_px as f64) * st.fps_size as f64 / 100.0).round() as i32;
    let fpos = st.fps_pos.clamp(0, 2) as u8;
    let fps_i = items.iter().cloned().find(|&i| key(i) == "fps");
    let mut rest: Vec<usize> = items.iter().cloned().filter(|&i| key(i) != "fps").collect();
    let mut real_done = false;
    if let (true, Some(i)) = (st.combined_now(), fps_i) {
        // the vertical panel: the FPS with its FG tag under it, and every other
        // frame figure in one list beside it, on the side away from the
        // screen's edge (fps_pos 2: the list on the left). FPS alone: centred.
        let mut parts: Vec<(String, String, u32)> = rest.iter().map(|&i| (label(i), val(i), col(i))).collect();
        if let Some(rv) = &real {
            // Real FPS goes with the other figures, after the lows and latency
            let at = rest.iter().rposition(|&i| matches!(key(i), "avg" | "low1" | "low01" | "lat")).map_or(0, |p| p + 1);
            parts.insert(at, ("Real".into(), rv.clone(), 0x4FC3F7));
        }
        real_done = true;
        rest.clear();
        let (lab_px, val_px) = (c.px(11.0), c.px(12.0));
        let lh = c.px(16.0);
        let lab_w = parts.iter().map(|(l, _, _)| if names { draw::measure(l, Face::OSemi, lab_px).0 } else { 0 }).max().unwrap_or(0);
        let val_w = parts.iter().map(|(l, v, _)| fig_w(l, v, Face::OMono, val_px)).max().unwrap_or(0);
        let list_w = if parts.is_empty() { 0 } else { lab_w + if names { c.px(10.0) } else { 0 } + val_w };
        let list_h = parts.len() as i32 * lh;
        // the FPS block: the number, "FPS", then the chips under it
        let vw = fig_w("fps", &val(i), Face::OMono, fps_px).max(draw::measure("000", Face::OMono, fps_px).0);
        let fh = (fps_px as f64 * 1.15) as i32;
        let fps_lab_w = if names { draw::measure("FPS", Face::OSemi, c.px(12.0)).0 } else { 0 };
        let num_w = vw + if names { c.px(6.0) + fps_lab_w } else { 0 };
        // chips under the number, one per line: frame generation sets the
        // room; a stutter takes a line below it if the list leaves one, or
        // the frame generation chip's place for a moment, never more room
        let chip_h = c.px(16.0);
        let chip_w = |t: &str| draw::measure(t, Face::OBold, head_px).0 + c.px(10.0);
        let fg_w = fg_tag.as_ref().map_or(0, |t| chip_w(t));
        let fps_w = num_w.max(fg_w);
        let fps_h = fh + if fg_tag.is_some() { c.px(4.0) + chip_h } else { 0 };
        let mut chips: Vec<(String, u32)> = Vec::new();
        if let Some(t) = &fg_tag {
            chips.push((t.clone(), 0xFFD54F));
        }
        if let Some((ms, _)) = stutter_flash(s, st) {
            let mut t = format!("STUTTER {ms:.0} ms");
            if chip_w(&t) > fps_w {
                t = format!("{ms:.0} ms");
            }
            let room = fh + 2 * (c.px(4.0) + chip_h) <= list_h;
            if room || chips.is_empty() && fh + c.px(4.0) + chip_h <= list_h.max(fps_h) {
                chips.push((t, RED));
            } else if !chips.is_empty() {
                chips[0] = (t, RED);
            }
        }
        let gapx = c.px(18.0);
        let need = 2 * inner_x + fps_w + if parts.is_empty() { 0 } else { gapx + list_w };
        w = w.max(need);
        let right = w - inner_x;
        // where the FPS block and the list go
        let (fx, lx) = if parts.is_empty() {
            ((w - fps_w) / 2, 0)
        } else if fpos == 2 {
            (right - fps_w, inner_x)
        } else {
            (inner_x, right - list_w)
        };
        // the FPS, with "FPS" after it, centred in its block
        let nx = fx + (fps_w - num_w) / 2;
        ops.push(text_op(nx, y, vw + c.px(2.0), fh, &val(i), Face::OMono, fps_px, col(i), LEFT));
        if names {
            ops.push(text_op(nx + vw + c.px(6.0), y + fh / 2 - c.px(2.0), fps_lab_w, fh / 2, "FPS", Face::OSemi, c.px(12.0), DIM, LEFT));
        }
        for (k, (t, bg)) in chips.iter().enumerate() {
            let (tw, _) = draw::measure(t, Face::OBold, head_px);
            let cx = fx + (fps_w - (tw + c.px(10.0))) / 2;
            let cy = y + fh + c.px(4.0) + k as i32 * (chip_h + c.px(4.0));
            ops.push(Op::Fill { x: cx, y: cy, w: tw + c.px(10.0), h: chip_h, rgb: *bg, a: 1.0 });
            ops.push(text_op(cx + c.px(5.0), cy, tw, chip_h, t, Face::OBold, head_px, 0x07090C, LEFT));
        }
        // the list: names on the left, values lined up on the right
        for (r, (l, v, cl)) in parts.iter().enumerate() {
            let ly = y + r as i32 * lh;
            if names {
                ops.push(text_op(lx, ly, lab_w, lh, l, Face::OSemi, lab_px, DIM, LEFT));
            }
            ops.push(text_op(lx + list_w - val_w, ly, val_w, lh, v, Face::OMono, val_px, *cl, RIGHT));
        }
        y += fps_h.max(list_h) + c.px(4.0);
    } else if let Some(i) = fps_i {
        let vw = draw::measure("000", Face::OMono, fps_px).0;
        let fh = (fps_px as f64 * 1.3) as i32;
        let lab_w = if names { draw::measure("FPS", Face::OSemi, c.px(12.0)).0 } else { 0 };
        let fps_w = vw + c.px(4.0) + if names { c.px(4.0) + lab_w } else { 0 };
        // the other frame figures (numbers only; words stay as rows below)
        let side_keys: Vec<usize> = rest.iter().cloned().filter(|&i| !settings::is_text(key(i))).collect();
        let mut parts: Vec<(String, String, u32)> = side_keys.iter().map(|&i| (label(i), val(i), col(i))).collect();
        if let Some(rv) = &real {
            parts.push(("Real".into(), rv.clone(), 0x4FC3F7));
        }
        real_done = true;
        rest.retain(|i| !side_keys.contains(i));
        let lh = c.px(16.0);
        let ncols = if parts.is_empty() { 0 } else if fpos == 1 || parts.len() > 4 { 2 } else { 1 };
        let per = if ncols == 0 { 1 } else { (parts.len() + ncols - 1) / ncols };
        let cols: Vec<Vec<(String, String, u32)>> = parts.chunks(per.max(1)).map(|x| x.to_vec()).collect();
        let col_w = |cv: &[(String, String, u32)]| -> i32 {
            cv.iter().map(|(l, v, _)| {
                (if names { draw::measure(l, Face::OSemi, c.px(11.0)).0 + c.px(4.0) } else { 0 })
                    + fig_w(l, v, Face::OMono, c.px(12.0))
            }).max().unwrap_or(0)
        };
        let col_h = per as i32 * lh;
        let row_h = fh.max(if cols.is_empty() { 0 } else { col_h });
        // the pieces in order: 0 is the FPS, 1.. the columns
        let order: Vec<usize> = if cols.is_empty() {
            vec![0]
        } else {
            match fpos {
                0 => std::iter::once(0).chain(1..=cols.len()).collect(),
                2 => (1..=cols.len()).chain(std::iter::once(0)).collect(),
                _ => {
                    let mut v = vec![1, 0];
                    v.extend(2..=cols.len());
                    v
                }
            }
        };
        let mut x = inner_x;
        let gapx = c.px(18.0);
        let mut fps_x = inner_x;
        for (n, piece) in order.iter().enumerate() {
            if n > 0 {
                x += gapx;
            }
            if *piece == 0 {
                fps_x = x;
                let fy = y + (row_h - fh) / 2;
                ops.push(text_op(x, fy, vw + c.px(4.0), fh, &val(i), Face::OMono, fps_px, col(i), LEFT));
                if names {
                    ops.push(text_op(x + vw + c.px(8.0), fy + fh / 2 - c.px(2.0), lab_w, fh / 2, "FPS", Face::OSemi,
                                     c.px(12.0), DIM, LEFT));
                }
                x += fps_w;
            } else {
                let cvv = &cols[piece - 1];
                let cy = y + (row_h - cvv.len() as i32 * lh) / 2;
                for (r, (l, v, cl)) in cvv.iter().enumerate() {
                    let ly = cy + r as i32 * lh;
                    let mut lx = x;
                    if names {
                        let lw = draw::measure(l, Face::OSemi, c.px(11.0)).0;
                        ops.push(text_op(lx, ly, lw, lh, l, Face::OSemi, c.px(11.0), DIM, LEFT));
                        lx += lw + c.px(4.0);
                    }
                    let vw2 = fig_w(l, v, Face::OMono, c.px(12.0));
                    ops.push(text_op(lx, ly, vw2, lh, v, Face::OMono, c.px(12.0), *cl, LEFT));
                }
                x += col_w(cvv);
            }
        }
        w = w.max(x + pad);
        y += row_h;
        // frame generation and the bottleneck on a line under the number
        let mut chips: Vec<(String, u32)> = Vec::new();
        if let Some(t) = &fg_tag {
            chips.push((t.clone(), 0xFFD54F));
        }
        if has("bottleneck") {
            let t = shown_with("bottleneck", s, st);
            if t != "--" {
                let cl = colour_of("bottleneck", &t, s, st);
                chips.push((t, cl));
            }
        }
        if fs.is_none() && !s.status.is_empty() {
            chips.push((s.status.clone(), 0));
        }
        if let Some((ms, _)) = stutter_flash(s, st) {
            // in the room the line leaves, or in the frame generation chip's place
            let used: i32 = fps_x + chips.iter().map(|(t, bg)| if *bg == 0 { draw::measure(t, Face::OMedium, c.px(11.0)).0 + c.px(8.0) }
                                               else { draw::measure(t, Face::OBold, head_px).0 + c.px(14.0) }).sum::<i32>();
            let t = format!("STUTTER {ms:.0} ms");
            let tw = draw::measure(&t, Face::OBold, head_px).0 + c.px(14.0);
            if used + tw <= w - pad {
                chips.push((t, RED));
            } else if fg_tag.is_some() && !chips.is_empty() {
                chips[0] = (t, RED);
            } else if chips.is_empty() {
                chips.push((t, RED));
            }
        }
        if !chips.is_empty() {
            let mut xx = fps_x;
            let ch = c.px(18.0);
            for (t, bg) in chips {
                let (tw, _) = draw::measure(&t, Face::OBold, head_px);
                if bg == 0 {
                    let (sw, _) = draw::measure(&t, Face::OMedium, c.px(11.0));
                    ops.push(text_op(xx, y, sw, ch, &t, Face::OMedium, c.px(11.0), HEAD, LEFT));
                    xx += sw + c.px(8.0);
                } else {
                    ops.push(Op::Fill { x: xx, y: y + c.px(1.0), w: tw + c.px(10.0), h: c.px(16.0), rgb: bg, a: 1.0 });
                    ops.push(text_op(xx + c.px(5.0), y + c.px(1.0), tw, c.px(16.0), &t, Face::OBold, head_px, 0x07090C, LEFT));
                    xx += tw + c.px(14.0);
                }
            }
            w = w.max(xx + pad);
            y += ch + c.px(4.0);
        }
    }
    if !real_done && real.is_some() {
        // the game's own FPS when frame generation is on
        rest.insert(0, usize::MAX);
    }
    // other rows
    for &i in &rest {
        let (lab, v, cl) = if i == usize::MAX {
            ("Real".to_string(), real.clone().unwrap_or_default(), 0x4FC3F7)
        } else {
            (label(i), val(i), col(i))
        };
        {
            {
                // B list / F no panel (Meter: a little taller, for its bar)
                let meter = METER_NOW.with(|v| v.get()) && i != usize::MAX && meter_frac(key(i), s).is_some();
                let lh = c.px(if meter { 26.0 } else { 22.0 });
                let vw = if i == usize::MAX { draw::measure("000", Face::OMono, val_px).0 } else { slot_w(i, &v, Face::OMono, val_px, st) };
                let mut lw = 0;
                if names {
                    lw = draw::measure(&lab, Face::OSemi, lab_px).0;
                    ops.push(text_op(inner_x, y, lw + c.px(2.0), lh, &lab, Face::OSemi, lab_px, DIM, LEFT));
                }
                w = w.max(inner_x + lw + c.px(18.0) + vw + pad);
                let row_w = inner_w(w);
                ops.push(text_op(inner_x + row_w - vw, y, vw, c.px(22.0), &v, Face::OMono, val_px, cl, RIGHT));
                if meter {
                    // the bar runs the row's width, under its name and figure
                    meter_ops(&mut ops, key(i), s, inner_x, y + c.px(21.0), row_w, c.px(2.0).max(1), cl);
                }
                y += lh;
            }
        }
    }
    if frame && has("session") && fs.is_some() && !(st.combined_now() && fps_on) {
        let f = fs.unwrap();
        let mut t = format!("SESSION {}", shown("session", s));
        if let Some(a) = f.session_avg {
            t += &format!(" \u{b7} avg {a:.0}");
        }
        if let Some(l) = f.session_low1 {
            t += &format!(" \u{b7} 1% low {l:.0}");
        }
        let (tw, _) = draw::measure(&t, Face::OSemi, c.px(11.0));
        y += c.px(2.0);
        ops.push(text_op(inner_x, y, tw, c.px(16.0), &t, Face::OSemi, c.px(11.0), HEAD, LEFT));
        w = w.max(inner_x + tw + pad);
        y += c.px(16.0);
    }
    // CPU utilisation as a bar for each thread: a row across the whole
    // section, as tall as the style's other readings, the bars sharing out
    // whatever width the section has (so they always fit side by side)
    if g == 2 && st.cpu_threads && st.on[settings::metric("cpu")] {
        let th = threads_shown();
        if !th.is_empty() {
            let n = th.len() as i32;
            // the bars stand on their own, across the whole row: no "Util" label
            let lw = -c.px(10.0);
            let bh = match style { 2 => c.px(46.0), 3 | 4 => c.px(34.0), _ => c.px(30.0) };
            let gap = c.px(2.0).max(1);
            let min_bw = c.px(3.0).max(2);
            let start = inner_x + lw + c.px(10.0);
            // the width the other readings gave the section; at least room for slim bars
            let avail = (inner_w(w) - lw - c.px(10.0)).max(n * min_bw + (n - 1) * gap);
            let bw = ((avail - gap * (n - 1)) / n).max(min_bw);
            let spare = avail - (n * bw + (n - 1) * gap);
            y += c.px(4.0);
            let bx = start + spare / 2 + n * bw + (n - 1) * gap + gap;
            ops.push(Op::ThreadsArea { x: start + spare / 2, y, w: n * bw + (n - 1) * gap, h: bh, boxed: true, align: LEFT });
            w = w.max(bx - gap + pad);
            y += bh + c.px(4.0);
        }
    }
    // right-aligned values move with the final width
    Block { w, h: y + pad, ops, panel: panel_of(style), edge, lvl: 0, aux: (0, 0) }
}


/// In the vertical panel the frame time graph's part is drawn at 80% of the
/// overlay's size: its height, text and room shrink together (the panel still
/// gives it the full width, so it lines up). Horizontal stays as it is.
pub(super) const FTG_SCALE: f64 = 0.8;

pub(super) fn ftg_block(c: &Ctx, inner_w: Option<i32>) -> Block {
    let (style, g) = ftg_style(c.st);
    let compact = compact_of(c.st, g) || style == 0;
    if compact || !c.st.combined_now() {
        return ftg_block_at(c, inner_w);
    }
    let c2 = Ctx { k: c.k * FTG_SCALE, st: c.st, s: c.s, graph: c.graph, hist: c.hist };
    ftg_block_at(&c2, inner_w)
}

fn ftg_block_at(c: &Ctx, inner_w: Option<i32>) -> Block {
    FIG_G.with(|v| v.set(101));
    let st = c.st;
    let (style, g) = ftg_style(st);
    // Glass pill is slim by design, so its graph is too
    let compact = compact_of(st, g) || style == 0;
    let theme_t = theme_of_style(style);
    let panel = match theme_t {
        Some(t) => theme_panel(t, g),
        None => match style {
            6 => 6,
            5 => 0,
            _ => 1,
        },
    };
    let names_on = st.names;
    let ft_under = false;
    // Glass pill's graph is a glass pill too; Mini cards' graph is one of
    // its tiles (no panel; the tile is drawn below)
    let panel = if style == 0 { 2 } else { panel };
    // the same insets as the sections around it, so its box lines up with their
    // figures (compact: as tall as the compact sections beside it)
    // the slim line: thin, as the sections beside it
    let theme_pad = theme_t.map_or(0, |t| c.px(if compact { THIN_PAD } else { theme(t).pad }));
    let pad_x = c.px(if compact { 14.0 } else { 10.0 }) + theme_pad;
    let pad_y = c.px(if compact { 4.0 } else { 10.0 }) + theme_pad;
    let w = inner_w.unwrap_or(c.px(if compact { 300.0 * 0.9 - 2.8 } else { 300.0 })).max(c.px(if st.combined_now() { 160.0 } else { 200.0 }));
    // not compact: its own height, or the height of the panels beside it
    // (never so short the graph can't be read)
    let want = FTG_H.with(|v| v.get());
    // the slim line with names above is a little taller: the graph matches it
    let tall = compact && style != 0 && (st.cnames == 2 || st.cnames == 4);
    let h = if compact { c.px(if tall { 34.0 } else { 26.0 }) } else if want > 0 { (want - 2 * pad_y).max(c.px(56.0)) } else { c.px(84.0) };
    let mut ops = Vec::new();
    // the still part: the name (when names show) and the graph's box, in the
    // style's own corner shape
    // slim: FT, then (frame generation on) the shown frame time, the graph,
    // then the frame time (or with frame generation, the real one); every
    // figure in its own space beside the graph, never inside it
    let mut figs: Vec<Op> = Vec::new();
    let (mut t0, mut t1) = (0, w);
    if compact {
        // one figure on the right: the frame time you see (as the FT reading),
        // left out when the FT reading already shows it
        let fs = c.s.fs.as_ref();
        let shown = fs.map(|f| f.ft as f32).filter(|v| *v > 0.0);
        // with frame generation: then the time between the game's own frames
        let rend = fs.and_then(|f| f.rendered).filter(|r| *r > 0.0).map(|r| 1000.0 / r as f32);
        let fmt = |v: Option<f32>| match (v, rend) {
            (Some(v), Some(r)) => format!("{v:.1} \u{b7} {r:.1} ms"),
            (Some(v), None) => format!("{v:.1} ms"),
            _ => "--".to_string(),
        };
        let left: Option<String> = None;
        let right = (!ft_reading_shown(st)).then(|| fmt(shown));
        let fpx = c.px(11.5);
        let gap = c.px(8.0);
        let rgb = ft_rgb(st);
        t0 = if names_on { c.px(24.0) } else { 0 };
        if let Some(t) = &left {
            let lw = held_w(9001, draw::measure(t, Face::OMono, fpx).0);
            figs.push(text_op(t0, 0, lw + c.px(2.0), h, t, Face::OMono, fpx, rgb, LEFT));
            t0 += lw + gap;
        }
        if right.is_some() {
            // beside the graph, never inside it: with frame generation the
            // shown time over the time between the game's own frames, using
            // the row's height so the graph keeps its width. The room is the
            // figures' shape (every digit as 0), so it hugs them and doesn't
            // twitch as digits change
            let shape_w = |t: &str, px: i32| draw::measure(&digit_shape(t), Face::OMono, px).0;
            match (shown, rend) {
                (Some(sh), Some(r)) => {
                    let (top, bot) = (format!("{sh:.1} ms"), format!("{r:.1} ms"));
                    let px2 = c.px(12.0);
                    let rw = shape_w(&top, px2).max(shape_w(&bot, px2));
                    let fx = w - rw - c.px(2.0);
                    let half = h / 2;
                    figs.push(text_op(fx, 0, rw + c.px(2.0), half, &top, Face::OMono, px2, rgb, RIGHT));
                    figs.push(Op::Fill { x: fx + c.px(2.0), y: half, w: rw, h: c.px(1.0).max(1), rgb, a: 0.55 });
                    figs.push(text_op(fx, half, rw + c.px(2.0), h - half, &bot, Face::OMono, px2, rgb, RIGHT));
                    t1 = w - rw - gap;
                }
                _ => {
                    let t = fmt(shown);
                    let px1 = c.px(14.0);
                    let rw = shape_w(&t, px1);
                    figs.push(text_op(w - rw - c.px(2.0), 0, rw + c.px(2.0), h, &t, Face::OMono, px1, rgb, RIGHT));
                    t1 = w - rw - gap;
                }
            }
        }
        t1 = t1.max(t0 + c.px(20.0));
    }
    // the graph has no box: only its line (and a faint dotted guide) shows
    let (tx, tw) = if compact { (t0, t1 - t0) } else { (0, w - c.px(TALL_SCALE)) };
    if names_on {
        if compact {
            ops.push(text_op(0, 0, c.px(24.0), h, "FT", Face::OBold, c.px(10.5), HEAD, LEFT));
        } else if ft_under {
            ops.push(text_op(0, h + c.px(2.0), c.px(40.0), c.px(14.0), "FT", Face::OBold, c.px(11.0), HEAD, LEFT));
        } else {
            ops.push(text_op(0, 0, c.px(40.0), c.px(18.0), "FT", Face::OBold, c.px(11.0), HEAD, LEFT));
        }
    }
    ops.extend(figs);
    let (ax, aw) = if compact { (tx, tw) } else { (0, w) };
    ops.push(Op::FtgArea { x: ax, y: 0, w: aw, h, compact });
    // drawn live when this picture isn't kept for quick redraws (the preview)
    if c.graph.is_some() {
        if let Some(d) = ftg_data(st, c.s) {
            ops.extend(ftg_live_ops(c, ax, 0, aw, h, compact, panel, &d));
        }
    }
    shift_ops(&mut ops, pad_x, pad_y);
    let edge = if panel == 1 { st.accent() } else { 0 };
    let extra = if ft_under { c.px(16.0) } else { 0 };
    Block { w: w + 2 * pad_x, h: h + 2 * pad_y + extra, ops, panel, edge, lvl: 0, aux: (0, 0) }
}
