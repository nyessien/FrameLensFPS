//! The Sensors tab: the cards of readings and the overlay's sections.

use super::*;
use std::sync::Mutex;

pub(super) fn tab_sensors(p: &mut P, st: &Settings, ed: &Editing) {
    // your idle watts belong to the PC, not to a game profile
    let idle_w = settings::get_normal().pc_idle_w;
    let np = now_playing();
    // now playing: a dark box like the sensor boxes, the accent on top only
    p.card(32.0, 116.0, 1536.0, 70.0, CARD, LINE);
    p.fill(32.0, 116.0, 1536.0, 2.0, lime());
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
    // getting started at the right of the card; else this session's average
    // FPS and 1% low while a game runs, or the last game once it's closed
    if !first_steps(p, 1246.0, 124.0, 306.0) {
        session_or_last(p, &np.exe);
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

    // one column per piece of hardware: GPU with Cooling under it, CPU with
    // SSD, and Game settings wide under CPU and System
    let (gpu, cpu, ssd, _) = names3();
    let (gd, cd, sd) = details();
    let grp = |g: usize| -> Vec<usize> { (0..METRICS.len()).filter(|&i| METRICS[i].group == g).collect() };
    // the fans a tool has reported spinning (none listed when none is found)
    let cooling: Vec<usize> = grp(3).into_iter()
        .filter(|&i| settings::fan_slot(i).map_or(false, |k| crate::sensors::fan_name(k).is_some()))
        .collect();
    // a reading's sub-readings sit straight under it, always there (greyed
    // while it's off), so the boxes never move
    let with_subs = |g: usize| -> Vec<usize> {
        let base: Vec<usize> = grp(g).into_iter().filter(|&i| settings::parent_of(METRICS[i].key).is_none()).collect();
        let mut out = Vec::new();
        for i in base {
            out.push(i);
            out.extend((0..METRICS.len()).filter(|&j| settings::parent_of(METRICS[j].key) == Some(METRICS[i].key)));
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
                        // (the thread panel is a PANEL button on Busiest's box)
                        out.push(Row::G(g));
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
    // jitter and lost packets aren't offered (2.49): ping sits with the system
    let is_gone = |i: &usize| matches!(METRICS[*i].key, "jitter" | "loss");
    let cards: Vec<(usize, &'static str, String, String, Vec<Row>)> = vec![
        (0, "FRAME", "Frame timing".into(), "From PresentMon".into(), rows_of(with_subs(0))),
        (1, "GPU", gpu, gd, rows_of(with_subs(1))),
        (2, "CPU", cpu, cd, rows_of(with_subs(2))),
        // the fans a tool reports sit in System, after the rest
        (3, "SYSTEM", "This PC".into(), "RAM, power, ping, time, fans (RPM)".into(),
         rows_of(grp(3).into_iter().filter(|i| !is_gone(i) && settings::fan_slot(*i).is_none()).chain(cooling.iter().copied()).collect())),
        // SSD under CPU
        (2, "SSD", ssd, sd, rows_of(grp(5))),
        // for benchmark videos: what's being tested, as a section of the overlay.
        // Upscaler and preset first (with their lines), then the rest, so it
        // packs into three rows under CPU
        // one wide box across the CPU and System columns, three boxes a row
        // four boxes a row: resolution, upscaler, preset, ray tracing; then
        // frame gen, V-Sync, low latency
        (1, "GAME", "Game settings".into(), "Your picks and the frames".into(), [0u8, 1, 2, 6, 3, 4, 5].into_iter().map(Row::Gs).collect()),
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
    // every reading is a tile: its name, its figure, its options in a strip
    // at its foot; the tile itself is the tick (lime outline: on)
    let tgap = 8.0;
    // each card's boxes in the order you moved them to (Sensors only: the
    // overlay keeps its own order)
    // Game settings spans two columns, its name down the left so its boxes
    // take the whole height (no scrolling anywhere on the page)
    let wide = |j: usize| cards[j].1 == "GAME";
    let card_w = |j: usize| if wide(j) { cw * 2.0 + 14.0 } else { cw };
    // SSD has a one line header, so it and Game settings can be the same
    // height and their tops line up
    let slim = |j: usize| matches!(cards[j].1, "SSD" | "COOLING");
    let head = |j: usize| if wide(j) { 10.0 } else if slim(j) { 46.0 } else { 92.0 };
    let tail = |j: usize| if wide(j) { 10.0 } else { 14.0 };
    let side = |j: usize| if wide(j) { GS_SIDE } else { 0.0 };
    let tiles: Vec<Vec<Tile>> = cards.iter().map(|c| {
        let mut t = ordered(tiles_of(p, st, &c.4, idle_w, ed), st, c.1);
        // fans: the speed without "RPM" (said once, in System's header); every
        // box, here and on the other cards, hugs its name, figure or buttons
        if c.1 == "SYSTEM" {
            for x in t.iter_mut() {
                if let Some(v) = x.value.strip_suffix(" RPM") {
                    x.value = v.to_string();
                }
            }
        }
        t
    }).collect();
    let mv = MOVE.lock().unwrap().clone();
    let hover = *HOVER_CARD.lock().unwrap();
    let flash = FLASH.lock().unwrap().clone().filter(|f| f.2.elapsed().as_millis() < 900);
    let mut rects: Vec<TileRect> = Vec::new();
    let mut card_rects: Vec<(&'static str, f64, f64, f64, f64)> = Vec::new();
    let flows: Vec<Vec<(Vec<usize>, f64)>> = tiles.iter().enumerate().map(|(j, t)| flow(t, card_w(j) - 32.0 - side(j), tgap)).collect();
    let rows_h = |ci: usize, from: usize| -> f64 {
        let f = &flows[ci];
        if from >= f.len() { 0.0 } else { f[from..].iter().map(|r| r.1).sum::<f64>() + tgap * (f.len() - from - 1) as f64 }
    };
    // every box ends on one line: the tallest column sets it, up to the
    // bottom of the window; a box with more than fits scrolls
    const TOP_Y: f64 = 204.0;
    const LAST_Y: f64 = 948.0;
    let gap = 12.0;
    let natural = |ci: usize| -> f64 { head(ci) + rows_h(ci, 0) + tail(ci) };
    let least = |ci: usize| head(ci) + tail(ci) + flows[ci].first().map_or(0.0, |r| r.1);
    // the lower boxes (Cooling, SSD) share one height: the taller one's
    // (the wide Game settings box is left out of the columns: it sits at the
    // foot of the CPU and System columns, as tall as its boxes need)
    let pairs: Vec<Vec<usize>> = (0..4).map(|c| (0..cards.len()).filter(|&j| cards[j].0 == c && !wide(j)).collect()).collect();
    // the lower boxes (SSD, Game settings) share one height, so their top
    // lines meet: the taller one's
    // Cooling: locked to two rows of fans
    let is_cool = |j: usize| cards[j].1 == "COOLING";
    let cool_h = |c: usize| head(c) + tail(c) + 58.0 + tgap + 58.0
        + flows[c].iter().take(2).map(|r| (r.1 - 58.0).max(0.0)).sum::<f64>();
    // SSD, under CPU: as tall as its boxes, CPU the rest
    let is_ssd = |j: usize| cards[j].1 == "SSD";
    let lower = pairs.iter().filter(|p| p.len() >= 2 && !is_ssd(p[1]))
        .map(|p| if is_cool(p[1]) { cool_h(p[1]) } else { natural(p[1]).max(least(p[1])) }).fold(0.0, f64::max);
    let game_h = (0..cards.len()).find(|&j| wide(j)).map_or(0.0, |j| natural(j).max(lower));
    let lower = lower.max(game_h);
    let lower_of = |_j: usize| lower;
    // GPU and CPU hold the Game settings box at their foot
    let foot_of = |c: usize| match c { 1 | 2 if game_h > 0.0 => gap + game_h, _ => 0.0 };
    let col_need: Vec<f64> = pairs.iter().enumerate().map(|(c, p)| foot_of(c) + match p.len() {
        0 => 0.0,
        1 => natural(p[0]),
        _ => natural(p[0]) + gap + lower_of(p[1]),
    }).collect();
    // every box ends on the same line, at the window's bottom edge
    let _ = &col_need;
    let end_y = LAST_Y;
    // each box's height: a box alone in its column takes the whole column;
    // in a column of two (GPU over Cooling, CPU over SSD) the lower one is
    // only as tall as its readings need (the taller of the two lower boxes
    // sets both, so their tops line up) and the upper one gets the rest
    let mut heights = vec![0.0f64; cards.len()];
    let room = end_y - TOP_Y;
    for (j, h) in heights.iter_mut().enumerate() {
        // (never shorter than its name column: tick, two name lines, RESET ORDER)
        if wide(j) { *h = game_h.max(146.0).min(room); }
    }
    for (c, idx) in pairs.iter().enumerate() {
        let room = room - foot_of(c);
        match idx.len() {
            0 => {}
            1 => heights[idx[0]] = room.max(least(idx[0])),
            // CPU over SSD: SSD as tall as its boxes, CPU the rest
            _ if is_ssd(idx[1]) => {
                let low = natural(idx[1]).max(least(idx[1]));
                heights[idx[0]] = (room - gap - low).max(least(idx[0]));
                heights[idx[1]] = low;
            }
            _ => {
                let low = lower_of(idx[1]).min(room - gap - least(idx[0]));
                let top = (room - gap - low).max(least(idx[0]));
                heights[idx[0]] = top;
                heights[idx[1]] = (room - gap - top).max(least(idx[1]));
            }
        }
    }
    let mut col_y = [TOP_Y; 4];
    let mut firsts = *CARD_FIRST.lock().unwrap();
    let open = *DROP_OPEN.lock().unwrap();
    // where the open list hangs: under its tile, drawn last so it sits on top
    let mut drop_at: Option<(f64, f64, f64, f64, Row)> = None;
    let mut span_at: Option<(f64, f64, f64, f64)> = None;
    let _ = (&REVEAL, KEEP_IN_VIEW.lock().unwrap().take());
    let tune = crate::tuning::now();
    for (ci_card, (col, kind, name, detail, items)) in cards.iter().enumerate() {
        let ci = *col;
        let x = 32.0 + ci as f64 * (cw + 14.0);
        // the wide box starts under the longer of the two columns it spans
        let y = if wide(ci_card) { col_y[ci].max(col_y[ci + 1]) } else { col_y[ci] };
        let h = heights[ci_card];
        let hd = head(ci_card);
        let cw = card_w(ci_card);
        p.card(x, y, cw, h, CARD, LINE);
        p.fill(x, y, cw, 2.0, lime());
        if wide(ci_card) {
            // down the left: the name and what a click does
            p.fill(x + 16.0, y + 16.0, 40.0, 40.0, 0x161D26);
            p.outline(x + 16.0, y + 16.0, 40.0, 40.0, 2.0, lime());
            p.fill(x + 30.0, y + 30.0, 12.0, 12.0, lime());
            // Game settings is a beta: read from each game's own settings file,
            // and not every game is covered yet
            super::beta(p, x + 64.0, y + 28.0);
            // the name stacked under the tick, a word a line ("Game", then
            // "Settings"); no small label over it, which only said GAME again
            for (k, w) in name.split(' ').enumerate() {
                let mut c = w.chars();
                let word: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
                p.text(x + 16.0, y + 64.0 + k as f64 * 20.0, GS_SIDE - 16.0, 22.0, &word, Face::Bold, 16.0, TEXT, LEFT);
            }
            p.fill(x + 16.0 + GS_SIDE - 12.0, y + 12.0, 1.0, h - 24.0, LINE);
        } else if slim(ci_card) {
            // one line: the name, then what it is, kept clear of what sits at
            // the right of the line (RESET ORDER, the moving note, show ›)
            p.fill(x + 16.0, y + 14.0, 20.0, 20.0, 0x161D26);
            p.outline(x + 16.0, y + 14.0, 20.0, 20.0, 2.0, lime());
            p.fill(x + 23.0, y + 21.0, 6.0, 6.0, lime());
            let kw = p.width(kind, Face::Semi, 11.0) + 10.0;
            p.text(x + 46.0, y + 12.0, kw, 24.0, kind, Face::Semi, 11.0, MUTED, LEFT);
            let reserve = head_right_w(p, kind, &mv, st, hover, folded[ci_card.min(6)]);
            let room = (cw - 46.0 - kw - 16.0 - reserve - 10.0).max(30.0);
            let shown_name = fit_to(p, name, Face::Bold, 15.0, room);
            p.text(x + 46.0 + kw, y + 12.0, room, 24.0, &shown_name, Face::Bold, 15.0, TEXT, LEFT);
            let nw = p.width(&shown_name, Face::Bold, 15.0);
            let dw = room - nw - 10.0;
            if dw > 40.0 && shown_name == *name {
                let d = fit_to(p, detail, Face::Medium, 12.0, dw);
                p.text(x + 56.0 + kw + nw, y + 13.0, dw, 24.0, &d, Face::Medium, 12.0, MUTED, LEFT);
            }
            p.fill(x, y + hd - 10.0, cw, 1.0, LINE);
            if folded[ci_card.min(6)] {
                let t = "show \u{203a}";
                let tw = p.width(t, Face::Medium, 12.0) + 6.0;
                p.text(x + cw - 16.0 - tw, y + 13.0, tw, 22.0, t, Face::Medium, 12.0, lime(), RIGHT);
                p.hit(x + cw - 22.0 - tw, y + 8.0, tw + 10.0, 30.0, Act::ShowUnavail(kind));
            }
        } else {
        // the box beside the name: outlined in the maker's colour for the GPU
        // and CPU (never changes with the accent), else in the accent
        let brand = match *kind { "GPU" => crate::overlay::brand_bar(1), "CPU" => crate::overlay::brand_bar(2), _ => None };
        let bc = brand.unwrap_or(lime());
        p.fill(x + 16.0, y + 19.0, 40.0, 40.0, 0x161D26);
        p.outline(x + 16.0, y + 19.0, 40.0, 40.0, 2.0, bc);
        p.fill(x + 30.0, y + 33.0, 12.0, 12.0, bc);
        p.text(x + 68.0, y + 12.0, cw - 80.0, 16.0, kind, Face::Semi, 11.0, MUTED, LEFT);
        // the name kept clear of the buttons at the top right (RESET ORDER,
        // RESET FIGURES, the moving note): cut short with "…" if it would reach them
        // (the Frame card's RESET FIGURES and span sit on the line below, by
        // the description, so only RESET ORDER shares the name's line)
        let reserve = head_right_w(p, kind, &mv, st, hover, false);
        let name_room = (cw - 80.0 - if reserve > 0.0 { reserve - 12.0 } else { 0.0 }).max(60.0);
        let shown_name = fit_to(p, name, Face::Bold, 16.0, name_room);
        p.text(x + 68.0, y + 27.0, name_room, 22.0, &shown_name, Face::Bold, 16.0, TEXT, LEFT);
        // how it's tuned: a chip in line with the description for the GPU
        // ("16 GB · 360 W") and CPU ("8 cores, 16 threads"); RAM's on the
        // System card. A click opens App settings, Hardware
        let which = match *kind { "GPU" => 1, "CPU" => 2, "SYSTEM" => 3, _ => 0 };
        let part = card_part(&tune, which).filter(|pt| pt.kind != crate::tuning::Kind::NotRead);
        let chip_w = part.map_or(0.0, |pt| p.width(&pt.label(tune.profile), Face::Bold, 9.5) + 14.0);
        let mut dw = cw - 80.0;
        // the System card says it shorter to leave room for RAM's chip
        let detail: &str = if which == 3 && part.is_some() { "RAM, power, ping, time" } else { detail };
        if let Some(part) = part {
            // the System card's chip is RAM's: named before it
            let tag_w = if which == 3 { p.width("RAM", Face::Semi, 10.0) + 6.0 } else { 0.0 };
            let room = (cw - 80.0 - chip_w - tag_w - 10.0).max(40.0);
            let tw = p.width(detail, Face::Medium, 12.0).min(room);
            dw = tw + 2.0;
            let mut cx = x + 68.0 + tw + 10.0;
            if which == 3 {
                p.text(cx, y + 48.0, 40.0, 18.0, "RAM", Face::Semi, 10.0, FAINT, LEFT);
                cx += tag_w;
            }
            let w = tune_chip(p, cx, y + 48.0, part, tune.profile, 9.5);
            p.hit(cx, y + 48.0, w, 19.0, Act::OpenHardware);
        }
        if *kind == "FRAME" {
            // kept clear of RESET FIGURES and the span on the same line
            let grp = p.width("RESET 00:00", Face::Bold, 9.5).max(p.width("RESET FIGURES", Face::Bold, 9.5)) + 26.0 + 24.0 + 4.0 + span_btn_w(p) + 4.0;
            dw = dw.min(cw - 80.0 - grp - 10.0).max(40.0);
        }
        let detail_s = fit_to(p, detail, Face::Medium, 12.0, dw);
        p.text(x + 68.0, y + 48.0, dw, 18.0, &detail_s, Face::Medium, 12.0, MUTED, LEFT);
        p.fill(x, y + 76.0, cw, 1.0, LINE);
        }
        if folded[ci_card.min(6)] {
            let t = "show \u{203a}";
            let tw = p.width(t, Face::Medium, 12.0) + 6.0;
            p.text(x + cw - 16.0 - tw, y + 48.0, tw, 18.0, t, Face::Medium, 12.0, lime(), RIGHT);
            p.hit(x + cw - 22.0 - tw, y + 42.0, tw + 10.0, 28.0, Act::ShowUnavail(kind));
        }
        // no fans detected: say what can report them, and list nothing
        if items.is_empty() && *kind == "COOLING" {
            p.text(x + 20.0, y + hd, cw - 40.0, 20.0, "Your fans show once one of these shares them:",
                   Face::Medium, 12.0, MUTED, LEFT);
            p.text(x + 20.0, y + hd + 20.0, cw - 40.0, 20.0, "HWiNFO64 or AIDA64 (shared memory on),",
                   Face::Medium, 12.0, FAINT, LEFT);
            p.text(x + 20.0, y + hd + 38.0, cw - 40.0, 20.0, "or LibreHardwareMonitor (web server on).",
                   Face::Medium, 12.0, FAINT, LEFT);
        }
        // the rows of tiles that fit, from the scrolled-to one
        let fl = &flows[ci_card];
        let ts = &tiles[ci_card];
        let body = h - hd - tail(ci_card);
        let over = rows_h(ci_card, 0) > body + 0.5;
        let body = if over { body - 26.0 } else { body };
        // the last first row that still fills the box
        let mut last_first = 0;
        while last_first + 1 < fl.len() && rows_h(ci_card, last_first) > body + 0.5 {
            last_first += 1;
        }
        let first = firsts[ci_card.min(6)].min(last_first);
        firsts[ci_card.min(6)] = first;
        let mut shown = 0;
        let mut used = 0.0;
        for r in &fl[first..] {
            if shown > 0 && used + tgap + r.1 > body + 0.5 {
                break;
            }
            used += if shown > 0 { tgap } else { 0.0 } + r.1;
            shown += 1;
        }
        if over {
            p.wheel(x, y, cw, h, Act::CardScroll(ci_card as u8, 1), 60.0);
            p.scrollbar(x + cw - 7.0, y + hd - 10.0, body - 6.0, first, shown, fl.len());
        }
        let mut ty = y + hd;
        let moving = mv.as_ref().filter(|m| m.card == *kind);
        for (row, rh) in fl.iter().skip(first).take(shown) {
            let mut tx = x + 16.0 + side(ci_card);
            for &k in row {
                let t = &ts[k];
                let id = tile_id(t);
                rects.push(TileRect { card: *kind, id: id.clone(), x: tx, y: ty, w: t.w, h: *rh,
                                      px: (p.s(tx), p.s(ty), p.s(tx + t.w), p.s(ty + *rh)) });
                match moving {
                    // the box being moved: an empty dashed space where it was
                    Some(m) if m.id == id => dashed(p, tx, ty, t.w, *rh, 0x3A4654),
                    Some(_) => {
                        let _ = draw_tile(p, t, tx, ty, *rh, None);
                        // the places it can go
                        dashed(p, tx - 3.0, ty - 3.0, t.w + 6.0, *rh + 6.0, 0x6E8A2A);
                    }
                    None => {
                        if let Some(r) = draw_tile(p, t, tx, ty, *rh, open) {
                            drop_at = Some((tx, ty, t.w.max(220.0), *rh, r));
                        }
                        // just dropped here: a brief glow
                        if flash.as_ref().map_or(false, |f| f.0 == *kind && f.1 == id) {
                            p.outline(tx - 2.0, ty - 2.0, t.w + 4.0, *rh + 4.0, 2.0, lime());
                            p.fill_a(tx - 5.0, ty - 5.0, t.w + 10.0, *rh + 10.0, lime(), 0.10);
                        }
                    }
                }
                tx += t.w + tgap;
            }
            ty += rh + tgap;
        }
        card_rects.push((*kind, x, y, cw, h));
        // the card's header: how to move boxes, while moving, and putting the
        // order back
        let mut hx = x + cw - 16.0;
        if slim(ci_card) && folded[ci_card.min(6)] {
            hx -= p.width("show \u{203a}", Face::Medium, 12.0) + 6.0 + 10.0;
        }
        let has_order = st.tile_order.iter().any(|o| o.0 == *kind);
        if wide(ci_card) {
            // the wide box has no header row: these sit at the foot of its
            // name column
            let (lx, ly, lw) = (x + 16.0, y + h - 34.0, GS_SIDE - 28.0);
            if moving.is_some() {
                p.fill(lx, ly, lw, 22.0, lime());
                p.text(lx, ly, lw, 22.0, "ESC TO CANCEL", Face::Bold, 10.0, ink(), CENTRE);
            } else {
                // always in place: greyed while the boxes are in their own order
                if !has_order {
                    p.off = Some("Nothing to reset: these boxes are in their usual order".into());
                }
                p.button(lx, ly, lw, 22.0, "RESET ORDER", false, 9.5, Act::ResetOrder(*kind));
                p.off = None;
            }
        } else if moving.is_some() {
            let t = "DRAG TO MOVE \u{b7} ESC TO CANCEL";
            let w = p.width(t, Face::Bold, 10.0) + 16.0;
            p.fill(hx - w, y + 10.0, w, 20.0, lime());
            p.text(hx - w, y + 10.0, w, 20.0, t, Face::Bold, 10.0, ink(), CENTRE);
        } else {
            // the Frame card: start the figures again from now
            if *kind == "FRAME" {
                // on the description's line, at the right: the name's line keeps RESET ORDER
                let (mut hx, ry) = (x + cw - 16.0, y + 47.0);
                let fs = crate::frames::current(0.0).0;
                let at = fs.as_ref().and_then(|f| f.reset_at);
                let t = match at { Some(a) => format!("RESET {}", history::clock(a)), None => "RESET FIGURES".into() };
                let w = p.width(&t, Face::Bold, 9.5) + 26.0;
                // the span: how far back Average FPS and the lows reach (its list
                // also has RESET NOW); as wide as its longest name, so it never moves
                let sp_t = format!("{} \u{25bc}", span_short(st.low_span));
                let spw = span_btn_w(p);
                p.button(hx - spw, ry, spw, 20.0, &sp_t, open == Some("span") || st.low_span > 0, 9.5, Act::Drop("span"));
                span_at = Some((hx - spw, ry, spw, 20.0));
                hx -= spw + 4.0;
                if fs.is_some() {
                    // after a reset: a small × beside it goes back to the whole session
                    if at.is_some() {
                        let xw = 20.0;
                        p.button(hx - xw, ry, xw, 20.0, "\u{d7}", false, 11.0, Act::ClearReset);
                        p.border(hx - xw, ry, xw, 20.0, lime());
                        hx -= xw + 4.0;
                    }
                    p.button(hx - w, ry, w, 20.0, &t, false, 9.5, Act::ResetFigures);
                    if at.is_some() {
                        p.border(hx - w, ry, w, 20.0, lime());
                    }
                } else {
                    p.off = Some("Start a game first: there are no figures to reset yet".into());
                    p.button(hx - w, ry, w, 20.0, &t, false, 9.5, Act::ResetFigures);
                    p.off = None;
                }
            }
            {
                // always in place: greyed while the boxes are in their own order
                let t = "RESET ORDER";
                let w = p.width(t, Face::Bold, 9.5) + 14.0;
                if !has_order {
                    p.off = Some("Nothing to reset: these boxes are in their usual order".into());
                }
                p.button(hx - w, y + 10.0, w, 20.0, t, false, 9.5, Act::ResetOrder(*kind));
                p.off = None;
                hx -= w + 10.0;
            }
            if !st.moved_tile && hover == Some(*kind) {
                let t = "and hold to move";
                let tw = p.width(t, Face::Medium, 11.0);
                p.text(hx - tw, y + 10.0, tw + 2.0, 20.0, t, Face::Medium, 11.0, MUTED, LEFT);
                let k = "RIGHT CLICK";
                let kw = p.width(k, Face::Bold, 9.5) + 10.0;
                p.border(hx - tw - 6.0 - kw, y + 12.0, kw, 16.0, LINE2);
                p.text(hx - tw - 6.0 - kw, y + 12.0, kw, 16.0, k, Face::Bold, 9.5, lime(), CENTRE);
            }
        }
        if over {
            // what's out of sight, so readings below the fold aren't missed
            let below: usize = fl.iter().skip(first + shown).map(|r| r.0.len()).sum();
            let above: usize = fl.iter().take(first).map(|r| r.0.len()).sum();
            let fy = y + h - 30.0;
            p.fill(x + 16.0, fy, cw - 32.0, 1.0, LINE3);
            let (t, d) = if below > 0 {
                (format!("{below} MORE BELOW \u{b7} SCROLL OR CLICK"), 1)
            } else {
                (format!("{above} MORE ABOVE \u{b7} SCROLL OR CLICK"), -(first as i32))
            };
            p.text(x + 16.0, fy + 2.0, cw - 32.0, 24.0, &t, Face::Semi, 10.5, if below > 0 { lime() } else { MUTED }, CENTRE);
            p.hit(x + 10.0, fy, cw - 20.0, 26.0, Act::CardScroll(ci_card as u8, d));
        }
        col_y[ci] = y + h + gap;
        if wide(ci_card) { col_y[ci + 1] = col_y[ci]; }
    }
    // moving a box: the other cards fade, a bar shows where it will land, and
    // the box follows the mouse, lifted
    if let Some(m) = &mv {
        for (k, x, y, w, h) in &card_rects {
            if *k != m.card {
                p.fill_a(*x, *y, *w, *h, 0x07090C, 0.62);
            }
        }
        let mine: Vec<&TileRect> = rects.iter().filter(|r| r.card == m.card).collect();
        // keeping the still picture: what moves (the landing bar and the box
        // held) is drawn over it on each move instead, not the whole tab
        if MOVE_MODE.load(std::sync::atomic::Ordering::Relaxed) == 1 {
            let held = mine.iter().find(|r| r.id == m.id).and_then(|r| {
                tiles.iter().flatten().find(|t| tile_id(t) == m.id).map(|t| (t.clone(), r.w, r.h))
            });
            *HELD.lock().unwrap() = held.map(|(t, w, h)| Held { tile: t, w, h, boxes: mine.iter().map(|r| (r.x, r.y, r.w, r.h)).collect() });
        } else if let Some(to) = m.to {
            let (bx, by, bh) = match mine.get(to) {
                Some(r) => (r.x - 6.0, r.y, r.h),
                None => mine.last().map_or((0.0, 0.0, 0.0), |r| (r.x + r.w + 2.0, r.y, r.h)),
            };
            if bh > 0.0 {
                p.fill(bx, by - 2.0, 4.0, bh + 4.0, lime());
            }
        }
        if MOVE_MODE.load(std::sync::atomic::Ordering::Relaxed) == 1 {
            // (drawn over the kept picture)
        } else if let Some(r) = mine.iter().find(|r| r.id == m.id) {
            let (mx, my) = (m.mx as f64 / p.k, m.my as f64 / p.k);
            let (hx, hy) = (mx - m.gx, my - m.gy);
            if let Some(t) = tiles.iter().flatten().find(|t| tile_id(t) == m.id) {
                p.fill_a(hx + 6.0, hy + 10.0, r.w, r.h, 0x000000, 0.55);
                let _ = draw_tile(p, t, hx, hy, r.h, None);
                p.outline(hx - 1.0, hy - 1.0, r.w + 2.0, r.h + 2.0, 2.0, lime());
                p.fill_a(hx - 5.0, hy - 5.0, r.w + 10.0, r.h + 10.0, lime(), 0.08);
            }
        }
    }
    *TILE_RECTS.lock().unwrap() = rects;
    // the open list, on top of everything: a click anywhere else closes it
    match (open, span_at) {
        (Some("span"), Some((sx, sy, sw, sh))) => {
            let dw = 300.0;
            draw_entries(p, st, sx + sw - dw, sy, dw, sh, &span_entries(st));
        }
        _ => {}
    }
    match drop_at {
        _ if open == Some("span") && span_at.is_some() => {}
        Some((dx, ry, dw, rh, r)) => draw_drop(p, st, dx, ry, match r {
            Row::Gs(_) => dw.max(340.0),
            // the frame time box with the pacing score on: room for its notes
            Row::M(i) if METRICS[i].key == "ft" && st.ftg_on && st.ft_view == 1 => dw.max(430.0),
            _ => dw,
        }, rh, &r, ed),
        None if open.is_some() => *DROP_OPEN.lock().unwrap() = None,
        None => {}
    }
    *CARD_FIRST.lock().unwrap() = firsts;
    let _ = &np;
}

// ---- moving boxes (right click and hold) --------------------------------------

/// Moving a box smoothly: 0 drawn as usual, 1 drawing the tab to keep as a
/// still picture (without what moves).
pub(super) static MOVE_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// The box held and its card's boxes (tab units), for drawing over the picture.
pub(super) struct Held {
    tile: Tile,
    w: f64,
    h: f64,
    boxes: Vec<(f64, f64, f64, f64)>,
}
static HELD: Mutex<Option<Held>> = Mutex::new(None);
/// The still picture of the tab while a box is moved, and the areas drawn
/// over it last time (window pixels).
static MOVE_BACK: Mutex<Option<(i32, i32, Vec<u32>)>> = Mutex::new(None);
static MOVE_DIRTY: Mutex<Vec<(i32, i32, i32, i32)>> = Mutex::new(Vec::new());

/// Keep the tab just drawn (without what moves) as the still picture.
pub(super) fn keep_move_back(cv: &Canvas) {
    *MOVE_BACK.lock().unwrap() = Some((cv.w, cv.h, cv.px.clone()));
    MOVE_DIRTY.lock().unwrap().clear();
}

/// The move is over: forget the still picture.
pub(super) fn drop_move_back() {
    if MOVE_BACK.lock().unwrap().take().is_some() {
        MOVE_DIRTY.lock().unwrap().clear();
        *HELD.lock().unwrap() = None;
    }
}

/// Mid-move: put back only where things were drawn last time, then draw the
/// landing bar and the box held over the still picture. False: no picture
/// kept yet (or the window changed size), so the tab is drawn in full.
pub(super) fn paint_move(cv: &mut Canvas, k: f64, fresh: bool) -> bool {
    let g = MOVE_BACK.lock().unwrap();
    let Some((w, h, px)) = g.as_ref() else { return false };
    if *w != cv.w || *h != cv.h || px.len() != cv.px.len() {
        return false;
    }
    let mut d = MOVE_DIRTY.lock().unwrap();
    if fresh {
        cv.px.copy_from_slice(px);
    } else {
        for &(x, y, rw, rh) in d.iter() {
            let (x0, x1) = (x.max(0), (x + rw).min(*w));
            if x1 <= x0 {
                continue;
            }
            for yy in y.max(0)..(y + rh).min(*h) {
                let a = (yy * w + x0) as usize;
                let b = (yy * w + x1) as usize;
                cv.px[a..b].copy_from_slice(&px[a..b]);
            }
        }
    }
    d.clear();
    drop(g);
    let held = HELD.lock().unwrap();
    let Some(hd) = held.as_ref() else { return true };
    let Some(m) = MOVE.lock().unwrap().clone() else { return true };
    let mut none = Vec::new();
    let mut p = P { cv, k, hits: &mut none, maxy: 0.0, off: None };
    let mut mark = |x: f64, y: f64, w: f64, h: f64| {
        d.push((((x - 4.0) * k).floor() as i32, ((y - 4.0) * k).floor() as i32, ((w + 8.0) * k).ceil() as i32, ((h + 8.0) * k).ceil() as i32));
    };
    if let Some(to) = m.to {
        let (bx, by, bh) = match hd.boxes.get(to) {
            Some(r) => (r.0 - 6.0, r.1, r.3),
            None => hd.boxes.last().map_or((0.0, 0.0, 0.0), |r| (r.0 + r.2 + 2.0, r.1, r.3)),
        };
        if bh > 0.0 {
            p.fill(bx, by - 2.0, 4.0, bh + 4.0, lime());
            mark(bx, by - 2.0, 4.0, bh + 4.0);
        }
    }
    let (mx, my) = (m.mx as f64 / k, m.my as f64 / k);
    let (hx, hy) = (mx - m.gx, my - m.gy);
    p.fill_a(hx + 6.0, hy + 10.0, hd.w, hd.h, 0x000000, 0.55);
    let _ = draw_tile(&mut p, &hd.tile, hx, hy, hd.h, None);
    p.outline(hx - 1.0, hy - 1.0, hd.w + 2.0, hd.h + 2.0, 2.0, lime());
    p.fill_a(hx - 5.0, hy - 5.0, hd.w + 10.0, hd.h + 10.0, lime(), 0.08);
    mark(hx - 5.0, hy - 5.0, hd.w + 16.0, hd.h + 20.0);
    true
}

/// A box as drawn: its card, id, place (window units) and pixels (for the mouse).
#[derive(Clone)]
pub(super) struct TileRect {
    pub card: &'static str,
    pub id: String,
    pub x: f64, pub y: f64, pub w: f64, pub h: f64,
    pub px: (i32, i32, i32, i32),
}

/// A box being moved: its card and id, where it was picked up within the box
/// (window units), the mouse now (pixels) and where it would land.
#[derive(Clone)]
pub(super) struct Move {
    pub card: &'static str,
    pub id: String,
    pub gx: f64, pub gy: f64,
    pub mx: i32, pub my: i32,
    pub to: Option<usize>,
}

pub(super) static TILE_RECTS: Mutex<Vec<TileRect>> = Mutex::new(Vec::new());
pub(super) static MOVE: Mutex<Option<Move>> = Mutex::new(None);
/// The card the mouse is over (for the "right click and hold" note).
pub(super) static HOVER_CARD: Mutex<Option<&'static str>> = Mutex::new(None);
/// The box just dropped, to glow briefly: (card, id, when).
pub(super) static FLASH: Mutex<Option<(&'static str, String, std::time::Instant)>> = Mutex::new(None);

/// A box's id: its reading, or its name (GPU TEMPS, THREAD PANEL).
fn tile_id(t: &Tile) -> String {
    // (the LOWS box's name carries the span picked: its id never does)
    t.key.map_or_else(|| t.name.split(" \u{b7} ").next().unwrap_or(&t.name).to_string(), |k| k.to_string())
}

/// A card's boxes in the order you moved them to; boxes not in that order
/// (a reading ticked since, say) stay after the box they follow.
fn ordered(tiles: Vec<Tile>, st: &Settings, card: &str) -> Vec<Tile> {
    let Some((_, order)) = st.tile_order.iter().find(|o| o.0 == card) else { return tiles };
    let ids: Vec<String> = tiles.iter().map(tile_id).collect();
    let mut out: Vec<usize> = order.iter().filter_map(|o| ids.iter().position(|i| i == o)).collect();
    for k in 0..tiles.len() {
        if out.contains(&k) {
            continue;
        }
        let at = (0..k).rev().find_map(|j| out.iter().position(|&x| x == j)).map_or(0, |p| p + 1);
        out.insert(at, k);
    }
    let mut slots: Vec<Option<Tile>> = tiles.into_iter().map(Some).collect();
    out.into_iter().filter_map(|k| slots[k].take()).collect()
}

/// A text cut to fit a width, with "…" when it's cut.
fn fit_to(p: &mut P, t: &str, face: Face, px: f64, w: f64) -> String {
    if p.width(t, face, px) <= w {
        return t.to_string();
    }
    let mut s: String = t.to_string();
    while !s.is_empty() {
        s.pop();
        let c = format!("{}\u{2026}", s.trim_end());
        if p.width(&c, face, px) <= w {
            return c;
        }
    }
    String::new()
}

/// How much of a card's header line, from the right, its buttons and notes
/// take (as drawn below the boxes): the name is kept clear of it.
fn head_right_w(p: &mut P, kind: &str, mv: &Option<Move>, st: &Settings, hover: Option<&'static str>, folded: bool) -> f64 {
    let mut w = 0.0;
    if folded {
        w += p.width("show \u{203a}", Face::Medium, 12.0) + 6.0 + 10.0;
    }
    if mv.as_ref().map_or(false, |m| m.card == kind) {
        return w + p.width("DRAG TO MOVE \u{b7} ESC TO CANCEL", Face::Bold, 10.0) + 16.0;
    }
    // RESET ORDER is always there (greyed when there's nothing to reset)
    w += p.width("RESET ORDER", Face::Bold, 9.5) + 14.0 + 10.0;

    if !st.moved_tile && hover == Some(kind) {
        w += p.width("and hold to move", Face::Medium, 11.0) + 6.0 + p.width("RIGHT CLICK", Face::Bold, 9.5) + 10.0;
    }
    w
}

/// A dashed outline.
fn dashed(p: &mut P, x: f64, y: f64, w: f64, h: f64, rgb: u32) {
    let (d, g): (f64, f64) = (6.0, 4.0);
    let mut t = 0.0;
    while t < w {
        let l = d.min(w - t);
        p.fill(x + t, y, l, 1.0, rgb);
        p.fill(x + t, y + h - 1.0, l, 1.0, rgb);
        t += d + g;
    }
    let mut t = 0.0;
    while t < h {
        let l = d.min(h - t);
        p.fill(x, y + t, 1.0, l, rgb);
        p.fill(x + w - 1.0, y + t, 1.0, l, rgb);
        t += d + g;
    }
}

/// Right button down on a box (Sensors): pick it up. True when one was.
pub(super) fn move_start(mx: i32, my: i32, k: f64) -> bool {
    let rects = TILE_RECTS.lock().unwrap().clone();
    let Some(r) = rects.iter().find(|r| mx >= r.px.0 && mx < r.px.2 && my >= r.px.1 && my < r.px.3) else { return false };
    let at = rects.iter().filter(|x| x.card == r.card).position(|x| x.id == r.id);
    *MOVE.lock().unwrap() = Some(Move { card: r.card, id: r.id.clone(), gx: mx as f64 / k - r.x, gy: my as f64 / k - r.y, mx, my, to: at });
    *DROP_OPEN.lock().unwrap() = None;
    true
}

/// The mouse moved while a box is held: where it would land (None: outside
/// its card, so letting go puts it back).
pub(super) fn move_to(mx: i32, my: i32) {
    let rects = TILE_RECTS.lock().unwrap().clone();
    let mut g = MOVE.lock().unwrap();
    let Some(m) = g.as_mut() else { return };
    m.mx = mx;
    m.my = my;
    let mine: Vec<&TileRect> = rects.iter().filter(|r| r.card == m.card).collect();
    // inside a box: before or after it by which half; else the nearest box in
    // the same row (or after the last), but only within the card
    let (l, t, r, b) = mine.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |a, x| (a.0.min(x.px.0), a.1.min(x.px.1), a.2.max(x.px.2), a.3.max(x.px.3)));
    // a wide margin round the card still counts, so a drop near it lands
    let slack = ((r - l).max(b - t) / 6).max(90);
    if mx < l - slack || mx > r + slack || my < t - slack || my > b + slack {
        m.to = None;
        return;
    }
    // the nearest row of boxes (the gap between rows counts for the closer
    // one), then before or after a box by which half of it the mouse is over
    let dist = |x: &TileRect| if my < x.px.1 { x.px.1 - my } else if my >= x.px.3 { my - x.px.3 + 1 } else { 0 };
    let Some(near) = mine.iter().map(|x| dist(x)).min() else { m.to = Some(0); return };
    let top = mine.iter().filter(|x| dist(x) == near).map(|x| x.px.1).min().unwrap_or(0);
    let row: Vec<(usize, &&TileRect)> = mine.iter().enumerate().filter(|(_, x)| (x.px.1 - top).abs() < 8).collect();
    m.to = Some(match row.iter().find(|(_, x)| mx < (x.px.0 + x.px.2) / 2) {
        Some((i, _)) => *i,
        None => row.last().map_or(mine.len(), |(i, _)| i + 1),
    });
}

/// Right button up: drop the box where it would land (saved for this card),
/// or put it back.
pub(super) fn move_end(cancel: bool) {
    let Some(m) = MOVE.lock().unwrap().take() else { return };
    let Some(to) = m.to.filter(|_| !cancel) else { return };
    let ids: Vec<String> = TILE_RECTS.lock().unwrap().iter().filter(|r| r.card == m.card).map(|r| r.id.clone()).collect();
    let Some(from) = ids.iter().position(|i| *i == m.id) else { return };
    if to == from || to == from + 1 {
        return;
    }
    let mut ids = ids;
    let it = ids.remove(from);
    ids.insert(if to > from { to - 1 } else { to }, it);
    // boxes scrolled out of sight keep their places after the ones shown
    let card = m.card;
    settings::update(|s| {
        let old = s.tile_order.iter().find(|o| o.0 == card).map(|o| o.1.clone()).unwrap_or_default();
        let mut o = ids.clone();
        o.extend(old.into_iter().filter(|x| !ids.contains(x)));
        s.tile_order.retain(|x| x.0 != card);
        s.tile_order.push((card.to_string(), o));
        s.moved_tile = true;
    });
    *FLASH.lock().unwrap() = Some((card, m.id, std::time::Instant::now()));
}

/// The card under the mouse, for the note on how to move boxes.
pub(super) fn hover_at(mx: i32, my: i32) -> bool {
    let rects = TILE_RECTS.lock().unwrap();
    let now = rects.iter().find(|r| mx >= r.px.0 && mx < r.px.2 && my >= r.px.1 && my < r.px.3).map(|r| r.card);
    let mut g = HOVER_CARD.lock().unwrap();
    if *g != now {
        *g = now;
        return true;
    }
    false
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
    /// the frame pacing panel's switch
    Pace,
    /// a Game settings box (GS_IDS)
    Gs(u8),
}

/// How wide the name column down the left of the Game settings box is.
const GS_SIDE: f64 = 112.0;


/// The Game settings boxes: resolution, upscaler, preset, frame generation,
/// V-Sync, low latency.
pub(super) const GS_IDS: [&str; 7] = ["gs_res", "gs_up", "gs_preset", "gs_fg", "gs_vsync", "gs_lat", "gs_rt"];
const GS_NAMES: [&str; 7] = ["RESOLUTION", "UPSCALER", "PRESET", "FRAME GEN", "V-SYNC", "LOW LATENCY", "RAY TRACING"];
pub(super) const GS_COLOUR: u32 = 0x4FC3F7;

/// Versions of one reading that share a row: (id, row name, its readings with
/// their short labels for the cells).
pub(super) const GROUPS: &[(&str, &str, &[(&str, &str)])] = &[
    ("lows", "Lows", &[("low1", "1%"), ("low01", "0.1%")]),
    ("gtemp", "Temperatures", &[("gpu_t", "CORE"), ("gpu_hot", "HOTSPOT"), ("gpu_mem", "MEMORY"), ("gpu_hi", "HIGHEST")]),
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
    fn on(&self, st: &Settings) -> bool {
        match self {
            Row::M(i) => st.on[*i],
            Row::G(g) => members(g).iter().any(|&i| st.on[i]),
            Row::Pace => st.pace_on,
            Row::Gs(n) => st.gs_on[(*n as usize).min(6)],
        }
    }
    fn act(&self) -> Act {
        match self {
            Row::M(i) => Act::Metric(*i),
            Row::G(g) => Act::GroupTick(g),
            Row::Pace => Act::PaceOn,
            Row::Gs(n) => Act::GsTick(*n),
        }
    }
    fn id(&self) -> &'static str {
        match self {
            Row::M(i) => METRICS[*i].key,
            Row::G(g) => g,
            Row::Pace => "pace",
            Row::Gs(n) => GS_IDS[(*n as usize).min(6)],
        }
    }
}


/// One line in a list of options.
#[derive(Clone)]
pub(super) enum Entry {
    /// a reading of a group: (name, reading)
    Member(&'static str, usize),
    /// a tick box: (name, short, ticked, what it does)
    Opt(&'static str, &'static str, bool, Act),
    /// one of a few: (name, short, chosen, what it does)
    Radio(&'static str, &'static str, bool, Act),
    Head(&'static str),
    Line,
    Note(String),
    /// a link: (text, what it does)
    Link(&'static str, Act),
    /// one of a few, its name made now: (name, chosen, what it does)
    Pick(String, bool, Act),
    /// a heading made now
    HeadS(String),
}

/// The Game settings lists: the upscaler and its modes (with the resolution
/// each renders at), and the preset. Typed values show as they're typed.
fn gs_entries(n: u8, ed: &Editing) -> Vec<Entry> {
    use crate::gamesettings as gs;
    use Entry::*;
    let now = gs::now();
    if !now.game {
        return vec![Note("Start a game: picks are kept for each game".into())];
    }
    let (p, yours) = gs::pick(&now.key, &now.exe);
    let mut v = Vec::new();
    if n == 1 {
        v.push(Head("UPSCALER"));
        for (i, m) in gs::MAKERS.iter().enumerate() {
            v.push(Pick(m.to_string(), p.maker == i as u8, Act::GsMaker(i as u8)));
        }
        if p.maker > 0 {
            v.push(Line);
            v.push(HeadS(match now.out {
                Some((w, h)) => format!("MODE \u{b7} RENDER RESOLUTION AT {w} \u{d7} {h}"),
                None => "MODE".into(),
            }));
            for (i, (nm, share)) in gs::modes(p.maker).iter().enumerate() {
                let res = now.out.map(|o| gs::render(o, *share)).map_or(String::new(), |(w, h)| format!(" \u{b7} ~{w} \u{d7} {h}"));
                v.push(Pick(format!("{} \u{b7} {}{res}", gs::short(nm), gs::pct_text(*share)), p.mode == i as i32, Act::GsMode(i as i32)));
            }
            let typed = match ed { Editing::GsCustom(t) => Some(format!("{t}|")), _ => None };
            let cur = typed.unwrap_or_else(|| if p.custom >= 20.0 { gs::pct_text(p.custom / 100.0) } else { "type a %".into() });
            v.push(Pick(format!("Custom \u{b7} {cur}"), p.mode == gs::CUSTOM, Act::EditGsCustom));
            if now.up_from == "NVIDIA app override" {
                v.push(Note(format!("NVIDIA app override in use: {}", gs::short(&now.mode.clone().unwrap_or_default()))));
            } else if !yours && p.mode >= 0 {
                v.push(Note("Suggested by the game's settings file: your pick always wins".into()));
            } else {
                v.push(Note("Custom: games with a scale slider or dynamic resolution".into()));
            }
            v.push(Note("~ sizes: worked out from each mode's scale, not measured".into()));
        }
    } else if n == 2 {
        v.push(Head("PRESET"));
        for (i, nm) in gs::PRESETS.iter().enumerate() {
            v.push(Pick(nm.to_string(), p.preset == i as i32, Act::GsPreset(i as i32)));
        }
        v.push(Pick("Not set".into(), p.preset < 0, Act::GsPreset(-1)));
        v.push(Line);
        let typed = match ed { Editing::GsName(t) => Some(format!("{t}|")), _ => None };
        let cur = typed.unwrap_or_else(|| if p.name.is_empty() { "none (type one)".into() } else { p.name.clone() });
        v.push(Pick(format!("Game's own name \u{b7} {cur}"), !p.name.is_empty(), Act::EditGsName));
        if let Some(q) = &now.file_quality {
            v.push(Note(format!("The game's settings file says {q}")));
        } else {
            v.push(Note("Your pick tags this game's sessions in History too".into()));
        }
    } else if n == 6 {
        v.push(Head("RAY TRACING"));
        let always = gs::always_on(&p, &now.exe);
        for (i, nm) in gs::RT_NAMES.iter().enumerate() {
            if i == 0 && always {
                // the off rule: a game that always uses ray tracing can't be Off
                v.push(Note("Off: can't be off in this game".into()));
                continue;
            }
            v.push(Pick(nm.to_string(), yours && p.rt == i as i32, Act::GsRt(i as i32)));
        }
        v.push(Pick("Not set (follow the settings file)".into(), !yours || p.rt < 0, Act::GsRt(-1)));
        v.push(Line);
        v.push(Pick("Always on in this game".into(), always, Act::GsAlways));
        if always && p.always == 0 {
            v.push(Note("On FrameLens's always on list: untick if that's wrong".into()));
        }
        v.push(Note(match &now.file_rt {
            Some(f) => format!("The game's settings file says {f}"),
            None => "Not in this game's settings file: pick it here".into(),
        }));
    }
    if now.file_old && matches!(n, 1 | 2 | 6) {
        v.push(Note("The game's settings file is from older hardware: start the game once to update it".into()));
    }
    v
}

/// What's in a row's list of options (empty: it has none, so no button).
/// The frame time box's VIEW button: the view in use, or VIEW when off.
const FT_VIEW_LABELS: [&str; 3] = ["VIEW", "SCORE", "DETAIL"];
fn ft_view_label(st: &Settings) -> &'static str {
    if st.ftg_on { FT_VIEW_LABELS[st.ft_view.clamp(0, 2) as usize] } else { "VIEW" }
}
/// Where the pacing score's sources are listed.
const SCORE_PAGE: &str = "https://nyessien.github.io/FrameLensFPS/faq.html#pacing-score";

fn entries_of(st: &Settings, r: &Row) -> Vec<Entry> {
    entries_of_inner(st, r)
}

fn entries_of_inner(st: &Settings, r: &Row) -> Vec<Entry> {
    use Entry::*;
    let mi = |k: &str| settings::metric(k);
    match r {
        Row::M(i) => match METRICS[*i].key {
            "fps" => vec![Head("SHOW \u{b7} PICK ANY"), Opt("Tech tag", "TAG", st.fg_tag, Act::FgTag), Opt("Real FPS", "REAL", st.real_fps, Act::RealFps)],
            "ft" => {
                let status = crate::overlay::ftg_status(st);
                let note = if status.contains("not") || status.contains("start") { format!("Graph: {status}") } else { format!("Graph: {status} \u{b7} placed on the Place tab") };
                let mut v = vec![Head("SHOW AS \u{b7} NUMBER, AND GRAPH OR VIEW"), Opt("Number", "NUMBER", st.ft_number, Act::FtNumber),
                     Opt("Graph", "GRAPH", st.ftg_on && st.ft_view == 0, Act::FtgOn),
                     Opt("Detail, then pacing score (click again for off)", ft_view_label(st), st.ftg_on && st.ft_view > 0, Act::FtView), Note(note)];
                if st.ftg_on && st.ft_view == 2 {
                    v.extend([Head("WHAT DETAIL ADDS"),
                              Note("Dashed line: your screen's refresh. Under it, a frame every refresh".into()),
                              Note("Amber: uneven stretches (the pacing score's rule) \u{b7} red: stutters".into()),
                              Note("Faint line, with frame generation on: the game's real frames".into())]);
                }
                if st.ftg_on && st.ft_view != 1 {
                    v.extend([Head("TOP OF THE GRAPH \u{b7} PICK ONE"),
                              Radio("Fits the frames", "AUTO", st.ft_cap == 0, Act::FtCap(0)),
                              Radio("20 ms", "20 MS", st.ft_cap == 20, Act::FtCap(20)),
                              Radio("33 ms (30 FPS)", "33 MS", st.ft_cap == 33, Act::FtCap(33)),
                              Radio("50 ms", "50 MS", st.ft_cap == 50, Act::FtCap(50)),
                              Radio("100 ms", "100 MS", st.ft_cap == 100, Act::FtCap(100)),
                              Note("Spikes over the top are cut off with a red notch; max shows the real frame".into())]);
                }
                if st.ftg_on && st.ft_view == 1 {
                    v.extend([Head("HOW THE SCORE IS JUDGED"),
                              Note("PACE: how smooth it looks, not how well you'll play".into()),
                              Note("Slowest 5% of frames against the average; within 4 ms is even".into()),
                              Note("A big hitch makes it CHOPPY straight away".into()),
                              Note("SPEED: under 60 FPS slow, 60 to 90 OK, 90 to 144 good, 144+ fluid".into()),
                              Note("INPUT: with frame generation, a warning over 60 ms latency".into()),
                              Note("(or under 40 real FPS when latency isn't measured)".into()),
                              Note("Cut-offs set from published studies; not tested as a score".into())]);
                }
                // (always there, so the box keeps its arrow and its width)
                v.push(Link("How the pacing score works \u{b7} the studies \u{203a}", Act::OpenUrl(SCORE_PAGE.into())));
                v
            }
            "lat" => vec![Head("FROM \u{b7} PICK ONE"),
                          Radio("Auto (Reflex or Intel XeLL when the game has it)", "AUTO", st.lat_from == 0, Act::LatFrom(0)),
                          Radio("Reflex or Intel XeLL (measured)", "MEASURED", st.lat_from == 1, Act::LatFrom(1)),
                          Radio("PresentMon", "PRESENTMON", st.lat_from == 2, Act::LatFrom(2)),
                          Line, Opt("Show what frame generation adds, in front of the latency (+24 ms)", "FG ADDED", st.fg_added, Act::FgAdded),
                          Opt("Show what's lowering it, after the figure (REFLEX \u{b7} XELL \u{b7} AL2)", "TAG", st.lat_tag, Act::LatTag)],
            "anim" => vec![Head("SHOW AS"), Opt("Real", "REAL", st.anim_real, Act::AnimAs(false)), Opt("Average", "AVG", st.anim_avg, Act::AnimAs(true))],
            "vram" => vec![Head("SHOW AS \u{b7} PICK ONE OR BOTH"), Opt("GB", "GB", st.vram_gb, Act::ShowAs(2)), Opt("Percent", "%", st.vram_pct, Act::ShowAs(3))],
            "self" => vec![Head("SHOW AS \u{b7} PICK ONE OR BOTH"), Opt("Memory (MB)", "MB", st.self_mb, Act::ShowAs(8)), Opt("CPU %", "CPU %", st.self_cpu, Act::ShowAs(9))],
            "ping" => vec![Head("PING \u{b7} PICK ONE"),
                           Radio("Auto", "AUTO", st.ping_to == 0, Act::PingTo(0)),
                           Radio("Your router", "ROUTER", st.ping_to == 1, Act::PingTo(1)),
                           Radio("1.1.1.1", "1.1.1.1", st.ping_to == 2, Act::PingTo(2)),
                           Line, Opt("Only while the game is online", "ONLINE ONLY", st.ping_online, Act::PingOnline)],
            _ => vec![],
        },
        Row::G(g) => {
            let name = group(g).map_or("", |x| x.1);
            let mut v = match *g {
                "lows" => vec![Head("PICK ANY"), Member("1% low", mi("low1")), Member("0.1% low", mi("low01"))],
                "gtemp" => vec![Head("PICK ANY"), Member("Core", mi("gpu_t")), Member("Hotspot", mi("gpu_hot")), Member("Memory", mi("gpu_mem")),
                                Member("Highest (the hottest now)", mi("gpu_hi"))],
                "gpwr" => vec![Head("PICK ANY"), Member("Power draw", mi("gpu_pwr")), Member("Power cable", mi("pin16v"))],
                "gclk" => vec![Head("PICK ANY"), Member("GPU clock", mi("gpu_clk")), Member("Memory clock", mi("mem_clk")),
                               Line, Opt("Show why it drops (HOT \u{b7} PWR \u{b7} LIM)", "WHY", st.clk_why, Act::ClkWhy)],
                "cpu" => vec![Head("SHOW"), Member("Utilisation", mi("cpu")), Member("Busiest thread", mi("cpu_max")), Member("Clock", mi("cpu_clk")),
                              Line, Head("UTILISATION AS"), Radio("Percent", "%", !st.cpu_threads, Act::CpuAs(false)), Radio("Each thread (small bars)", "THREADS", st.cpu_threads, Act::CpuAs(true)),
                              Head("CLOCK AS"), Opt("Fastest core", "FASTEST", st.clk_fast, Act::ShowAs(6)), Opt("Average", "AVG", st.clk_avg, Act::ShowAs(7))],
                "ram" => vec![Head("IN USE \u{b7} PICK ONE OR BOTH"), Member("In use", mi("ram")), Opt("    as GB", "GB", st.ram_gb, Act::ShowAs(4)), Opt("    as percent", "%", st.ram_pct, Act::ShowAs(5)),
                              Line, Head("ALSO SHOW"), Member("Temperature", mi("ram_t")), Member("Read speed", mi("ram_rd")), Member("Write speed", mi("ram_wr"))],
                "sspeed" => vec![Head("PICK ANY"), Member("Read", mi("ssd_r")), Member("Write", mi("ssd_w")), Member("Active", mi("ssd_act"))],
                _ => vec![],
            };
            v.push(Note(format!("{name}'s tick turns all of these on or off")));
            v
        }
        // how much it shows: picked from its button, so the box never grows a line
        Row::Gs(_) => Vec::new(),
        Row::Pace => vec![Head("SHOWS THE LAST \u{b7} PICK ONE"),
                          Radio("1 minute", "1 MIN", st.pace_mins == 1, Act::PaceMins(1)),
                          Radio("2 minutes", "2 MIN", st.pace_mins == 2, Act::PaceMins(2)),
                          Radio("5 minutes", "5 MIN", st.pace_mins == 5, Act::PaceMins(5))],
    }
}








/// The open list of options, hanging under its row (or over it when there's
/// no room below), on top of the cards.
fn draw_drop(p: &mut P, st: &Settings, dx: f64, ry: f64, dw: f64, rh: f64, r: &Row, ed: &Editing) {
    let entries = match r { Row::Gs(n) => gs_entries(*n, ed), _ => entries_of(st, r) };
    draw_entries(p, st, dx, ry, dw, rh, &entries);
}

/// RESET FIGURES' list: reset now, and how far back Average FPS and the lows reach.
fn span_entries(st: &Settings) -> Vec<Entry> {
    use Entry::*;
    let mut v = vec![Link("RESET NOW", Act::ResetFigures), Line, Head("AVERAGE FPS, 1% AND 0.1% LOWS COVER")];
    for (sp, name) in [(0u32, "Whole session"), (30, "Last 30 s"), (60, "Last 1 min"), (120, "Last 2 min"), (300, "Last 5 min"), (900, "Last 15 min")] {
        v.push(Radio(name, "", st.low_span == sp, Act::LowSpan(sp)));
    }
    v.push(Note("Rolling. Only RESET NOW wipes the figures.".into()));
    v
}

/// The span button's width: room for its longest name, so it never moves.
fn span_btn_w(p: &P) -> f64 {
    crate::frames::SPANS.iter().map(|&sp| p.width(&format!("{} \u{25bc}", span_short(sp)), Face::Bold, 9.5)).fold(0.0, f64::max) + 18.0
}

/// The span's short name, for the button and the boxes.
pub(super) fn span_short(sp: u32) -> &'static str {
    match sp { 30 => "30 S", 60 => "1 MIN", 120 => "2 MIN", 300 => "5 MIN", 900 => "15 MIN", _ => "SESSION" }
}

pub(super) fn draw_entries(p: &mut P, st: &Settings, dx: f64, ry: f64, dw: f64, rh: f64, entries: &[Entry]) {
    let item_h = 30.0;
    let hgt: f64 = 12.0 + entries.iter().map(|e| match e {
        Entry::Head(_) | Entry::HeadS(_) => 24.0,
        Entry::Line => 9.0,
        Entry::Note(_) => 28.0,
        _ => item_h,
    }).sum::<f64>();
    let below = ry + rh - 2.0;
    let dy = if below + hgt > 1000.0 { (ry - hgt + 2.0).max(110.0) } else { below };
    // inside the window's right edge
    let dx = dx.min(1568.0 - dw).max(32.0);
    // a click anywhere else closes it (and does nothing else)
    p.hit(0.0, 0.0, 1600.0, 1100.0, Act::DropClose);
    p.fill(dx + 3.0, dy + 4.0, dw, hgt, 0x000000);
    p.fill(dx, dy, dw, hgt, 0x0A0F15);
    p.border(dx, dy, dw, hgt, lime());
    p.hit(dx, dy, dw, hgt, Act::Nothing);
    let mut y = dy + 6.0;
    for e in entries {
        match e {
            Entry::Head(t) => {
                p.text(dx + 12.0, y + 4.0, dw - 24.0, 18.0, t, Face::Semi, 10.0, FAINT, LEFT);
                y += 24.0;
            }
            Entry::HeadS(t) => {
                p.text(dx + 12.0, y + 4.0, dw - 24.0, 18.0, t, Face::Semi, 10.0, FAINT, LEFT);
                y += 24.0;
            }
            Entry::Pick(name, on, a) => {
                p.tick(dx + 12.0, y + 7.0, 16.0, *on);
                p.text(dx + 36.0, y, dw - 48.0, item_h, name, Face::Semi, 13.0, TEXT, LEFT);
                p.hit(dx + 4.0, y, dw - 8.0, item_h, a.clone());
                y += item_h;
            }
            Entry::Line => {
                p.fill(dx + 12.0, y + 4.0, dw - 24.0, 1.0, LINE);
                y += 9.0;
            }
            Entry::Link(t, a) => {
                p.text(dx + 12.0, y, dw - 24.0, item_h, t, Face::Semi, 12.5, lime(), LEFT);
                p.hit(dx + 4.0, y, dw - 8.0, item_h, a.clone());
                y += item_h;
            }
            Entry::Note(t) => {
                p.fill(dx + 12.0, y + 2.0, dw - 24.0, 1.0, LINE);
                p.text(dx + 12.0, y + 4.0, dw - 24.0, 24.0, t, Face::Medium, 11.0, FAINT, LEFT);
                y += 28.0;
            }
            Entry::Member(name, i) => {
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


// ---- tiles ------------------------------------------------------------------------

/// One reading on a card: the tile is its tick, its options sit in a strip
/// at its foot.
#[derive(Clone)]
pub(super) struct Tile {
    name: String,
    /// a small line under the figure (why the frame rate is capped), with room
    /// kept for it always so the box never grows
    sub: Option<String>,
    /// its reading (None: a panel's switch)
    key: Option<&'static str>,
    value: String,
    colour: u32,
    on: bool,
    act: Act,
    foot: Vec<(String, bool, Act)>,
    /// more options than fit the strip: a small arrow opens the list
    more: Option<Row>,
    /// several readings in one tile (GPU TEMPS): (label, figure, its tag,
    /// colour, on the overlay)
    cells: Vec<(&'static str, String, String, u32, bool)>,
    w: f64,
    h: f64,
}

const TILE_TOP: f64 = 58.0;
const TILE_FOOT: f64 = 24.0;
const NAME_PX: f64 = 11.5;
const FIG_PX: f64 = 21.0;
const FOOT_PX: f64 = 11.0;
const SUB_PX: f64 = 11.0;
const SUB_H: f64 = 15.0;

/// A list's options as cells: a tick each; a choice of two as both; a choice
/// of more as one cell that steps to the next. The rest wait behind the arrow.
fn cells_of(entries: &[Entry]) -> (Vec<(String, bool, Act)>, bool) {
    let mut out = Vec::new();
    let mut more = false;
    let mut k = 0;
    while k < entries.len() {
        match &entries[k] {
            Entry::Radio(..) => {
                let mut set = Vec::new();
                while let Some(Entry::Radio(n, s, on, a)) = entries.get(k) {
                    set.push((if s.is_empty() { n.to_uppercase() } else { s.to_string() }, *on, a.clone()));
                    k += 1;
                }
                if set.len() <= 2 {
                    out.extend(set);
                } else {
                    let c = set.iter().position(|e| e.1).unwrap_or(0);
                    let next = set[(c + 1) % set.len()].2.clone();
                    out.push((format!("{} \u{203a}", set[c].0), true, next));
                }
                continue;
            }
            Entry::Link(..) => more = true,
            Entry::Opt(_, s, on, a) => {
                if s.is_empty() {
                    more = true;
                } else {
                    out.push((s.to_string(), *on, a.clone()));
                }
            }
            _ => {}
        }
        k += 1;
    }
    (out, more)
}

/// A reading's figure; NA when this PC doesn't give it (which tool it needs
/// is on App settings, Sources).
fn tile_value(i: usize) -> (String, u32) {
    let m = &METRICS[i];
    // CPU use as thread bars changes the overlay only: here it's always its %
    let v = crate::overlay::text_plain(m.key);
    // the overlay's raised note (what frame generation adds) has its own line here
    let v = v.rsplit('\x1f').next().unwrap_or("").to_string();
    if v == "--" || crate::overlay::no_data(m.key) {
        return ("NA".into(), 0x4A5563);
    }
    (v, m.colour)
}

/// A tile's name: the reading's full name, shortened where it runs long.
fn tile_name(i: usize) -> String {
    match METRICS[i].key {
        "ram_t" => "RAM TEMP".into(),
        "pin16v" => "CABLE V".into(),
        "cpu_max" => "BUSIEST".into(),
        "anim" => "ANIM ERROR".into(),
        "self" => "FRAMELENS".into(),
        _ => settings::metric_full(i).to_uppercase(),
    }
}

/// The tiles of a card, from its rows (a group gives a tile per reading).
fn tiles_of(p: &P, st: &Settings, rows: &[Row], idle_w: i32, ed: &Editing) -> Vec<Tile> {
    let mut out = Vec::new();
    let mut gs_now: Option<crate::gamesettings::Now> = None;
    let one = |i: usize, foot: Vec<(String, bool, Act)>, more: Option<Row>| -> Tile {
        let (mut value, colour) = tile_value(i);
        let mut sub = None;
        if METRICS[i].key == "lat" {
            // how much of it frame generation adds: room kept for the line always
            // and where the figure comes from
            let from = match crate::overlay::lat_src_now() {
                1 => "from NVIDIA Reflex",
                2 => "estimated by PresentMon",
                3 => "from Intel XeLL",
                _ => "",
            };
            sub = Some(match crate::overlay::fg_added_now() {
                Some((ms, true)) => format!("{ms:.0} ms from FG"),
                Some((ms, false)) => format!("~{ms:.0} ms from FG"),
                None => from.to_string(),
            });
        }
        if matches!(METRICS[i].key, "avg" | "low1" | "low01") {
            // started again (RESET FIGURES): from when, until the game closes
            // room for the line always, so a reset never moves the boxes
            sub = Some(crate::frames::current(0.0).0.and_then(|f| f.reset_at)
                .map_or(String::new(), |a| format!("since {}", history::clock(a))));
        }
        if METRICS[i].key == "bottleneck" {
            // "CAPPED · V-SYNC (DRIVER)": the reason goes on its own small line
            let v = value.clone();
            let mut parts = v.splitn(2, " \u{b7} ");
            value = parts.next().unwrap_or("").to_string();
            sub = Some(parts.next().unwrap_or("").to_string());
        }
        let name = if METRICS[i].key == "avg" && st.low_span > 0 { format!("{} \u{b7} {}", tile_name(i), span_short(st.low_span)) } else { tile_name(i) };
        Tile { name, sub, key: Some(METRICS[i].key), value, colour, on: st.on[i],
               act: Act::Metric(i), foot, more, cells: Vec::new(), w: 0.0, h: 0.0 }
    };
    for r in rows {
        match r {
            Row::M(i) => {
                let (mut foot, more) = cells_of(&entries_of_inner(st, r));
                if METRICS[*i].key == "sys_pwr" {
                    // your PC at idle, from a wall meter: makes PC power this PC's own
                    let t = match ed {
                        Editing::IdleW(t) => format!("IDLE {t}|"),
                        _ if idle_w > 0 => format!("IDLE {idle_w} W"),
                        _ => "IDLE W?".to_string(),
                    };
                    foot.push((t, matches!(ed, Editing::IdleW(_)) || idle_w > 0, Act::EditIdleW));
                    foot.push(("AUTO".into(), idle_w == 0, Act::IdleAuto));
                }
                out.push(one(*i, foot, more.then_some(*r)));
            }
            Row::G("lows") => {
                // the 1% and 0.1% lows in one box: each figure over its own
                // button (lime: on the overlay)
                let mut cells = Vec::new();
                let mut foot = Vec::new();
                for (i, lab) in [(settings::metric("low1"), "1%"), (settings::metric("low01"), "0.1%")] {
                    let v = crate::overlay::text_plain(METRICS[i].key);
                    let v = if v == "--" { "NA".to_string() } else { v };
                    cells.push((lab, v, String::new(), METRICS[i].colour, st.on[i]));
                    foot.push((lab.to_string(), st.on[i], Act::Metric(i)));
                }
                // how they're counted: the percentile or the average of the
                // slowest (lime: the one in use); no figure above either
                cells.push(("PCTL", String::new(), String::new(), 0, !st.low_avg));
                foot.push(("PCTL".into(), !st.low_avg, Act::LowAvg(false)));
                cells.push(("AVG", String::new(), String::new(), 0, st.low_avg));
                foot.push(("AVG".into(), st.low_avg, Act::LowAvg(true)));
                let any = members("lows").iter().any(|&i| st.on[i]);
                let lname = if st.low_span > 0 { format!("LOWS \u{b7} {}", span_short(st.low_span)) } else { "LOWS".into() };
                out.push(Tile { name: lname, sub: None, key: None, value: String::new(), colour: METRICS[settings::metric("low1")].colour, on: any,
                                act: Act::GroupTick("lows"), foot, more: None, cells, w: 0.0, h: 0.0 });
            }
            Row::G("gtemp") => {
                // the GPU's temperatures in one tile: core, hotspot, memory and
                // the hottest now; the strip picks which go on the overlay
                let mut cells = Vec::new();
                let mut foot = Vec::new();
                // °C (or °F) once in the title; the strip's buttons sit under
                // their own figures
                for (i, lab, cell) in [(settings::metric("gpu_t"), "CORE", "CORE"), (settings::metric("gpu_hot"), "HOT", "HOT"), (settings::metric("gpu_mem"), "MEM", "MEM"), (settings::metric("gpu_hi"), "HIGH", "HIGH")] {
                    if crate::overlay::no_data(METRICS[i].key) && METRICS[i].key != "gpu_hi" {
                        continue;
                    }
                    let raw = crate::overlay::text_plain(METRICS[i].key);
                    let (v, tag) = match raw.split_once('\x1e') { Some((a, b)) => (a.to_string(), b.to_string()), None => (raw.clone(), String::new()) };
                    let v = if v == "--" { "NA".to_string() } else { v.trim_end_matches(settings::deg()).to_string() };
                    cells.push((lab, v, tag, METRICS[i].colour, st.on[i]));
                    foot.push((cell.to_string(), st.on[i], Act::Metric(i)));
                }
                let any = members("gtemp").iter().any(|&i| st.on[i]);
                out.push(Tile { name: format!("GPU TEMPS {}", settings::deg()), sub: None, key: None, value: String::new(), colour: 0xFF8A80, on: any,
                                act: Act::GroupTick("gtemp"), foot, more: None, cells, w: 0.0, h: 0.0 });
            }
            Row::G(g) => {
                // the group's own options go on its first reading's tile
                let (gfoot, more) = cells_of(&entries_of_inner(st, r));
                // how the CPU clock is taken belongs on the clock's own tile
                let for_clock = |c: &(String, bool, Act)| matches!(c.2, Act::ShowAs(6) | Act::ShowAs(7));
                for (n, &i) in members(g).iter().enumerate() {
                    let foot: Vec<(String, bool, Act)> = if METRICS[i].key == "cpu_clk" {
                        gfoot.iter().filter(|c| for_clock(c)).cloned().collect()
                    } else if METRICS[i].key == "cpu_max" {
                        // the thread panel: all threads, beside the busiest one
                        vec![("PANEL".to_string(), st.thr_panel, Act::ThrPanel)]
                    } else if n == 0 {
                        gfoot.iter().filter(|c| !for_clock(c)).cloned().collect()
                    } else {
                        Vec::new()
                    };
                    out.push(one(i, foot, (n == 0 && more).then_some(*r)));
                }
            }
            Row::Gs(n) => {
                let n = *n as usize;
                let g = gs_now.get_or_insert_with(crate::gamesettings::now);
                let sz = |s: (i32, i32)| format!("{} \u{d7} {}", s.0, s.1);
                let wait = || ("--".to_string(), "start a game".to_string());
                // only the upscaler and preset carry a small line (the render
                // size, where the preset came from): the card fits with no scrolling
                let (value, sub) = if !g.game { wait() } else {
                    match n {
                        0 => match (st.gs_res, g.render, g.out) {
                            // the render size is worked out from the mode's scale: "≈"
                            (1, Some(r), _) => (format!("~{}", sz(r)), String::new()),
                            (_, _, Some(o)) => (sz(o), String::new()),
                            _ => wait(),
                        },
                        1 => match (g.maker, &g.mode) {
                            (0, _) => ("Off".into(), "PICK to choose".into()),
                            // (a custom share: the maker and the share, "DLSS 62.5%")
                            (m, Some(md)) => {
                                let maker = crate::gamesettings::MAKERS[m as usize].split(' ').next().unwrap_or("");
                                let custom = md.strip_prefix("Custom ");
                                (match custom { Some(pc) => format!("{maker} {pc}"), None => format!("{maker} {}", crate::gamesettings::short(md)) },
                                 match (g.render, g.share) {
                                     (Some(r), Some(_)) if custom.is_some() => format!("~{} \u{b7} custom", sz(r)),
                                     (Some(r), Some(s)) => format!("~{} \u{b7} {}", sz(r), crate::gamesettings::pct_text(s)),
                                     _ => g.up_from.to_string(),
                                 })
                            }
                            (m, None) => (crate::gamesettings::MAKERS[m as usize].split(' ').next().unwrap_or("").to_string(), "pick the mode".into()),
                        },
                        2 => match &g.preset {
                            Some(pr) => (pr.clone(), match (&g.file_quality, g.preset_from) {
                                (Some(q), "settings file") => format!("file says {q}"),
                                _ => g.preset_from.to_string(),
                            }),
                            None => ("--".into(), g.file_quality.as_ref().map_or("PICK to choose".into(), |q| format!("file says {q}"))),
                        },
                        6 => match &g.rt {
                            Some(r) => (r.clone(), match (&g.file_rt, g.rt_from) {
                                (Some(f), "settings file") => format!("file says {f}"),
                                _ => g.rt_from.to_string(),
                            }),
                            None => ("--".into(), "PICK to choose".into()),
                        },
                        3 => (g.fg.clone().unwrap_or_else(|| "--".into()), String::new()),
                        4 => (g.vsync.clone().unwrap_or_else(|| "--".into()), String::new()),
                        _ => (g.lowlat.clone().unwrap_or_else(|| "--".into()), String::new()),
                    }
                };
                // a settings file from older hardware: said, where it would have been used
                let sub = if g.game && g.file_old && matches!(n, 1 | 2 | 6) && !sub.contains("your pick") && !sub.contains("override") {
                    "file from older hardware".to_string()
                } else { sub };
                let (value, sub) = if !g.game { (value, if matches!(n, 1 | 2 | 6) { Some(sub) } else { None }) }
                                   else { (value, matches!(n, 1 | 2 | 6).then_some(sub)) };
                let foot: Vec<(String, bool, Act)> = match n {
                    0 => vec![("OUT".into(), st.gs_res == 0, Act::GsRes(0)), ("RENDER".into(), st.gs_res == 1, Act::GsRes(1)),
                              ("BOTH".into(), st.gs_res == 2, Act::GsRes(2))],
                    1 | 2 | 6 => vec![("PICK".into(), false, Act::Drop(GS_IDS[n]))],
                    _ => Vec::new(),
                };
                let on = st.gs_on[n];
                out.push(Tile { name: GS_NAMES[n].into(), sub, key: None, value, colour: GS_COLOUR, on,
                                act: Act::GsTick(n as u8), foot, more: matches!(n, 1 | 2 | 6).then_some(*r), cells: Vec::new(), w: 0.0, h: 0.0 });
            }
            Row::Pace => {
                let on = r.on(st);
                let (foot, more) = cells_of(&entries_of_inner(st, r));
                let name = "FRAME PACING";
                out.push(Tile { name: name.into(), sub: None, key: None, value: if on { "ON".into() } else { "OFF".into() },
                                colour: if on { lime() } else { 0x4A5563 }, on, act: r.act(), foot,
                                more: more.then_some(*r), cells: Vec::new(), w: 0.0, h: 0.0 });
            }
        }
    }
    for t in out.iter_mut() {
        t.w = tile_w(p, t);
    }
    for t in out.iter_mut() {
        // Game settings boxes: room for their longer lines (never shrinking),
        // measured at the small size they're drawn at (small text isn't
        // exactly 70% as wide as big text, so scaling the big width falls short)
        if t.colour == GS_COLOUR && t.key.is_none() {
            static GSW: Mutex<[f64; 7]> = Mutex::new([0.0; 7]);
            let i = GS_NAMES.iter().position(|x| *x == t.name).unwrap_or(0);
            // room from the start for the longest each box can show, so it
            // never grows mid game (a game's own longer preset name still fits)
            let (vals, subs): (&[&str], &[&str]) = match i {
                0 => (&["~0000 \u{d7} 0000"], &[]),
                1 => (&["XeSS Ultra Quality Plus"], &["~0000 \u{d7} 0000 \u{b7} 76.9%", "file from older hardware", "NVIDIA app override"]),
                2 => (&["Very high"], &["file says Very high", "file from older hardware"]),
                3 => (&["4\u{d7} DLSS", "4\u{d7} XeSS", "4\u{d7} FSR"], &[]),
                4 => (&["Off"], &[]),
                5 => (&["Anti-Lag 2"], &[]),
                _ => (&["Path tracing"], &["file says Path tracing", "file from older hardware"]),
            };
            let k = tile_k(t);
            let nw = p.width(&t.name, Face::Semi, NAME_PX * k);
            let vw = vals.iter().map(|v| p.width(v, Face::Mono, FIG_PX * k)).fold(p.width(&t.value, Face::Mono, FIG_PX * k), f64::max);
            let sw = subs.iter().map(|v| p.width(v, Face::Semi, SUB_PX * k)).fold(p.width(t.sub.as_deref().unwrap_or(""), Face::Semi, SUB_PX * k), f64::max);
            let fw: f64 = t.foot.iter().map(|c| p.width(&c.0, Face::Semi, FOOT_PX * k) + 16.0 * k).sum::<f64>() + if t.more.is_some() { 22.0 * k } else { 0.0 };
            // (4 px spare, for how each PC draws small text)
            let need = (nw.max(vw).max(sw) + 20.0 * k + 4.0).max(fw + 6.0);
            let mut g = GSW.lock().unwrap();
            g[i] = g[i].max(need);
            t.w = g[i].ceil();
        }
        let k = tile_k(t);
        t.h = (TILE_TOP + if t.sub.is_some() { SUB_H } else { 0.0 } + if t.foot.is_empty() && t.more.is_none() { 0.0 } else { TILE_FOOT }) * k;
    }
    out
}

/// A tile's width: as wide as its name, its figure (measured with each digit
/// as a 0, so a changing figure doesn't make it jump, and with room for
/// every form its buttons can pick) or its strip of option buttons,
/// whichever is widest, and no wider. It never shrinks back while
/// the app is open, so nothing reflows when a figure gets shorter.
/// A box's name width. Average FPS and the lows name the span picked
/// ("LOWS · 5 MIN"), so they keep room for the longest span name at all times.
fn name_w(p: &P, t: &Tile) -> f64 {
    let spanned = t.key == Some("avg") || matches!(t.act, Act::GroupTick("lows"));
    if !spanned {
        return p.width(&t.name, Face::Semi, NAME_PX);
    }
    let base = t.name.split(" \u{b7} ").next().unwrap_or(&t.name);
    crate::frames::SPANS.iter().filter(|&&sp| sp > 0)
        .map(|&sp| p.width(&format!("{base} \u{b7} {}", span_short(sp)), Face::Semi, NAME_PX))
        .fold(p.width(&t.name, Face::Semi, NAME_PX), f64::max)
}

fn tile_w(p: &P, t: &Tile) -> f64 {
    // (held by the name without its span, so a new span keeps the same room)
    let kn = t.name.split(" \u{b7} ").next().unwrap_or(&t.name).to_string();
    static WIDEST: Mutex<Option<std::collections::HashMap<String, f64>>> = Mutex::new(None);
    let held = |k: String, v: f64| -> f64 {
        let mut g = WIDEST.lock().unwrap();
        let e = g.get_or_insert_with(std::collections::HashMap::new).entry(k).or_insert(0.0);
        *e = e.max(v);
        *e
    };
    // (the frame time box's BAR button keeps room for its longest look)
    let fw: f64 = t.foot.iter().map(|c| {
        let w = if t.key == Some("ft") && FT_VIEW_LABELS.contains(&c.0.as_str()) {
            FT_VIEW_LABELS.iter().map(|l| p.width(l, Face::Semi, FOOT_PX)).fold(0.0, f64::max)
        } else {
            p.width(&c.0, Face::Semi, FOOT_PX)
        };
        w + 16.0
    }).sum::<f64>() + if t.more.is_some() { 22.0 } else { 0.0 };
    if !t.cells.is_empty() {
        // several readings: each column as wide as its figure (and tag) or
        // its button's label
        let cw: f64 = t.cells.iter().map(|c| held(format!("{}|{}", kn, c.0), cell_w(p, c)) + COL_PAD * 2.0).sum::<f64>();
        return held(format!("{}|tile", kn), (cw + 2.0).max(name_w(p, t) + 20.0).max(fw).ceil());
    }
    let nw = name_w(p, t);
    let (fig, tag) = t.value.split_once('\x1e').unwrap_or((&t.value, ""));
    // fan speeds show without "RPM" (the Cooling card says it once)
    let fig = fig.strip_suffix(" RPM").unwrap_or(fig);
    let shape: String = fig.chars().map(|ch| if ch.is_ascii_digit() { '0' } else { ch }).collect();
    let tw = if tag.is_empty() { 0.0 } else { 4.0 + p.width(tag, Face::Bold, 11.0) };
    // readings whose buttons pick one form or both keep room for both at all
    // times, so a click never makes the box grow or shrink (VRAM and RAM
    // with room for a two digit figure, as a 16 to 96 GB card or PC reaches)
    let both = match t.key {
        Some("ram" | "vram") => "00.0 GB 100%",
        Some("cpu_clk") => "0000 / 0000 MHz",
        Some("self") => "0000 MB 00.0%",
        Some("anim") => "0.0 / +00.0 ms",
        _ => "",
    };
    let vw = held(format!("{}|fig", kn), p.width(&shape, Face::Mono, FIG_PX).max(p.width(fig, Face::Mono, FIG_PX)).max(p.width(both, Face::Mono, FIG_PX)) + tw);
    // the capped reason's line, as it reads now
    let sw = t.sub.as_ref().map_or(0.0, |s| p.width(s, Face::Semi, SUB_PX));
    let w = (nw.max(vw).max(sw) + 20.0).max(fw).ceil();
    held(format!("{}|tile", kn), w)
}


const CELL_PX: f64 = 18.0;
const COL_PAD: f64 = 8.0;
const TAG_PX: f64 = 10.0;

/// A column's width in a several-readings tile (inside its padding): its
/// figure (digits measured as 0) and tag, or its button's label.
fn cell_w(p: &P, c: &(&'static str, String, String, u32, bool)) -> f64 {
    // a button with no figure over it (the lows' PCTL / AVG): its label
    if c.1.is_empty() {
        return p.width(c.0, Face::Semi, FOOT_PX);
    }
    let shape: String = c.1.chars().map(|ch| if ch.is_ascii_digit() { '0' } else { ch }).collect();
    // room for three digits (100, 100°C) in every column
    let fig = p.width(&shape, Face::Mono, CELL_PX).max(p.width(&c.1, Face::Mono, CELL_PX)).max(p.width("100", Face::Mono, CELL_PX));
    let tag = if c.2.is_empty() { 0.0 } else { 3.0 + p.width(&c.2, Face::Semi, TAG_PX) };
    (fig + tag).max(p.width(c.0, Face::Semi, FOOT_PX))
}

/// Tiles into rows across the card; each row as tall as its tallest tile.
fn flow(tiles: &[Tile], avail: f64, gap: f64) -> Vec<(Vec<usize>, f64)> {
    let mut rows: Vec<(Vec<usize>, f64)> = Vec::new();
    let mut used = 0.0;
    for (k, t) in tiles.iter().enumerate() {
        let need = if used > 0.0 { gap + t.w } else { t.w };
        match rows.last_mut() {
            Some(r) if used + need <= avail + 0.5 => {
                r.0.push(k);
                r.1 = r.1.max(t.h);
                used += need;
            }
            _ => {
                rows.push((vec![k], t.h));
                used = t.w;
            }
        }
    }
    rows
}

/// Draw one tile; Some(row) when its list of options is open (to hang under it).
/// How big a tile draws: the Game settings boxes at 70%, so seven fit in
/// two rows; everything else full size.
fn tile_k(t: &Tile) -> f64 {
    if t.colour == GS_COLOUR && t.key.is_none() && t.cells.is_empty() { 0.7 } else { 1.0 }
}

fn draw_tile(p: &mut P, t: &Tile, x: f64, y: f64, h: f64, open: Option<&'static str>) -> Option<Row> {
    // a sub-reading whose reading is off: greyed in its place, saying why
    let own = t.key.or_else(|| match &t.act { Act::GroupTick(g) => members(g).first().map(|&i| METRICS[i].key), _ => None });
    let parent_off = own.and_then(settings::parent_of).filter(|pk| !settings::get().on[settings::metric(pk)]);
    let was_off = p.off.clone();
    if let Some(pk) = parent_off {
        p.off = Some(format!("This sits under {}: turn {} on first", tile_name(settings::metric(pk)), tile_name(settings::metric(pk))));
    }
    let r = draw_tile_in(p, t, x, y, h, open);
    if parent_off.is_some() {
        p.stripes(x, y, t.w, h);
    }
    p.off = was_off;
    r
}

fn draw_tile_in(p: &mut P, t: &Tile, x: f64, y: f64, h: f64, open: Option<&'static str>) -> Option<Row> {
    let acc = lime();
    let k = tile_k(t);
    p.fill(x, y, t.w, h, if t.on { 0x0E1510 } else { 0x0A0F15 });
    p.border(x, y, t.w, h, if t.on { acc } else { LINE2 });
    p.text(x + 10.0 * k, y + 6.0 * k, t.w - 14.0 * k, 17.0 * k, &t.name, Face::Semi, NAME_PX * k, if t.on { acc } else { FAINT }, LEFT);
    let vy = y + 23.0 * k;
    if t.cells.is_empty() {
        // a figure with a small tag after it (HOT, MEM: which temperature)
        let (fig, tag) = t.value.split_once('\x1e').unwrap_or((&t.value, ""));
        p.text(x + 10.0 * k, vy, t.w - 14.0 * k, 30.0 * k, fig, Face::Mono, FIG_PX * k, if t.on { t.colour } else { 0x4A5563 }, LEFT);
        if !tag.is_empty() {
            let fw = p.width(fig, Face::Mono, FIG_PX);
            p.text(x + 10.0 + fw + 4.0, vy + 9.0, 60.0, 16.0, tag, Face::Bold, 11.0, if t.on { 0xFF8A65 } else { 0x4A5563 }, LEFT);
        }
    }
    let mut top_h = TILE_TOP * k;
    if let Some(sub) = &t.sub {
        // what frame generation adds is a cost: amber, like the overlay's note
        let sc = if t.key == Some("lat") { 0xF2C14E } else { MUTED };
        p.text(x + 10.0 * k, y + (TILE_TOP - 6.0) * k, t.w - 14.0 * k, SUB_H * k, sub, Face::Semi, SUB_PX * k, if t.on { sc } else { 0x4A5563 }, LEFT);
        top_h += SUB_H * k;
    }
    // the tile is the tick (the strip's cells sit above it, so they win)
    p.hit(x, y, t.w, top_h.min(h), t.act.clone());
    // several readings (GPU TEMPS): the figures in columns, and the strip's
    // buttons each under its own figure (lime: on the overlay); a figure off
    // the overlay is dimmed; Highest after a thin line, with its tag
    if !t.cells.is_empty() {
        let fy = y + h - TILE_FOOT;
        p.fill(x + 1.0, fy, t.w - 2.0, 1.0, if t.on { 0x2E3A1C } else { LINE2 });
        let mut cx = x + 1.0;
        let n = t.cells.len();
        for (k, c) in t.cells.iter().enumerate() {
            let colw = if k + 1 == n { x + t.w - 1.0 - cx } else { cell_w(p, c) + COL_PAD * 2.0 };
            let lit = c.4;
            if (c.0 == "HIGH" || c.0 == "PCTL") && k > 0 {
                p.fill(cx, vy + 2.0, 1.0, fy - vy - 2.0, LINE2);
            }
            let fc = if !lit || c.1 == "NA" { 0x4A5563 } else { c.3 };
            p.text(cx + COL_PAD, vy, colw, 30.0, &c.1, Face::Mono, CELL_PX, fc, LEFT);
            if !c.2.is_empty() {
                let fw = p.width(&c.1, Face::Mono, CELL_PX);
                p.text(cx + COL_PAD + fw + 3.0, vy, 44.0, 30.0, &c.2, Face::Semi, TAG_PX, if lit { 0xFF8A65 } else { 0x4A5563 }, LEFT);
            }
            if lit {
                p.fill(cx, fy + 1.0, colw, TILE_FOOT - 2.0, if t.on { acc } else { 0x2A3440 });
            }
            p.text(cx + COL_PAD, fy, colw - COL_PAD, TILE_FOOT, c.0, Face::Semi, FOOT_PX, if lit { if t.on { ink() } else { TEXT } } else { FAINT }, LEFT);
            if let Some(f) = t.foot.get(k) {
                p.hit(cx, fy, colw, TILE_FOOT, f.2.clone());
            }
            cx += colw;
        }
    }
    let mut opened = None;
    if (!t.foot.is_empty() || t.more.is_some()) && t.cells.is_empty() {
        let tf = TILE_FOOT * k;
        let fy = y + h - tf;
        p.fill(x + 1.0, fy, t.w - 2.0, 1.0, if t.on { 0x2E3A1C } else { LINE2 });
        let mut cx = x + 1.0;
        for (label, sel, act) in &t.foot {
            let w = p.width(label, Face::Semi, FOOT_PX * k) + 16.0 * k;
            if *sel {
                p.fill(cx, fy + 1.0, w, tf - 2.0, if t.on { acc } else { 0x2A3440 });
            }
            p.text(cx, fy, w, tf, label, Face::Semi, FOOT_PX * k, if *sel { if t.on { ink() } else { TEXT } } else { FAINT }, CENTRE);
            p.hit(cx, fy, w, tf, act.clone());
            cx += w;
        }
        // a lone PICK opens the list from anywhere along the strip
        if t.more.is_some() && t.foot.len() == 1 && matches!(t.foot[0].2, Act::Drop(_)) {
            p.hit(x + 1.0, fy, t.w - 24.0 * k, tf, t.foot[0].2.clone());
        }
        if let Some(r) = t.more {
            let is_open = open == Some(r.id());
            let w = 22.0 * k;
            let ax = x + t.w - w - 1.0;
            p.text(ax, fy, w, tf, if is_open { "\u{25b2}" } else { "\u{25bc}" }, Face::Semi, 9.5 * k, acc, CENTRE);
            p.hit(ax, fy, w, tf, Act::Drop(r.id()));
            if is_open {
                opened = Some(r);
            }
        }
    }
    opened
}

/// The right of the Now playing card: THIS SESSION (average FPS and 1% low
/// over the whole session) while a game runs; LAST GAME after it closes.
fn session_or_last(p: &mut P, exe: &str) {
    let (x, w) = (1246.0, 306.0);
    let fps_rgb = METRICS[settings::metric("fps")].colour;
    if !exe.is_empty() {
        let f = crate::frames::current(0.0).0;
        let fig = |v: Option<f64>| v.filter(|v| v.is_finite() && *v > 0.0).map_or("--".to_string(), |v| format!("{v:.0}"));
        let (avg, low) = (fig(f.as_ref().and_then(|f| f.session_avg)), fig(f.as_ref().and_then(|f| f.session_low1)));
        p.fill(x - 22.0, 128.0, 1.0, 46.0, LINE);
        p.text(x, 126.0, w, 16.0, "THIS SESSION", Face::Semi, 11.0, MUTED, LEFT);
        let mut cx = x;
        for (v, lab) in [(avg, "AVG FPS"), (low, "1% LOW")] {
            p.text(cx, 142.0, 120.0, 30.0, &v, Face::Mono, 22.0, if v == "--" { MUTED } else { fps_rgb }, LEFT);
            let vw = p.width(&v, Face::Mono, 22.0);
            p.text(cx + vw + 6.0, 154.0, 80.0, 14.0, lab, Face::Semi, 10.5, MUTED, LEFT);
            cx += 150.0;
        }
        return;
    }
    // no game running: the last session of the last game run
    let games = history::games();
    let Some(g) = games.iter().max_by_key(|g| g.last) else { return };
    let ses = history::load(&g.key);
    let Some(s) = ses.last() else { return };
    let sum = s.sum();
    let day = match history::ago(s.start).as_str() {
        d @ ("Today" | "Yesterday") => format!("{d} {}", history::clock(s.start)),
        d => d.to_string(),
    };
    let mut line = vec![day, history::played(sum.secs)];
    if sum.shown.is_finite() && sum.shown > 0.0 {
        line.push(format!("avg {:.0}", sum.shown));
    }
    if sum.lo1().is_finite() && sum.lo1() > 0.0 {
        line.push(format!("1% low {:.0}", sum.lo1()));
    }
    let title = if g.title.is_empty() { &g.key } else { &g.title };
    p.fill(x - 22.0, 128.0, 1.0, 46.0, LINE);
    p.text(x, 126.0, w, 16.0, "LAST GAME", Face::Semi, 11.0, MUTED, LEFT);
    p.text(x, 141.0, w, 20.0, title, Face::Bold, 15.0, TEXT, LEFT);
    p.text(x, 162.0, w, 16.0, &line.join(" \u{b7} "), Face::Medium, 11.0, MUTED, LEFT);
}
