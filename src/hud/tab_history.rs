//! The History tab: years, months, weeks, days, games and sessions.

use super::*;

pub(super) fn tab_history(p: &mut P, ed: &Editing) {
    let games = history::games();
    let v = history::view().lock().unwrap().clone();
    if games.is_empty() {
        p.fill(32.0, 116.0, 1536.0, 300.0, 0x0B0F14);
        p.border(32.0, 116.0, 1536.0, 300.0, LINE);
        p.text(64.0, 150.0, 1400.0, 30.0, "No games logged yet", Face::Bold, 24.0, TEXT, LEFT);
        let lines = [
            "Run a game with FrameLens open. After a minute its first session appears here.",
            "Every game gets one continuous record: run it today and again in two weeks, and the new session joins the same record.",
            "Each minute keeps shown and real FPS, 1% and 0.1% lows, frame times, stutters, latency, temperatures and power.",
            "Sessions are saved with the game, GPU, CPU, RAM, driver, resolution, frame generation and your preset: the record the",
            "community feature will compare later. Everything stays on this PC until you turn sharing on.",
        ];
        for (i, l) in lines.iter().enumerate() {
            p.text(64.0, 196.0 + i as f64 * 26.0, 1450.0, 22.0, l, Face::Medium, 14.0, MUTED, LEFT);
        }
        return;
    }
    let key = v.game.clone().filter(|k| games.iter().any(|g| &g.key == k)).unwrap_or_else(|| games[0].key.clone());
    let game = games.iter().find(|g| g.key == key).cloned().unwrap();
    let ss = history::load(&key);
    if let Some(start) = v.sess {
        if let Some(s) = ss.iter().find(|s| s.start == start) {
            hist_session(p, &key, &game, s, &ss, &v);
            return;
        }
    }
    hist_list(p, &games, &key, &v, ed);
    hist_game(p, &key, &game, &ss, &v);
}

