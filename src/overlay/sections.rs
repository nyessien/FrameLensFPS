//! Building each section of the panel: readings, cards and the frame time graph.

use super::*;

pub(super) fn section(c: &Ctx, g: usize, items: &[usize], horizontal: bool) -> Block {
    FIG_G.with(|v| v.set(g));
    CB_NOW.with(|v| v.set(c.st.cb_safe));
    MINE_NOW.with(|v| v.set(c.st.font_figures));
    let style = c.st.style_of(g);
    let compact = compact_of(c.st, g);
    if style == 21 {
        return cards_block(c, g, items, horizontal || compact, compact);
    }
    let Some(t) = theme_of_style(style) else {
        if !compact {
            return section_base(c, g, items, horizontal);
        }
        // compact: laid out like the Glass pill on that style's panel
        // (Underline keeps its thin bar under each figure)
        let mut st2 = c.st.clone();
        st2.mix = false;
        st2.style_all = if style == 8 { 8 } else { 0 };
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
    let has_fps = g == 0 && items.iter().any(|&i| METRICS[i].key == "fps");
    // the combined panel: every style the same size, so no bubble or big dash
    let combined = c.st.combined_now();
    let bubble = t == T_GLASS_BUBBLE && has_fps && !combined;
    COMPACT_NOW.with(|v| v.set(compact));
    SECTOR_NOW.with(|v| v.set(t == T_SECTOR));
    let mut b = measuring_as(Some(t), c.k, || if bubble {
        bubble_block(&c2, items, horizontal, compact)
    } else if has_fps && !compact && !combined && t == T_WHEEL {
        wheel_block(&c2, items, horizontal)
    } else {
        section_base(&c2, g, items, horizontal)
    });
    SECTOR_NOW.with(|v| v.set(false));
    COMPACT_NOW.with(|v| v.set(false));
    if has_fps && combined && t == T_WHEEL {
        // combined: a strip of shift lights across the top of the frame part
        let n = 10;
        let d = c.px(8.0) as f32;
        let gap = (d * 0.45).max(2.0);
        let lw = ((d + gap) * n as f32 - gap).ceil() as i32;
        let top = d as i32 + c.px(6.0);
        shift_ops(&mut b.ops, 0, top);
        let mut lights = Vec::new();
        lights_ops(&mut lights, ((b.w - lw).max(0) / 2) as f32, c.px(2.0) as f32, d, gap, n, lights_lit(&c2, n));
        b.ops.extend(lights);
        b.h += top;
    }
    if has_fps && compact && t == T_WHEEL {
        // compact: a short strip of shift lights in front
        let gap = c.px(6.0);
        let (lead, ops) = mini_lights(&c2, b.h);
        shift_ops(&mut b.ops, lead + gap, 0);
        b.ops.extend(ops);
        b.w += lead + gap;
    }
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
    let pad = c.px(if combined { 5.0 } else { th.pad });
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
    let k = c.k;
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
    let fg_tag = if st.fg_tag { fs.and_then(fg_text) } else { None };
    let real = if frame && st.real_fps { fs.and_then(|f| f.rendered).map(|r| format!("{r:.0}")) } else { None };

    if style == 0 {
        // ---- A: a pill of values only ----
        let mut x = c.px(14.0);
        let h = c.px(34.0);
        if !heading.is_empty() && names {
            let (w, _) = draw::measure(&heading, Face::OBold, head_px);
            x += brand_name_ops(&mut ops, c, x, 0, w, h, &heading, head_px, brand_head(g));
            x += w + c.px(10.0);
        }
        for (n, &i) in items.iter().enumerate() {
            if n > 0 {
                x += c.px(12.0);
            }
            let big = key(i) == "fps";
            let px = if big { c.px(20.0 * st.fps_size as f64 / 100.0) } else { c.px(14.0) };
            // compact: FPS, LAT and ANIM named, in the size of the GPU / CPU names
            if let Some(nm) = compact_name(key(i)) {
                let (nw, _) = draw::measure(nm, Face::OBold, head_px);
                ops.push(text_op(x, 0, nw, h, nm, Face::OBold, head_px, HEAD, LEFT));
                x += nw + c.px(6.0);
            }
            let w = slot_w(i, &val(i), Face::OMono, px, st);
            ops.push(text_op(x, 0, w, h, &val(i), Face::OMono, px, col(i), if big { LEFT } else { RIGHT }));
            x += w;
            // with frame generation and REAL ticked: the game's own frame rate
            // after a thin divider, "150 | 50", in the same size and colour
            if let Some(rv) = real.as_ref().filter(|_| big) {
                x += c.px(7.0);
                ops.push(Op::Fill { x, y: h / 2 - px * 2 / 5, w: c.px(1.5).max(1), h: px * 4 / 5, rgb: HEAD, a: 0.7 });
                x += c.px(1.5).max(1) + c.px(7.0);
                let rw = draw::measure(&digit_shape(rv), Face::OMono, px).0;
                ops.push(text_op(x, 0, rw, h, rv, Face::OMono, px, col(i), LEFT));
                x += rw;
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
        let line_h = if frame && has_fps { c.px(40.0 * (st.fps_size as f64 / 100.0).max(1.0)) } else { c.px(28.0) };
        let mut x = pad + c.px(4.0);
        if !heading.is_empty() {
            let (w, _) = draw::measure(&heading, Face::OBold, head_px);
            x += brand_name_ops(&mut ops, c, x, pad, w, line_h, &heading, head_px, brand_head(g));
            x += w + c.px(10.0);
        }
        for (n, &i) in items.iter().enumerate() {
            if n > 0 {
                x += c.px(14.0);
            }
            let big = key(i) == "fps";
            let shadow_names = names && !(style == 2 && !big);
            if shadow_names {
                let (lw, _) = draw::measure(&label(i), Face::OSemi, lab_px);
                ops.push(text_op(x, pad, lw, line_h, &label(i), Face::OSemi, lab_px, DIM, LEFT));
                x += lw + c.px(6.0);
            }
            match style {
                2 if !big && !settings::is_text(key(i)) => {
                    // C: a ring with the value inside
                    let d = c.px(34.0);
                    let cy = pad as f32 + line_h as f32 / 2.0;
                    ops.push(Op::Ring { cx: x as f32 + d as f32 / 2.0, cy, r: d as f32 / 2.0 - 3.0 * k as f32,
                                        th: 4.0 * k as f32, frac: frac_of(key(i), num(key(i), s), s), rgb: col(i) });
                    let short = ring_text(&val(i)); let _ = val(i).replace(" GB", "").replace(" MB/s", "").replace(" ms", "").replace(" W", "W");
                    ops.push(text_op(x, pad, d, line_h, &short, Face::OMono, c.px(10.0), 0xFFFFFF, CENTRE));
                    if names {
                        let (lw, _) = draw::measure(&label(i), Face::OSemi, c.px(11.0));
                        ops.push(text_op(x + d + c.px(4.0), pad, lw, line_h, &label(i), Face::OSemi, c.px(11.0), DIM, LEFT));
                        x += lw + c.px(4.0);
                    }
                    x += d;
                }
                3 if !big && !settings::is_text(key(i)) => {
                    // D: a short bar, then the value
                    let bw = c.px(46.0);
                    let by = pad + line_h / 2 - c.px(2.0);
                    ops.push(Op::Fill { x, y: by, w: bw, h: c.px(5.0), rgb: 0xFFFFFF, a: 0.12 });
                    let f = frac_of(key(i), num(key(i), s), s);
                    ops.push(Op::Fill { x, y: by, w: (bw as f32 * f) as i32, h: c.px(5.0), rgb: col(i), a: 1.0 });
                    x += bw + c.px(6.0);
                    let vw = slot_w(i, &val(i), Face::OMono, val_px, st);
                    ops.push(text_op(x, pad, vw, line_h, &val(i), Face::OMono, val_px, col(i), RIGHT));
                    x += vw;
                }
                8 if !big && !settings::is_text(key(i)) => {
                    // I: the value with a thin bar under it
                    let vw = slot_w(i, &val(i), Face::OMono, val_px, st).max(c.px(46.0));
                    ops.push(text_op(x, pad, vw, line_h - c.px(6.0), &val(i), Face::OMono, val_px, 0xFFFFFF, LEFT));
                    let by = pad + line_h - c.px(5.0);
                    ops.push(Op::Fill { x, y: by, w: vw, h: c.px(3.0), rgb: 0xFFFFFF, a: 0.25 });
                    let f = frac_of(key(i), num(key(i), s), s);
                    ops.push(Op::Fill { x, y: by, w: (vw as f32 * f) as i32, h: c.px(3.0), rgb: col(i), a: 1.0 });
                    x += vw;
                }
                4 if !big && !frame && !settings::is_text(key(i)) => {
                    // E: value with a little history line
                    let sw = c.px(60.0);
                    let vw = slot_w(i, &val(i), Face::OMono, c.px(13.0), st);
                    ops.push(text_op(x, pad, vw.max(sw), line_h / 2, &val(i), Face::OMono, c.px(13.0), col(i), LEFT));
                    spark_ops(c, key(i), col(i), x, pad + line_h / 2, sw, line_h / 2, &mut ops);
                    x += vw.max(sw);
                }
                _ => {
                    let px = if big { ((big_px as f64) * st.fps_size as f64 / 100.0) as i32 } else { val_px };
                    let vw = slot_w(i, &val(i), Face::OMono, px, st);
                    ops.push(text_op(x, pad, vw, line_h, &val(i), Face::OMono, px, col(i), if big { LEFT } else { RIGHT }));
                    x += vw;
                }
            }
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
            let at = rest.iter().rposition(|&i| matches!(key(i), "low1" | "low01" | "lat")).map_or(0, |p| p + 1);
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
    if frame && style == 4 && fps_i.is_none() {
        // graph style without FPS: the other frame figures on one line
        let mut x = inner_x;
        let mut parts: Vec<(String, String, u32)> = rest.iter().map(|&i| (label(i), val(i), col(i))).collect();
        if let Some(rv) = &real {
            parts.push(("Real".into(), rv.clone(), 0x4FC3F7));
        }
        real_done = true;
        let lh = c.px(18.0);
        for (l, v, cl) in parts {
            if names {
                let lw = draw::measure(&l, Face::OSemi, c.px(11.0)).0;
                ops.push(text_op(x, y, lw, lh, &l, Face::OSemi, c.px(11.0), DIM, LEFT));
                x += lw + c.px(4.0);
            }
            let vw = fig_w(&l, &v, Face::OMono, c.px(12.0));
            ops.push(text_op(x, y, vw, lh, &v, Face::OMono, c.px(12.0), cl, LEFT));
            x += vw + c.px(10.0);
        }
        w = w.max(x + pad);
        if !rest.is_empty() || real.is_some() {
            y += lh + c.px(2.0);
        }
        rest.clear();
    }
    if !real_done && real.is_some() {
        // the game's own FPS when frame generation is on
        rest.insert(0, usize::MAX);
    }
    // other rows
    let ring_mode = style == 2;
    let mut ring_x = inner_x;
    let ring_d = c.px(48.0);
    let mut ring_row = false;
    for &i in &rest {
        let (lab, v, cl, fr, k2) = if i == usize::MAX {
            ("Real".to_string(), real.clone().unwrap_or_default(), 0x4FC3F7, 0.0, "real")
        } else {
            (label(i), val(i), col(i), frac_of(key(i), num(key(i), s), s), key(i))
        };
        let word = k2 != "real" && settings::is_text(k2);
        if word && ring_row {
            // finish the row of rings before the words
            y += ring_d + c.px(18.0);
            ring_row = false;
            ring_x = inner_x;
        }
        match style {
            2 if ring_mode && !word => {
                // C: rings, three to a row, label under
                if ring_x + ring_d > inner_x + 3 * (ring_d + c.px(10.0)) {
                    ring_x = inner_x;
                    y += ring_d + c.px(18.0);
                }
                let r = ring_d as f32 / 2.0 - 3.0 * k as f32;
                ops.push(Op::Ring { cx: ring_x as f32 + ring_d as f32 / 2.0, cy: y as f32 + ring_d as f32 / 2.0, r,
                                    th: 5.0 * k as f32, frac: fr, rgb: cl });
                let short = ring_text(&v); let _ = v.replace(" GB", "").replace(" MB/s", "").replace(" ms", "").replace(" W", "W");
                ops.push(text_op(ring_x, y, ring_d, ring_d, &short, Face::OMono, c.px(11.0), 0xFFFFFF, CENTRE));
                if names {
                    ops.push(text_op(ring_x - c.px(6.0), y + ring_d, ring_d + c.px(12.0), c.px(16.0), &lab.to_uppercase(),
                                     Face::OSemi, c.px(10.0), DIM, CENTRE));
                }
                ring_x += ring_d + c.px(10.0);
                ring_row = true;
                w = w.max(ring_x + pad);
            }
            8 if !word => {
                // I: name and value, a thin bar under (no panel)
                let lh = c.px(17.0);
                if names {
                    ops.push(text_op(inner_x, y, c.px(120.0), lh, &lab, Face::OSemi, c.px(12.0), 0xE6EDF3, LEFT));
                }
                let vw = draw::measure(&v, Face::OMono, c.px(14.0)).0;
                let row_w = inner_w(w).max(c.px(150.0));
                w = w.max(inner_x + row_w + pad);
                ops.push(text_op(inner_x + row_w - vw, y, vw, lh, &v, Face::OMono, c.px(14.0), 0xFFFFFF, RIGHT));
                y += lh + c.px(1.0);
                ops.push(Op::Fill { x: inner_x, y, w: row_w, h: c.px(3.0), rgb: 0xFFFFFF, a: 0.25 });
                ops.push(Op::Fill { x: inner_x, y, w: (row_w as f32 * fr) as i32, h: c.px(3.0), rgb: cl, a: 1.0 });
                y += c.px(8.0);
            }
            3 if !word => {
                // D: label and value, a bar under
                let lh = c.px(17.0);
                if names {
                    ops.push(text_op(inner_x, y, c.px(120.0), lh, &lab, Face::OSemi, c.px(12.0), DIM, LEFT));
                }
                let vw = draw::measure(&v, Face::OMono, c.px(13.0)).0;
                let row_w = inner_w(w).max(c.px(170.0));
                w = w.max(inner_x + row_w + pad);
                ops.push(text_op(inner_x + row_w - vw, y, vw, lh, &v, Face::OMono, c.px(13.0), cl, RIGHT));
                y += lh;
                ops.push(Op::Fill { x: inner_x, y, w: row_w, h: c.px(5.0), rgb: 0xFFFFFF, a: 0.12 });
                ops.push(Op::Fill { x: inner_x, y, w: (row_w as f32 * fr) as i32, h: c.px(5.0), rgb: cl, a: 1.0 });
                y += c.px(9.0);
            }
            4 if !frame && k2 != "real" && !word => {
                // E: value and a history line
                let lh = c.px(17.0);
                if names {
                    ops.push(text_op(inner_x, y, c.px(120.0), lh, &lab, Face::OSemi, c.px(12.0), DIM, LEFT));
                }
                let row_w = inner_w(w).max(c.px(170.0));
                w = w.max(inner_x + row_w + pad);
                ops.push(text_op(inner_x, y, row_w, lh, &v, Face::OMono, c.px(13.0), cl, RIGHT));
                y += lh;
                spark_ops(c, k2, cl, inner_x, y, row_w, c.px(18.0), &mut ops);
                y += c.px(22.0);
            }
            _ => {
                // B list / F no panel
                let lh = c.px(22.0);
                let vw = if i == usize::MAX { draw::measure("000", Face::OMono, val_px).0 } else { slot_w(i, &v, Face::OMono, val_px, st) };
                let mut lw = 0;
                if names {
                    lw = draw::measure(&lab, Face::OSemi, lab_px).0;
                    ops.push(text_op(inner_x, y, lw + c.px(2.0), lh, &lab, Face::OSemi, lab_px, DIM, LEFT));
                }
                w = w.max(inner_x + lw + c.px(18.0) + vw + pad);
                let row_w = inner_w(w);
                ops.push(text_op(inner_x + row_w - vw, y, vw, lh, &v, Face::OMono, val_px, cl, RIGHT));
                y += lh;
            }
        }
    }
    if ring_row {
        y += ring_d + c.px(18.0);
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

/// Mini cards: every reading on its own small tile, its name on top and the
/// figure under it, three to a row (one row when laid out across or compact).
pub(super) fn cards_block(c: &Ctx, g: usize, items: &[usize], across: bool, compact: bool) -> Block {
    let st = c.st;
    let s = c.s;
    LAT_STAR.with(|v| v.set(s.fs.as_ref().map_or(false, |f| f.lat_src == 2)));
    let key = |i: usize| METRICS[i].key;
    let items: Vec<usize> = items.iter().cloned().filter(|&i| !(key(i) == "ft" && !st.ft_number)).collect();
    // the FPS tile first
    let mut items = items;
    if let Some(at) = items.iter().position(|&i| key(i) == "fps") {
        let f = items.remove(at);
        items.insert(0, f);
    }
    let alpha = (if st.background == 2 { 1.0 } else { st.tint as f32 / 100.0 }).max(0.55);
    let scale = if compact { 0.82 } else { 1.0 };
    let (lab_px, val_px, big_px) = (c.px(9.5 * scale), c.px(15.0 * scale), c.px(20.0 * scale * (st.fps_size as f64 / 100.0).clamp(0.85, 2.0)));
    let (padx, pady, gap) = (c.px(9.0 * scale), c.px(6.0 * scale), c.px(5.0));
    let fs = s.fs.as_ref();
    let fg_tag = if g == 0 && st.fg_tag { fs.and_then(fg_text) } else { None };
    struct Tile { lab: String, val: String, rgb: u32, big: bool }
    let mut tiles: Vec<Tile> = items.iter().map(|&i| {
        let k = key(i);
        let lab = match compact_name(k) {
            Some(n) => n.to_string(),
            None => if k == "lat" && LAT_STAR.with(|c| c.get()) { format!("{}*", METRICS[i].short) } else { short_label(i) },
        }.to_uppercase();
        let val = shown_with(k, s, st);
        let val = if val.trim().is_empty() { "--".to_string() } else { val };
        let rgb = colour_of(k, &val, s, st);
        Tile { lab, val, rgb, big: k == "fps" }
    }).collect();
    // compact, frame generation on and REAL ticked: "150 | 50" in the FPS tile
    if compact && st.real_fps {
        if let (Some(t), Some(r)) = (tiles.first_mut().filter(|t| t.big), fs.and_then(|f| f.rendered)) {
            t.val = format!("{} | {r:.0}", t.val);
        }
    }
    if st.combined_now() && g == 0 && tiles.first().map_or(false, |t| t.big) {
        // the vertical panel: a big FPS card beside the other frame cards
        let real = if st.real_fps { fs.and_then(|f| f.rendered).map(|r| format!("{r:.0}")) } else { None };
        if let Some(rv) = real {
            let at = items.iter().rposition(|&i| matches!(key(i), "low1" | "low01" | "lat")).map_or(1, |p| p + 1);
            tiles.insert(at.min(tiles.len()), Tile { lab: "REAL".into(), val: rv, rgb: 0x4FC3F7, big: false });
        }
        let fps = tiles.remove(0);
        return cards_frame_vertical(c, fps.val, fps.rgb, fg_tag, tiles.into_iter().map(|t| (t.lab, t.val, t.rgb)).collect(),
                                    (lab_px, val_px, padx, pady, gap));
    }
    if let Some(t) = &fg_tag {
        let lab = if t.contains("FG") || t.starts_with("AFMF") { "FRAME GEN" } else { "UPSCALER" };
        // a small beta mark when the mode came from the game's settings file
        let from_file = fs.and_then(|f| crate::upmode::of(&f.exe, None, true)).map_or(false, |u| u.mode.is_some());
        let lab = if from_file { format!("{lab} \u{3b2}") } else { lab.to_string() };
        tiles.insert(1.min(tiles.len()), Tile { lab, val: t.replace("FG ", ""), rgb: TAG_GOLD, big: false });
    }
    let mut ops = Vec::new();
    // the section's name: at the side of its tiles; on top in the vertical panel
    let comb = st.combined_now();
    let edge = if comb { c.px(10.0) } else { 0 };
    let mut x0 = edge;
    let mut y_top = if comb { c.px(8.0) } else { 0 };
    if st.names && g != 0 && !tiles.is_empty() {
        let head = group_title(g, st).to_uppercase();
        let hp = c.px(10.0);
        let (hw, _) = draw::measure(&head, Face::OBold, hp);
        if comb {
            brand_name_ops(&mut ops, c, edge, y_top, hw, hp + c.px(6.0), &head, hp, brand_head(g));
            y_top += hp + c.px(12.0);
        } else {
            let shift = brand_name_ops(&mut ops, c, 0, c.px(4.0), hw, hp + c.px(6.0), &head, hp, brand_head(g));
            x0 = hw + shift + c.px(8.0);
        }
    }
    if tiles.is_empty() {
        return Block { w: 0, h: 0, ops: Vec::new(), panel: 0, edge: 0, lvl: 0, aux: (0, 0) };
    }
    // every tile fits its own name and figure; a tile that grows doesn't
    // widen the others. A tile follows its figure at once, shrinking half a
    // second after it gets narrower (see fig_w).
    let lab_h = lab_px + c.px(3.0);
    let sizes: Vec<(i32, i32)> = tiles.iter().map(|t| {
        let (lw, _) = draw::measure(&t.lab, Face::OSemi, lab_px);
        let vp = if t.big { big_px } else { val_px };
        let vw = fig_w(&t.lab, &t.val, Face::OMono, vp);
        let want = lw.max(vw) + 2 * padx;
        let w = CARD_W.with(|m| {
            let mut m = m.borrow_mut();
            let e = m.entry((g, t.lab.clone())).or_insert((want, None));
            if want >= e.0 {
                *e = (want, None);
            } else {
                match e.1 {
                    Some(t) if t.elapsed() >= SHRINK_AFTER => *e = (want, None),
                    Some(_) => {}
                    None => e.1 = Some(Instant::now()),
                }
            }
            e.0
        });
        (w, pady + lab_h + vp + c.px(4.0) + pady)
    }).collect();
    let cols = if across { tiles.len() } else { 3.min(tiles.len()) };
    let levels = items.iter().filter_map(|&i| s.levels.get(key(i))).cloned().max().unwrap_or(0);
    let (mut w, mut y) = (x0, y_top);
    // on the vertical panel the tiles are a shade lighter, so they show on it
    let tile_rgb = if comb { 0x1B232D } else { 0x0A0E12 };
    let alpha = if comb { 1.0 } else { alpha };
    for (r, row) in tiles.chunks(cols).enumerate() {
        let mut x = x0;
        let mut row_h = 0;
        for (n, t) in row.iter().enumerate() {
            let (tw, th) = sizes[r * cols + n];
            ops.push(Op::Round { x, y, w: tw, h: th, r: c.px(6.0) as f32, rgb: tile_rgb, a: alpha });
            // a reading past its limit gets a coloured line along the bottom
            if t.rgb == RED || t.rgb == AMBER {
                ops.push(Op::Fill { x: x + c.px(6.0), y: y + th - c.px(2.0), w: tw - c.px(12.0), h: c.px(2.0), rgb: t.rgb, a: 1.0 });
            }
            let vp = if t.big { big_px } else { val_px };
            ops.push(text_op(x + padx, y + pady, tw - 2 * padx, lab_px + c.px(2.0), &t.lab, Face::OSemi, lab_px, DIM, LEFT));
            ops.push(text_op(x + padx, y + pady + lab_h, tw - 2 * padx, vp + c.px(4.0), &t.val, Face::OMono, vp, t.rgb, LEFT));
            x += tw + gap;
            row_h = row_h.max(th);
        }
        w = w.max(x - gap);
        y += row_h + gap;
    }
    let h = y - gap + if comb { c.px(8.0) } else { 0 };
    let w = w + edge;
    Block { w, h, ops, panel: 0, edge: 0, lvl: levels, aux: (0, 0) }
}

pub(super) fn ftg_block(c: &Ctx, inner_w: Option<i32>) -> Block {
    FIG_G.with(|v| v.set(101));
    let st = c.st;
    let (style, g) = ftg_style(st);
    // Glass pill is slim by design, so its graph is too
    let compact = compact_of(st, g) || style == 0;
    let theme_t = theme_of_style(style);
    let panel = match theme_t {
        Some(t) => theme_panel(t, g),
        None => match style {
            7 => 7,
            6 => 6,
            5 | 8 => 0,
            _ => 1,
        },
    };
    // Glass pill's graph is a glass pill too
    let panel = if style == 0 { 2 } else { panel };
    // the same insets as the sections around it, so its box lines up with their
    // figures (compact: as tall as the compact sections beside it)
    let theme_pad = theme_t.map_or(0, |t| c.px(theme(t).pad));
    let pad_x = c.px(if compact { 14.0 } else { 10.0 }) + theme_pad;
    let pad_y = c.px(if compact { 4.0 } else { 10.0 }) + theme_pad;
    let w = inner_w.unwrap_or(c.px(if compact { 300.0 * 0.9 - 2.8 } else { 300.0 })).max(c.px(if st.combined_now() { 160.0 } else { 200.0 }));
    let h = if compact { c.px(26.0) } else { c.px(84.0) };
    let mut ops = Vec::new();
    // the still part: the name (when names show) and the graph's box, in the
    // style's own corner shape
    let light = panel == 7 || matches!(theme_t, Some(2) | Some(T_EINK) | Some(T_COMIC) | Some(T_RALLY));
    let track = if light { (0x000000, 0.07) } else { (0x000000, 0.26) };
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
        t0 = if st.names { c.px(24.0) } else { 0 };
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
    let (tx, ty, tw, th) = if compact { (t0, 0, t1 - t0, h) } else { (0, c.px(22.0), w - c.px(TALL_SCALE), h - c.px(22.0)) };
    let r = match (panel, theme_t) {
        (2, _) => th as f32 / 2.0,
        (_, Some(T_EINK)) => c.px(2.0) as f32,
        (_, Some(t)) if theme(t).big == draw::TF_STENCIL => 0.0,
        (_, Some(_)) => c.px(4.0) as f32,
        _ => c.px(if compact { 6.0 } else { 5.0 }) as f32,
    };
    if st.names {
        if compact {
            ops.push(text_op(0, 0, c.px(24.0), h, "FT", Face::OBold, c.px(10.5), HEAD, LEFT));
        } else {
            ops.push(text_op(0, 0, c.px(40.0), c.px(18.0), "FT", Face::OBold, c.px(11.0), HEAD, LEFT));
        }
    }
    ops.push(Op::Round { x: tx, y: ty, w: tw, h: th, r, rgb: track.0, a: track.1 });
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
    Block { w: w + 2 * pad_x, h: h + 2 * pad_y, ops, panel, edge, lvl: 0, aux: (0, 0) }
}
