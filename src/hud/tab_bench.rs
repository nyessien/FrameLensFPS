//! The Benchmark tab.

use super::*;

pub(super) fn tab_bench(p: &mut P, st: &Settings, ed: &Editing) {
    let hit0 = p.hits.len();
    let games = crate::bench::games();
    let np = now_playing();
    let phase = crate::bench::phase();
    let key = BENCH_GAME.lock().unwrap().clone()
        .or_else(|| (!np.exe.is_empty()).then(|| history::key_of(&np.exe)))
        .or_else(|| games.first().map(|g| g.0.clone()));
    let runs = key.as_ref().map(|k| crate::bench::runs(k)).unwrap_or_default();
    let title = runs.last().map(|r| r.title.clone())
        .or_else(|| key.as_ref().and_then(|k| games.iter().find(|g| &g.0 == k).map(|g| g.1.clone())))
        .unwrap_or_else(|| if np.game.is_empty() { "No runs yet".into() } else { np.game.clone() });
    // the games you've benchmarked, on the left
    bench_list(p, &games, key.as_deref(), &np, ed);
    let (x0, w0) = (348.0, 1220.0);
    p.text(x0, 108.0, 760.0, 34.0, &title, Face::Bold, 25.0, TEXT, LEFT);
    let sub = match runs.last() {
        Some(r) => format!("{} run{} \u{b7} last {}", runs.len(), if runs.len() == 1 { "" } else { "s" }, history::short_day(r.start)),
        None => "No runs yet \u{b7} Ctrl + Shift + B starts and stops a run while a game is open".into(),
    };
    p.text(x0, 142.0, 620.0, 18.0, &sub, Face::Medium, 12.5, MUTED, LEFT);

    // start (or stop), and the menu for the rest
    let running = phase != crate::bench::Phase::Idle;
    let mx = x0 + w0 - 44.0;
    p.more_button(mx, 112.0, POP_BENCH);
    let (lab, bw) = if running { ("STOP", 96.0) } else { ("START RUN \u{25bc}", 140.0) };
    let sx = mx - 8.0 - bw;
    if running {
        p.fill(sx, 112.0, bw, 30.0, RED);
        p.text(sx, 112.0, bw, 30.0, lab, Face::Bold, 12.0, INK, CENTRE);
        p.hit(sx, 112.0, bw, 30.0, Act::BenchStop);
    } else {
        p.button(sx, 112.0, bw, 30.0, lab, true, 12.0, Act::Popup(POP_RUN));
    }
    let numbers_note = !running && (crate::numbers::armed(crate::numbers::BENCH) || crate::numbers::done_line(crate::numbers::BENCH).is_some());
    if numbers_note {
        numbers_controls(p, crate::numbers::BENCH, key.as_deref(), sx - 8.0, 112.0, 30.0, 150.0, x0 + w0);
    }
    let note = crate::bench::note();
    if !note.is_empty() && !numbers_note {
        p.text(x0 + w0 - 668.0, 150.0, 668.0, 16.0, &note, Face::Medium, 11.5, 0x7EE787, RIGHT);
    }
    *BENCH_SHOWN_KEY.lock().unwrap() = key.clone();

    // runs: newest first, tick up to six to compare (the first ticked is the base)
    let mut picks = BENCH_PICK.lock().unwrap().clone();
    picks.retain(|t| runs.iter().any(|r| r.start == *t));
    if picks.is_empty() {
        if let Some(r) = runs.last() {
            picks.push(r.start);
        }
    }
    *BENCH_PICK.lock().unwrap() = picks.clone();
    let sel: Vec<&crate::bench::Run> = picks.iter().filter_map(|t| runs.iter().find(|r| r.start == *t)).collect();
    let col = |i: usize| RUN_COLS[i.min(BENCH_MAX - 1)];

    // four figures for the base run
    let fy = 176.0;
    if let Some(r) = sel.first() {
        let fps_sub = if r.fg && r.real.is_finite() { format!("real {} \u{b7} frame gen", num_or(r.real, 0)) } else { "average".into() };
        let figs: [(&str, String, String, u32); 4] = [
            ("FPS", num_or(r.avg, 0), fps_sub, C_SHOWN),
            ("1% LOW", num_or(r.lo1(), 0), match r.low_other() { Some(m) => format!("only {m} saved"), None if crate::frames::low_avg() => "avg of slowest".into(), None => "percentile".into() }, C_LOW),
            ("STUTTERS", num_or(r.stut, 0), format!("in {:.0} s", r.secs), TEXT),
            ("GPU TEMP", if r.gpu_t.is_finite() { format!("{:.0}\u{b0}", settings::temp32(r.gpu_t)) } else { "\u{2013}".into() }, "average".into(), TEXT),
        ];
        let mut fx = x0;
        for (lab, val, sub, rgb) in figs.iter() {
            p.text(fx, fy, 260.0, 16.0, lab, Face::Semi, 11.0, FAINT, LEFT);
            p.text(fx, fy + 16.0, 300.0, 52.0, val, Face::Bold, 44.0, *rgb, LEFT);
            p.text(fx, fy + 70.0, 300.0, 16.0, sub, Face::Medium, 12.0, MUTED, LEFT);
            fx += p.width(val, Face::Bold, 44.0).max(p.width(sub, Face::Medium, 12.0)).max(90.0) + 80.0;
        }
        let rn = if sel.len() > 1 { format!("{} (base of {} ticked)", run_name(r), sel.len()) } else { run_name(r) };
        p.text(fx, fy + 30.0, x0 + w0 - fx, 20.0, &rn, Face::Medium, 12.0, FAINT, LEFT);
    } else {
        p.text(x0, fy + 20.0, w0, 40.0, "No runs for this game yet: press START RUN, or Ctrl + Shift + B while the game is open.",
               Face::Medium, 14.0, MUTED, LEFT);
    }

    // the chart's views: frame times and compare, or the full details
    let view = st.bench_view.clamp(0, 3);
    let ty = 288.0;
    let tabs: Vec<(&str, i32)> = if view >= 2 { vec![("ALL FIGURES", 2), ("BY TUNING", 3)] } else { vec![("FRAME TIMES", 0), ("COMPARE", 1)] };
    let mut tx0 = x0;
    if view >= 2 {
        let t = "\u{2039} BACK";
        let tw = p.width(t, Face::Bold, 13.5);
        p.text(tx0, ty, tw + 4.0, 22.0, t, Face::Bold, 13.5, MUTED, LEFT);
        p.hit(tx0 - 6.0, ty - 4.0, tw + 12.0, 30.0, Act::BenchView(0));
        tx0 += tw + 30.0;
    }
    for (lab, v) in tabs {
        let on = view == v;
        let tw = p.width(lab, Face::Bold, 13.5);
        p.text(tx0, ty, tw + 4.0, 22.0, lab, Face::Bold, 13.5, if on { lime() } else { FAINT }, LEFT);
        if on {
            p.fill(tx0, ty + 23.0, tw, 2.0, lime());
        }
        p.hit(tx0 - 6.0, ty - 4.0, tw + 12.0, 30.0, Act::BenchView(v));
        tx0 += tw + 26.0;
    }
    if view < 2 && !runs.is_empty() {
        let t = "MORE DETAILS \u{203a}";
        let tw = p.width(t, Face::Semi, 11.5);
        p.text(tx0 + 14.0, ty + 2.0, tw + 4.0, 20.0, t, Face::Semi, 11.5, lime(), LEFT);
        p.hit(tx0 + 8.0, ty - 4.0, tw + 16.0, 30.0, Act::BenchView(2));
    }
    {
        let big = BENCH_BIG.load(std::sync::atomic::Ordering::Relaxed);
        let t = if big { "CLOSE (ESC)" } else { "ENLARGE" };
        let tw = p.width(t, Face::Semi, 11.0);
        let ex = if big { 1568.0 - tw - 8.0 } else { x0 + w0 - tw - 4.0 };
        let ey = if big { 122.0 } else { ty + 2.0 };
        if big {
            // drawn after the big view below
        } else {
            p.text(ex, ey, tw + 4.0, 20.0, t, Face::Semi, 11.0, MUTED, LEFT);
            p.hit(ex - 6.0, ey - 4.0, tw + 16.0, 28.0, Act::BenchBig);
        }
    }

    const RUN_ROWS: usize = 5;
    let th = 30.0 + RUN_ROWS as f64 * 32.0;
    let runs_y = 920.0 - th;
    let big = BENCH_BIG.load(std::sync::atomic::Ordering::Relaxed);
    let (cx, cy, cw, ch) = if big {
        // the bigger view: over everything below the header, nothing under it clickable
        p.hits.truncate(hit0);
        p.fill(0.0, 101.0, 1600.0, 900.0, BG);
        let t = "CLOSE (ESC)";
        let tw = p.width(t, Face::Semi, 11.0);
        p.text(1568.0 - tw - 4.0, 116.0, tw + 4.0, 20.0, t, Face::Semi, 11.0, MUTED, LEFT);
        p.hit(1568.0 - tw - 10.0, 112.0, tw + 16.0, 28.0, Act::BenchBig);
        (32.0, 140.0, 1536.0, 776.0)
    } else {
        (x0, 322.0, w0, runs_y - 14.0 - 322.0)
    };
    if view != 0 {
        p.fill(cx, cy, cw, ch, 0x0B0F14);
        p.border(cx, cy, cw, ch, LINE);
    }
    if view == 3 && !runs.is_empty() {
        bench_tuning(p, &runs, sel.first().copied(), cx, cy, cw, ch);
    } else if sel.is_empty() {
        p.text(cx + 20.0, cy + ch / 2.0 - 20.0, cw - 40.0, 40.0, "No runs for this game yet: start one with START RUN or Ctrl + Shift + B while the game runs.",
               Face::Medium, 13.0, FAINT, CENTRE);
    } else if view == 0 {
        // one line per run; a row of colour keys under the title
        let (gx, gy, gw, gh) = (cx + 44.0, cy + 62.0, cw - 64.0, ch - 96.0);
        let mut lx = cx + 14.0;
        for (i, r) in sel.iter().enumerate() {
            let n = run_name(r);
            let tw = p.width(&n, Face::Semi, 10.5).min(200.0);
            if lx + tw + 22.0 > cx + cw - 10.0 {
                break;
            }
            p.fill(lx, cy + 42.0, 12.0, 3.0, col(i));
            p.text(lx + 16.0, cy + 34.0, tw + 4.0, 18.0, &n, Face::Semi, 10.5, 0xB4BCC6, LEFT);
            lx += tw + 30.0;
        }
        let series: Vec<(u32, Vec<f32>)> = sel.iter().enumerate().map(|(i, r)| {
            let mut cache = BENCH_FRAMES.lock().unwrap();
            let fr = match cache.iter().find(|(t, _)| *t == r.start) {
                Some((_, f)) => f.clone(),
                None => {
                    let f = crate::bench::frames_of(r);
                    cache.push((r.start, f.clone()));
                    if cache.len() > BENCH_MAX + 2 {
                        cache.remove(0);
                    }
                    f
                }
            };
            (col(i), fr)
        }).collect();
        let peak = sel.iter().map(|r| r.p99).filter(|v| v.is_finite()).fold(1.0f32, f32::max);
        let top = chart_top(peak * 1.6);
        for i in 1..=4 {
            let v = top / 4.0 * i as f32;
            let yy = gy + gh - gh * i as f64 / 4.0;
            p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
            p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{v:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
        }
        // a faint dotted guide across the middle: no box, only the lines
        let mut dx = gx;
        while dx < gx + gw {
            p.fill_a(dx, gy + gh / 2.0, 3.0, 1.0, 0xFFFFFF, 0.18);
            dx += 6.0;
        }
        let longest = sel.iter().map(|r| r.secs).fold(1.0f32, f32::max) as f64;
        // the base drawn last, on top
        for (rgb, fr) in series.iter().rev() {
            if fr.is_empty() {
                continue;
            }
            let px = gw.max(1.0) as usize;
            let mut pts = Vec::with_capacity(px);
            let mut t = 0.0f64;
            let mut bucket = usize::MAX;
            let mut worst = 0.0f32;
            for v in fr {
                t += *v as f64 / 1000.0;
                let b = ((t / longest) * px as f64) as usize;
                if b != bucket && bucket != usize::MAX {
                    pts.push((gx + bucket as f64, gy + gh - (worst.min(top) / top) as f64 * gh));
                    worst = 0.0;
                }
                bucket = b;
                worst = worst.max(*v);
            }
            p.line(&pts, if sel.len() > 3 { 1.1 } else { 1.4 }, *rgb, 0.9);
        }
        for k in 0..=4 {
            let s = longest * k as f64 / 4.0;
            p.text(gx + gw * k as f64 / 4.0 - 30.0, gy + gh + 8.0, 60.0, 14.0, &format!("{s:.0} s"), Face::Mono, 9.5, FAINT, CENTRE);
        }
    } else if view == 1 {
        // bars: the FPS group (each run's average, 1% low and 0.1% low side by
        // side), or one measure at a time
        let group = st.bench_metric < 0;
        let mi = (st.bench_metric.clamp(0, MEASURES.len() as i32 - 1)) as usize;
        let m = &MEASURES[mi];
        // four groups, then the measures in the chosen one (FPS opens on
        // all three side by side)
        let group_of = |short: &str| -> usize {
            match short {
                "AVG FPS" | "REAL FPS" | "1% LOW" | "0.1% LOW" => 0,
                "99TH PCT" | "STUTTERS" | "LATENCY" | "HELD BACK" | "ABOVE HZ" | "PING" => 1,
                "GPU BOUND" | "POWER" | "FPS/W" => 2,
                _ => 3,
            }
        };
        let cur_g = if group { 0 } else { group_of(m.short) };
        let first_in = |g: usize| -> i32 {
            if g == 0 { return -1; }
            MEASURES.iter().enumerate().find(|(_, mm)| group_of(mm.short) == g && has_data(mm, &sel)).map_or(-1, |(i, _)| i as i32)
        };
        let mut bx = cx + 14.0;
        for (g, name) in ["FPS", "SMOOTHNESS", "POWER", "HEAT"].iter().enumerate() {
            let target = first_in(g);
            if g > 0 && target < 0 {
                continue;
            }
            let bw = p.width(name, Face::Semi, 10.0) + 18.0;
            p.button(bx, cy + 36.0, bw, 24.0, name, cur_g == g, 10.0, Act::BenchMetric(target));
            bx += bw + 4.0;
        }
        bx += 10.0;
        p.fill(bx, cy + 38.0, 1.0, 20.0, LINE2);
        bx += 12.0;
        if cur_g == 0 {
            let gw = p.width("ALL THREE", Face::Semi, 9.5) + 12.0;
            p.button(bx, cy + 38.0, gw, 20.0, "ALL THREE", group, 9.5, Act::BenchMetric(-1));
            bx += gw + 3.0;
        }
        for (i, mm) in MEASURES.iter().enumerate() {
            if group_of(mm.short) != cur_g || (i != mi && !has_data(mm, &sel)) {
                continue;
            }
            let bw = p.width(mm.short, Face::Semi, 9.5) + 12.0;
            p.button(bx, cy + 38.0, bw, 20.0, mm.short, !group && i == mi, 9.5, Act::BenchMetric(i as i32));
            bx += bw + 3.0;
        }
        if group {
            bench_group_bars(p, &sel, cx, cy, cw, ch, &col);
        } else {
        let vals: Vec<f32> = sel.iter().map(|r| (m.get)(r)).collect();
        // latency from different sources (Reflex, XeLL, estimated): no best
        let mixed = m.short == "LATENCY" && sel.iter().any(|r| !lat_comparable(sel[0], r));
        let best = if mixed { None } else { m.best(&vals) };
        let top = vals.iter().filter(|v| v.is_finite()).fold(0.0f32, |a, b| a.max(*b)).max(1e-3) * 1.08;
        let (nx, nw) = (cx + 14.0, 180.0);
        let (bx0, bmax) = (nx + nw + 8.0, cw - nw - 150.0);
        let area_y = cy + 70.0;
        let slot = ((ch - 100.0) / BENCH_MAX as f64).min(40.0);
        for (i, r) in sel.iter().enumerate() {
            let y = area_y + i as f64 * slot;
            let v = vals[i];
            p.text(nx, y, nw, slot, &run_name(r), Face::Medium, 11.5, if i == 0 { TEXT } else { 0xB4BCC6 }, LEFT);
            p.fill_a(bx0, y + slot / 2.0 - 9.0, bmax, 18.0, 0xFFFFFF, 0.04);
            let w = if v.is_finite() { (v / top).clamp(0.0, 1.0) as f64 * bmax } else { 0.0 };
            p.fill(bx0, y + slot / 2.0 - 9.0, w.max(2.0), 18.0, col(i));
            let mut lab = m.fmt(v);
            if m.short == "LATENCY" && v.is_finite() {
                // where it came from (2.57 on): measured by the game or estimated
                match r.lsrc.as_str() { "Reflex" => lab += " Reflex", "XeLL" => lab += " XeLL", "PresentMon" => lab += " est.", "mixed" => lab += " mixed", _ => {} }
            }
            if i > 0 && (m.short != "LATENCY" || lat_comparable(sel[0], r)) {
                // this run against the base: + means higher (latency only
                // from the same source: measured and estimated differ)
                if let Some(c) = pct(vals[0], v) {
                    lab = format!("{lab}  {}{c:.0}%", if c > 0.0 { "+" } else { "" });
                }
            }
            p.text(bx0 + w + 8.0, y, 150.0, slot, &lab, Face::Mono, 12.0, col(i), LEFT);
            if best == Some(i) {
                p.text(cx + cw - 60.0, y, 48.0, slot, "BEST", Face::Bold, 9.5, lime(), RIGHT);
            }
            if i == 0 && sel.len() > 1 {
                p.text(nx - 2.0, y + slot - 12.0, 60.0, 12.0, "BASE", Face::Bold, 8.5, FAINT, LEFT);
            }
        }
        let note = format!("{} \u{b7} {} is better{}", m.name, if !m.judged() { "neither" } else if m.up { "higher" } else { "lower" },
                           if mixed { " \u{b7} measured (Reflex, XeLL) and estimated latency aren't compared" } else if sel.len() > 1 { " \u{b7} % against the base run" } else { "" });
        p.text(cx + 14.0, cy + ch - 22.0, cw - 28.0, 16.0, &note, Face::Medium, 10.5, FAINT, LEFT);
        }
    } else {
        // numbers: a column per run, a row per measure, the best marked
        let (lx, lw) = (cx + 14.0, 120.0);
        let colw = ((cw - lw - 28.0) / BENCH_MAX as f64).floor();
        let hy = cy + 36.0;
        for (i, r) in sel.iter().enumerate() {
            let x = lx + lw + i as f64 * colw;
            let n = if i == 0 && sel.len() > 1 { format!("BASE {}", if r.label.is_empty() { history::clock(r.start) } else { r.label.clone() }) }
                    else if r.label.is_empty() { history::clock(r.start) } else { r.label.clone() };
            p.fill(x + 4.0, hy + 20.0, colw - 8.0, 2.0, col(i));
            p.text(x + 4.0, hy, colw - 8.0, 20.0, &n, Face::Semi, 10.5, col(i), LEFT);
        }
        let shown: Vec<&BMeasure> = MEASURES.iter().filter(|m| has_data(m, &sel)).collect();
        let rh = ((ch - 66.0) / shown.len().max(1) as f64).floor().min(40.0);
        for (k, m) in shown.iter().enumerate() {
            let y = hy + 26.0 + k as f64 * rh;
            p.fill(lx, y + rh - 1.0, cw - 28.0, 1.0, LINE3);
            p.text(lx, y, lw, rh, m.name, Face::Medium, 11.0, MUTED, LEFT);
            let vals: Vec<f32> = sel.iter().map(|r| (m.get)(r)).collect();
            let mixed = m.short == "LATENCY" && sel.iter().any(|r| !lat_comparable(sel[0], r));
            let best = if mixed { None } else { m.best(&vals) };
            for (i, v) in vals.iter().enumerate() {
                let x = lx + lw + i as f64 * colw;
                if best == Some(i) {
                    p.fill_a(x + 2.0, y + 1.0, colw - 4.0, rh - 3.0, 0x7EE787, 0.10);
                }
                p.text(x + 6.0, y, colw - 10.0, rh, &m.fmt(*v), Face::Mono, 11.5, col(i), LEFT);
                if i > 0 && m.short == "LATENCY" && !lat_comparable(sel[0], sel[i]) && v.is_finite() {
                    p.text(x + 4.0, y, colw - 10.0, rh, "other source", Face::Mono, 9.0, MUTED, RIGHT);
                } else if i > 0 {
                    // this run against the base: + means higher
                    if let Some(c) = pct(vals[0], *v) {
                        let good = (c >= 0.0) == m.up;
                        p.text(x + 4.0, y, colw - 10.0, rh, &format!("{}{c:.0}%", if c > 0.0 { "+" } else { "" }), Face::Mono, 9.0,
                               if c.abs() < 0.5 || !m.judged() { MUTED } else if good { 0x7EE787 } else { AMBER }, RIGHT);
                    }
                }
            }
        }
    }
    if big {
        return;
    }
    // the runs: date, label, FPS and 1% low, ticks to compare
    let (tx, tw) = (x0, w0);
    let ty = runs_y;
    let cols: [(&str, f64, u8); 4] = [("RUN", 40.0, LEFT), ("LABEL", 230.0, LEFT), ("FPS", tw - 230.0, RIGHT), ("1% LOW", tw - 110.0, RIGHT)];
    for (l, x, al) in cols {
        let (xx, ww) = if al == RIGHT { (tx + x - 100.0, 100.0) } else { (tx + x, 150.0) };
        p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
    }
    // how the lows are counted, beside their heading
    super::low_switch(p, tx + tw - 14.0, ty, 28.0);
    let full = BENCH_FULL.lock().unwrap().map_or(false, |t| t.elapsed().as_secs_f64() < 4.0);
    let hint = if full { "6 runs at most: untick one first".to_string() }
        else { format!("tick up to {BENCH_MAX} runs to compare \u{b7} {} ticked", picks.len()) };
    p.text(tx + 330.0, ty, 400.0, 28.0, &hint, Face::Medium, 10.5, if full { AMBER } else { FAINT }, LEFT);
    p.fill(tx, ty + 28.0, tw, 1.0, LINE);
    // five at a time; the wheel scrolls (ticked runs stay ticked out of view)
    let total = runs.len();
    let first = BENCH_RUN_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(total.saturating_sub(RUN_ROWS));
    BENCH_RUN_FIRST.store(first, std::sync::atomic::Ordering::Relaxed);
    p.wheel(tx, ty + 29.0, tw, RUN_ROWS as f64 * 32.0, Act::BenchRunScroll(1), 32.0);
    p.scrollbar(tx + tw - 4.0, ty + 31.0, RUN_ROWS as f64 * 32.0 - 4.0, first, RUN_ROWS, total);
    let mut row_menu: Option<(f64, i64)> = None;
    for (i, r) in runs.iter().rev().skip(first).take(RUN_ROWS).enumerate() {
        let ry = ty + 29.0 + i as f64 * 32.0;
        let pi = picks.iter().position(|t| *t == r.start);
        if let Some(pi) = pi {
            p.fill(tx, ry, tw - 8.0, 32.0, 0x121A23);
            p.fill(tx, ry, 3.0, 32.0, col(pi));
        }
        p.hit(tx, ry, tw - 50.0, 32.0, Act::BenchPick(r.start));
        p.tick(tx + 12.0, ry + 8.0, 16.0, pi.is_some());
        p.text(tx + 40.0, ry, 180.0, 32.0, &format!("{} {}", history::short_day(r.start), history::clock(r.start)), Face::Medium, 12.5, TEXT, LEFT);
        p.text(tx + 230.0, ry, tw - 600.0, 32.0, if r.label.is_empty() { "\u{2013}" } else { &r.label }, Face::Medium, 12.5,
               if r.label.is_empty() { FAINT } else { TEXT }, LEFT);
        p.text(tx + tw - 330.0, ry, 100.0, 32.0, &num_or(r.avg, 0), Face::Mono, 12.5, 0x7EE787, RIGHT);
        // (an older run with only the other method's figure: dimmed and marked)
        let other = r.low_other();
        p.text(tx + tw - 210.0, ry, 100.0, 32.0, &num_or(r.lo1(), 0), Face::Mono, 12.5, if other.is_none() { TEXT } else { FAINT }, RIGHT);
        if let Some(m) = other {
            p.text(tx + tw - 110.0, ry, 40.0, 32.0, m, Face::Semi, 9.0, FAINT, LEFT);
        }
        // the run's own menu: delete
        let open = popup_is(POP_ROW) && *BENCH_ROW.lock().unwrap() == Some(r.start);
        for k in 0..3 {
            p.dot(tx + tw - 38.0 + k as f64 * 6.0, ry + 16.0, 1.6, if open { lime() } else { MUTED });
        }
        p.hit(tx + tw - 50.0, ry, 40.0, 32.0, Act::BenchRow(r.start));
        if open {
            row_menu = Some((ry + 30.0, r.start));
        }
        p.fill(tx, ry + 32.0, tw - 8.0, 1.0, LINE3);
    }
    if total == 0 {
        p.text(tx + 40.0, ty + 34.0, tw - 80.0, 30.0, "Your runs will be listed here.", Face::Medium, 12.5, FAINT, LEFT);
    }
    let older = runs.iter().any(|r| !r.v2);
    if older {
        p.text(tx, ty + th - 2.0, 600.0, 16.0, "Faint 1% lows: runs from before 1.0.3, counted another way", Face::Medium, 10.5, FAINT, LEFT);
    }

    // the menus last, so they sit over everything
    if let Some((my, t)) = row_menu {
        p.menu(tx + tw - 10.0, (my).min(940.0 - 50.0), &[("Delete run".to_string(), Act::BenchDelete(t), RED)]);
    }
    if popup_is(POP_BENCH) {
        let mut items: Vec<(String, Act, u32)> = Vec::new();
        if !running {
            items.push(("Reset numbers".into(), Act::NumArm(crate::numbers::BENCH), TEXT));
        }
        items.push(("Open folder".into(), Act::BenchFolder, TEXT));
        if !runs.is_empty() {
            items.push(("Save picture".into(), Act::BenchImage, TEXT));
        }
        p.menu(mx + 44.0, 146.0, &items);
    }
    if popup_is(POP_RUN) && !running {
        bench_run_panel(p, st, ed, key.as_deref(), &np, sx + bw, 146.0);
    }
}

/// Start run's panel: how long, this game's label, once or three times.
fn bench_run_panel(p: &mut P, st: &Settings, ed: &Editing, key: Option<&str>, np: &Now, right: f64, y: f64) {
    let w = 380.0;
    let x = right - w;
    // the length buttons wrap: find how many rows they take first
    let (mut rx, mut rows) = (x + 16.0, 1.0);
    for v in crate::bench::LENGTHS {
        let l = if v == 0 { "Stop it myself".to_string() } else { format!("{v} s") };
        let bw = p.width(&l, Face::Semi, 11.5) + 18.0;
        if rx + bw > x + w - 16.0 {
            rx = x + 16.0;
            rows += 1.0;
        }
        rx += bw + 5.0;
    }
    let h = 32.0 + rows * 30.0 + 8.0 + 60.0 + 24.0 + 16.0 + 32.0 + 14.0;
    p.fill(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 0x000000);
    p.fill(x, y, w, h, 0x141C25);
    p.border(x, y, w, h, 0x2E3A48);
    p.hit(x, y, w, h, Act::Noop);
    p.text(x + 16.0, y + 12.0, 200.0, 16.0, "LENGTH", Face::Semi, 10.5, FAINT, LEFT);
    let (mut bx, mut by) = (x + 16.0, y + 32.0);
    for v in crate::bench::LENGTHS {
        let l = if v == 0 { "Stop it myself".to_string() } else { format!("{v} s") };
        let bw = p.width(&l, Face::Semi, 11.5) + 18.0;
        if bx + bw > x + w - 16.0 {
            bx = x + 16.0;
            by += 30.0;
        }
        p.button(bx, by, bw, 24.0, &l, st.bench_len == v, 11.5, Act::BenchLen(v));
        bx += bw + 5.0;
    }
    let ly = by + 38.0;
    p.text(x + 16.0, ly, 200.0, 16.0, "LABEL", Face::Semi, 10.5, FAINT, LEFT);
    let mine = key.and_then(|k| st.bench_labels.get(k)).cloned().unwrap_or_default();
    let typing = matches!(ed, Editing::Label(_));
    let shown = match ed {
        Editing::Label(t) => format!("{t}|"),
        _ => if mine.is_empty() { "e.g. Ultra, DLSS Quality".to_string() } else { mine.clone() },
    };
    p.fill(x + 16.0, ly + 20.0, w - 32.0, 28.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(x + 16.0, ly + 20.0, w - 32.0, 28.0, if typing { lime() } else { LINE2 });
    p.text(x + 24.0, ly + 20.0, w - 48.0, 28.0, &shown, Face::Medium, 12.0, if mine.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    if key.is_some() {
        p.hit(x + 16.0, ly + 20.0, w - 32.0, 28.0, Act::EditLabel);
    }
    let times = BENCH_TIMES.load(std::sync::atomic::Ordering::Relaxed).max(1);
    let oy = ly + 60.0;
    let mut bx = x + 16.0;
    for (l, n) in [("Run once", 1u8), ("Run 3 times", 3)] {
        let bw = p.width(l, Face::Semi, 11.5) + 20.0;
        p.button(bx, oy, bw, 24.0, l, times == n, 11.5, Act::BenchTimes(n));
        bx += bw + 5.0;
    }
    if let Some(n) = settings::profile_of(&np.exe).filter(|pf| pf.bench_len > 0).map(|pf| format!("{}'s profile sets {} s", pf.name, pf.bench_len)) {
        p.text(bx + 8.0, oy, x + w - bx - 24.0, 24.0, &n, Face::Medium, 10.5, FAINT, LEFT);
    }
    let no_game = crate::frames::current(0.0).0.is_none();
    p.off = no_game.then(|| "Start a game first: a run records the game drawing frames now".to_string());
    p.button(x + 16.0, y + h - 46.0, w - 32.0, 32.0, "START", true, 13.0, Act::BenchStart(times as u32));
    p.off = None;
}

/// The TUNING view: this game's runs with the same settings label, grouped by
/// how the hardware was tuned, each group against the STOCK runs.
fn bench_tuning(p: &mut P, runs: &[crate::bench::Run], base: Option<&crate::bench::Run>, cx: f64, cy: f64, cw: f64, ch: f64) {
    let label = base.map(|r| r.label.clone()).or_else(|| runs.last().map(|r| r.label.clone())).unwrap_or_default();
    let mine: Vec<&crate::bench::Run> = runs.iter().filter(|r| r.label == label).collect();
    let mut groups: Vec<(String, Vec<&crate::bench::Run>)> = Vec::new();
    let mut untagged = 0;
    for r in &mine {
        if r.tune.is_empty() {
            untagged += 1;
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == r.tune) {
            Some(g) => g.1.push(r),
            None => groups.push((r.tune.clone(), vec![r])),
        }
    }
    // STOCK first, the rest by when they were first run
    groups.sort_by_key(|g| if g.0 == "STOCK" { 0 } else { 1 });
    let sub = format!("{} \u{b7} runs of the same settings, grouped by how the hardware was tuned",
                      if label.is_empty() { "No label".to_string() } else { label.clone() });
    p.text(cx + 14.0, cy + 36.0, cw - 28.0, 20.0, &sub, Face::Medium, 12.0, MUTED, LEFT);
    if groups.is_empty() {
        let t = if untagged > 0 { "These runs are from before FrameLens kept how the hardware was tuned. New runs keep it." }
                else { "No runs with this label yet." };
        p.text(cx + 20.0, cy + ch / 2.0 - 20.0, cw - 40.0, 40.0, t, Face::Medium, 13.0, FAINT, CENTRE);
        return;
    }
    let mean = |g: &[&crate::bench::Run], f: &dyn Fn(&crate::bench::Run) -> f32| -> f32 {
        let v: Vec<f32> = g.iter().map(|r| f(r)).filter(|v| v.is_finite()).collect();
        if v.is_empty() { f32::NAN } else { v.iter().sum::<f32>() / v.len() as f32 }
    };
    // (heading, figure, decimals, higher is better (None: not judged), as a difference not %)
    type Get = fn(&crate::bench::Run) -> f32;
    let cols: [(&str, Get, usize, Option<bool>, bool); 7] = [
        ("AVG FPS", |r| r.avg, 1, Some(true), false),
        ("1% LOW", |r| r.lo1(), 1, Some(true), false),
        ("GPU POWER", |r| r.power, 0, Some(false), false),
        ("GPU TEMP", |r| crate::settings::temp32(r.gpu_t), 0, Some(false), true),
        ("FPS/W", |r| if r.power.is_finite() && r.power > 0.0 { r.avg / r.power } else { f32::NAN }, 3, Some(true), false),
        ("GPU CLOCK", |r| r.gclk, 0, None, false),
        ("CPU V", |r| r.cv, 3, None, true),
    ];
    let stock = groups.iter().find(|g| g.0 == "STOCK").map(|g| g.1.clone());
    let (lx, hy) = (cx + 14.0, cy + 64.0);
    let (w_runs, w_tune) = (64.0, 170.0);
    let colw = ((cw - 28.0 - w_runs - w_tune) / cols.len() as f64).floor();
    p.text(lx, hy, w_runs, 20.0, "RUNS", Face::Semi, 10.5, FAINT, LEFT);
    p.text(lx + w_runs, hy, w_tune, 20.0, "TUNING", Face::Semi, 10.5, FAINT, LEFT);
    for (j, c) in cols.iter().enumerate() {
        p.text(lx + w_runs + w_tune + j as f64 * colw, hy, colw - 8.0, 20.0, c.0, Face::Semi, 10.5, FAINT, RIGHT);
    }
    p.fill(lx, hy + 24.0, cw - 28.0, 1.0, LINE);
    let rh = ((ch - 64.0 - 30.0 - 46.0) / groups.len().max(1) as f64).min(48.0).floor();
    for (k, (tune, g)) in groups.iter().enumerate().take(8) {
        let y = hy + 28.0 + k as f64 * rh;
        let is_stock = tune == "STOCK";
        p.text(lx, y, w_runs, rh, &format!("{} run{}", g.len(), if g.len() == 1 { "" } else { "s" }), Face::Medium, 12.0, MUTED, LEFT);
        let tc = if is_stock { 0x8B98A5 } else if tune.contains("UV") && !tune.contains("OC") { 0x4FC3F7 } else { 0xFF8A65 };
        let tw = (p.width(tune, Face::Bold, 10.5) + 14.0).min(w_tune - 10.0);
        p.border(lx + w_runs, y + rh / 2.0 - 10.0, tw, 20.0, tc);
        p.text(lx + w_runs, y + rh / 2.0 - 10.0, tw, 20.0, tune, Face::Bold, 10.5, tc, CENTRE);
        for (j, c) in cols.iter().enumerate() {
            let x = lx + w_runs + w_tune + j as f64 * colw;
            let v = mean(g, &|r: &crate::bench::Run| (c.1)(r));
            let txt = if v.is_finite() { format!("{v:.*}", c.2) } else { "\u{2013}".into() };
            let vw = colw - 8.0;
            // against stock: green better, red worse, grey within run-to-run noise
            let mut diff = String::new();
            let mut dc = MUTED;
            if let (false, Some(sg), true) = (is_stock, stock.as_ref(), v.is_finite()) {
                let s = mean(sg, &|r: &crate::bench::Run| (c.1)(r));
                if s.is_finite() && s != 0.0 {
                    if c.4 {
                        let d = v - s;
                        let same = if c.2 == 0 { d.abs() < 0.5 } else { d.abs() < 0.005 };
                        diff = if same { "\u{b1}0".into() } else if c.2 == 0 { format!("{d:+.0}") } else { format!("{d:+.2}") };
                        if let Some(up) = c.3 {
                            dc = if d.abs() < 0.5 { MUTED } else if (d > 0.0) == up { 0x7EE787 } else { RED };
                        }
                    } else {
                        let pc = (v / s - 1.0) * 100.0;
                        diff = if pc.abs() < 0.05 { "\u{b1}0%".into() } else { format!("{pc:+.1}%") };
                        if let Some(up) = c.3 {
                            dc = if pc.abs() < 1.0 { MUTED } else if (pc > 0.0) == up { 0x7EE787 } else { RED };
                        }
                    }
                }
            }
            if diff.is_empty() {
                p.text(x, y, vw, rh, &txt, Face::Mono, 13.0, TEXT, RIGHT);
            } else {
                // the figure, and under it the change against stock
                p.text(x, y + rh / 2.0 - 19.0, vw, 22.0, &txt, Face::Mono, 13.0, TEXT, RIGHT);
                p.text(x, y + rh / 2.0 + 2.0, vw, 16.0, &diff, Face::Mono, 10.5, dc, RIGHT);
            }
        }
        p.fill(lx, y + rh - 1.0, cw - 28.0, 1.0, LINE3);
    }
    let foot = if stock.is_none() {
        "Run once at stock to see what your tuning gains: every figure is compared with this label's STOCK runs."
    } else {
        "Green is better, red is worse, grey is within run-to-run noise (under 1%). Every figure is against this label's STOCK runs."
    };
    p.text(cx + 14.0, cy + ch - 44.0, cw - 28.0, 16.0, foot, Face::Medium, 11.0, FAINT, LEFT);
    let note = if untagged > 0 { format!("{untagged} older run{} kept no tuning and {} left out. ", if untagged == 1 { "" } else { "s" }, if untagged == 1 { "is" } else { "are" }) } else { String::new() };
    p.text(cx + 14.0, cy + ch - 24.0, cw - 28.0, 16.0,
           &format!("{note}Tuning comes from App settings, Hardware: driver or Afterburner offsets, clocks against your stock, RAM speed."),
           Face::Medium, 10.5, FAINT, LEFT);
}

/// Two runs' latency can be compared: from the same source, or either from
/// before 2.57 (unknown). Reflex, XeLL and PresentMon's estimate differ.
fn lat_comparable(a: &crate::bench::Run, b: &crate::bench::Run) -> bool {
    a.lsrc.is_empty() || b.lsrc.is_empty() || (a.lsrc == b.lsrc && a.lsrc != "mixed")
}
