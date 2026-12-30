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
    // title
    if let Some(k) = &key {
        p.game_backdrop(348.0, 104.0, 1220.0, 68.0, k);
    }
    p.text(348.0, 112.0, 560.0, 34.0, &title, Face::Bold, 25.0, TEXT, LEFT);
    // the time spent benchmarking, cleared runs included
    let total = key.as_deref().map_or(0.0, crate::bench::total_secs);
    let sub = if total > 0.0 && key.as_deref().and_then(crate::bench::cleared).is_some() {
        format!("{} run{} saved \u{b7} {} benchmarked in all \u{b7} Ctrl + Shift + B starts and stops a run", runs.len(),
                if runs.len() == 1 { "" } else { "s" }, history::played(total as f32))
    } else {
        format!("{} run{} saved \u{b7} every frame kept \u{b7} Ctrl + Shift + B starts and stops a run", runs.len(), if runs.len() == 1 { "" } else { "s" })
    };
    let nn = crate::numbers::armed(crate::numbers::BENCH) || crate::numbers::done_line(crate::numbers::BENCH).is_some();
    p.text(348.0, 146.0, if nn { 1220.0 - 790.0 } else { 560.0 }, 18.0, &sub, Face::Medium, 12.5, MUTED, LEFT);
    // start, stop, three runs, the folder
    let mut bx = 1568.0;
    let running = phase != crate::bench::Phase::Idle;
    // while choosing this game or all for RESET NUMBERS, picture and folder make room
    let choosing = crate::bench::Phase::Idle == phase && crate::numbers::armed(crate::numbers::BENCH);
    for (lab, act, on) in [("SAVE PICTURE", Act::BenchImage, false),
                           ("OPEN FOLDER", Act::BenchFolder, false),
                           ("RUN 3 TIMES", Act::BenchStart(3), false),
                           (if running { "STOP" } else { "START RUN" }, if running { Act::BenchStop } else { Act::BenchStart(1) }, true)] {
        if choosing && matches!(lab, "SAVE PICTURE" | "OPEN FOLDER") {
            continue;
        }
        let bw = p.width(lab, Face::Semi, 11.5) + 24.0;
        bx -= bw;
        // what can't be done right now is greyed, with the reason on a click
        let no_game = crate::frames::current(0.0).0.is_none();
        p.off = match lab {
            "START RUN" | "RUN 3 TIMES" if !running && no_game => Some("Start a game first: a run records the game drawing frames now".into()),
            "SAVE PICTURE" if runs.is_empty() => Some("No runs for this game yet, so there's nothing to save".into()),
            _ => None,
        };
        p.button(bx, 116.0, bw, 30.0, lab, on, 11.5, act);
        p.off = None;
        if running && lab == "STOP" {
            p.fill(bx, 116.0, bw, 30.0, RED);
            p.text(bx, 116.0, bw, 30.0, "STOP", Face::Bold, 11.5, INK, CENTRE);
        }
        bx -= 6.0;
    }
    // RESET NUMBERS (not while a run records)
    let numbers_note = if running { false } else {
        numbers_controls(p, crate::numbers::BENCH, key.as_deref(), bx, 116.0, 30.0, 150.0, 1568.0);
        crate::numbers::armed(crate::numbers::BENCH) || crate::numbers::done_line(crate::numbers::BENCH).is_some()
    };
    let note = crate::bench::note();
    if !note.is_empty() && !numbers_note {
        p.text(900.0, 150.0, 668.0, 16.0, &note, Face::Medium, 11.5, 0x7EE787, RIGHT);
    }
    // the run's settings, on one row: how long, and this game's label
    let (sx, sy, sw) = (348.0, 176.0, 1220.0);
    p.fill(sx, sy, sw, 40.0, 0x0B0F14);
    p.border(sx, sy, sw, 40.0, LINE);
    p.text(sx + 14.0, sy + 7.0, 70.0, 26.0, "LENGTH", Face::Semi, 10.5, FAINT, LEFT);
    let mut bx = sx + 80.0;
    for v in crate::bench::LENGTHS {
        let l = if v == 0 { "STOP IT MYSELF".to_string() } else { format!("{v} S") };
        let bw = p.width(&l, Face::Semi, 10.5) + 16.0;
        p.button(bx, sy + 9.0, bw, 22.0, &l, st.bench_len == v, 10.5, Act::BenchLen(v));
        bx += bw + 4.0;
    }
    bx += 24.0;
    p.text(bx, sy + 7.0, 54.0, 26.0, "LABEL", Face::Semi, 10.5, FAINT, LEFT);
    bx += 54.0;
    *BENCH_SHOWN_KEY.lock().unwrap() = key.clone();
    let mine = key.as_ref().and_then(|k| st.bench_labels.get(k)).cloned().unwrap_or_default();
    let typing = matches!(ed, Editing::Label(_));
    let shown = match ed {
        Editing::Label(t) => format!("{t}|"),
        _ => if mine.is_empty() { format!("name this game's settings, e.g. Ultra, DLSS Quality") } else { mine.clone() },
    };
    let note = settings::profile_of(&np.exe).filter(|p| p.bench_len > 0).map(|pf| format!("{}'s profile sets {} s", pf.name, pf.bench_len));
    let note_w = note.as_ref().map_or(0.0, |n| p.width(n, Face::Medium, 11.0) + 20.0);
    let lw = (sx + sw - 12.0 - bx - note_w).max(160.0);
    p.fill(bx, sy + 7.0, lw, 26.0, if typing { 0x121A23 } else { 0x0E1319 });
    p.border(bx, sy + 7.0, lw, 26.0, if typing { lime() } else { LINE2 });
    p.text(bx + 8.0, sy + 7.0, lw - 16.0, 26.0, &shown, Face::Medium, 12.0, if mine.is_empty() && !typing { FAINT } else { TEXT }, LEFT);
    if key.is_some() {
        p.hit(bx, sy + 7.0, lw, 26.0, Act::EditLabel);
    }
    if let Some(n) = note {
        p.text(bx + lw + 10.0, sy + 7.0, note_w, 26.0, &n, Face::Medium, 11.0, FAINT, LEFT);
    }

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
    // chart area: frame times, bars or numbers
    let big = BENCH_BIG.load(std::sync::atomic::Ordering::Relaxed);
    let (cx, cy, cw, ch) = if big {
        // the bigger view: over everything below the header, nothing under it clickable
        p.hits.truncate(hit0);
        p.fill(0.0, 101.0, 1600.0, 900.0, BG);
        (32.0, 116.0, 1536.0, 800.0)
    } else {
        // the compare chart: taller (the runs list is a fifth of the tab) and
        // wider (the averages column is 20% narrower)
        (348.0, 232.0, BENCH_CW, BENCH_RUNS_Y - 12.0 - 232.0)
    };
    p.fill(cx, cy, cw, ch, 0x0B0F14);
    p.border(cx, cy, cw, ch, LINE);
    let view = st.bench_view.clamp(0, 3);
    let title = ["FRAME TIMES, MS", "COMPARE AS BARS", "COMPARE AS NUMBERS", "BY TUNING, AGAINST STOCK"][view as usize];
    p.text(cx + 14.0, cy + 8.0, 300.0, 22.0, title, Face::Semi, 10.5, FAINT, LEFT);
    {
        let mut vx = cx + cw - 12.0;
        for (i, l) in ["TUNING", "NUMBERS", "BARS", "FRAME TIMES"].iter().enumerate() {
            let v = 3 - i as i32;
            let bw = p.width(l, Face::Semi, 10.0) + 14.0;
            vx -= bw;
            p.button(vx, cy + 8.0, bw, 22.0, l, view == v, 10.0, Act::BenchView(v));
            vx -= 4.0;
        }
        p.text(vx - 50.0, cy + 8.0, 46.0, 22.0, "VIEW", Face::Semi, 10.0, FAINT, RIGHT);
        let (l, bw) = if big { ("CLOSE (ESC)", 96.0) } else { ("EXPAND", 70.0) };
        p.button(vx - 60.0 - bw, cy + 8.0, bw, 22.0, l, big, 10.0, Act::BenchBig);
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
    // table of runs
    const RUN_ROWS: usize = 4;
    let (tx, ty, tw) = (348.0, BENCH_RUNS_Y, BENCH_CW);
    let th = 29.0 + RUN_ROWS as f64 * 32.0;
    p.fill(tx, ty, tw, th, 0x0B0F14);
    p.border(tx, ty, tw, th, LINE);
    let cols: [(&str, f64, u8); 9] = [("RUN", 40.0, LEFT), ("LABEL", 166.0, LEFT), ("AVG", 400.0, RIGHT), ("1% LOW", 466.0, RIGHT),
        ("0.1%", 524.0, RIGHT), ("MS", 576.0, RIGHT), ("STUTTERS", 680.0, RIGHT), ("TUNING", 710.0, LEFT), ("", 760.0, RIGHT)];
    for (l, x, al) in cols {
        let (xx, ww) = if al == RIGHT { (tx + x - 100.0, 100.0) } else { (tx + x, 150.0) };
        p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
    }
    let full = BENCH_FULL.lock().unwrap().map_or(false, |t| t.elapsed().as_secs_f64() < 4.0);
    // runs from before 1.0.3 show their lows and stutters faint: counted another way
    let hint = if full { "6 runs at most: untick one first".to_string() }
        else if runs.iter().any(|r| !r.v2) { format!("{} of {} \u{b7} faint: older count", picks.len(), BENCH_MAX) }
        else { format!("{} of {} ticked", picks.len(), BENCH_MAX) };
    p.text(tx + 230.0, ty, 150.0, 28.0, &hint, Face::Medium, 10.5, if full { AMBER } else { FAINT }, LEFT);
    p.fill(tx, ty + 28.0, tw, 1.0, LINE);
    // four at a time; the wheel scrolls (ticked runs stay ticked out of view)
    let total = runs.len();
    let first = BENCH_RUN_FIRST.load(std::sync::atomic::Ordering::Relaxed).min(total.saturating_sub(RUN_ROWS));
    BENCH_RUN_FIRST.store(first, std::sync::atomic::Ordering::Relaxed);
    p.wheel(tx, ty + 29.0, tw, RUN_ROWS as f64 * 32.0, Act::BenchRunScroll(1), 32.0);
    p.scrollbar(tx + tw - 6.0, ty + 31.0, RUN_ROWS as f64 * 32.0 - 4.0, first, RUN_ROWS, total);
    for (i, r) in runs.iter().rev().skip(first).take(RUN_ROWS).enumerate() {
        let ry = ty + 29.0 + i as f64 * 32.0;
        let pi = picks.iter().position(|t| *t == r.start);
        let on = pi.is_some();
        if let Some(pi) = pi {
            p.fill(tx + 1.0, ry, tw - 2.0, 32.0, 0x121A23);
            p.fill(tx + 1.0, ry, 3.0, 32.0, col(pi));
        }
        p.hit(tx, ry, tw - 70.0, 32.0, Act::BenchPick(r.start));
        p.tick(tx + 14.0, ry + 8.0, 16.0, on);
        let cells = [
            (format!("{} {}", history::short_day(r.start), history::clock(r.start)), TEXT),
            (r.label.clone(), TEXT),
            (num_or(r.avg, 0), 0x7EE787),
            (num_or(r.low1, 0), if r.v2 { AMBER } else { FAINT }),
            (num_or(r.low01, 0), if r.v2 { RED } else { FAINT }),
            (num_or(r.ms, 1), TEXT),
            // counted before 1.0.3: judged another way, so marked
            (num_or(r.stut, 0), if r.v2 { TEXT } else { FAINT }),
            (if r.tune.is_empty() { "\u{2013}".to_string() } else { r.tune.clone() }, if r.tune == "STOCK" || r.tune.is_empty() { FAINT } else { 0xFF8A65 }),
        ];
        for (j, (t, c)) in cells.iter().enumerate() {
            let (_, x, al) = cols[j];
            let (xx, ww) = if al == RIGHT { (tx + x - 100.0, 100.0) } else { (tx + x, if j == 0 { 120.0 } else if j == 7 { tw - 72.0 - x - 10.0 } else { 160.0 }) };
            p.text(xx, ry, ww, 32.0, t, if al == RIGHT { Face::Mono } else { Face::Medium }, if j == 7 { 11.5 } else { 12.5 }, *c, al);
        }
        p.button(tx + tw - 72.0, ry + 6.0, 54.0, 20.0, "DELETE", false, 9.5, Act::BenchDelete(r.start));
        p.fill(tx, ry + 32.0, tw, 1.0, LINE3);
    }
    // right: one run's numbers, or the averages of the ticked runs
    let (vx, vy, vw) = (348.0 + BENCH_CW + 16.0, 232.0, 1568.0 - (348.0 + BENCH_CW + 16.0));
    let vh = BENCH_RUNS_Y + 29.0 + RUN_ROWS as f64 * 32.0 - vy;
    p.fill(vx, vy, vw, vh, 0x0B0F14);
    p.border(vx, vy, vw, vh, LINE);
    let head = match sel.len() {
        0 => "NO RUN PICKED".to_string(),
        1 => if sel[0].label.is_empty() { run_name(sel[0]).to_uppercase() } else { sel[0].label.to_uppercase() },
        n => format!("AVERAGE OF {n} RUNS"),
    };
    p.text(vx + 16.0, vy + 12.0, vw - 32.0, 16.0, &head, Face::Semi, 10.5, FAINT, LEFT);
    if !sel.is_empty() {
        let many = sel.len() > 1;
        let shown: Vec<&BMeasure> = MEASURES.iter().filter(|m| has_data(m, &sel)).collect();
        // rows shrink a little if there are many, so the foot always fits
        let rh = ((vh - 40.0 - 96.0) / shown.len().max(1) as f64).min(40.0).floor();
        for (i, m) in shown.iter().enumerate() {
            let ry = vy + 40.0 + i as f64 * rh;
            p.fill(vx + 16.0, ry + rh - 1.0, vw - 32.0, 1.0, LINE3);
            p.text(vx + 16.0, ry, 130.0, rh, m.name, Face::Medium, 12.5, MUTED, LEFT);
            let vals: Vec<f32> = sel.iter().map(|r| (m.get)(r)).filter(|v| v.is_finite()).collect();
            // each run counts the same
            let avg = if vals.is_empty() { f32::NAN } else { vals.iter().sum::<f32>() / vals.len() as f32 };
            p.text(vx + 140.0, ry, 100.0, rh, &m.fmt(avg), Face::Mono, 14.0, if many { TEXT } else { C_RUN_A }, LEFT);
            let lo = vals.iter().cloned().fold(f32::INFINITY, f32::min);
            let hi = vals.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
            if many && vals.len() > 1 && m.fmt(lo) != m.fmt(hi) {
                p.text(vx + 214.0, ry, vw - 230.0, rh, &format!("low {} \u{b7} high {}", m.fmt(lo), m.fmt(hi)), Face::Mono, 10.0, FAINT, RIGHT);
            }
        }
        // stutters by likely cause, when any were named
        let mut causes = [0u32; 6];
        for r in sel.iter() {
            for (i, c) in r.causes.iter().enumerate() {
                causes[i] += c;
            }
        }
        if causes.iter().any(|c| *c > 0) {
            let short = ["loading", "another app", "VRAM full", "GPU slowing", "CPU limited", "other"];
            let txt = causes.iter().enumerate().filter(|(_, c)| **c > 0).map(|(i, c)| format!("{} {c}", short[i]))
                .collect::<Vec<_>>().join(" \u{b7} ");
            p.text(vx + 16.0, vy + vh - 84.0, vw - 32.0, 20.0, &format!("Stutter causes: {txt}"), Face::Medium, 11.5, 0xB4BCC6, LEFT);
        }
        let foot = if many { "Each run counts the same in these averages." }
                   else { "Tick up to 6 runs to compare them and see their averages." };
        p.text(vx + 16.0, vy + vh - 58.0, vw - 32.0, 30.0, foot, Face::Medium, 11.5, FAINT, LEFT);
        let mut drivers: Vec<&str> = sel.iter().map(|r| r.driver.as_str()).filter(|d| !d.is_empty()).collect();
        drivers.dedup();
        drivers.sort();
        drivers.dedup();
        let dl = match drivers.len() {
            0 => "Driver \u{2013}".to_string(),
            1 => format!("Driver {}", drivers[0]),
            _ => format!("Drivers differ: {}", drivers.join(", ")),
        };
        p.text(vx + 16.0, vy + vh - 26.0, vw - 32.0, 18.0, &dl, Face::Medium, 11.5, if drivers.len() > 1 { AMBER } else { FAINT }, LEFT);
    }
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
        ("1% LOW", |r| r.low1, 1, Some(true), false),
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
