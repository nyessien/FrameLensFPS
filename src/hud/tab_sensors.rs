//! The Sensors tab: the cards of readings and the overlay's sections.

use super::*;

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
    let is_net = |i: &usize| matches!(METRICS[*i].key, "ping" | "jitter" | "loss");
    let cards: Vec<(usize, &str, String, String, Vec<usize>)> = vec![
        (0, "FRAME", "Frame timing".into(), "From PresentMon".into(), with_subs(0)),
        (1, "GPU", gpu, gd, with_subs(1)),
        (1, "NETWORK", "Connection".into(), "Ping, jitter and lost packets".into(), grp(3).into_iter().filter(is_net).collect()),
        (2, "CPU", cpu, cd, with_subs(2)),
        (3, "SYSTEM", "This PC".into(), "RAM, power and the time".into(), grp(3).into_iter().filter(|i| !is_net(i)).collect()),
        (3, "COOLING", "Fans".into(), fans, cooling),
        (2, "SSD", ssd, sd, grp(5)),
    ];
    let cw = (1536.0 - 42.0) / 4.0;
    let row_h = 42.0;
    // each reading with what sits under it (SHOW AS, PANEL...), as one block
    // cleaner: a reading's display options only show while it's ticked
    // (frame time and CPU keep theirs: the graph and the thread panel have
    // their own switches there)
    let on_k = |key: &str| st.on[settings::metric(key)];
    let block_h = |key: &str| -> f64 {
        let mut h = row_h;
        let opts = on_k(key);
        if opts && matches!(key, "ft" | "fps" | "vram" | "ram" | "cpu_clk" | "cpu" | "anim" | "lat" | "gpu_clk" | "self") {
            h += 34.0;
        }
        if key == "ping" && on_k(key) {
            h += 68.0;
        }
        if key == "sys_pwr" && on_k(key) {
            h += 34.0;
        }
        if key == "ft" && opts {
            // the graph's status line, and the frame pacing panel's switch and
            // how long (where the graph and the pacing panel go is on Place)
            h += 22.0 + row_h + if st.pace_on { 34.0 } else { 0.0 };
        }
        if key == "cpu" && opts {
            // the thread panel's switch (how and where it shows is on Place)
            h += row_h;
        }
        h
    };
    // every box ends on one line: the tallest column sets it, up to the
    // bottom of the window; a box with more than fits scrolls
    const TOP_Y: f64 = 204.0;
    const LAST_Y: f64 = 924.0;
    let gap = 12.0;
    let natural = |items: &Vec<usize>| -> f64 { 80.0 + items.iter().map(|&i| block_h(METRICS[i].key)).sum::<f64>() + 10.0 };
    let mut col_need = [0.0f64; 4];
    let mut col_cards = [0usize; 4];
    for (col, _, _, _, items) in cards.iter() {
        col_need[*col] += natural(items) + if col_cards[*col] > 0 { gap } else { 0.0 };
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
            let need = natural(&cards[j].4);
            // never smaller than its tallest reading, so a box is never empty
            let least = |q: usize| 90.0 + cards[q].4.iter().map(|&i| block_h(METRICS[i].key)).fold(0.0, f64::max);
            if n + 1 == idx.len() {
                heights[j] = left.max(least(j));
            } else {
                let rest: f64 = idx[n + 1..].iter().map(|&q| natural(&cards[q].4).min(270.0).max(least(q))).sum::<f64>();
                heights[j] = need.min(left - rest).max(least(j));
                left -= heights[j];
            }
        }
    }
    let mut col_y = [TOP_Y; 4];
    let mut firsts = *CARD_FIRST.lock().unwrap();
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
        let hs: Vec<f64> = items.iter().map(|&i| block_h(METRICS[i].key)).collect();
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
        if let Some(k) = keep.and_then(|m| items.iter().position(|&i| i == m)) {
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
        for &i in items.iter().skip(first).take(shown) {
            let m = &METRICS[i];
            let on = st.on[i];
            // a sub-reading sits indented under the one it belongs to
            let ind = if settings::parent_of(m.key).is_some() { 24.0 } else { 0.0 };
            let x = x + ind;
            let cw = cw - ind;
            p.tick(x + 16.0, ry + 12.0, 18.0, on);
            // cleaner: the source line only when the reading needs something
            // (where each reading comes from is in App settings, Sources)
            let src = source_of(m.key);
            let mut needs = src.starts_with("needs") || src.contains("not") || src.contains("isn't");
            // the network readings say where the pings go
            let src = if matches!(m.key, "ping" | "jitter" | "loss") && on {
                let n = crate::net::now();
                needs = true;
                if n.to.is_empty() { "Windows ping \u{b7} starting".to_string() }
                else if st.ping_online && !n.online { format!("online games only \u{b7} to {}", n.to.split(" (").next().unwrap_or(&n.to)) }
                else { format!("to {}", n.to) }
            } else if m.key == "pin16v" {
                // which cables this card has, found by itself
                needs = true;
                if crate::sensors::no_cables() {
                    "no power cable: this graphics chip is powered by the board".to_string()
                } else if let Some(c) = crate::sensors::cables() {
                    format!("{} \u{b7} voltage and power", c.name)
                } else if crate::sensors::found().lock().unwrap().hwinfo {
                    "your card doesn't report its cables".to_string()
                } else {
                    src
                }
            } else if m.key == "sys_pwr" && on {
                needs = true;
                if idle_w > 0 { format!("your idle {} W + live CPU and GPU", idle_w) }
                else { "estimate \u{b7} add your idle watts below".to_string() }
            } else { src };
            if needs {
                p.text(x + 44.0, ry + 2.0, cw - 170.0, 22.0, &settings::metric_full(i), Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                p.text(x + 44.0, ry + 21.0, cw - 170.0, 16.0, &src, Face::Medium, 11.0, FAINT, LEFT);
            } else {
                p.text(x + 44.0, ry, cw - 170.0, row_h, &settings::metric_full(i), Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
            }
            let v = value_text(m.key);
            p.text(x + cw - 140.0, ry, 124.0, row_h, &v, Face::Mono, 14.0, if on && v != "--" { m.colour } else { 0x4A5563 }, RIGHT);
            p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
            p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::Metric(i));
            ry += row_h;
            let opts = on;
            if opts && m.key == "gpu_clk" {
                // why the clock is held back, in place of MHz (NVIDIA's own reasons)
                p.tick(x + 44.0, ry + 9.0, 16.0, st.clk_why);
                p.text(x + 66.0, ry, cw - 80.0, 34.0, "SHOW WHY IT DROPS", Face::Semi, 12.0, TEXT, LEFT);
                p.text(x + 66.0, ry, cw - 82.0, 34.0, "HOT \u{b7} PWR \u{b7} LIM", Face::Mono, 11.0, FAINT, RIGHT);
                p.hit(x + 40.0, ry, cw - 56.0, 34.0, Act::ClkWhy);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if on && m.key == "sys_pwr" {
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
            if on && m.key == "ping" {
                p.text(x + 44.0, ry, 80.0, 34.0, "TO", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 76.0;
                for (i, name) in ["AUTO", "ROUTER", "1.1.1.1"].iter().enumerate() {
                    p.tick(bx, ry + 9.0, 16.0, st.ping_to == i as i32);
                    p.text(bx + 21.0, ry, 120.0, 34.0, name, Face::Semi, 11.5, TEXT, LEFT);
                    let w = 21.0 + p.width(name, Face::Semi, 11.5) + 12.0;
                    p.hit(bx - 4.0, ry, w, 34.0, Act::PingTo(i as i32));
                    bx += w;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
                p.tick(x + 44.0, ry + 9.0, 16.0, st.ping_online);
                p.text(x + 66.0, ry, cw - 80.0, 34.0, "ONLY WHILE THE GAME IS ONLINE", Face::Semi, 12.0, TEXT, LEFT);
                p.hit(x + 40.0, ry, cw - 56.0, 34.0, Act::PingOnline);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            // show as: two tick boxes under some readings
            let sub: Option<(&str, &str, bool, bool, Act, Act)> = if !opts { None } else { match m.key {
                "ft" => Some(("NUMBER", "GRAPH", st.ft_number, st.ftg_on, Act::FtNumber, Act::FtgOn)),
                "fps" => Some(("TECH TAG", "REAL FPS", st.fg_tag, st.real_fps, Act::FgTag, Act::RealFps)),
                "anim" => Some(("REAL", "AVERAGE", st.anim_real, st.anim_avg, Act::AnimAs(false), Act::AnimAs(true))),
                "cpu_clk" => Some(("FASTEST CORE", "AVERAGE", st.clk_fast, st.clk_avg, Act::ShowAs(6), Act::ShowAs(7))),
                "cpu" => Some(("PERCENT", "EACH THREAD", !st.cpu_threads, st.cpu_threads, Act::CpuAs(false), Act::CpuAs(true))),
                "vram" => Some(("GB", "%", st.vram_gb, st.vram_pct, Act::ShowAs(2), Act::ShowAs(3))),
                "ram" => Some(("GB", "%", st.ram_gb, st.ram_pct, Act::ShowAs(4), Act::ShowAs(5))),
                "self" => Some(("MB", "CPU %", st.self_mb, st.self_cpu, Act::ShowAs(8), Act::ShowAs(9))),
                _ => None,
            } };
            if let Some((a, b, on_a, on_b, act_a, act_b)) = sub {
                p.text(x + 44.0, ry, 80.0, 34.0, "SHOW AS", Face::Semi, 12.0, MUTED, LEFT);
                p.tick(x + 120.0, ry + 9.0, 16.0, on_a);
                p.text(x + 142.0, ry, 130.0, 34.0, a, Face::Semi, 12.0, TEXT, LEFT);
                p.hit(x + 116.0, ry, 100.0, 34.0, act_a);
                let bx = (x + 222.0).max(x + 142.0 + p.width(a, Face::Semi, 12.0) + 18.0);
                p.tick(bx, ry + 9.0, 16.0, on_b);
                p.text(bx + 22.0, ry, 90.0, 34.0, b, Face::Semi, 12.0, TEXT, LEFT);
                p.hit(bx - 4.0, ry, 110.0, 34.0, act_b);
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if m.key == "lat" && opts {
                // where latency comes from: Reflex (LAT) or PresentMon (LAT*)
                p.text(x + 44.0, ry, 80.0, 34.0, "FROM", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 96.0;
                for (i, name) in ["AUTO", "REFLEX", "PRESENTMON"].iter().enumerate() {
                    p.tick(bx, ry + 9.0, 16.0, st.lat_from == i as i32);
                    p.text(bx + 21.0, ry, 120.0, 34.0, name, Face::Semi, 11.5, TEXT, LEFT);
                    let w = 21.0 + p.width(name, Face::Semi, 11.5) + 11.0;
                    p.hit(bx - 4.0, ry, w, 34.0, Act::LatFrom(i as i32));
                    bx += w;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
            }
            if m.key == "cpu" && opts {
                // the thread panel: each thread's clock and use (how and where
                // it shows is on the Place tab)
                let on = st.thr_panel;
                p.tick(x + 16.0, ry + 12.0, 18.0, on);
                p.text(x + 44.0, ry + 2.0, cw - 60.0, 22.0, "Thread panel", Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                p.text(x + 44.0, ry + 21.0, cw - 60.0, 16.0, "Each thread's clock and use \u{b7} placed on the Place tab", Face::Medium, 11.0, FAINT, LEFT);
                p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
                p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::ThrPanel);
                ry += row_h;
            }
            if m.key == "ft" && opts {
                // where the graph's figures come from (RTSS only); its panel is placed on Place
                let status = crate::overlay::ftg_status(st);
                // a problem first; otherwise where its panel is placed
                let line = if status.contains("not") || status.contains("start") { format!("Graph: {status}") } else { format!("Graph: {status} \u{b7} placed on the Place tab") };
                p.text(x + 44.0, ry, cw - 60.0, 22.0, &line, Face::Medium, 11.0, FAINT, LEFT);
                ry += 22.0;
                // the frame pacing panel: FPS, frame time and latency on one timeline
                let on = st.pace_on;
                p.tick(x + 16.0, ry + 12.0, 18.0, on);
                p.text(x + 44.0, ry + 2.0, cw - 60.0, 22.0, "Frame pacing panel", Face::Semi, 14.0, if on { TEXT } else { MUTED }, LEFT);
                p.text(x + 44.0, ry + 21.0, cw - 60.0, 16.0, "FPS, frame time and latency on one timeline", Face::Medium, 11.0, FAINT, LEFT);
                p.fill(x + 16.0, ry + row_h - 1.0, cw - 32.0, 1.0, LINE3);
                p.hit(x + 10.0, ry, cw - 20.0, row_h, Act::PaceOn);
                ry += row_h;
                // how long it shows: only while the panel is on
                if on {
                let tc = TEXT;
                p.text(x + 44.0, ry, 80.0, 34.0, "SHOW", Face::Semi, 12.0, MUTED, LEFT);
                let mut bx = x + 120.0;
                for m in [1, 2, 5] {
                    p.tick(bx, ry + 9.0, 16.0, st.pace_mins == m);
                    let l = format!("{m} MIN");
                    p.text(bx + 22.0, ry, 60.0, 34.0, &l, Face::Semi, 12.0, tc, LEFT);
                    p.hit(bx - 4.0, ry, 80.0, 34.0, Act::PaceMins(m));
                    bx += 84.0;
                }
                p.fill(x + 16.0, ry + 33.0, cw - 32.0, 1.0, LINE3);
                ry += 34.0;
                }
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
    *CARD_FIRST.lock().unwrap() = firsts;
    let _ = &np;
}