pub(super) fn hist_game(p: &mut P, key: &str, game: &history::Game, ss: &[history::Sess], v: &history::View) {
    let dd = history::days(key);
    // fit the view to this game's record the first time it's shown
    let v = {
        let mut g = history::view().lock().unwrap();
        if g.fitted != key {
            g.fitted = key.to_string();
            hist_fit(&mut g, &dd);
        }
        let _ = v;
        g.clone()
    };
    let x0 = 348.0;
    let w0 = 1220.0;
    p.text(x0, 108.0, 900.0, 34.0, &game.title, Face::Bold, 25.0, TEXT, LEFT);
    let ago = history::ago(game.last).to_lowercase();
    p.text(x0, 142.0, 700.0, 18.0,
           &format!("{} day{} \u{b7} {} session{} \u{b7} last {ago}", dd.days.len(), if dd.days.len() == 1 { "" } else { "s" },
                    game.sessions, if game.sessions == 1 { "" } else { "s" }),
           Face::Medium, 12.5, MUTED, LEFT);
    // one menu for the rarer things: patch notes, export, reset, delete
    let mx = x0 + w0 - 44.0;
    p.more_button(mx, 112.0, POP_HIST);
    let nn = crate::numbers::armed(crate::numbers::HIST) || crate::numbers::done_line(crate::numbers::HIST).is_some();
    if nn {
        numbers_controls(p, crate::numbers::HIST, Some(key), mx - 6.0, 112.0, 30.0, 146.0, x0 + w0);
    } else if !v.note.is_empty() {
        p.text(x0 + w0 - 700.0, 146.0, 700.0, 16.0, &v.note, Face::Medium, 11.5, C_OK, RIGHT);
    }
    let pn = settings::get_normal().patch_notes;
    if pn {
        history::refresh_notes(key);
    }

    let bk = hist_buckets(&dd, &v);
    let in_view: Vec<usize> = bk.iter().flat_map(|b| b.days.iter().copied()).collect();
    let all = sum_of(&dd, &in_view);

    // four figures for what's in view
    let fy = 176.0;
    let fg = in_view.last().and_then(|&i| dd.days[i].sess.last()).map(|&si| ss[si].fg.clone()).unwrap_or_default();
    let fg_mult = fg.split_whitespace().next().unwrap_or("").to_string();
    let real_sub = if !fg.is_empty() && all.real.is_finite() { format!("real {} \u{b7} FG {fg_mult}", num_or(all.real, 0)) } else { "average".into() };
    let secs = all.secs as i64;
    let figs: [(&str, String, String, u32); 4] = [
        ("FPS", num_or(if all.shown.is_finite() { all.shown } else { all.real }, 0), real_sub, C_SHOWN),
        ("1% LOW", num_or(all.lo1(), 0), match all.low_other() { Some(m) => format!("only {m} saved"), None if crate::frames::low_avg() => "avg of slowest".into(), None => "percentile".into() }, C_LOW),
        // the real count, for the time it was counted in; the pace after it
        ("STUTTERS", if all.stut.is_finite() { fmt_count(all.stut) } else { "\u{2013}".into() },
         if all.stut.is_finite() {
             let t = history::played(history::stut_secs(all.stut, all.stut_h, all.secs));
             if all.stut_h.is_finite() { format!("in {t} \u{b7} about {} an hour", num_or(all.stut_h, 0)) } else { format!("in {t}") }
         } else { "not counted".into() }, TEXT),
        ("PLAYED", format!("{}:{:02}", secs / 3600, (secs % 3600) / 60), "hours".into(), TEXT),
    ];
    let mut fx = x0;
    for (lab, val, sub, rgb) in figs.iter() {
        p.text(fx, fy, 260.0, 16.0, lab, Face::Semi, 11.0, FAINT, LEFT);
        // how the lows are counted (the same switch as the LOWS box's)
        if *lab == "1% LOW" {
            let lw = p.width(lab, Face::Semi, 11.0);
            let sw = p.width("PCTL", Face::Semi, 9.5) + p.width("AVG", Face::Semi, 9.5) + 24.0;
            super::low_switch(p, fx + lw + 10.0 + sw, fy, 16.0);
        }
        p.text(fx, fy + 16.0, 300.0, 52.0, val, Face::Bold, 44.0, *rgb, LEFT);
        p.text(fx, fy + 70.0, 300.0, 16.0, sub, Face::Medium, 12.0, MUTED, LEFT);
        fx += p.width(val, Face::Bold, 44.0).max(p.width(sub, Face::Medium, 12.0)).max(90.0) + 80.0;
    }

    // the span: week, month, year or all time, and the arrows to step through
    let ry = 272.0;
    let mut sx = x0;
    for (lab, lv) in [("WEEK", 2u8), ("MONTH", 3), ("YEAR", 1), ("ALL", 0)] {
        let on = v.level == lv;
        let tw = p.width(lab, Face::Bold, 13.5);
        p.text(sx, ry, tw + 4.0, 22.0, lab, Face::Bold, 13.5, if on { lime() } else { FAINT }, LEFT);
        if on {
            p.fill(sx, ry + 23.0, tw, 2.0, lime());
        }
        p.hit(sx - 6.0, ry - 4.0, tw + 12.0, 30.0, Act::HistLevel(lv));
        sx += tw + 26.0;
    }
    let span = span_name(&v);
    if v.level == 0 {
        p.text(x0 + w0 - 400.0, ry, 400.0, 22.0, &span, Face::Medium, 13.0, 0xC9D1D9, RIGHT);
    } else {
        p.button(x0 + w0 - 30.0, ry - 3.0, 30.0, 28.0, "\u{203a}", false, 15.0, Act::HistSPage(1));
        p.text(x0 + w0 - 340.0, ry, 300.0, 22.0, &span, Face::Medium, 13.0, 0xC9D1D9, RIGHT);
        let tw = p.width(&span, Face::Medium, 13.0);
        p.button(x0 + w0 - 40.0 - tw - 40.0, ry - 3.0, 30.0, 28.0, "\u{2039}", false, 15.0, Act::HistSPage(-1));
    }

    // what changed: game patches, drivers, Windows, a new graphics card
    let notes = history::notes(key);
    let all_s: Vec<&history::Sess> = ss.iter().collect();
    let chg = changes(&all_s, &notes);
    let day_marks = |di: usize| -> bool {
        (di > 0 && dd.days[di].era != dd.days[di - 1].era) || chg.iter().any(|c| dd.days[di].sess.contains(&c.at))
    };

    // the chart: FPS as a line, the 1% low as a soft band under it
    let (cx, cy, cw, ch) = (x0, 314.0, w0, 540.0);
    let (gx, gy, gw, gh) = (cx + 40.0, cy + 8.0, cw - 48.0, ch - 40.0);
    let fps_of = |s: &history::Sum| if s.shown.is_finite() { s.shown } else { s.real };
    let sums: Vec<history::Sum> = bk.iter().map(|b| sum_of(&dd, &b.days)).collect();
    let peak = sums.iter().map(|s| fps_of(s)).filter(|v| v.is_finite()).fold(30.0f32, f32::max);
    let top = chart_top(peak);
    for i in 0..=4 {
        let val = top / 4.0 * i as f32;
        let yy = gy + gh - gh * i as f64 / 4.0;
        p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, if i == 0 { 0.12 } else { 0.06 });
        p.text(cx, yy - 7.0, 32.0, 14.0, &format!("{val:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
    }
    let n = bk.len().max(1);
    let step = gw / n as f64;
    let xi = |i: usize| gx + step * (i as f64 + 0.5);
    let yv = |v: f32| gy + gh - (v.clamp(0.0, top) / top) as f64 * gh;
    let mut line: Vec<(f64, f64)> = Vec::new();
    let mut low: Vec<(f64, f64)> = Vec::new();
    for (i, s) in sums.iter().enumerate() {
        if bk[i].days.is_empty() {
            continue;
        }
        let f = fps_of(s);
        if f.is_finite() {
            line.push((xi(i), yv(f)));
        }
        if s.lo1().is_finite() {
            low.push((xi(i), yv(s.lo1())));
        }
    }
    if low.len() >= 2 {
        let mut band = low.clone();
        band.push((low.last().unwrap().0, gy + gh));
        band.push((low[0].0, gy + gh));
        p.poly(&band, C_LOW, 0.14);
        p.line(&low, 1.5, C_LOW, 0.7);
    }
    p.line(&line, 2.5, C_SHOWN, 1.0);
    if line.len() == 1 {
        p.dot(line[0].0, line[0].1, 3.5, C_SHOWN);
    }
    // the day picked: a faint line down from it
    let picked = v.sel.and_then(|di| bk.iter().position(|b| b.month.is_none() && b.days.contains(&di)));
    if let Some(i) = picked {
        let f = fps_of(&sums[i]);
        let y0 = if f.is_finite() { yv(f) + 8.0 } else { gy };
        p.dashed(&[(xi(i), y0), (xi(i), gy + gh)], 1.0, lime());
    }
    // a dot wherever something changed
    for (i, b) in bk.iter().enumerate() {
        let f = fps_of(&sums[i]);
        if f.is_finite() && b.days.iter().any(|&di| day_marks(di)) {
            p.dot(xi(i), yv(f), 7.0, 0x0B0F14);
            p.dot(xi(i), yv(f), 5.0, lime());
        }
    }
    // the labels along the bottom, thinned so they never meet
    let mut last_end = f64::MIN;
    for (i, b) in bk.iter().enumerate() {
        let lw = p.width(&b.label, Face::Semi, 11.0) + 8.0;
        let x = xi(i);
        if x - lw / 2.0 < last_end + 6.0 {
            continue;
        }
        p.text(x - lw / 2.0, gy + gh + 8.0, lw, 14.0, &b.label, Face::Semi, 11.0, if b.days.is_empty() { 0x3A444F } else { MUTED }, CENTRE);
        last_end = x + lw / 2.0;
    }
    if in_view.is_empty() {
        p.text(gx, gy, gw, gh, "Not played in this stretch", Face::Medium, 13.0, FAINT, CENTRE);
    }
    // a click on a day opens its card, on a month opens that month
    for (i, b) in bk.iter().enumerate() {
        if !b.days.is_empty() {
            p.hit(xi(i) - step / 2.0, gy, step, gh + 24.0, Act::HistPick(i));
        }
    }
    // the key
    let ky = cy + ch + 4.0;
    let mut kx = gx;
    p.fill(kx, ky + 8.0, 14.0, 3.0, C_SHOWN);
    p.text(kx + 20.0, ky, 60.0, 18.0, "FPS", Face::Medium, 11.5, MUTED, LEFT);
    kx += 70.0;
    p.fill_a(kx, ky + 4.0, 14.0, 10.0, C_LOW, 0.3);
    p.text(kx + 20.0, ky, 80.0, 18.0, "1% low", Face::Medium, 11.5, MUTED, LEFT);
    kx += 86.0;
    p.dot(kx + 5.0, ky + 9.0, 4.5, lime());
    let how = if matches!(v.level, 0 | 1) { "click a month to open it" } else { "click a day for its details and sessions" };
    p.text(kx + 16.0, ky, 700.0, 18.0, &format!("patch, driver, Windows update or new graphics card \u{b7} {how}"), Face::Medium, 11.5, MUTED, LEFT);

    // the card for the day picked
    if let (Some(i), Some(di)) = (picked, v.sel) {
        day_card(p, ss, &dd, &chg, di, &v, xi(i), { let f = fps_of(&sums[i]); if f.is_finite() { yv(f) } else { gy + gh / 2.0 } }, gx, gy, gw, gh);
    }

    if popup_is(POP_HIST) {
        let st = if v.del { ("CLICK AGAIN TO DELETE", RED) } else { ("Delete game", TEXT) };
        let items: Vec<(String, Act, u32)> = vec![
            (format!("Steam patch notes: {}", if pn { "on" } else { "off" }), Act::PatchNotes, TEXT),
            ("Export CSV".into(), Act::HistExport, TEXT),
            ("Reset numbers".into(), Act::NumArm(crate::numbers::HIST), TEXT),
            (st.0.into(), Act::HistDelete, st.1),
        ];
        p.menu(mx + 44.0, 146.0, &items);
    }
}

/// The name of the stretch in view: "December 2026", "2026", "22 to 28 Dec 2026".
fn span_name(v: &history::View) -> String {
    let mon = history::MONTHS;
    match v.level {
        0 => "All time".into(),
        1 => v.year.to_string(),
        2 => {
            let (y, m, d) = v.wk;
            let (y2, m2, d2) = history::date_of(history::day_num(y, m, d) + 6);
            if m == m2 { format!("{d} to {d2} {} {y2}", mon[m2 as usize - 1]) }
            else if y == y2 { format!("{d} {} to {d2} {} {y2}", mon[m as usize - 1], mon[m2 as usize - 1]) }
            else { format!("{d} {} {y} to {d2} {} {y2}", mon[m as usize - 1], mon[m2 as usize - 1]) }
        }
        _ => format!("{} {}", history::MONTH_NAMES[v.month as usize - 1], v.year),
    }
}

/// A small card for one day: its figures, what changed and its sessions.
fn day_card(p: &mut P, ss: &[history::Sess], dd: &history::Days, chg: &[Change], di: usize, v: &history::View,
            px: f64, py: f64, gx: f64, gy: f64, gw: f64, gh: f64) {
    let day = &dd.days[di];
    let s = &day.sum;
    let mon = history::MONTHS;
    // what changed that day
    let mut lines: Vec<(String, String)> = Vec::new();
    if di > 0 && day.era != dd.days[di - 1].era {
        lines.push((format!("New graphics card: {}", dd.eras.get(day.era).map(|e| e.gpu.clone()).unwrap_or_default()), String::new()));
    }
    for c in chg.iter().filter(|c| day.sess.contains(&c.at)) {
        lines.push((c.label.clone(), c.url.clone()));
    }
    let per = 4usize;
    let ns = day.sess.len();
    let pages = ((ns + per - 1) / per).max(1);
    let pg = v.page.min(pages - 1);
    let rows_s = ns.saturating_sub(pg * per).min(per);
    let w = 320.0;
    let h = 44.0 + 4.0 * 22.0 + 12.0 + lines.len() as f64 * 22.0 + 30.0 + rows_s as f64 * 24.0 + if pages > 1 { 28.0 } else { 6.0 };
    let x = if px + 18.0 + w <= gx + gw { px + 18.0 } else { px - 18.0 - w };
    let y = (py + 16.0).min(gy + gh - h).max(gy);
    p.fill(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 0x000000);
    p.fill(x, y, w, h, 0x141C25);
    p.border(x, y, w, h, 0x2E3A48);
    p.hit(x, y, w, h, Act::Noop);
    p.text(x + 16.0, y + 12.0, w - 60.0, 20.0, &format!("{} {} {}", history::DAYS[day.wd as usize % 7], day.d, mon[day.m as usize - 1]),
           Face::Bold, 15.0, TEXT, LEFT);
    p.text(x + w - 34.0, y + 8.0, 24.0, 24.0, "\u{d7}", Face::Medium, 16.0, MUTED, CENTRE);
    p.hit(x + w - 38.0, y + 6.0, 32.0, 28.0, Act::HistPick(usize::MAX));
    let fps = if s.shown.is_finite() { s.shown } else { s.real };
    let fps_t = if s.shown.is_finite() && s.real.is_finite() && s.shown - s.real > 1.0 {
        format!("{} \u{b7} real {}", num_or(s.shown, 0), num_or(s.real, 0))
    } else {
        num_or(fps, 0)
    };
    let rows: [(&str, String); 4] = [
        ("FPS", fps_t),
        ("1% low", num_or(s.lo1(), 0)),
        ("Stutters", history::stut_text(s.stut, s.stut_h, s.secs)),
        ("Played", format!("{} \u{b7} {ns} session{}", history::played(s.secs), if ns == 1 { "" } else { "s" })),
    ];
    let mut ly = y + 42.0;
    for (k, val) in rows.iter() {
        p.text(x + 16.0, ly, 120.0, 22.0, k, Face::Medium, 12.5, MUTED, LEFT);
        p.text(x + 110.0, ly, w - 126.0, 22.0, val, Face::Semi, 12.5, TEXT, RIGHT);
        ly += 22.0;
    }
    ly += 6.0;
    p.fill(x + 16.0, ly, w - 32.0, 1.0, 0x243040);
    ly += 6.0;
    for (t, url) in &lines {
        p.dot(x + 20.0, ly + 11.0, 3.5, lime());
        let lw = if url.is_empty() { w - 46.0 } else { w - 150.0 };
        p.text(x + 30.0, ly, lw, 22.0, t, Face::Medium, 12.0, lime(), LEFT);
        if !url.is_empty() {
            p.text(x + w - 116.0, ly, 100.0, 22.0, "PATCH NOTES \u{203a}", Face::Semi, 10.5, MUTED, RIGHT);
            p.hit(x + w - 120.0, ly, 108.0, 22.0, Act::OpenUrl(url.clone()));
        }
        ly += 22.0;
    }
    p.text(x + 16.0, ly + 6.0, w - 32.0, 16.0, "SESSIONS \u{b7} CLICK ONE TO OPEN IT", Face::Semi, 10.0, FAINT, LEFT);
    ly += 28.0;
    let list: Vec<usize> = day.sess.iter().rev().copied().skip(pg * per).take(per).collect();
    for si in list {
        let se = &ss[si];
        p.text(x + 16.0, ly, w - 50.0, 24.0, &format!("{} \u{b7} {}", history::clock(se.start), history::played(se.sum().secs)),
               Face::Medium, 12.5, TEXT, LEFT);
        // its stutters, as counted
        let sm = se.sum();
        let st_t = if sm.stut.is_finite() { let n = sm.stut.round() as i64; if n == 1 { "1 stutter".to_string() } else { format!("{n} stutters") } } else { String::new() };
        p.text(x + w - 160.0, ly, 124.0, 24.0, &st_t, Face::Medium, 12.0, MUTED, RIGHT);
        p.text(x + w - 30.0, ly, 14.0, 24.0, "\u{203a}", Face::Medium, 14.0, MUTED, CENTRE);
        p.hit(x + 10.0, ly, w - 20.0, 24.0, Act::HistOpen(se.start));
        ly += 24.0;
    }
    if pages > 1 {
        let t = format!("{} to {} of {ns}", pg * per + 1, (pg * per + per).min(ns));
        p.button(x + 16.0, ly + 2.0, 26.0, 22.0, "\u{2039}", false, 13.0, Act::HistPage(-1));
        p.text(x + 46.0, ly + 2.0, w - 92.0, 22.0, &t, Face::Medium, 11.5, MUTED, CENTRE);
        p.button(x + w - 42.0, ly + 2.0, 26.0, 22.0, "\u{203a}", false, 13.0, Act::HistPage(1));
    }
}

pub(super) fn hist_session(p: &mut P, key: &str, game: &history::Game, s: &history::Sess, ss: &[history::Sess], v: &history::View) {
    let sm = s.sum();
    p.game_backdrop(32.0, 104.0, 1536.0, 88.0, key);
    p.text(32.0, 112.0, 600.0, 18.0, &format!("\u{2190} {}", game.title.to_uppercase()), Face::Semi, 12.0, lime(), LEFT);
    p.hit(28.0, 108.0, 420.0, 24.0, Act::HistOpen(0));
    p.text(32.0, 132.0, 1100.0, 34.0, &format!("Session \u{b7} {}, {} to {}", history::day_text(s.start), history::clock(s.start),
                                                 history::clock(s.end())), Face::Bold, 25.0, TEXT, LEFT);
    p.text(32.0, 166.0, 1100.0, 18.0, &format!("{} recorded \u{b7} {} \u{b7} counts every minute with frames, menus included",
                                                 history::played(sm.secs), if s.fg.is_empty() { "no frame generation".to_string() } else { format!("frame generation {}", s.fg) }),
           Face::Medium, 12.5, MUTED, LEFT);
    let bw = p.width("EXPORT CSV", Face::Semi, 11.5) + 22.0;
    p.button(1568.0 - bw, 136.0, bw, 26.0, "EXPORT CSV", false, 11.5, Act::HistExport);
    if !v.note.is_empty() {
        p.text(868.0, 168.0, 700.0, 16.0, &v.note, Face::Medium, 11.0, C_OK, RIGHT);
    }
    let cw = (1536.0 - 50.0) / 6.0;
    let y = 196.0;
    let best = ss.iter().map(|x| x.sum().real).filter(|v| v.is_finite()).fold(f32::MIN, f32::max);
    p.stat(32.0, y, cw, "FPS SHOWN", &num_or(sm.shown, 0), "avg", &format!("frame time {} ms", num_or(sm.shown_ms, 1)), MUTED, C_SHOWN);
    p.stat(32.0 + (cw + 10.0), y, cw, "REAL FPS", &num_or(sm.real, 0), "avg",
           if ss.len() > 1 && sm.real.is_finite() && sm.real >= best - 0.05 { "best session so far" } else { "the game's own frames" }, MUTED, C_REAL);
    // counted before 1.0.3 with frame generation on: the game's own frames only
    let older = s.older_count();
    let method = match sm.low_other() { Some(m) => m, None if crate::frames::low_avg() => "avg", None => "pctl" };
    p.stat(32.0 + 2.0 * (cw + 10.0), y, cw, "1% LOW", &num_or(sm.lo1(), 0), method,
           &format!("0.1% low {}{}", num_or(sm.lo01(), 0), if older { " \u{b7} older count" } else { "" }), if older { AMBER } else { MUTED }, C_LOW);
    // how the lows are counted (the same switch as the LOWS box's)
    super::low_switch(p, 32.0 + 3.0 * (cw + 10.0) - 18.0, y + 4.0, 16.0);
    p.stat(32.0 + 3.0 * (cw + 10.0), y, cw, "REAL MS", &num_or(sm.real_ms, 1), "avg", &format!("shown {} ms", num_or(sm.shown_ms, 1)), MUTED, TEXT);
    p.stat(32.0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &num_or(sm.stut, 0), "",
           &if sm.stut.is_finite() { format!("in {}", history::played(history::stut_secs(sm.stut, sm.stut_h, sm.secs))) } else { "counted from 1.39".into() }, MUTED, TEXT);
    // with frame generation: about how much of the latency it added
    let fg_ms = s.mins.iter().find_map(|m| crate::overlay::fg_mult(&m.fg))
        .and_then(|m| if sm.real.is_finite() { crate::overlay::fg_cost(sm.real as f64, m) } else { None });
    p.stat(32.0 + 5.0 * (cw + 10.0), y, cw, "LATENCY", &num_or(sm.lat, 0), "ms avg",
           &match fg_ms {
               Some(ms) => format!("~{ms:.0} ms from FG"),
               None if sm.lat_max.is_finite() => format!("max {:.0} ms", sm.lat_max),
               None => "PC latency".into(),
           }, if fg_ms.is_some() { 0xF2C14E } else { MUTED }, TEXT);

    // minute by minute
    let (cx, cy, cwid, chh) = (32.0, 296.0, 1060.0, 330.0);
    p.fill(cx, cy, cwid, chh, 0x0B0F14);
    p.border(cx, cy, cwid, chh, LINE);
    p.text(cx + 14.0, cy + 10.0, 500.0, 14.0, "REAL FPS MINUTE BY MINUTE", Face::Semi, 10.5, FAINT, LEFT);
    p.ring(cx + cwid - 300.0, cy + 17.0, 5.0, 1.5, RED);
    p.text(cx + cwid - 290.0, cy + 9.0, 280.0, 16.0, "minute with a stutter", Face::Semi, 11.5, 0xB4BCC6, LEFT);
    p.fill(cx + cwid - 160.0, cy + 16.0, 5.0, 2.0, C_LOW);
    p.fill(cx + cwid - 152.0, cy + 16.0, 5.0, 2.0, C_LOW);
    p.text(cx + cwid - 140.0, cy + 9.0, 130.0, 16.0, "1% low (real)", Face::Semi, 11.5, 0xB4BCC6, LEFT);
    let (gx, gy, gw, gh) = (cx + 44.0, cy + 36.0, cwid - 64.0, 250.0);
    let top = chart_top(s.mins.iter().map(|m| m.real).filter(|v| v.is_finite()).fold(30.0, f32::max));
    for i in 1..=4 {
        let val = top / 4.0 * i as f32;
        let yy = gy + gh - gh * i as f64 / 4.0;
        p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
        p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{val:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
    }
    if s.whole() {
        p.text(gx, gy + gh / 2.0 - 30.0, gw, 22.0, "Minute by minute detail was removed: this session is older than the minute-detail setting",
               Face::Semi, 13.0, MUTED, CENTRE);
        p.text(gx, gy + gh / 2.0 - 6.0, gw, 20.0, "Its totals and averages are kept (App settings, Backup and restore)", Face::Medium, 12.0, FAINT, CENTRE);
    }
    let n = s.mins.len().max(2) as f64 - 1.0;
    let xi = |i: usize| gx + i as f64 / n * gw;
    let yv = |v: f32| gy + gh - (v.min(top) / top) as f64 * gh;
    let total_min = s.mins.len();
    let step = if total_min > 150 { 30 } else if total_min > 40 { 10 } else { 5 };
    for k in ((step - 1)..total_min).step_by(step) {
        p.text(xi(k) - 30.0, gy + gh + 8.0, 60.0, 14.0, &format!("{}:{:02}", (k + 1) / 60, (k + 1) % 60), Face::Mono, 9.5, FAINT, CENTRE);
    }
    let lo: Vec<(f64, f64)> = s.mins.iter().enumerate().filter(|(_, m)| m.lo1().is_finite()).map(|(i, m)| (xi(i), yv(m.lo1()))).collect();
    let re: Vec<(f64, f64)> = s.mins.iter().enumerate().filter(|(_, m)| m.real.is_finite()).map(|(i, m)| (xi(i), yv(m.real))).collect();
    p.dashed(&lo, 1.3, C_LOW);
    p.line(&re, 2.0, C_REAL, 1.0);
    if re.len() == 1 {
        p.fill(re[0].0 - 2.0, re[0].1 - 2.0, 4.0, 4.0, C_REAL);
    }
    for (i, m) in s.mins.iter().enumerate() {
        if m.stut.is_finite() && m.stut > 0.0 && m.lo1().is_finite() {
            p.ring(xi(i), yv(m.lo1()), 4.5, 1.6, RED);
        }
    }

    // against the game's average
    let others: Vec<history::Minute> = ss.iter().flat_map(|x| x.mins.iter().cloned()).collect();
    let mut avg = history::sum(&others);
    // the game's lows: each session's own, weighted by its length
    {
        let (mut a1, mut a01, mut n1, mut n01) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for x in ss {
            let m = x.sum();
            if m.lo1().is_finite() && m.secs > 0.0 { a1 += (m.lo1() * m.secs) as f64; n1 += m.secs as f64; }
            if m.lo01().is_finite() && m.secs > 0.0 { a01 += (m.lo01() * m.secs) as f64; n01 += m.secs as f64; }
        }
        // (put in both, so the picked method reads it)
        avg.low1 = if n1 > 0.0 { (a1 / n1) as f32 } else { f32::NAN };
        avg.low01 = if n01 > 0.0 { (a01 / n01) as f32 } else { f32::NAN };
        (avg.p1, avg.p01) = (avg.low1, avg.low01);
    }
    let (vx, vy, vw, vh) = (32.0, 642.0, 1060.0, 278.0);
    p.fill(vx, vy, vw, vh, 0x0B0F14);
    p.border(vx, vy, vw, vh, LINE);
    p.text(vx + 14.0, vy + 10.0, 600.0, 14.0, "THIS SESSION AGAINST YOUR AVERAGE FOR THIS GAME", Face::Semi, 10.5, FAINT, LEFT);
    let rows: [(&str, f32, f32, bool, u32, &str); 6] = [
        ("Real FPS", sm.real, avg.real, true, C_REAL, ""),
        ("Shown FPS", sm.shown, avg.shown, true, C_SHOWN, ""),
        ("1% low", sm.lo1(), avg.lo1(), true, C_LOW, ""),
        // this session's count against the game's usual pace over the same time
        ("Stutters", sm.stut, if avg.stut_h.is_finite() && sm.stut.is_finite() { avg.stut_h * history::stut_secs(sm.stut, sm.stut_h, sm.secs) / 3600.0 } else { f32::NAN }, false, 0xB4BCC6, ""),
        ("Latency", sm.lat, avg.lat, false, 0xB4BCC6, " ms"),
        ("GPU temperature", settings::temp32(sm.gpu_t), settings::temp32(avg.gpu_t), false, 0xB4BCC6, "\u{b0}"),
    ];
    for (i, (label, a, b, up, rgb, unit)) in rows.iter().enumerate() {
        let ry = vy + 38.0 + i as f64 * 36.0;
        p.text(vx + 14.0, ry, 170.0, 24.0, label, Face::Medium, 13.0, MUTED, LEFT);
        let dp = if *up || *label == "Stutters" { 0 } else { 1 };
        p.text(vx + 190.0, ry, 140.0, 24.0, &format!("{}{unit}  vs  {}{unit}", num_or(*a, dp), num_or(*b, dp)),
               Face::Mono, 12.0, TEXT, LEFT);
        let (bx, bw) = (vx + 400.0, 520.0);
        p.fill(bx, ry + 8.0, bw, 8.0, LINE3);
        let mx = a.max(*b).max(0.001);
        if a.is_finite() && b.is_finite() {
            p.fill(bx, ry + 8.0, bw * (*a / mx) as f64, 8.0, *rgb);
            p.fill(bx + bw * (*b / mx) as f64 - 1.0, ry + 4.0, 2.0, 16.0, TEXT);
        }
        let (t, c) = match pct(*b, *a) {
            Some(c) if c.abs() < 0.5 => ("same".into(), MUTED),
            Some(c) => (format!("{}{c:.0}%", if c > 0.0 { "+" } else { "" }), if (c > 0.0) == *up { C_OK } else { AMBER }),
            None => ("\u{2013}".into(), MUTED),
        };
        p.text(vx + vw - 120.0, ry, 106.0, 24.0, &t, Face::Mono, 13.0, c, RIGHT);
    }
    p.text(vx + 14.0, vy + vh - 26.0, vw - 28.0, 16.0, "The white mark is your average for this game across every session (for stutters, your usual pace over this session's length).", Face::Medium, 11.0, FAINT, LEFT);

    stutter_panel(p, s, vx, vy, vw, vh);

    // the PC and the game
    let (rx, rw) = (1108.0, 460.0);
    let kv = |p: &mut P, y: f64, k: &str, v: &str| {
        p.text(rx + 14.0, y, 200.0, 30.0, k, Face::Medium, 13.0, MUTED, LEFT);
        p.text(rx + 150.0, y, rw - 164.0, 30.0, v, Face::Semi, 13.0, TEXT, RIGHT);
        p.fill(rx + 14.0, y + 30.0, rw - 28.0, 1.0, LINE3);
    };
    p.fill(rx, 296.0, rw, 362.0, 0x0B0F14);
    p.border(rx, 296.0, rw, 362.0, LINE);
    p.text(rx + 14.0, 306.0, 300.0, 14.0, "PC AND GAME", Face::Semi, 10.5, FAINT, LEFT);
    let dash = |v: &str| if v.is_empty() { "\u{2013}".to_string() } else { v.to_string() };
    kv(p, 326.0, "GPU", &dash(&s.gpu));
    kv(p, 357.0, "CPU", &dash(&s.cpu));
    kv(p, 388.0, "RAM", &if s.ram.is_empty() { "\u{2013}".into() } else { format!("{} GB", s.ram) });
    kv(p, 419.0, "Driver", &dash(&s.driver));
    kv(p, 450.0, "Windows", &dash(&s.os));
    kv(p, 481.0, "Game version", &dash(&s.version_text()));
    kv(p, 512.0, "Resolution", &if s.res.is_empty() { "\u{2013}".into() } else { s.res.replace('x', " \u{d7} ") });
    kv(p, 543.0, "Frame generation", &if s.fg.is_empty() { "off".into() } else { s.fg.clone() });
    p.text(rx + 14.0, 574.0, 200.0, 30.0, "Your preset", Face::Medium, 13.0, MUTED, LEFT);
    let pr = if !s.preset.is_empty() { format!("{} \u{25bc}", s.preset) }
             else if !s.up.is_empty() { format!("{} \u{25bc}", s.up.to_uppercase()) } else { "SET \u{25bc}".to_string() };
    let pw = p.width(&pr, Face::Bold, 11.0) + 16.0;
    p.border(rx + rw - 14.0 - pw, 579.0, pw, 20.0, LINE2);
    let pc = if !s.preset.is_empty() { TEXT } else if !s.up.is_empty() { 0x76B900 } else { FAINT };
    p.text(rx + rw - 14.0 - pw, 579.0, pw, 20.0, &pr, Face::Bold, 11.0, pc, CENTRE);
    p.hit(rx + rw - 18.0 - pw, 575.0, pw + 8.0, 28.0, Act::HistPreset(key.to_string(), s.start));
    let (n1, n2) = if !s.preset.is_empty() {
        ("Set by you. Click to change it.".to_string(),
         if s.up.is_empty() { String::new() } else { format!("The game's settings file said {}.", s.up) })
    } else if !s.up.is_empty() {
        ("Quality from the game's settings file, read like Notepad.".to_string(), "Click to set a preset yourself.".to_string())
    } else {
        ("No quality setting was read for this session,".to_string(), "so click to say which preset you used.".to_string())
    };
    p.text(rx + 14.0, 610.0, rw - 28.0, 16.0, &n1, Face::Medium, 11.0, FAINT, LEFT);
    p.text(rx + 14.0, 626.0, rw - 28.0, 16.0, &n2, Face::Medium, 11.0, FAINT, LEFT);

    p.fill(rx, 672.0, rw, 248.0, 0x0B0F14);
    p.border(rx, 672.0, rw, 248.0, LINE);
    p.text(rx + 14.0, 682.0, 300.0, 14.0, "SENSORS", Face::Semi, 10.5, FAINT, LEFT);
    let am = |a: f32, m: f32, u: &str| -> String {
        if a.is_finite() && m.is_finite() { format!("avg {a:.0}{u} \u{b7} max {m:.0}{u}") } else if m.is_finite() { format!("max {m:.0}{u}") } else { "\u{2013}".into() }
    };
    kv(p, 702.0, "GPU temperature", &am(settings::temp32(sm.gpu_t), settings::temp32(sm.gpu_t_max), "\u{b0}"));
    kv(p, 731.0, "GPU power", &am(sm.gpu_w, sm.gpu_w_max, " W"));
    kv(p, 760.0, "CPU temperature", &am(settings::temp32(sm.cpu_t), settings::temp32(sm.cpu_t_max), "\u{b0}"));
    kv(p, 789.0, "VRAM", &if sm.vram.is_finite() { format!("max {:.1} GB", sm.vram) } else { "\u{2013}".into() });
    kv(p, 818.0, "Bottleneck", &if sm.gpu_bound.is_finite() { format!("GPU bound {:.0}% of the time", sm.gpu_bound) } else { "\u{2013}".into() });
    // and where it came from (2.57 on): measured by the game, or estimated
    let lsrc = match s.lat_src.as_str() { "Reflex" => " \u{b7} Reflex", "XeLL" => " \u{b7} Intel XeLL", "PresentMon" => " \u{b7} estimated", "mixed" => " \u{b7} mixed sources", _ => "" };
    let lt = am(sm.lat, sm.lat_max, " ms");
    kv(p, 847.0, "Latency", &if lt.starts_with('\u{2013}') { lt } else { format!("{lt}{lsrc}") });
    // the low latency settings during it (1.0.1 on)
    if !s.lowlat.is_empty() {
        kv(p, 876.0, "Low latency", &s.lowlat);
    }
}
