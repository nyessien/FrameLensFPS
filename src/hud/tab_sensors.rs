//! The Sensors tab: the cards of readings and the overlay's sections.

use super::*;
use std::sync::Mutex;

pub(super) fn tab_sensors(p: &mut P, st: &Settings, ed: &Editing) {
    // your idle watts belong to the PC, not to a game profile
    let idle_w = settings::get_normal().pc_idle_w;
    let np = now_playing();
    // now playing: a dark box like the sensor boxes, the accent on top only
    p.card(32.0, 116.0, 1536.0, 70.0, CARD, LINE);
    p.fill(32.0, 116.0, 1536.0, 2.0, st.accent());
    // the game's banner (or icon) at the left of the card
    let mut tx = 56.0;
    if !np.exe.is_empty() {
        crate::art::note_exe(&np.exe);
        let key = history::key_of(&np.exe);
        use crate::art::Kind;
        if let Some((k, img)) = crate::art::first(&key, &[Kind::Banner, Kind::Hero, Kind::Icon]) {
            let w = if k == Kind::Icon { 54.0 } else { 116.0 };
            p.fill(42.0, 124.0, w, 54.0, INK);
            if k == Kind::Icon {
                p.art(46.0, 128.0, 46.0, 46.0, &img, false, 1.0);
            } else {
                p.art(42.0, 124.0, w, 54.0, &img, true, 1.0);
            }
            tx = 42.0 + w + 16.0;
        }
    }
    p.text(tx, 126.0, 300.0, 16.0, "NOW PLAYING", Face::Semi, 11.0, MUTED, LEFT);
    let game = if np.game.is_empty() { "Waiting for a game" } else { &np.game };
    p.text(tx, 142.0, 900.0 - tx, 32.0, game, Face::Bold, 22.0, if np.game.is_empty() { MUTED } else { TEXT }, LEFT);
    if !np.exe.is_empty() {
        // total play time from History (it saves each minute as it goes), this session under it
        let key = history::key_of(&np.exe);
        let session = crate::frames::current(0.0).0.map_or(0, |f| f.session_s) as f32;
        let total = history::games().iter().find(|g| g.key == key).map_or(0.0, |g| g.secs).max(session);
        p.fill(944.0, 128.0, 1.0, 46.0, LINE);
        p.text(966.0, 126.0, 260.0, 16.0, "TOTAL PLAYTIME", Face::Semi, 11.0, MUTED, LEFT);
        p.text(966.0, 141.0, 260.0, 24.0, &history::played(total), Face::Bold, 18.0, TEXT, LEFT);
        p.text(966.0, 163.0, 260.0, 16.0, &format!("This session {}", history::played(session)), Face::Medium, 11.5, MUTED, LEFT);
    }

    // one column per piece of hardware; CPU with SSD, System with Cooling
    let (gpu, cpu, ssd, _) = names3();
    let (gd, cd, sd) = details();
    let grp = |g: usize| -> Vec<usize> { (0..METRICS.len()).filter(|&i| METRICS[i].group == g).collect() };
    // only fans a tool has reported spinning, each under that tool's name;
    // nothing listed when none can be detected
    let fan_n = (0..crate::sensors::FAN_SLOTS).filter(|&k| crate::sensors::fan_name(k).is_some()).count();
    let tool = crate::sensors::fan_source();
    let fans = match (fan_n, tool) {
        (0, _) => "No fans detected".to_string(),
        (1, t) => format!("1 fan \u{b7} names from {t}"),
        (n, t) => format!("{n} fans \u{b7} names from {t}"),
    };
    let cooling: Vec<usize> = grp(4).into_iter()
        .filter(|&i| settings::fan_slot(i).map_or(false, |k| crate::sensors::fan_name(k).is_some()))
        .collect();
    // a reading's sub-readings sit straight under it, and only while it's on
    let st_on = |k: &str| st.on[settings::metric(k)];
    let with_subs = |g: usize| -> Vec<usize> {
        let base: Vec<usize> = grp(g).into_iter().filter(|&i| settings::parent_of(METRICS[i].key).is_none()).collect();
        let mut out = Vec::new();
        for i in base {
            out.push(i);
            if st_on(METRICS[i].key) {
                out.extend((0..METRICS.len()).filter(|&j| settings::parent_of(METRICS[j].key) == Some(METRICS[i].key)));
            }
        }
        out
    };
    // the rows of a card: readings, with versions of one reading folded into
    // one row (a group), and the thread and frame pacing panels as rows of their own
    let rows_of = |items: Vec<usize>| -> Vec<Row> {
        let mut out = Vec::new();
        for i in items {
            let key = METRICS[i].key;
            match group_of(key) {
                Some(g) => {
                    if !out.iter().any(|r| matches!(r, Row::G(x) if *x == g)) {
                        out.push(Row::G(g));
                        if g == "cpu" {
                            out.push(Row::Thr);
                        }
                    }
                }
                None => {
                    out.push(Row::M(i));
                    if key == "ft" {
                        out.push(Row::Pace);
                    }
                }
            }
        }
        out
    };
    let is_net = |i: &usize| matches!(METRICS[*i].key, "ping" | "jitter" | "loss");
    let cards: Vec<(usize, &'static str, String, String, Vec<Row>)> = vec![
        (0, "FRAME", "Frame timing".into(), "From PresentMon".into(), rows_of(with_subs(0))),
        (1, "GPU", gpu, gd, rows_of(with_subs(1))),
        (1, "NETWORK", "Connection".into(), "Ping, jitter and lost packets".into(), rows_of(grp(3).into_iter().filter(is_net).collect())),
        (2, "CPU", cpu, cd, rows_of(with_subs(2))),
        (3, "SYSTEM", "This PC".into(), "RAM, power and the time".into(), rows_of(grp(3).into_iter().filter(|i| !is_net(i)).collect())),
        (3, "COOLING", "Fans".into(), fans, rows_of(cooling)),
        (2, "SSD", ssd, sd, rows_of(grp(5))),
    ];
    // a card where nothing works on this PC (and nothing is ticked) folds to
    // its title, with a way to open it anyway
    let shown_anyway = UNAVAIL_SHOW.lock().unwrap().clone();
    let mut folded = [false; 7];
    let cards: Vec<(usize, &'static str, String, String, Vec<Row>)> = cards.into_iter().enumerate().map(|(n, (c, kind, name, detail, rows))| {
        let dead = |r: &Row| match r {
            Row::M(i) => crate::overlay::no_data(METRICS[*i].key),
            Row::G(g) => members(g).iter().all(|&i| crate::overlay::no_data(METRICS[i].key)),
            _ => false,
        };
        if kind != "COOLING" && !rows.is_empty() && rows.iter().all(dead) && !rows.iter().any(|r| r.on(st)) && !shown_anyway.contains(&kind) {
            folded[n.min(6)] = true;
            (c, kind, name, "Not available on this PC".to_string(), Vec::new())
        } else {
            (c, kind, name, detail, rows)
        }
    }).collect();
    let cw = (1536.0 - 42.0) / 4.0;
    let row_h = 42.0;
    // how each row lays out: its figures in cells beside the name when they
    // fit, else in a strip of cells under it (as many lines as it needs)
    let mut lays: std::collections::HashMap<(usize, usize), Lay> = std::collections::HashMap::new();
    for (ci_card, (_, _, _, _, rows)) in cards.iter().enumerate() {
        for (ri, r) in rows.iter().enumerate() {
            let ind = if r.indent() { 24.0 } else { 0.0 };
            lays.insert((ci_card, ri), lay_row(p, st, r, cw - ind));
        }
    }
    let extra = |r: &Row| -> f64 {
        match r {
            Row::M(i) if METRICS[*i].key == "sys_pwr" && st.on[*i] => 34.0,
            Row::Pace if st.pace_on => 34.0,
            _ => 0.0,
        }
    };
    let row_height = |ci: usize, ri: usize, r: &Row| -> f64 { lays.get(&(ci, ri)).map_or(row_h, |l| l.height(row_h)) + extra(r) };
    // every box ends on one line: the tallest column sets it, up to the
    // bottom of the window; a box with more than fits scrolls
    const TOP_Y: f64 = 204.0;
    const LAST_Y: f64 = 924.0;
    let gap = 12.0;
    let hs_of = |ci: usize| -> Vec<f64> { cards[ci].4.iter().enumerate().map(|(ri, r)| row_height(ci, ri, r)).collect() };
    let natural = |ci: usize| -> f64 { 80.0 + hs_of(ci).iter().sum::<f64>() + 10.0 };
    let least = |ci: usize| 90.0 + hs_of(ci).iter().cloned().fold(0.0, f64::max);
    let mut col_need = [0.0f64; 4];
    let mut col_cards = [0usize; 4];
    for (ci, (col, _, _, _, _)) in cards.iter().enumerate() {
        col_need[*col] += natural(ci) + if col_cards[*col] > 0 { gap } else { 0.0 };
        col_cards[*col] += 1;
    }
    let end_y = (TOP_Y + col_need.iter().cloned().fold(0.0, f64::max)).min(LAST_Y);
    // each box's height: in a column of two, the first keeps what it needs
    // (leaving the second at least 270 or what it needs, so it isn't cramped),
    // the last stretches
    let mut heights = vec![0.0f64; cards.len()];
    for c in 0..4 {
        let idx: Vec<usize> = (0..cards.len()).filter(|&j| cards[j].0 == c).collect();
        let room = end_y - TOP_Y - gap * (idx.len() as f64 - 1.0).max(0.0);
        let mut left = room;
        for (n, &j) in idx.iter().enumerate() {
            let need = natural(j);
            if n + 1 == idx.len() {
                heights[j] = left.max(least(j));
            } else {
                let rest: f64 = idx[n + 1..].iter().map(|&q| natural(q).min(270.0).max(least(q))).sum::<f64>();
                heights[j] = need.min(left - rest).max(least(j));
                left -= heights[j];
            }
        }
    }
    let mut col_y = [TOP_Y; 4];
    let mut firsts = *CARD_FIRST.lock().unwrap();
    let open = *DROP_OPEN.lock().unwrap();
    // where the open list hangs: under its row, drawn last so it sits on top
    let mut drop_at: Option<(f64, f64, f64, f64, Row)> = None;
    for (ci_card, (col, kind, name, detail, items)) in cards.iter().enumerate() {
        let ci = *col;
        let x = 32.0 + ci as f64 * (cw + 14.0);
        let y = col_y[ci];
        let h = heights[ci_card];
        p.card(x, y, cw, h, CARD, LINE);
        p.fill(x, y, cw, 2.0, st.accent());
        // the box beside the name: outlined in the maker's colour for the GPU
        // and CPU (never changes with the accent), else in the accent
        let brand = match *kind { "GPU" => crate::overlay::brand_bar(1), "CPU" => crate::overlay::brand_bar(2), _ => None };
        let bc = brand.unwrap_or(lime());
        p.fill(x + 16.0, y + 19.0, 40.0, 40.0, 0x161D26);
        // solid and even on every side, whatever the window's zoom
        p.outline(x + 16.0, y + 19.0, 40.0, 40.0, 2.0, bc);
        p.fill(x + 30.0, y + 33.0, 12.0, 12.0, bc);
        p.text(x + 68.0, y + 12.0, cw - 80.0, 16.0, kind, Face::Semi, 11.0, MUTED, LEFT);
        p.text(x + 68.0, y + 27.0, cw - 80.0, 22.0, name, Face::Bold, 16.0, TEXT, LEFT);
        p.text(x + 68.0, y + 48.0, cw - 80.0, 18.0, detail, Face::Medium, 12.0, MUTED, LEFT);
        p.fill(x, y + 76.0, cw, 1.0, LINE);
        if folded[ci_card.min(6)] {
            let t = "show \u{203a}";
            let tw = p.width(t, Face::Medium, 12.0) + 6.0;
            p.text(x + cw - 16.0 - tw, y + 48.0, tw, 18.0, t, Face::Medium, 12.0, lime(), RIGHT);
            p.hit(x + cw - 22.0 - tw, y + 42.0, tw + 10.0, 28.0, Act::ShowUnavail(kind));
        }
        // no fans detected: say what can report them, and list nothing
        if items.is_empty() && *kind == "COOLING" {
            p.text(x + 20.0, y + 90.0, cw - 40.0, 20.0, "Your fans show once one of these shares them:",
                   Face::Medium, 12.0, MUTED, LEFT);
            p.text(x + 20.0, y + 110.0, cw - 40.0, 20.0, "HWiNFO64 or AIDA64 (shared memory on),",
                   Face::Medium, 12.0, FAINT, LEFT);
            p.text(x + 20.0, y + 128.0, cw - 40.0, 20.0, "or LibreHardwareMonitor (web server on).",
                   Face::Medium, 12.0, FAINT, LEFT);
        }
        // which readings fit, from the scrolled-to one
        let mut body = h - 80.0 - 10.0;
        let hs = hs_of(ci_card);
        let fit_from = |body: f64| {
            let mut last_first = items.len();
            let mut acc = 0.0;
            while last_first > 0 && acc + hs[last_first - 1] <= body + 0.5 {
                acc += hs[last_first - 1];
                last_first -= 1;
            }
            last_first
        };
        let mut last_first = fit_from(body);
        if last_first > 0 {
            // a box with more than fits keeps a line at its foot saying so
            body -= 24.0;
            last_first = fit_from(body);
        }
        let mut first = firsts[ci_card.min(6)].min(last_first).min(items.len().saturating_sub(1));
        let fits = |first: usize| {
            let (mut shown, mut used) = (0usize, 0.0);
            for k2 in first..items.len() {
                if shown > 0 && used + hs[k2] > body + 0.5 {
                    break;
                }
                used += hs[k2];
                shown += 1;
            }
            shown
        };
        let mut shown = fits(first);
        if std::mem::take(&mut REVEAL.lock().unwrap()[ci_card.min(6)]) && first + shown < items.len() && first > 0 {
            let k = first + shown;
            let was = first - 1;
            let mut f2 = was;
            while k >= f2 + fits(f2) && f2 < k && f2 < last_first {
                f2 += 1;
            }
            first = f2.max(first).min(last_first);
            shown = fits(first);
        }
        // the reading just ticked: scroll just enough that all of it shows
        let keep = *KEEP_IN_VIEW.lock().unwrap();
        if let Some(k) = keep.and_then(|m| items.iter().position(|r| r.holds(m))) {
            if k < first {
                first = k;
            }
            while k >= first + shown && first < k {
                first += 1;
                shown = fits(first);
            }
            shown = fits(first);
            *KEEP_IN_VIEW.lock().unwrap() = None;
        }
        firsts[ci_card.min(6)] = first;
        if last_first > 0 {
            // the whole box scrolls with the wheel, heading and foot included
            p.wheel(x, y, cw, h, Act::CardScroll(ci_card as u8, 1), row_h);
            p.scrollbar(x + cw - 7.0, y + 82.0, body - 6.0, first, shown, items.len());
        }
        let mut ry = y + 80.0;
        for ri in first..(first + shown).min(items.len()) {
            let r = items[ri];
            let lay = lays.get(&(ci_card, ri)).cloned().unwrap_or_default();
            // a sub-reading sits indented under the one it belongs to
            let ind = if r.indent() { 24.0 } else { 0.0 };
            let x = x + ind;
            let cw = cw - ind;
            let on = r.on(st);
            let full_h = lay.height(row_h);
            p.tick(x + 16.0, ry + 12.0, 18.0, on);
            let (name, src) = row_words(st, &r, idle_w);
            let nw = p.width(&name, Face::Semi, 14.0).min(cw - 120.0);
            match &src {
                Some(src) => {
                    p.text(x + 44.0, ry + 2.0, nw + 4.0, 22.0, &name, Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                    p.text(x + 44.0, ry + 21.0, cw - 60.0 - if lay.strip { 0.0 } else { lay.right_w }, 16.0, src, Face::Medium, 11.0, FAINT, LEFT);
                }
                None => p.text(x + 44.0, ry, nw + 4.0, row_h, &name, Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT),
            }
            // the whole row ticks the reading (a group: all of its readings)
            p.hit(x + 10.0, ry, cw - 20.0, row_h, r.act());
            // the button for its options, beside the name, only while it's on
            let id = r.id();
            let entries = entries_of(st, &r);
            if on && !entries.is_empty() {
                let label = pill_text(&entries, lay.pill_mode);
                let pw = p.width(&label, Face::Semi, 10.0) + 26.0;
                let px_ = x + 44.0 + nw + 10.0;
                let is_open = open == Some(id);
                let py = ry + if src.is_some() { 5.0 } else { 11.0 };
                p.fill(px_, py, pw, 20.0, if is_open { 0x122030 } else { 0x0C1117 });
                p.border(px_, py, pw, 20.0, if is_open { st.accent() } else { LINE2 });
                p.text(px_ + 7.0, py, pw - 20.0, 20.0, &label, Face::Semi, 10.0, TEXT, LEFT);
                p.text(px_ + pw - 15.0, py, 10.0, 20.0, if is_open { "\u{25b2}" } else { "\u{25bc}" }, Face::Semi, 7.0, st.accent(), LEFT);
                p.hit(px_ - 2.0, py - 4.0, pw + 4.0, 28.0, Act::Drop(id));
                if is_open {
                    drop_at = Some((x + 30.0, ry, cw - 46.0, row_h, r));
                }
            }
            // its figures: in cells that hug them, beside the name or underneath
            if on && !lay.figs.is_empty() {
                if lay.strip {
                    let mut cy = ry + row_h - 4.0;
                    for line in &lay.lines {
                        let lw: f64 = line.iter().map(|&k| lay.figs[k].strip_w).sum();
                        p.fill(x + 44.0, cy, lw, 38.0, 0x0A0F15);
                        p.border(x + 44.0, cy, lw, 38.0, LINE);
                        let mut cx = x + 44.0;
                        for (n, &k) in line.iter().enumerate() {
                            let f = &lay.figs[k];
                            if n > 0 {
                                p.fill(cx, cy + 1.0, 1.0, 36.0, LINE);
                            }
                            p.text(cx + 9.0, cy + 3.0, f.strip_w - 12.0, 14.0, &f.label, Face::Semi, 9.0, FAINT, LEFT);
                            p.text(cx + 9.0, cy + 16.0, f.strip_w - 12.0, 20.0, &f.value, Face::Mono, 13.0, f.colour, LEFT);
                            cx += f.strip_w;
                        }
                        cy += 38.0 + 4.0;
                    }
                } else {
                    let mut cx = x + cw - 16.0;
                    for f in lay.figs.iter().rev() {
                        let w = f.inline_w;
                        cx -= w;
                        let cy = ry + (row_h - 24.0) / 2.0;
                        p.fill(cx, cy, w, 24.0, 0x0A0F15);
                        p.border(cx, cy, w, 24.0, LINE);
                        let lw = p.width(&f.label, Face::Semi, 9.0);
                        p.text(cx + 8.0, cy, lw + 2.0, 24.0, &f.label, Face::Semi, 9.0, FAINT, LEFT);
                        p.text(cx + 8.0 + lw + 6.0, cy, w - lw - 14.0, 24.0, &f.value, Face::Mono, 13.0, f.colour, LEFT);
                        cx -= 6.0;
                    }
                }
            } else if !matches!(r, Row::Thr | Row::Pace) {
                // off: the plain figure, dim, with no cell
                let v = value_text(METRICS[r.primary()].key);
                p.text(x + cw - 140.0, ry, 124.0, row_h, &v, Face::Mono, 14.0, 0x4A5563, RIGHT);
            }
            p.fill(x + 16.0, ry + full_h - 1.0, cw - 32.0, 1.0, LINE3);
            ry += full_h;
            if let Row::M(i) = r {
                if st.on[i] && METRICS[i].key == "sys_pwr" {
                    // the whole PC at idle, from a wall meter: makes PC power this PC's own
                    p.text(x + 44.0, ry, 140.0, 34.0, "YOUR PC AT IDLE", Face::Semi, 12.0, MUTED, LEFT);
                    let editing = matches!(ed, Editing::IdleW(_));
                    let t = match ed {
                        Editing::IdleW(t) => format!("{t}|"),
                        _ if idle_w > 0 => format!("{} W", idle_w),
                        _ => "type watts".to_string(),
                    };
                    let (bx, bw) = (x + 168.0, 96.0);
                    p.fill(bx, ry + 5.0, bw, 24.0, 0x0A0D11);
                    p.border(bx, ry + 5.0, bw, 24.0, if editing { lime() } else { LINE2 });
                    p.text(bx + 8.0, ry + 5.0, bw - 16.0, 24.0, &t, if idle_w > 0 || editing { Face::Mono } else { Face::Medium }, 11.5,
                           if idle_w > 0 || editing { lime() } else { FAINT }, LEFT);
                    p.hit(bx, ry + 5.0, bw, 24.0, Act::EditIdleW);
                    p.button(x + cw - 16.0 - 64.0, ry + 5.0, 64.0, 24.0, "AUTO", idle_w == 0, 10.5, Act::IdleAuto);
                    p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                    ry += 34.0;
                }
            }
            if matches!(r, Row::Pace) && st.pace_on {
                // how long it shows: only while the panel is on
                p.text(x + 44.0, ry, 80.0, 34.0, "SHOW", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 120.0;
                for m in [1, 2, 5] {
                    p.tick(bx, ry + 9.0, 16.0, st.pace_mins == m);
                    let l = format!("{m} MIN");
                    p.text(bx + 22.0, ry, 60.0, 34.0, &l, Face::Semi, 12.0, TEXT, LEFT);
                    p.hit(bx - 4.0, ry, 80.0, 34.0, Act::PaceMins(m));
                    bx += 84.0;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
        }
        if last_first > 0 {
            // what's out of sight, so readings below the fold aren't missed
            let below = items.len().saturating_sub(first + shown);
            let fy = y + h - 30.0;
            p.fill(x + 16.0, fy, cw - 32.0, 1.0, LINE3);
            let (t, d) = if below > 0 {
                (format!("{below} MORE BELOW \u{b7} SCROLL OR CLICK"), 1)
            } else {
                (format!("{first} MORE ABOVE \u{b7} SCROLL OR CLICK"), -(first as i32))
            };
            p.text(x + 16.0, fy + 2.0, cw - 32.0, 24.0, &t, Face::Semi, 10.5, if below > 0 { lime() } else { MUTED }, CENTRE);
            p.hit(x + 10.0, fy, cw - 20.0, 26.0, Act::CardScroll(ci_card as u8, d));
        }
        col_y[ci] = y + h + gap;
    }
    // the open list, on top of everything: a click anywhere else closes it
    match drop_at {
        Some((dx, ry, dw, rh, r)) => draw_drop(p, st, dx, ry, dw, rh, &r),
        None if open.is_some() => *DROP_OPEN.lock().unwrap() = None,
        None => {}
    }
    *CARD_FIRST.lock().unwrap() = firsts;
    let _ = &np;
}

// ---- rows, groups and their options ------------------------------------------

/// The reading whose list of options is open (its row's id), if any.
pub(super) static DROP_OPEN: Mutex<Option<&'static str>> = Mutex::new(None);
/// What each group had ticked when its tick was last turned off, to bring back.
/// Cards opened anyway although nothing in them works on this PC.
pub(super) static UNAVAIL_SHOW: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
pub(super) static GROUP_KEEP: Mutex<Vec<(&'static str, Vec<usize>)>> = Mutex::new(Vec::new());

/// A row on a Sensors card.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    /// one reading
    M(usize),
    /// versions of one reading, folded together (see GROUPS)
    G(&'static str),
    /// the thread panel's switch
    Thr,
    /// the frame pacing panel's switch
    Pace,
}

/// Versions of one reading that share a row: (id, row name, its readings with
/// their short labels for the cells).
pub(super) const GROUPS: &[(&str, &str, &[(&str, &str)])] = &[
    ("gtemp", "Temperatures", &[("gpu_t", "CORE"), ("gpu_hot", "HOTSPOT"), ("gpu_mem", "MEMORY")]),
    ("gpwr", "Power", &[("gpu_pwr", "DRAW"), ("pin16v", "CABLE")]),
    ("gclk", "Clocks", &[("gpu_clk", "GPU"), ("mem_clk", "MEMORY")]),
    ("cpu", "Utilisation", &[("cpu", "UTIL"), ("cpu_max", "BUSIEST"), ("cpu_clk", "CLOCK")]),
    ("ram", "RAM", &[("ram", "IN USE"), ("ram_t", "TEMP"), ("ram_rd", "READ"), ("ram_wr", "WRITE")]),
    ("sspeed", "Speed", &[("ssd_r", "READ"), ("ssd_w", "WRITE"), ("ssd_act", "ACTIVE")]),
];

pub(super) fn group_of(key: &str) -> Option<&'static str> {
    GROUPS.iter().find(|g| g.2.iter().any(|m| m.0 == key)).map(|g| g.0)
}

fn group(id: &str) -> Option<&'static (&'static str, &'static str, &'static [(&'static str, &'static str)])> {
    GROUPS.iter().find(|g| g.0 == id)
}

/// A group's readings (as METRICS indexes).
pub(super) fn members(id: &str) -> Vec<usize> {
    group(id).map(|g| g.2.iter().map(|m| settings::metric(m.0)).collect()).unwrap_or_default()
}

impl Row {
    fn indent(&self) -> bool {
        matches!(self, Row::M(i) if settings::parent_of(METRICS[*i].key).is_some())
    }
    fn on(&self, st: &Settings) -> bool {
        match self {
            Row::M(i) => st.on[*i],
            Row::G(g) => members(g).iter().any(|&i| st.on[i]),
            Row::Thr => st.thr_panel,
            Row::Pace => st.pace_on,
        }
    }
    fn act(&self) -> Act {
        match self {
            Row::M(i) => Act::Metric(*i),
            Row::G(g) => Act::GroupTick(g),
            Row::Thr => Act::ThrPanel,
            Row::Pace => Act::PaceOn,
        }
    }
    fn id(&self) -> &'static str {
        match self {
            Row::M(i) => METRICS[*i].key,
            Row::G(g) => g,
            Row::Thr => "thr_panel",
            Row::Pace => "pace",
        }
    }
    /// The reading a row stands for (a group: its first).
    fn primary(&self) -> usize {
        match self {
            Row::M(i) => *i,
            Row::G(g) => members(g).first().copied().unwrap_or(0),
            _ => 0,
        }
    }
    /// Whether this row shows a reading (to keep one just ticked in view).
    fn holds(&self, i: usize) -> bool {
        match self {
            Row::M(j) => *j == i,
            Row::G(g) => members(g).contains(&i),
            _ => false,
        }
    }
}

/// A row's name, and the line under it when the reading needs something.
fn row_words(st: &Settings, r: &Row, idle_w: i32) -> (String, Option<String>) {
    match r {
        Row::Thr => ("Thread panel".into(), Some("Each thread's clock and use \u{b7} placed on the Place tab".into())),
        Row::Pace => ("Frame pacing panel".into(), Some("FPS, frame time and latency on one timeline".into())),
        Row::M(i) => (settings::metric_full(*i), need_line(st, *i, idle_w)),
        Row::G(g) => {
            let name = group(g).map_or("", |x| x.1).to_string();
            // the first ticked reading in it that needs something says so
            let ms = members(g);
            let line = ms.iter().filter(|&&i| st.on[i]).find_map(|&i| need_line(st, i, idle_w));
            (name, line)
        }
    }
}

/// The line under a reading when it needs something (a tool, a cable...).
fn need_line(st: &Settings, i: usize, idle_w: i32) -> Option<String> {
    let m = &METRICS[i];
    let on = st.on[i];
    let src = source_of(m.key);
    let needs = src.starts_with("needs") || src.contains("not") || src.contains("isn't");
    if matches!(m.key, "ping" | "jitter" | "loss") && on {
        // the network readings say where the pings go
        let n = crate::net::now();
        return Some(if n.to.is_empty() { "Windows ping \u{b7} starting".to_string() }
            else if st.ping_online && !n.online { format!("online games only \u{b7} to {}", n.to.split(" (").next().unwrap_or(&n.to)) }
            else { format!("to {}", n.to) });
    }
    if m.key == "pin16v" {
        // which cables this card has, found by itself
        return Some(if crate::sensors::no_cables() {
            "no power cable: this graphics chip is powered by the board".to_string()
        } else if let Some(c) = crate::sensors::cables() {
            format!("{} \u{b7} voltage and power", c.name)
        } else if crate::sensors::found().lock().unwrap().hwinfo {
            "your card doesn't report its cables".to_string()
        } else {
            src
        });
    }
    if m.key == "sys_pwr" && on {
        return Some(if idle_w > 0 { format!("your idle {} W + live CPU and GPU", idle_w) }
                    else { "estimate \u{b7} add your idle watts below".to_string() });
    }
    needs.then_some(src)
}

/// One line in a list of options.
#[derive(Clone)]
pub(super) enum Entry {
    /// a reading of a group: (name, short for the button, reading)
    Member(&'static str, &'static str, usize),
    /// a tick box: (name, short, ticked, what it does)
    Opt(&'static str, &'static str, bool, Act),
    /// one of a few: (name, short, chosen, what it does)
    Radio(&'static str, &'static str, bool, Act),
    Head(&'static str),
    Line,
    Note(String),
}

/// What's in a row's list of options (empty: it has none, so no button).
fn entries_of(st: &Settings, r: &Row) -> Vec<Entry> {
    use Entry::*;
    let mi = |k: &str| settings::metric(k);
    match r {
        Row::M(i) => match METRICS[*i].key {
            "fps" => vec![Head("SHOW \u{b7} PICK ANY"), Opt("Tech tag", "TAG", st.fg_tag, Act::FgTag), Opt("Real FPS", "REAL", st.real_fps, Act::RealFps)],
            "ft" => {
                let status = crate::overlay::ftg_status(st);
                let note = if status.contains("not") || status.contains("start") { format!("Graph: {status}") } else { format!("Graph: {status} \u{b7} placed on the Place tab") };
                vec![Head("SHOW AS \u{b7} PICK ONE OR BOTH"), Opt("Number", "NUMBER", st.ft_number, Act::FtNumber), Opt("Graph", "GRAPH", st.ftg_on, Act::FtgOn), Note(note)]
            }
            "lat" => vec![Head("FROM \u{b7} PICK ONE"),
                          Radio("Auto (Reflex when the game has it)", "AUTO", st.lat_from == 0, Act::LatFrom(0)),
                          Radio("Reflex", "REFLEX", st.lat_from == 1, Act::LatFrom(1)),
                          Radio("PresentMon", "PRESENTMON", st.lat_from == 2, Act::LatFrom(2))],
            "anim" => vec![Head("SHOW AS"), Opt("Real", "REAL", st.anim_real, Act::AnimAs(false)), Opt("Average", "AVG", st.anim_avg, Act::AnimAs(true))],
            "vram" => vec![Head("SHOW AS \u{b7} PICK ONE OR BOTH"), Opt("GB", "GB", st.vram_gb, Act::ShowAs(2)), Opt("Percent", "%", st.vram_pct, Act::ShowAs(3))],
            "self" => vec![Head("SHOW AS \u{b7} PICK ONE OR BOTH"), Opt("Memory (MB)", "MB", st.self_mb, Act::ShowAs(8)), Opt("CPU %", "CPU %", st.self_cpu, Act::ShowAs(9))],
            "ping" => vec![Head("PING \u{b7} PICK ONE"),
                           Radio("Auto", "AUTO", st.ping_to == 0, Act::PingTo(0)),
                           Radio("Your router", "ROUTER", st.ping_to == 1, Act::PingTo(1)),
                           Radio("1.1.1.1", "1.1.1.1", st.ping_to == 2, Act::PingTo(2)),
                           Line, Opt("Only while the game is online", "", st.ping_online, Act::PingOnline)],
            _ => vec![],
        },
        Row::G(g) => {
            let name = group(g).map_or("", |x| x.1);
            let mut v = match *g {
                "gtemp" => vec![Head("PICK ANY"), Member("Core", "CORE", mi("gpu_t")), Member("Hotspot", "HOTSPOT", mi("gpu_hot")), Member("Memory", "MEMORY", mi("gpu_mem"))],
                "gpwr" => vec![Head("PICK ANY"), Member("Power draw", "DRAW", mi("gpu_pwr")), Member("Power cable", "CABLE", mi("pin16v"))],
                "gclk" => vec![Head("PICK ANY"), Member("GPU clock", "GPU", mi("gpu_clk")), Member("Memory clock", "MEMORY", mi("mem_clk")),
                               Line, Opt("Show why it drops (HOT \u{b7} PWR \u{b7} LIM)", "", st.clk_why, Act::ClkWhy)],
                "cpu" => vec![Head("SHOW"), Member("Utilisation", "%", mi("cpu")), Member("Busiest thread", "BUSIEST", mi("cpu_max")), Member("Clock", "CLOCK", mi("cpu_clk")),
                              Line, Head("UTILISATION AS"), Radio("Percent", "", !st.cpu_threads, Act::CpuAs(false)), Radio("Each thread (small bars)", "", st.cpu_threads, Act::CpuAs(true)),
                              Head("CLOCK AS"), Opt("Fastest core", "", st.clk_fast, Act::ShowAs(6)), Opt("Average", "", st.clk_avg, Act::ShowAs(7))],
                "ram" => vec![Head("IN USE \u{b7} PICK ONE OR BOTH"), Member("In use", "", mi("ram")), Opt("    as GB", "GB", st.ram_gb, Act::ShowAs(4)), Opt("    as percent", "%", st.ram_pct, Act::ShowAs(5)),
                              Line, Head("ALSO SHOW"), Member("Temperature", "TEMP", mi("ram_t")), Member("Read speed", "READ", mi("ram_rd")), Member("Write speed", "WRITE", mi("ram_wr"))],
                "sspeed" => vec![Head("PICK ANY"), Member("Read", "READ", mi("ssd_r")), Member("Write", "WRITE", mi("ssd_w")), Member("Active", "ACTIVE", mi("ssd_act"))],
                _ => vec![],
            };
            v.push(Note(format!("{name}'s tick turns all of these on or off")));
            v
        }
        _ => vec![],
    }
}

/// The button's words: what's on, then how many more there are to pick
/// (mode 1 leaves out the count; 2 is the arrow alone).
fn pill_text(entries: &[Entry], mode: u8) -> String {
    let st = settings::get();
    let mut on = Vec::new();
    let mut more = 0;
    for e in entries {
        match e {
            Entry::Member(_, s, i) => if st.on[*i] { if !s.is_empty() { on.push(*s); } } else { more += 1 },
            Entry::Opt(_, s, t, _) => if *t { if !s.is_empty() { on.push(*s); } } else if !s.is_empty() { more += 1 },
            Entry::Radio(_, s, t, _) => if *t && !s.is_empty() { on.push(*s) },
            _ => {}
        }
    }
    if mode >= 2 {
        return String::new();
    }
    let what = if on.len() > 3 { format!("{} ON", on.len()) } else if on.is_empty() { "PICK".into() } else { on.join(" + ") };
    if mode == 0 && more > 0 { format!("{what} \u{b7} {more} MORE") } else { what }
}

/// One figure in a cell: its label, its value, its colour, and how wide its
/// cell is beside the name and in a strip.
#[derive(Clone, Default)]
pub(super) struct Fig {
    label: String,
    value: String,
    colour: u32,
    inline_w: f64,
    strip_w: f64,
}

/// How a row lays out: its figures, whether they go in a strip under the
/// name, the lines of that strip, and which form of button fits.
#[derive(Clone, Default)]
pub(super) struct Lay {
    figs: Vec<Fig>,
    strip: bool,
    lines: Vec<Vec<usize>>,
    pill_mode: u8,
    /// room the cells beside the name take (for the line under the name)
    right_w: f64,
}

impl Lay {
    fn height(&self, row_h: f64) -> f64 {
        if self.strip && !self.lines.is_empty() { row_h + self.lines.len() as f64 * 42.0 + 4.0 } else { row_h }
    }
}

/// A reading's figures, each with its label (RAM in GB and % gives two).
fn figs_of(st: &Settings, r: &Row) -> Vec<(String, String, u32)> {
    let one = |i: usize, label: &str| -> Vec<(String, String, u32)> {
        let m = &METRICS[i];
        let v = value_text(m.key);
        let col = if v == "--" { 0x4A5563 } else { m.colour };
        if matches!(m.key, "ram" | "vram" | "self") && v != "--" {
            // two forms ticked (GB and %): a cell each
            let parts = split_figs(&v);
            if parts.len() > 1 {
                return parts.into_iter().map(|p| (label.to_string(), p, col)).collect();
            }
        }
        vec![(label.to_string(), v, col)]
    };
    match r {
        Row::M(i) => {
            let short = settings::metric_short(*i).to_uppercase();
            let short = if short.is_empty() { METRICS[*i].key.to_uppercase() } else { short };
            one(*i, &short)
        }
        Row::G(g) => {
            let Some(gr) = group(g) else { return vec![] };
            let mut out = Vec::new();
            for (k, label) in gr.2 {
                let i = settings::metric(k);
                if st.on[i] {
                    out.extend(one(i, label));
                }
            }
            out
        }
        _ => vec![],
    }
}

/// "18.6 GB 58%" into its figures: a new one starts at each number after a unit.
fn split_figs(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut had_unit = false;
    for tok in v.split_whitespace() {
        let num = tok.chars().next().map_or(false, |c| c.is_ascii_digit());
        if num && !cur.is_empty() && (had_unit || cur.ends_with('%')) {
            out.push(std::mem::take(&mut cur));
            had_unit = false;
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(tok);
        if !num {
            had_unit = true;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Works out a row's layout for a card this wide: the figures sit in cells
/// beside the name when everything fits on one line (shortening the button
/// first if that's what it takes), else in a strip of cells under the name.
fn lay_row(p: &P, st: &Settings, r: &Row, cw: f64) -> Lay {
    let mut lay = Lay::default();
    if !r.on(st) {
        return lay;
    }
    for (label, value, colour) in figs_of(st, r) {
        let lw = p.width(&label, Face::Semi, 9.0);
        let vw = p.width(&value, Face::Mono, 13.0);
        lay.figs.push(Fig { inline_w: lw + 6.0 + vw + 16.0, strip_w: lw.max(vw) + 20.0, label, value, colour });
    }
    let (name, _) = row_words(st, r, 0);
    let nw = p.width(&name, Face::Semi, 14.0);
    let entries = entries_of(st, r);
    let pill_w = |mode: u8| -> f64 {
        if entries.is_empty() { 0.0 } else { p.width(&pill_text(&entries, mode), Face::Semi, 10.0) + 26.0 + 10.0 }
    };
    let cells: f64 = lay.figs.iter().map(|f| f.inline_w + 6.0).sum();
    let room = cw - 44.0 - 16.0 - nw - 10.0;
    for mode in 0..3u8 {
        if pill_w(mode) + cells <= room {
            lay.pill_mode = mode;
            lay.right_w = cells;
            return lay;
        }
    }
    // a strip under the name, wrapping onto more lines if it must
    lay.strip = true;
    lay.pill_mode = if pill_w(0) <= room { 0 } else if pill_w(1) <= room { 1 } else { 2 };
    let avail = cw - 44.0 - 16.0;
    let mut line: Vec<usize> = Vec::new();
    let mut used = 0.0;
    for (k, f) in lay.figs.iter().enumerate() {
        if !line.is_empty() && used + f.strip_w > avail {
            lay.lines.push(std::mem::take(&mut line));
            used = 0.0;
        }
        line.push(k);
        used += f.strip_w;
    }
    if !line.is_empty() {
        lay.lines.push(line);
    }
    lay
}

/// The open list of options, hanging under its row (or over it when there's
/// no room below), on top of the cards.
fn draw_drop(p: &mut P, st: &Settings, dx: f64, ry: f64, dw: f64, rh: f64, r: &Row) {
    let entries = entries_of(st, r);
    let item_h = 30.0;
    let hgt: f64 = 12.0 + entries.iter().map(|e| match e {
        Entry::Head(_) => 24.0,
        Entry::Line => 9.0,
        Entry::Note(_) => 28.0,
        _ => item_h,
    }).sum::<f64>();
    let below = ry + rh - 2.0;
    let dy = if below + hgt > 1000.0 { (ry - hgt + 2.0).max(110.0) } else { below };
    // a click anywhere else closes it (and does nothing else)
    p.hit(0.0, 0.0, 1600.0, 1100.0, Act::DropClose);
    p.fill(dx + 3.0, dy + 4.0, dw, hgt, 0x000000);
    p.fill(dx, dy, dw, hgt, 0x0A0F15);
    p.border(dx, dy, dw, hgt, st.accent());
    p.hit(dx, dy, dw, hgt, Act::Nothing);
    let mut y = dy + 6.0;
    for e in &entries {
        match e {
            Entry::Head(t) => {
                p.text(dx + 12.0, y + 4.0, dw - 24.0, 18.0, t, Face::Semi, 10.0, FAINT, LEFT);
                y += 24.0;
            }
            Entry::Line => {
                p.fill(dx + 12.0, y + 4.0, dw - 24.0, 1.0, LINE);
                y += 9.0;
            }
            Entry::Note(t) => {
                p.fill(dx + 12.0, y + 2.0, dw - 24.0, 1.0, LINE);
                p.text(dx + 12.0, y + 4.0, dw - 24.0, 24.0, t, Face::Medium, 11.0, FAINT, LEFT);
                y += 28.0;
            }
            Entry::Member(name, _, i) => {
                let on = st.on[*i];
                let none = crate::overlay::no_data(METRICS[*i].key);
                p.tick(dx + 12.0, y + 7.0, 16.0, on);
                p.text(dx + 36.0, y, dw - 150.0, item_h, name, Face::Semi, 13.0, if none { MUTED } else { TEXT }, LEFT);
                let v = if none { "not available".to_string() } else { value_text(METRICS[*i].key) };
                p.text(dx + dw - 130.0, y, 118.0, item_h, &v, if none { Face::Medium } else { Face::Mono }, 11.5, FAINT, RIGHT);
                p.hit(dx + 4.0, y, dw - 8.0, item_h, Act::Metric(*i));
                y += item_h;
            }
            Entry::Opt(name, _, on, a) | Entry::Radio(name, _, on, a) => {
                p.tick(dx + 12.0, y + 7.0, 16.0, *on);
                p.text(dx + 36.0, y, dw - 48.0, item_h, name, Face::Semi, 13.0, TEXT, LEFT);
                p.hit(dx + 4.0, y, dw - 8.0, item_h, a.clone());
                y += item_h;
            }
        }
    }
}
