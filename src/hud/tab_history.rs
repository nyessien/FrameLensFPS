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
        if g.anim.map_or(false, |(t, _, _)| t.elapsed().as_millis() > 450) {
            g.anim = None;
        }
        let _ = v;
        g.clone()
    };
    let x0 = 348.0;
    let w0 = 1220.0;
    p.game_backdrop(x0, 104.0, w0, 68.0, key);
    p.text(x0, 112.0, 700.0, 34.0, &game.title, Face::Bold, 25.0, TEXT, LEFT);
    let eras = if dd.eras.len() > 1 {
        format!(" \u{b7} graphics cards: {}", dd.eras.iter().map(|e| e.gpu.clone()).collect::<Vec<_>>().join(" \u{2192} "))
    } else {
        String::new()
    };
    // shorter while RESET NUMBERS has its line on the right
    let nn = crate::numbers::armed(crate::numbers::HIST) || crate::numbers::done_line(crate::numbers::HIST).is_some();
    p.text(x0, 146.0, if nn { w0 - 790.0 } else { 900.0 }, 18.0,
           &format!("First played {} {} \u{b7} {} days played \u{b7} last played {}{eras}",
                    history::day_text(game.first), history::local(game.first).0, dd.days.len(), history::ago(game.last).to_lowercase()),
           Face::Medium, 12.5, MUTED, LEFT);
    // patch notes, export, reset numbers, delete
    let mut bx = x0 + w0;
    let del = if v.del { "CLICK AGAIN TO DELETE" } else { "DELETE GAME" };
    let bw = p.width(del, Face::Semi, 11.5) + 22.0;
    bx -= bw;
    p.button(bx, 116.0, bw, 26.0, del, false, 11.5, Act::HistDelete);
    if v.del {
        p.border(bx, 116.0, bw, 26.0, RED);
    }
    bx = numbers_controls(p, crate::numbers::HIST, Some(key), bx - 4.0, 116.0, 26.0, 148.0, x0 + w0);
    // while choosing this game or all, export and patch notes make room
    let pn = settings::get_normal().patch_notes;
    if !crate::numbers::armed(crate::numbers::HIST) {
        let bw = p.width("EXPORT CSV", Face::Semi, 11.5) + 22.0;
        bx -= bw + 4.0;
        p.button(bx, 116.0, bw, 26.0, "EXPORT CSV", false, 11.5, Act::HistExport);
        let lab = if pn { "STEAM PATCH NOTES ON" } else { "STEAM PATCH NOTES OFF" };
        let bw = p.width(lab, Face::Semi, 11.5) + 22.0;
        bx -= bw + 4.0;
        p.button(bx, 116.0, bw, 26.0, lab, pn, 11.5, Act::PatchNotes);
    }
    if pn {
        history::refresh_notes(key);
    }
    let numbers_note = crate::numbers::armed(crate::numbers::HIST) || crate::numbers::done_line(crate::numbers::HIST).is_some();
    if !v.note.is_empty() && !numbers_note {
        p.text(x0 + w0 - 700.0, 148.0, 700.0, 16.0, &v.note, Face::Medium, 11.0, C_OK, RIGHT);
    }

    let (items, overview) = hist_items(&dd, &v);
    let per = strip_per(v.level);
    let pages = ((items.len() + per - 1) / per).max(1);
    let page = v.spage.unwrap_or(pages - 1).min(pages - 1);
    let (a, b) = page_span(items.len(), per, page);
    let shown: Vec<&Item> = items[a..b].iter().collect();
    let sel = v.sel.filter(|&i| i < shown.len());
    let cur: &Item = sel.map(|i| shown[i]).unwrap_or(&overview);
    let mon = history::MONTHS;

    // the trail, on the left
    let ry = 178.0;
    let mut crumbs: Vec<(String, Act)> = vec![("All time".into(), Act::HistCrumb(0))];
    if v.level >= 1 {
        crumbs.push((v.year.to_string(), Act::HistCrumb(1)));
    }
    if v.level == 2 {
        crumbs.push(("Weeks".into(), Act::HistCrumb(2)));
    }
    if v.level == 3 {
        crumbs.push((mon[v.month as usize - 1].into(), Act::HistCrumb(3)));
    }
    if let Some(i) = sel {
        crumbs.push((shown[i].name.clone(), Act::HistCrumb(9)));
    }
    let mut cx = x0;
    for (i, (t, a)) in crumbs.iter().enumerate() {
        let last = i == crumbs.len() - 1;
        let face = if last { Face::Bold } else { Face::Medium };
        let tw = p.width(t, face, 13.5);
        p.text(cx, ry, tw + 4.0, 22.0, t, face, 13.5, if last { lime() } else { MUTED }, LEFT);
        if !last {
            p.hit(cx, ry, tw, 22.0, a.clone());
            p.text(cx + tw + 6.0, ry, 14.0, 22.0, "\u{203a}", Face::Medium, 13.5, 0x3A444F, LEFT);
        }
        cx += tw + 22.0;
    }
    // the scale, and the calendar, on the right
    let mut bx = x0 + w0;
    let gw_ = p.width("GO TO DATE", Face::Semi, 11.0) + 22.0;
    bx -= gw_;
    p.button(bx, ry - 1.0, gw_, 24.0, "GO TO DATE", v.cal.is_some(), 11.0, Act::HistCal(0));
    let cal_x = bx;
    bx -= 10.0;
    for (i, l) in ["DAYS", "WEEKS", "MONTHS", "YEARS"].iter().enumerate() {
        let lv = 3 - i as u8;
        let bw = p.width(l, Face::Semi, 11.0) + 20.0;
        bx -= bw;
        p.button(bx, ry - 1.0, bw, 24.0, l, v.level == lv, 11.0, Act::HistLevel(lv));
        bx -= 2.0;
    }

    // the strip
    let sy = 210.0;
    let sh = 58.0;
    p.button(x0, sy, 28.0, sh, "\u{2039}", false, 16.0, Act::HistSPage(-1));
    p.button(x0 + w0 - 28.0, sy, 28.0, sh, "\u{203a}", false, 16.0, Act::HistSPage(1));
    if page == 0 {
        p.fill_a(x0 + 1.0, sy + 1.0, 26.0, sh - 2.0, 0x07090C, 0.6);
    }
    if page + 1 >= pages {
        p.fill_a(x0 + w0 - 27.0, sy + 1.0, 26.0, sh - 2.0, 0x07090C, 0.6);
    }
    let n = shown.len().max(1);
    let sw = (w0 - 72.0 - (n as f64 - 1.0) * 6.0) / n as f64;
    let maxs = shown.iter().map(|it| sum_of(&dd, &it.days).secs).fold(1.0f32, f32::max);
    for (i, it) in shown.iter().enumerate() {
        let x = x0 + 36.0 + i as f64 * (sw + 6.0);
        let s = sum_of(&dd, &it.days);
        let played = !it.days.is_empty();
        let on = sel == Some(i);
        let (bg, fg, edge) = if on { (lime(), ink(), lime()) } else if played { (0x0B0F14, TEXT, LINE) } else { (0x07090C, 0x3A444F, LINE3) };
        p.fill(x, sy, sw, sh, bg);
        p.border(x, sy, sw, sh, edge);
        p.text(x, sy + 6.0, sw, 13.0, &it.top, Face::Semi, 9.5, if on { ink() } else if played { FAINT } else { 0x2E3740 }, CENTRE);
        p.text(x, sy + 19.0, sw, 20.0, &it.big, Face::Bold, 15.5, fg, CENTRE);
        let mins = (s.secs / 60.0).round() as i64;
        let sub = if !played { "not played".to_string() } else if mins < 60 { format!("{mins} m") } else if mins < 600 { format!("{} h {:02}", mins / 60, mins % 60) } else { format!("{} h", (mins + 30) / 60) };
        p.text(x, sy + 38.0, sw, 13.0, &sub, Face::Medium, 10.0, if on { ink() } else { MUTED }, CENTRE);
        let bw = sw * 0.6;
        p.fill(x + (sw - bw) / 2.0, sy + sh - 7.0, bw, 3.0, if on { 0x8FB024 } else { LINE });
        p.fill(x + (sw - bw) / 2.0, sy + sh - 7.0, bw * (s.secs / maxs) as f64, 3.0, if on { ink() } else { C_REAL });
        if played {
            p.hit(x, sy, sw, sh, Act::HistPick(i));
        }
    }

    // five figures for what's picked
    let all = sum_of(&dd, &cur.days);
    let era = cur.days.last().map(|&i| dd.days[i].era).unwrap_or(0);
    let era_avg = dd.eras.get(era).map(|e| e.real).unwrap_or(f32::NAN);
    let era_name = dd.eras.get(era).map(|e| e.gpu.clone()).unwrap_or_default();
    let nsess: usize = cur.days.iter().map(|&i| dd.days[i].sess.len()).sum();
    let cw = (w0 - 50.0) / 6.0;
    let y = 278.0;
    let secs = all.secs as i64;
    p.stat(x0, y, cw, "PLAYED", &format!("{}:{:02}", secs / 3600, (secs % 3600) / 60), "h",
           &format!("{} session{} \u{b7} {}", nsess, if nsess == 1 { "" } else { "s" }, cur.name), MUTED, TEXT);
    let fg = cur.days.last().and_then(|&i| dd.days[i].sess.last()).and_then(|&si| ss[si].mins.last()).map(|m| m.fg.clone()).unwrap_or_default();
    let fgt = if fg.is_empty() { "no frame generation".to_string() } else { format!("FG {}", fg.split_whitespace().next().unwrap_or("")) };
    p.stat(x0 + (cw + 10.0), y, cw, "FPS SHOWN", &num_or(all.shown, 0), "avg", &fgt, MUTED, C_SHOWN);
    let (t, c) = change_text(pct(era_avg, all.real), true);
    let vs = if dd.eras.len() > 1 { format!("{era_name} avg") } else { "your avg".into() };
    p.stat(x0 + 2.0 * (cw + 10.0), y, cw, "REAL FPS", &num_or(all.real, 0), "avg",
           &if v.level == 0 && sel.is_none() { "the game's own frames".into() } else if t.is_empty() { format!("same as {vs}") } else { format!("{t} vs {vs}") },
           if v.level == 0 && sel.is_none() { MUTED } else { c }, C_REAL);
    p.stat(x0 + 3.0 * (cw + 10.0), y, cw, "1% LOW", &num_or(all.low1, 0), "on screen", &format!("0.1% low {}", num_or(all.low01, 0)), MUTED, C_LOW);
    p.stat(x0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &num_or(all.stut_h, 1), "/ hour",
           &if all.stut.is_finite() { format!("{:.0} in all", all.stut) } else { "counted from 1.39".into() }, MUTED, TEXT);
    p.stat(x0 + 5.0 * (cw + 10.0), y, cw, "LATENCY", &num_or(all.lat, 0), "ms avg",
           &if all.lat_max.is_finite() { format!("max {:.0} ms", all.lat_max) } else { "PC latency".into() }, MUTED, TEXT);

    // the graph
    let (cx, cy, cwid, chh) = (x0, 372.0, w0, 272.0);
    p.fill(cx, cy, cwid, chh, 0x0B0F14);
    p.border(cx, cy, cwid, chh, LINE);
    p.text(cx + 14.0, cy + 10.0, 760.0, 14.0, &cur.title, Face::Semi, 10.5, FAINT, LEFT);
    let heat = matches!(cur.panel, Panel::Heat);
    let notes = history::notes(key);
    let all_s: Vec<&history::Sess> = ss.iter().collect();
    let chg = changes(&all_s, &notes);
    if heat {
        // colour by, and the scale
        let mut lx = cx + cwid - 14.0;
        for (l, hrs) in [("HOURS PLAYED", true), ("REAL FPS", false)] {
            let bw = p.width(l, Face::Semi, 10.5) + 18.0;
            lx -= bw;
            p.button(lx, cy + 6.0, bw, 20.0, l, v.heat_hours == hrs, 10.5, Act::HistHeat(hrs));
            lx -= 2.0;
        }
        let ramp = if v.heat_hours { HEAT_HOURS } else { HEAT_FPS };
        let (lo, hi) = if v.heat_hours { ("Less", "More") } else { ("Slower", "Faster") };
        lx -= 12.0;
        let tw = p.width(hi, Face::Medium, 11.0);
        lx -= tw;
        p.text(lx, cy + 6.0, tw + 4.0, 20.0, hi, Face::Medium, 11.0, MUTED, LEFT);
        for k in (0..5).rev() {
            lx -= 12.0;
            p.fill(lx, cy + 11.0, 10.0, 10.0, ramp[k]);
        }
        let tw = p.width(lo, Face::Medium, 11.0);
        lx -= tw + 6.0;
        p.text(lx, cy + 6.0, tw + 4.0, 20.0, lo, Face::Medium, 11.0, MUTED, LEFT);
        let t = "Click a day to open it";
        let tw = p.width(t, Face::Medium, 11.0);
        lx -= tw + 18.0;
        p.text(lx, cy + 6.0, tw + 4.0, 20.0, t, Face::Medium, 11.0, MUTED, LEFT);
        draw_heat(p, &dd, v.heat_hours, cx + 16.0, cy + 36.0, cwid - 32.0);
    } else {
        let mut lx = cx + cwid - 14.0;
        for (label, rgb, dash) in [("Patch, driver, Windows", C_PATCH, 2u8), ("1% low", C_LOW, 1), ("Real FPS", C_REAL, 0), ("Shown FPS", C_SHOWN, 0)] {
            let tw = p.width(label, Face::Semi, 11.5);
            lx -= tw;
            p.text(lx, cy + 8.0, tw + 4.0, 16.0, label, Face::Semi, 11.5, 0xB4BCC6, LEFT);
            lx -= 20.0;
            match dash {
                0 => p.fill(lx, cy + 15.0, 14.0, 3.0, rgb),
                1 => {
                    p.fill(lx, cy + 15.0, 5.0, 2.0, rgb);
                    p.fill(lx + 8.0, cy + 15.0, 5.0, 2.0, rgb);
                }
                _ => p.fill(lx + 5.0, cy + 10.0, 3.0, 12.0, rgb),
            }
            lx -= 12.0;
        }
        let (gx, gy, gw, gh) = (cx + 44.0, cy + 34.0, cwid - 64.0, 140.0);
        // the panels in play: the one shown, and while sliding the one it came from
        let panel_of = |i: i32| -> &Item { if i < 0 || i as usize >= shown.len() { &overview } else { shown[i as usize] } };
        let mut draw: Vec<(&Item, f64)> = vec![(cur, 0.0)];
        if let Some((t0, from, to)) = v.anim {
            let k = (t0.elapsed().as_secs_f64() / 0.42).min(1.0);
            let e = 1.0 - (1.0 - k).powi(3);
            let dir = if to > from { 1.0 } else { -1.0 };
            draw = vec![(panel_of(from), -dir * e * gw), (cur, dir * (1.0 - e) * gw)];
        }
        let mut peak = 30.0f32;
        for (it, _) in &draw {
            for &i in &it.days {
                let s = &dd.days[i].sum;
                peak = peak.max(s.shown.max(s.real));
                if matches!(it.panel, Panel::Sessions(_)) {
                    for &si in &dd.days[i].sess {
                        for m in &ss[si].mins {
                            if m.shown.is_finite() { peak = peak.max(m.shown); }
                            if m.real.is_finite() { peak = peak.max(m.real); }
                        }
                    }
                }
            }
        }
        let top = chart_top(peak);
        for i in 1..=4 {
            let val = top / 4.0 * i as f32;
            let yy = gy + gh - gh * i as f64 / 4.0;
            p.fill_a(gx, yy, gw, 1.0, 0xFFFFFF, 0.07);
            p.text(cx + 4.0, yy - 7.0, 34.0, 14.0, &format!("{val:.0}"), Face::Mono, 9.5, FAINT, RIGHT);
        }
        p.fill_a(gx, gy + gh, gw, 1.0, 0xFFFFFF, 0.12);
        for (it, ox) in &draw {
            match &it.panel {
                Panel::Buckets(b) => draw_buckets(p, &dd, b, gx, gy, gw, gh, top, *ox, gx, gx + gw),
                Panel::Sessions(di) => draw_day(p, ss, &dd, *di, &chg, gx, gy, gw, gh, top, *ox, gx, gx + gw),
                Panel::Heat => {}
            }
        }
        if cur.days.is_empty() {
            p.text(gx, gy, gw, gh, "Not played", Face::Medium, 13.0, FAINT, CENTRE);
        }
        // the latest two changes in what's shown, before and after
        let in_view: std::collections::HashSet<usize> = cur.days.iter().flat_map(|&i| dd.days[i].sess.iter().copied()).collect();
        let mut latest: Vec<&Change> = chg.iter().filter(|c| in_view.contains(&c.at)).collect();
        latest.sort_by_key(|c| (std::cmp::Reverse(c.at), c.kind));
        let by = cy + chh - 70.0;
        p.fill(cx + 14.0, by, cwid - 28.0, 60.0, 0x10141A);
        p.border(cx + 14.0, by, cwid - 28.0, 60.0, LINE);
        if latest.is_empty() {
            p.text(cx + 28.0, by, cwid - 56.0, 60.0, "Game patches, driver updates and Windows updates in this stretch are marked here, with a before and after summary.",
                   Face::Medium, 12.5, 0xB4BCC6, LEFT);
        }
        for (j, c) in latest.iter().take(2).enumerate() {
            let ly = by + 1.0 + j as f64 * 29.0;
            let rgb = change_rgb(c.kind);
            p.fill(cx + 26.0, ly + 8.0, 3.0, 14.0, rgb);
            let mut tw = cwid - 70.0;
            if !c.url.is_empty() {
                let bw = p.width("PATCH NOTES", Face::Semi, 10.5) + 18.0;
                p.button(cx + cwid - 26.0 - bw, ly + 4.0, bw, 22.0, "PATCH NOTES", false, 10.5, Act::OpenUrl(c.url.clone()));
                tw -= bw + 10.0;
            }
            let when = history::day_text(ss[c.at].start);
            p.text(cx + 36.0, ly, tw, 30.0, &format!("{when}: {}", c.text), Face::Medium, 12.0, 0xB4BCC6, LEFT);
        }
    }

    // the table: what the graph shows, newest first
    let (tx, ty, tw, th) = (x0, 656.0, w0, 264.0);
    p.fill(tx, ty, tw, th, CARD);
    p.border(tx, ty, tw, th, LINE);
    let rows = 7usize;
    if let Panel::Sessions(di) = cur.panel {
        let cols: [(&str, f64, u8); 10] = [("START", 12.0, LEFT), ("TIME", 190.0, RIGHT), ("SHOWN", 290.0, RIGHT), ("REAL", 380.0, RIGHT),
            ("1% LOW", 480.0, RIGHT), ("STUTTER/H", 590.0, RIGHT), ("GPU MAX", 690.0, RIGHT), ("RESOLUTION", 730.0, LEFT), ("DRIVER", 880.0, LEFT),
            ("PRESET", 1040.0, LEFT)];
        for (l, c2, al) in cols {
            let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 140.0) };
            p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
        }
        p.fill(tx, ty + 28.0, tw, 1.0, LINE);
        let list: Vec<usize> = dd.days[di].sess.iter().rev().copied().collect();
        for (i, &si) in list.iter().take(rows).enumerate() {
            let s = &ss[si];
            let ry = ty + 29.0 + i as f64 * 30.0;
            let sm = s.sum();
            p.hit(tx, ry, tw, 30.0, Act::HistOpen(s.start));
            let cells: [(String, u32); 9] = [
                (history::clock(s.start), TEXT),
                (history::played(sm.secs), TEXT),
                (num_or(sm.shown, 0), C_SHOWN),
                (num_or(sm.real, 0), C_REAL),
                (num_or(sm.low1, 0), C_LOW),
                (num_or(sm.stut_h, 1), if sm.stut_h > 4.0 { AMBER } else { TEXT }),
                (if sm.gpu_t_max.is_finite() { format!("{:.0}\u{b0}", settings::temp32(sm.gpu_t_max)) } else { "\u{2013}".into() }, TEXT),
                (if s.res.is_empty() { "\u{2013}".into() } else { s.res.replace('x', " \u{d7} ") }, TEXT),
                (if s.driver.is_empty() { "\u{2013}".into() } else { s.driver.clone() }, TEXT),
            ];
            for (j, (t, rgb)) in cells.iter().enumerate() {
                let (_, c2, al) = cols[j];
                let face = if al == RIGHT { Face::Mono } else { Face::Medium };
                let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 150.0) };
                p.text(xx, ry, ww, 30.0, t, face, 12.5, *rgb, al);
            }
            let pr = if !s.preset.is_empty() { format!("{} \u{25bc}", s.preset) }
                     else if !s.up.is_empty() { format!("{} \u{25bc}", s.up.to_uppercase()) } else { "SET \u{25bc}".to_string() };
            let pw = p.width(&pr, Face::Bold, 10.5) + 14.0;
            p.border(tx + 1040.0, ry + 6.0, pw, 18.0, LINE2);
            let pc = if !s.preset.is_empty() { 0xB4BCC6 } else if !s.up.is_empty() { 0x76B900 } else { FAINT };
            p.text(tx + 1040.0, ry + 6.0, pw, 18.0, &pr, Face::Bold, 10.5, pc, CENTRE);
            p.hit(tx + 1036.0, ry + 2.0, pw + 8.0, 26.0, Act::HistPreset(key.to_string(), s.start));
            // new hardware since the session before: a lime line and what changed
            let changed = if si > 0 { hw_diff(&ss[si - 1], s) } else { Vec::new() };
            if changed.is_empty() {
                p.fill(tx, ry + 30.0, tw, 1.0, LINE3);
            } else {
                p.fill(tx, ry + 29.0, tw, 2.0, lime());
                let t = changed.join(", ");
                let cw2 = p.width(&t, Face::Bold, 9.5) + 14.0;
                p.fill(tx + tw - 10.0 - cw2, ry + 23.0, cw2, 15.0, lime());
                p.text(tx + tw - 10.0 - cw2, ry + 23.0, cw2, 15.0, &t, Face::Bold, 9.5, ink(), CENTRE);
            }
        }
        p.text(tx + 12.0, ty + th - 30.0, 800.0, 26.0, "Sessions that day \u{b7} click one to open it \u{b7} click PRESET to say which settings you used",
               Face::Medium, 11.5, FAINT, LEFT);
        hist_cal(p, &dd, &v, cal_x + gw_, ry);
        return;
    }
    // a row for each year, month, week or day in the graph
    let first_col = match v.level { 0 => "YEAR", 1 => if sel.is_some() { "DAY" } else { "MONTH" }, 2 => if sel.is_some() { "DAY" } else { "WEEK" }, _ => "DAY" };
    let cols: [(&str, f64, u8); 9] = [(first_col, 12.0, LEFT), ("DAYS", 300.0, RIGHT), ("SESSIONS", 410.0, RIGHT), ("TIME", 530.0, RIGHT),
        ("SHOWN", 630.0, RIGHT), ("REAL", 720.0, RIGHT), ("1% LOW", 820.0, RIGHT), ("STUTTER/H", 940.0, RIGHT), ("GPU MAX", 1040.0, RIGHT)];
    for (l, c2, al) in cols {
        let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 200.0) };
        p.text(xx, ty, ww, 28.0, l, Face::Semi, 10.5, FAINT, al);
    }
    p.fill(tx, ty + 28.0, tw, 1.0, LINE);
    // (name, days, what a click does)
    let mut list: Vec<(String, Vec<usize>, Act)> = Vec::new();
    match (&cur.panel, sel) {
        (Panel::Buckets(b), Some(_)) => {
            for (_, ds) in b.iter() {
                if let Some(&i) = ds.first() {
                    let d = &dd.days[i];
                    list.push((format!("{} {} {} {}", history::DAYS[d.wd as usize % 7], d.d, mon[d.m as usize - 1], d.y), ds.clone(), Act::HistDay(d.y, d.m, d.d)));
                }
            }
        }
        _ => {
            for (i, it) in shown.iter().enumerate() {
                if !it.days.is_empty() {
                    list.push((it.name.clone(), it.days.clone(), Act::HistPick(i)));
                }
            }
        }
    }
    list.reverse();
    let tpages = ((list.len() + rows - 1) / rows).max(1);
    let tp = v.page.min(tpages - 1);
    for (i, (name, ds, act)) in list.iter().skip(tp * rows).take(rows).enumerate() {
        let ry = ty + 29.0 + i as f64 * 30.0;
        let s = sum_of(&dd, ds);
        let ns: usize = ds.iter().map(|&k| dd.days[k].sess.len()).sum();
        p.hit(tx, ry, tw, 30.0, act.clone());
        let cells: [(String, u32); 9] = [
            (name.clone(), TEXT),
            (ds.len().to_string(), MUTED),
            (ns.to_string(), MUTED),
            (history::played(s.secs), TEXT),
            (num_or(s.shown, 0), C_SHOWN),
            (num_or(s.real, 0), C_REAL),
            (num_or(s.low1, 0), C_LOW),
            (num_or(s.stut_h, 1), if s.stut_h > 4.0 { AMBER } else { TEXT }),
            (if s.gpu_t_max.is_finite() { format!("{:.0}\u{b0}", settings::temp32(s.gpu_t_max)) } else { "\u{2013}".into() }, TEXT),
        ];
        for (j, (t, rgb)) in cells.iter().enumerate() {
            let (_, c2, al) = cols[j];
            let face = if al == RIGHT { Face::Mono } else { Face::Semi };
            let (xx, ww) = if al == RIGHT { (tx + c2 - 100.0, 100.0) } else { (tx + c2, 260.0) };
            p.text(xx, ry, ww, 30.0, t, face, 12.5, *rgb, al);
        }
        p.fill(tx, ry + 30.0, tw, 1.0, LINE3);
    }
    let py = ty + th - 30.0;
    p.text(tx + 12.0, py, 600.0, 26.0, "Newest first \u{b7} click a row to open it", Face::Medium, 11.5, FAINT, LEFT);
    if tpages > 1 {
        p.button(tx + tw - 170.0, py + 2.0, 76.0, 22.0, "NEWER", false, 11.0, Act::HistPage(-1));
        p.button(tx + tw - 88.0, py + 2.0, 76.0, 22.0, "OLDER", false, 11.0, Act::HistPage(1));
    }

    hist_cal(p, &dd, &v, cal_x + gw_, ry);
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
    p.stat(32.0 + 2.0 * (cw + 10.0), y, cw, "1% LOW", &num_or(sm.low1, 0), "on screen",
           &format!("0.1% low {}{}", num_or(sm.low01, 0), if older { " \u{b7} older count" } else { "" }), if older { AMBER } else { MUTED }, C_LOW);
    p.stat(32.0 + 3.0 * (cw + 10.0), y, cw, "REAL MS", &num_or(sm.real_ms, 1), "avg", &format!("shown {} ms", num_or(sm.shown_ms, 1)), MUTED, TEXT);
    p.stat(32.0 + 4.0 * (cw + 10.0), y, cw, "STUTTERS", &num_or(sm.stut, 0), "in session",
           &if sm.stut.is_finite() { format!("{} an hour", num_or(sm.stut_h, 1)) } else { "counted from 1.39".into() }, MUTED, TEXT);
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
    let lo: Vec<(f64, f64)> = s.mins.iter().enumerate().filter(|(_, m)| m.low1.is_finite()).map(|(i, m)| (xi(i), yv(m.low1))).collect();
    let re: Vec<(f64, f64)> = s.mins.iter().enumerate().filter(|(_, m)| m.real.is_finite()).map(|(i, m)| (xi(i), yv(m.real))).collect();
    p.dashed(&lo, 1.3, C_LOW);
    p.line(&re, 2.0, C_REAL, 1.0);
    if re.len() == 1 {
        p.fill(re[0].0 - 2.0, re[0].1 - 2.0, 4.0, 4.0, C_REAL);
    }
    for (i, m) in s.mins.iter().enumerate() {
        if m.stut.is_finite() && m.stut > 0.0 && m.low1.is_finite() {
            p.ring(xi(i), yv(m.low1), 4.5, 1.6, RED);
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
            if m.low1.is_finite() && m.secs > 0.0 { a1 += (m.low1 * m.secs) as f64; n1 += m.secs as f64; }
            if m.low01.is_finite() && m.secs > 0.0 { a01 += (m.low01 * m.secs) as f64; n01 += m.secs as f64; }
        }
        avg.low1 = if n1 > 0.0 { (a1 / n1) as f32 } else { f32::NAN };
        avg.low01 = if n01 > 0.0 { (a01 / n01) as f32 } else { f32::NAN };
    }
    let (vx, vy, vw, vh) = (32.0, 642.0, 1060.0, 278.0);
    p.fill(vx, vy, vw, vh, 0x0B0F14);
    p.border(vx, vy, vw, vh, LINE);
    p.text(vx + 14.0, vy + 10.0, 600.0, 14.0, "THIS SESSION AGAINST YOUR AVERAGE FOR THIS GAME", Face::Semi, 10.5, FAINT, LEFT);
    let rows: [(&str, f32, f32, bool, u32, &str); 6] = [
        ("Real FPS", sm.real, avg.real, true, C_REAL, ""),
        ("Shown FPS", sm.shown, avg.shown, true, C_SHOWN, ""),
        ("1% low", sm.low1, avg.low1, true, C_LOW, ""),
        ("Stutters an hour", sm.stut_h, avg.stut_h, false, 0xB4BCC6, ""),
        ("Latency", sm.lat, avg.lat, false, 0xB4BCC6, " ms"),
        ("GPU temperature", settings::temp32(sm.gpu_t), settings::temp32(avg.gpu_t), false, 0xB4BCC6, "\u{b0}"),
    ];
    for (i, (label, a, b, up, rgb, unit)) in rows.iter().enumerate() {
        let ry = vy + 38.0 + i as f64 * 36.0;
        p.text(vx + 14.0, ry, 170.0, 24.0, label, Face::Medium, 13.0, MUTED, LEFT);
        p.text(vx + 190.0, ry, 140.0, 24.0, &format!("{}{unit}  vs  {}{unit}", num_or(*a, if *up { 0 } else { 1 }), num_or(*b, if *up { 0 } else { 1 })),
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
    p.text(vx + 14.0, vy + vh - 26.0, vw - 28.0, 16.0, "The white mark is your average for this game across every session.", Face::Medium, 11.0, FAINT, LEFT);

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
