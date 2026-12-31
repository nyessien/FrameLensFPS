//! App settings: the sidebar and its pages.

use super::*;

pub(super) fn tab_app(p: &mut P, st: &Settings, ed: &Editing) {
    // pages that joined others: Numbers (6) went to the Look tab, On the
    // desktop (2) joined While gaming (1), Game info (10) joined Game detection (9)
    let page = match APP_PAGE.load(std::sync::atomic::Ordering::Relaxed) { 6 => 0, 2 => 1, 10 => 9, n => n };
    // the column: it doesn't scroll (it's never longer than the window);
    // only the page beside it does
    let maxy_before = p.maxy;
    let (cx, cy, cw) = (32.0, 116.0 + APP_SCROLL.with(|c| c.get()), 250.0);
    p.fill(cx, cy, cw, 800.0, CARD);
    p.border(cx, cy, cw, 800.0, LINE);
    let gm = st.game_mode.clamp(0, 3) as usize;
    let dm = st.desk_mode.clamp(0, 2) as usize;
    // the tags: 0 grey, 1 lit, 2 amber (something needs a look)
    let alerts_on = st.limits.iter().filter(|l| l.on).count();
    // when it shows: one tag when both say the same, else both
    let shows_tag = if GAME_TAGS[gm] == DESK_TAGS[dm] { GAME_TAGS[gm].to_string() } else { format!("{} \u{b7} {}", GAME_TAGS[gm], DESK_TAGS[dm]) };
    // the Hardware page's tag: TUNED (lit) when anything is, else STOCK
    let tune = crate::tuning::now();
    let tuned = tune.gpu.tuned() || tune.cpu.tuned() || tune.ram.tuned();
    let items: [(u8, &str, bool, Option<(String, u8)>); 9] = [
        (0, "Overlay", false, Some(((if st.overlay { "ON" } else { "OFF" }).into(), st.overlay as u8))),
        (1, "When it shows", true, Some((shows_tag, (st.overlay && (gm != 0 || dm != 0)) as u8))),
        (7, "Alerts", true, Some((format!("{alerts_on} ON"), (alerts_on > 0) as u8))),
        (8, "Sources", false, Some(sources_status(st))),
        (11, "Hardware", false, Some(((if tuned { "TUNED" } else { "STOCK" }).into(), tuned as u8))),
        (9, "Games", false, Some(((if st.read_settings { "BETA" } else { "OFF" }).into(), st.read_settings as u8))),
        (3, "Hotkeys", false, None),
        (4, "Backup, restore and reset", false, None),
        (5, "About FrameLens", false, None),
    ];
    let mut y = cy + 16.0;
    p.heading(cx + 16.0, y, "OVERLAY");
    y += 24.0;
    for (n, (id, name, sub, tag)) in items.iter().enumerate() {
        if n == 3 {
            y += 8.0;
            p.fill(cx + 12.0, y, cw - 24.0, 1.0, LINE);
            y += 14.0;
            p.heading(cx + 16.0, y, "APP");
            y += 24.0;
        }
        let on = *id == page;
        let dim = !st.overlay && (*id == 1 || *id == 7);
        if on {
            p.fill(cx + 8.0, y, cw - 16.0, 40.0, 0x16202B);
            p.fill(cx + 8.0, y, 3.0, 40.0, lime());
        }
        let ix = cx + 22.0 + if *sub { 16.0 } else { 0.0 };
        // the name runs up to its tag, or the column's edge when it has none
        let right = match tag { Some((t, _)) => cx + cw - 20.0 - (p.width(t, Face::Bold, 10.0) + 12.0) - 8.0, None => cx + cw - 16.0 };
        p.text(ix, y, right - ix, 40.0, name, Face::Semi, 14.0, if dim { FAINT } else if on { TEXT } else { 0xC9D1D9 }, LEFT);
        if *id == 11 {
            // Hardware is new: a small BETA tag after its name
            beta(p, ix + p.width(name, Face::Semi, 14.0) + 8.0, y + 12.0);
        }
        if let Some((t, lit)) = tag {
            let tw = p.width(t, Face::Bold, 10.0) + 12.0;
            let tx = cx + cw - 20.0 - tw;
            if *lit == 2 {
                p.fill(tx, y + 11.0, tw, 18.0, AMBER);
                p.text(tx, y + 11.0, tw, 18.0, t, Face::Bold, 10.0, ink(), CENTRE);
            } else if *lit == 1 {
                p.fill(tx, y + 11.0, tw, 18.0, lime());
                p.text(tx, y + 11.0, tw, 18.0, t, Face::Bold, 10.0, ink(), CENTRE);
            } else {
                p.fill(tx, y + 11.0, tw, 18.0, LINE2);
                p.text(tx, y + 11.0, tw, 18.0, t, Face::Bold, 10.0, MUTED, CENTRE);
            }
        }
        p.hit(cx + 8.0, y, cw - 16.0, 40.0, Act::AppPage(*id));
        y += 42.0;
    }
    // the column doesn't count towards how long the page is
    p.maxy = maxy_before;
    // the page beside it
    let (x, w) = (cx + cw + 24.0, 1568.0 - (cx + cw + 24.0));
    let (title, desc) = match page {
        0 => ("Overlay", "The master switch. When it's off, nothing shows in games or on the desktop."),
        1 => ("When it shows", "What the overlay shows while a game runs, and when no game is running."),
        7 => ("Alerts", "Warnings when a reading passes a limit, even for readings that aren't on your overlay. Click a limit to change it. \"auto\" limits suit this PC's CPU and graphics card; clear one to go back to auto."),
        8 => ("Sources", "Where FrameLens gets its readings. It sorts this out by itself; change things here only if a reading is missing or wrong."),
        9 => ("Games", "How FrameLens tells which app is your game, and what it reads about it. **All read only: nothing is changed, and nothing is sent except where a card says so.**"),
        3 => ("Hotkeys", "Every key in one place. Click a key, then press the new one (Backspace clears it, Esc keeps it)."),
        4 => ("Backup, restore and reset", "Your settings and game profiles in one file, and ways to start fresh."),
        11 => ("Hardware", "What stock means on this PC, and how your GPU, CPU and RAM are tuned now. Stock figures fill in by themselves where FrameLens can read them (AUTO); click one to type your own (YOURS)."),
        _ => ("About FrameLens", ""),
    };
    p.text(x, 116.0, w, 32.0, title, Face::Bold, 24.0, TEXT, LEFT);
    if page == 11 {
        // tuning is new: marked BETA by its title
        let tw = p.width(title, Face::Bold, 24.0);
        beta(p, x + tw + 12.0, 124.0);
    }
    // the description wraps rather than running across the whole window
    let dh = if desc.is_empty() { 20.0 } else { p.para(x, 150.0, w, desc, 13.0, MUTED) };
    let mut y = (150.0 + dh + 16.0).max(186.0);
    if !st.overlay && page == 1 {
        p.fill(x, y, w, 40.0, 0x2A2210);
        p.border(x, y, w, 40.0, 0x5A4614);
        p.text(x + 14.0, y, w - 28.0, 40.0, "The overlay is switched off, so this has no effect until you switch it back on (Overlay, or the show / hide key).",
               Face::Medium, 12.5, 0xFFD27A, LEFT);
        y += 52.0;
    }
    let card = |p: &mut P, y: f64, h: f64| {
        p.fill(x, y, w, h, CARD);
        p.border(x, y, w, h, LINE);
    };
    let tick_row = |p: &mut P, y: f64, on: bool, label: &str, sub: &str, act: Act, dim: bool| {
        p.tick(x + 16.0, y + 3.0, 16.0, on);
        p.text(x + 44.0, y - 4.0, w - 60.0, 24.0, label, Face::Semi, 14.0, if dim { FAINT } else { TEXT }, LEFT);
        if !sub.is_empty() {
            p.para(x + 44.0, y + 18.0, w - 60.0, sub, 11.5, FAINT);
        }
        p.hit(x + 10.0, y - 6.0, 520.0, if sub.is_empty() { 30.0 } else { 46.0 }, act);
    };
    let key_box = |p: &mut P, y: f64, label: &str, key: (u32, u32), editing: bool, act: Act, sub: &str| {
        card(p, y, if sub.is_empty() { 58.0 } else { 78.0 });
        p.text(x + 16.0, y + 12.0, 500.0, 34.0, label, Face::Semi, 14.0, TEXT, LEFT);
        if !sub.is_empty() {
            p.text(x + 16.0, y + 44.0, w - 280.0, 20.0, sub, Face::Medium, 11.5, FAINT, LEFT);
        }
        let hk = if editing { "press keys\u{2026}".to_string() } else { hotkey_text(key) };
        // beside the box: why a key was refused, or that another app holds it
        let which = match act { Act::EditPeek => 1, Act::EditReset => 3, Act::EditGsKey(j) => 4 + (j as usize).min(3), _ => 0 };
        let note = HK_NOTE.lock().unwrap().clone();
        if editing && !note.is_empty() {
            p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, &note, Face::Semi, 12.0, 0xFFB74D, RIGHT);
        } else if !editing && key.1 != 0 && key.0 == 0 && !(0x70..=0x87).contains(&key.1) {
            p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, "Off: needs Ctrl, Shift or Alt. Click to pick a new key", Face::Semi, 12.0, 0xFFB74D, RIGHT);
        } else if !editing && HK_TAKEN[which].load(std::sync::atomic::Ordering::Relaxed) {
            p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, "Taken by another app: pick another key", Face::Semi, 12.0, 0xFF6B6B, RIGHT);
        }
        p.fill(x + w - 236.0, y + 14.0, 220.0, 30.0, BG);
        p.border(x + w - 236.0, y + 14.0, 220.0, 30.0, if editing { lime() } else { LINE2 });
        p.text(x + w - 226.0, y + 14.0, 200.0, 30.0, &hk, Face::Mono, 13.0, lime(), LEFT);
        p.hit(x + w - 236.0, y + 14.0, 220.0, 30.0, act);
    };
    let choices = |p: &mut P, y: f64, names: &[&str], cur: usize, act: fn(i32) -> Act| {
        let n = names.len() as f64;
        let bw = (w - 32.0 - 8.0 * (n - 1.0)) / n;
        for (i, nm) in names.iter().enumerate() {
            p.button(x + 16.0 + i as f64 * (bw + 8.0), y, bw, 36.0, nm, i == cur, 12.5, act(i as i32));
        }
    };
    match page {
        0 => {
            card(p, y, 64.0);
            // a switch
            let (sx, sy) = (x + 16.0, y + 20.0);
            let k = p.k;
            p.cv.round_rect(p.s(sx), p.s(sy), p.s(46.0), p.s(24.0), (12.0 * k) as f32, if st.overlay { lime() } else { LINE2 }, 1.0);
            let kx = if st.overlay { sx + 25.0 } else { sx + 3.0 };
            p.cv.round_rect(p.s(kx), p.s(sy + 3.0), p.s(18.0), p.s(18.0), (9.0 * k) as f32, if st.overlay { ink() } else { TEXT }, 1.0);
            p.text(x + 76.0, y, 400.0, 64.0, "Overlay on", Face::Bold, 16.0, TEXT, LEFT);
            p.hit(x + 10.0, y + 10.0, 300.0, 44.0, Act::Overlay);
            // the key lives on the Hotkeys page; here it's just named, with a way there
            let link = "CHANGE IN HOTKEYS \u{203a}";
            let lkw = p.width(link, Face::Bold, 11.5) + 8.0;
            p.text(x + w - 16.0 - lkw, y, lkw, 64.0, link, Face::Bold, 11.5, lime(), RIGHT);
            p.hit(x + w - 20.0 - lkw, y + 16.0, lkw + 8.0, 32.0, Act::AppPage(3));
            let kt = format!("Show / hide with {}", hotkey_text(st.hotkey));
            p.text(x + 330.0, y, w - 360.0 - lkw, 64.0, &kt, Face::Semi, 12.5, MUTED, RIGHT);
            y += 76.0;
            card(p, y, 96.0);
            p.heading(x + 16.0, y + 12.0, "RIGHT NOW");
            if st.overlay {
                let summ = if st.desk_summary { ", with a summary after each game" } else { "" };
                p.text(x + 16.0, y + 36.0, w - 32.0, 22.0, &format!("In a game: {}", GAME_MODES[gm].to_lowercase()), Face::Semi, 13.5, TEXT, LEFT);
                p.text(x + 16.0, y + 60.0, w - 32.0, 22.0, &format!("On the desktop: {}{summ}", DESK_MODES[dm].to_lowercase()), Face::Semi, 13.5, TEXT, LEFT);
            } else {
                p.text(x + 16.0, y + 36.0, w - 32.0, 22.0, "Nothing shows anywhere.", Face::Semi, 13.5, TEXT, LEFT);
            }
            y += 108.0;
            // your screen: refresh rate, VRR range and the frame cap tip
            let sc = crate::screen::screen();
            card(p, y, 150.0);
            p.heading(x + 16.0, y + 12.0, "YOUR SCREEN");
            let hz_txt = if sc.hz > 0 { format!("{} Hz", sc.hz) } else { "not found".into() };
            p.text(x + 16.0, y + 34.0, 200.0, 28.0, "Refresh rate", Face::Semi, 14.0, TEXT, LEFT);
            p.text(x + 200.0, y + 34.0, 400.0, 28.0, &format!("{hz_txt} \u{b7} from Windows"), Face::Medium, 13.0, MUTED, LEFT);
            p.text(x + 16.0, y + 64.0, 200.0, 28.0, "VRR range", Face::Semi, 14.0, TEXT, LEFT);
            let (lo, hi) = crate::screen::range(st).unwrap_or((48, sc.hz.max(60)));
            let from = if st.vrr_min > 0 { "lowest set by you" } else if sc.vrr.is_some() { "from the monitor" } else { "not reported: assumed" };
            let rng = if sc.hz == 0 && st.vrr_min == 0 { "not found".to_string() } else { format!("{lo} to {hi} Hz \u{b7} {from}") };
            p.text(x + 200.0, y + 64.0, 420.0, 28.0, &rng, Face::Medium, 13.0, MUTED, LEFT);
            // the lowest rate, if the monitor doesn't say (or says wrong)
            let bx = x + w - 266.0;
            p.text(bx - 70.0, y + 64.0, 64.0, 28.0, "LOWEST", Face::Semi, 11.0, FAINT, RIGHT);
            if sc.hz == 0 {
                p.off = Some("Windows didn't give this screen's refresh rate, so there's no range to set".into());
            }
            p.button(bx, y + 64.0, 28.0, 28.0, "<", false, 12.0, Act::VrrMin((lo as i32 - 1).max(1)));
            p.fill(bx + 32.0, y + 64.0, 64.0, 28.0, BG);
            p.border(bx + 32.0, y + 64.0, 64.0, 28.0, LINE2);
            p.text(bx + 32.0, y + 64.0, 64.0, 28.0, &lo.to_string(), Face::Mono, 13.0, lime(), CENTRE);
            p.button(bx + 100.0, y + 64.0, 28.0, 28.0, ">", false, 12.0, Act::VrrMin((lo as i32 + 1).min(hi as i32 - 1)));
            p.button(bx + 136.0, y + 64.0, 114.0, 28.0, "AUTO", st.vrr_min == 0, 11.0, Act::VrrMin(0));
            p.off = None;
            let sub = if sc.hz > 0 { format!("When FPS stays above {} Hz: cap at {} (beside the overlay once a game, and in the summary)", sc.hz, crate::screen::cap(sc.hz)) }
                      else { "When FPS goes above the refresh rate".into() };
            tick_row(p, y + 104.0, st.vrr_tip, "Frame cap note", &sub, Act::VrrTip, false);
            y += 162.0;
            card(p, y, 70.0);
            let auto_on = st.autostart && crate::autostart::is_on();
            tick_row(p, y + 18.0, auto_on, "Start with Windows",
                     "opens FrameLens in the tray when you sign in, with the overlay on; a Startup folder shortcut, nothing in the registry", Act::Autostart(!auto_on), false);
            y += 82.0;
            card(p, y, 70.0);
            tick_row(p, y + 18.0, st.credit_mark, "Show the FrameLens mark on result cards",
                     "benchmark results, the summary after a game and saved benchmark pictures; never on the overlay while a game runs", Act::CreditMark, false);
            y += 82.0;
            card(p, y, 70.0);
            tick_row(p, y + 18.0, st.dash, "Dashboard",
                     "a big view of your sensors for a second screen, opened from the DASHBOARD button; the overlay keeps running", Act::DashOn, false);
            y += 82.0;
            card(p, y, 70.0);
            tick_row(p, y + 18.0, st.hide_na, "Hide readings with no data",
                     "no sensor for it, or HWiNFO64 not running: the reading leaves the overlay and dashboard until it has data", Act::HideNa, false);
            y += 82.0;
            card(p, y, 84.0);
            p.heading(x + 16.0, y + 12.0, "THIS WINDOW'S SIZE \u{b7} it scrolls when taller than the screen");
            choices(p, y + 36.0, &["SMALL", "NORMAL", "LARGE"], st.win_size.clamp(0, 2) as usize, Act::WinSize);
        }
        1 => {
            // two columns: while a game runs, and when none is
            let gap = 16.0;
            let half = (w - gap) / 2.0;
            let (lx, rx) = (x, x + half + gap);
            let colh = 452.0;
            let col_card = |p: &mut P, cx: f64| {
                p.fill(cx, y, half, colh, CARD);
                p.border(cx, y, half, colh, LINE);
            };
            let col_tick = |p: &mut P, cx: f64, ty: f64, on: bool, label: &str, sub: &str, act: Act, dim: bool| {
                p.tick(cx + 16.0, ty + 3.0, 16.0, on);
                p.text(cx + 44.0, ty - 4.0, half - 60.0, 24.0, label, Face::Semi, 14.0, if dim { FAINT } else { TEXT }, LEFT);
                if !sub.is_empty() {
                    p.text(cx + 44.0, ty + 18.0, half - 60.0, 18.0, sub, Face::Medium, 11.5, FAINT, LEFT);
                }
                p.hit(cx + 10.0, ty - 6.0, half - 20.0, if sub.is_empty() { 30.0 } else { 46.0 }, act);
            };
            // while a game is running
            col_card(p, lx);
            p.heading(lx + 16.0, y + 12.0, "WHILE A GAME IS RUNNING");
            let names: Vec<&str> = GAME_ORDER.iter().map(|&v| GAME_MODES[v as usize]).collect();
            for (i, (nm, &v)) in names.iter().zip(GAME_ORDER.iter()).enumerate() {
                p.button(lx + 16.0, y + 38.0 + i as f64 * 40.0, half - 32.0, 34.0, nm, gm as i32 == v, 12.0, Act::GameMode(v));
            }
            let dim = gm == 0;
            let sy = y + 210.0;
            p.fill(lx + 16.0, sy - 10.0, half - 32.0, 1.0, LINE3);
            p.heading(lx + 16.0, sy, if dim { "SPEAK UP FOR \u{b7} with the small views" } else { "SPEAK UP FOR" });
            if dim {
                p.off = Some("Speak up for only works with the small FPS views or NOTHING UNTIL A PROBLEM: the full overlay shows everything".into());
            }
            let qn = ["OFF", "CRITICAL ONLY", "CRITICAL AND LASTING WARNINGS"];
            let mut bx = lx + 16.0;
            for (i, nm) in qn.iter().enumerate() {
                let bw = p.width(nm, Face::Semi, 12.0) + 30.0;
                p.button(bx, sy + 24.0, bw, 32.0, nm, st.quiet_alerts == i as i32, 12.0, Act::QuietAlerts(i as i32));
                bx += bw + 8.0;
            }
            let sub = match st.quiet_alerts {
                0 => "Still checked in the background: peek shows them, and the summary lists them after the game",
                1 => "Only critical alerts show; warnings are still counted for the summary",
                _ => "Critical alerts show at once; a warning once it has lasted 10 s (an amber dot with SMALL FPS ONLY)",
            };
            p.text(lx + 16.0, sy + 60.0, half - 32.0, 20.0, sub, Face::Medium, 11.0, FAINT, LEFT);
            col_tick(p, lx, sy + 104.0, st.quiet_drops, "Big FPS drops and stutters", "when FPS falls well below its usual for a couple of seconds, or a stutter", Act::QuietDrops, dim);
            col_tick(p, lx, sy + 154.0, st.quiet_hold, "Hold Windows notifications until the game closes", "warnings wait and come afterwards; critical ones still show at once", Act::QuietHold, dim);
            p.off = None;
            // when no game is running
            col_card(p, rx);
            p.heading(rx + 16.0, y + 12.0, "WHEN NO GAME IS RUNNING");
            for (i, nm) in DESK_MODES.iter().enumerate() {
                p.button(rx + 16.0, y + 38.0 + i as f64 * 40.0, half - 32.0, 34.0, nm, i == dm, 12.0, Act::DeskMode(i as i32));
            }
            let ddim = dm != 1;
            let ty0 = y + 170.0;
            p.fill(rx + 16.0, ty0 - 10.0, half - 32.0, 1.0, LINE3);
            p.heading(rx + 16.0, ty0, if ddim { "STRIP SHOWS \u{b7} with SENSORS STRIP" } else { "STRIP SHOWS" });
            if ddim {
                p.off = Some("These only show with SENSORS STRIP chosen above".into());
            }
            let parts = [(1, "GPU load and temperature"), (2, "CPU load and temperature"), (4, "RAM in use"), (8, "SSD temperature")];
            let pw = (half - 32.0) / 2.0;
            for (i, (bt, nm)) in parts.iter().enumerate() {
                let (tx, ty) = (rx + 16.0 + (i % 2) as f64 * pw, ty0 + 30.0 + (i / 2) as f64 * 32.0);
                p.tick(tx, ty, 16.0, st.strip_parts & bt != 0);
                p.text(tx + 26.0, ty - 4.0, pw - 30.0, 24.0, nm, Face::Semi, 13.5, if ddim { FAINT } else { TEXT }, LEFT);
                p.hit(tx - 6.0, ty - 8.0, pw - 4.0, 32.0, Act::StripPart(*bt));
            }
            p.off = None;
            let my = ty0 + 110.0;
            p.fill(rx + 16.0, my - 12.0, half - 32.0, 1.0, LINE3);
            col_tick(p, rx, my, st.desk_summary, "Show a summary when a game closes", "average FPS, 1% low, peak temperatures, stutters and latency", Act::DeskSummary, false);
            let sd = !st.desk_summary;
            if sd {
                p.off = Some("Tick Show a summary when a game closes first".into());
            }
            p.text(rx + 44.0, my + 46.0, 130.0, 24.0, "Shows for", Face::Semi, 13.0, if sd { FAINT } else { TEXT }, LEFT);
            let slw = (half - 44.0 - 130.0 - 80.0).max(120.0);
            p.slider(rx + 44.0 + 120.0, my + 56.0, slw, st.summary_secs, 15, 180, Slider::Summary);
            p.text(rx + 44.0 + 130.0 + slw, my + 46.0, 70.0, 24.0, &format!("{} s", st.summary_secs), Face::Mono, 13.0, if sd { FAINT } else { lime() }, LEFT);
            col_tick(p, rx, my + 88.0, st.summary_skip, "Skip it for sessions under 2 minutes", "launchers opening and closing", Act::SummarySkip, sd);
            p.off = None;
            y += colh + 12.0;
            // the peek key: named here, set on the Hotkeys page
            card(p, y, 58.0);
            p.text(x + 16.0, y, 400.0, 58.0, "Peek at the full overlay (hold)", Face::Semi, 14.0, TEXT, LEFT);
            let link = "CHANGE IN HOTKEYS \u{203a}";
            let lkw = p.width(link, Face::Bold, 11.5) + 8.0;
            p.text(x + w - 16.0 - lkw, y, lkw, 58.0, link, Face::Bold, 11.5, lime(), RIGHT);
            p.hit(x + w - 20.0 - lkw, y + 13.0, lkw + 8.0, 32.0, Act::AppPage(3));
            let kt = if st.peek_key.1 == 0 { "No key set".to_string() } else { hotkey_text(st.peek_key) };
            p.text(x + 420.0, y, w - 460.0 - lkw, 58.0, &kt, Face::Mono, 13.0, MUTED, RIGHT);
            y += 70.0;
            p.para(x, y, w, "**Benchmarks keep their own rules, so quiet mode never hides figures you're measuring.** A game counts as closed once it has quit, not when you switch away.", 12.0, FAINT);
        }
        7 => {
            // how you're warned: four ticks in a row
            card(p, y, 74.0);
            p.heading(x + 16.0, y + 12.0, "HOW YOU'RE WARNED");
            let ways = [("Pop-up on the overlay", st.notify_popup), ("Windows notification", st.notify_windows),
                        ("Number turns amber / red", st.notify_colour), ("Sound", st.notify_sound)];
            let mut wx = x + 16.0;
            for (i, (l, on)) in ways.iter().enumerate() {
                let ww = p.width(l, Face::Semi, 13.0) + 46.0;
                p.border(wx, y + 34.0, ww, 30.0, LINE2);
                p.tick(wx + 10.0, y + 41.0, 16.0, *on);
                p.text(wx + 34.0, y + 34.0, ww - 38.0, 30.0, l, Face::Semi, 13.0, TEXT, LEFT);
                p.hit(wx, y + 34.0, ww, 30.0, Act::Notify(i as u8));
                wx += ww + 8.0;
            }
            y += 86.0;
            // why the colours change
            let why = "**Amber and red come from the limits below.** A reading turns amber when it reaches its warning level and red when it passes its limit. Every style does the same: the figure changes colour, and glass styles tint their panel too. Change a limit and the colours follow; untick Number turns amber / red to keep the normal colours.";
            let tw_ = w - 32.0;
            let wh = p.para_h(tw_, why, 12.0);
            card(p, y, 44.0 + wh);
            p.heading(x + 16.0, y + 12.0, "WHY COLOURS CHANGE");
            p.para(x + 16.0, y + 34.0, tw_, why, 12.0, MUTED);
            y += 44.0 + wh + 12.0;
            // the alerts that are on
            // the 8 that matter most (temperatures first); the rest with SHOW ALL
            const PRIORITY: [&str; 20] = ["gpu_t", "gpu_hot", "cpu_t", "gpu_mem", "ssd_t", "ram_t", "fps", "vram", "pin16", "pin16w",
                                          "fan_slow", "cpu_pwr", "gpu_pwr", "ram", "spike", "lat", "low1", "ssd_free", "anim", "ssd_act"];
            let mut on: Vec<usize> = (0..ALERTS.len()).filter(|&i| st.limits.get(i).map_or(false, |l| l.on)).collect();
            on.sort_by_key(|&i| PRIORITY.iter().position(|k| *k == ALERTS[i].key).unwrap_or(99));
            let total_on = on.len();
            on.truncate(8);
            let all = ALERT_ALL.load(std::sync::atomic::Ordering::Relaxed);
            let th = if on.is_empty() { 40.0 } else { 30.0 + on.len() as f64 * 34.0 };
            card(p, y, th + 40.0);
            p.heading(x + 16.0, y + 12.0, &if total_on > on.len() { format!("ALERTS THAT ARE ON \u{b7} the {} that matter most, of {total_on}", on.len()) }
                                        else { "ALERTS THAT ARE ON".to_string() });
            p.button(x + w - 166.0, y + 8.0, 150.0, 24.0, if all { "HIDE THE REST" } else { "SHOW ALL" }, false, 11.0, Act::AlertAll);
            if on.is_empty() {
                p.text(x + 16.0, y + 38.0, w - 32.0, 30.0, "None yet: + ADD AN ALERT shows every reading that can have an alert.", Face::Medium, 12.5, FAINT, LEFT);
            } else {
                ALERT_GROUP_NAMES.with(|c| c.set(true));
                alert_rows(p, st, ed, x + 1.0, y + 36.0, w - 2.0, &on);
                ALERT_GROUP_NAMES.with(|c| c.set(false));
            }
            y += th + 52.0;
            // every reading, folded away
            if all {
                y = alert_groups(p, st, ed, x, y, w) + 4.0;
            } else {
                card(p, y, 44.0);
                p.text(x + 16.0, y, 400.0, 44.0, "Every reading and its limits", Face::Semi, 14.0, TEXT, LEFT);
                p.text(x + w - 216.0, y, 200.0, 44.0, &format!("show all {} \u{203a}", ALERTS.len()), Face::Medium, 12.5, MUTED, RIGHT);
                p.hit(x, y, w, 44.0, Act::AlertAll);
                y += 56.0;
            }
            stutter_card(p, st, x, y, w);
        }
        8 => {
            // running now: a dot each, green when working
            // only what's running, unless unfolded; the rest fold into one line
            let all = source_cards();
            let all: Vec<_> = all.into_iter().take(8).collect();
            let idle: Vec<String> = all.iter().filter(|c| c.4 == 1).map(|c| c.0.clone()).collect();
            let show_all = SRC_ALL.load(std::sync::atomic::Ordering::Relaxed);
            let list: Vec<_> = all.iter().filter(|c| show_all || c.4 != 1).cloned().collect();
            let n = list.len();
            let rows = (n + 1) / 2;
            let rh = 30.0;
            let fold_h = if idle.is_empty() { 0.0 } else { 30.0 };
            card(p, y, 44.0 + rows as f64 * rh + fold_h);
            p.heading(x + 16.0, y + 12.0, "RUNNING NOW");
            let (tag, lvl) = sources_status(st);
            let tag = match tag.as_str() { "ALL OK" => "ALL TICKED READINGS WORKING".to_string(), "NO FPS" => "PRESENTMON ISN'T RUNNING: NO FPS".to_string(), _ => tag.replace("MISSING", "TICKED READINGS MISSING") };
            let tgw = p.width(&tag, Face::Bold, 10.0) + 14.0;
            p.fill(x + w - 16.0 - tgw, y + 10.0, tgw, 18.0, if lvl == 2 { AMBER } else { lime() });
            p.text(x + w - 16.0 - tgw, y + 10.0, tgw, 18.0, &tag, Face::Bold, 10.0, ink(), CENTRE);
            if !idle.is_empty() {
                let fy = y + 40.0 + rows as f64 * rh;
                let t = if show_all { "HIDE THE TOOLS THAT AREN'T RUNNING \u{2039}".to_string() }
                        else { format!("{} OPTIONAL TOOL{} NOT RUNNING ({}) \u{203a}", idle.len(), if idle.len() == 1 { "" } else { "S" }, idle.join(", ").to_uppercase()) };
                let tw = p.width(&t, Face::Bold, 11.0).min(w - 32.0);
                p.text(x + 16.0, fy, tw + 4.0, 24.0, &t, Face::Bold, 11.0, lime(), LEFT);
                p.hit(x + 10.0, fy, tw + 16.0, 24.0, Act::SrcAll);
            }
            let colw = (w - 48.0) / 2.0;
            for (i, (name, state, gives, note, kind)) in list.iter().enumerate() {
                let (sx, sy) = (x + 16.0 + (i % 2) as f64 * (colw + 16.0), y + 36.0 + (i / 2) as f64 * rh);
                let ok = *kind != 1;
                let d = 9.0;
                p.cv.round_rect(p.s(sx), p.s(sy + rh / 2.0 - d / 2.0), p.s(d), p.s(d), (d * p.k / 2.0) as f32, if ok { 0x7EE787 } else { 0x3A424D }, 1.0);
                p.text(sx + 18.0, sy, colw * 0.32, rh, name, Face::Semi, 13.5, if ok { TEXT } else { MUTED }, LEFT);
                let short = if note.starts_with("Optional") { "optional".to_string() }
                            else if note.contains(".dll") || note.is_empty() { String::new() } else { note.to_lowercase() };
                let right = if ok { gives.clone() }
                            else if short.is_empty() { state.to_lowercase() } else { format!("{} \u{b7} {short}", state.to_lowercase()) };
                // the note gets all the room after the name
                let nw = p.width(name, Face::Semi, 13.5) + 30.0;
                // (a space at the end: the last letter isn't shaved at the edge)
                p.text(sx + nw, sy, colw - nw, rh, &format!("{right} "), Face::Medium, 11.5, FAINT, RIGHT);
            }
            y += 56.0 + rows as f64 * rh + fold_h;
            // the order: one line of chips, or the arrows while changing it
            if SRC_EDIT.load(std::sync::atomic::Ordering::Relaxed) {
                let oh = source_order_rows(p, st, x, y, w);
                p.button(x + w - 96.0, y + 8.0, 80.0, 24.0, "DONE", true, 11.0, Act::SrcEdit);
                y += oh + 12.0;
            } else {
                card(p, y, 82.0);
                p.heading(x + 16.0, y + 12.0, "SOURCE ORDER \u{b7} each reading comes from the first one that has it");
                p.button(x + w - 96.0, y + 8.0, 80.0, 24.0, "CHANGE", false, 11.0, Act::SrcEdit);
                let mut chx = x + 16.0;
                for (i, o) in st.src_order.iter().enumerate() {
                    let l = src_label(o);
                    let cwid = p.width(l, Face::Semi, 12.5) + 22.0;
                    if i == 0 {
                        p.fill(chx, y + 40.0, cwid, 28.0, lime());
                        p.text(chx, y + 40.0, cwid, 28.0, l, Face::Semi, 12.5, ink(), CENTRE);
                    } else {
                        p.border(chx, y + 40.0, cwid, 28.0, LINE2);
                        p.text(chx, y + 40.0, cwid, 28.0, l, Face::Semi, 12.5, TEXT, CENTRE);
                    }
                    chx += cwid;
                    if i + 1 < st.src_order.len() {
                        p.text(chx, y + 40.0, 22.0, 28.0, "\u{203a}", Face::Semi, 14.0, FAINT, CENTRE);
                        chx += 22.0;
                    }
                }
                y += 94.0;
            }
            // where each reading comes from, folded away
            if SRC_TABLE.load(std::sync::atomic::Ordering::Relaxed) {
                p.text(x, y, 600.0, 24.0, "WHERE EACH READING COMES FROM \u{b7} checked every 10 s", Face::Semi, 11.0, FAINT, LEFT);
                p.button(x + w - 96.0, y, 80.0, 24.0, "HIDE", false, 11.0, Act::SrcTable);
                y += 30.0;
                sources_table(p, st, x, y, w);
                y = p.maxy + 16.0;
            } else {
                card(p, y, 44.0);
                p.text(x + 16.0, y, 400.0, 44.0, "Where each reading comes from", Face::Semi, 14.0, TEXT, LEFT);
                p.text(x + w - 216.0, y, 200.0, 44.0, "show the table \u{203a}", Face::Medium, 12.5, MUTED, RIGHT);
                p.hit(x, y, w, 44.0, Act::SrcTable);
                y += 56.0;
            }
            // safe, and the troubleshooting tools
            card(p, y, 52.0);
            p.cv.round_rect(p.s(x + 16.0), p.s(y + 22.0), p.s(9.0), p.s(9.0), (4.5 * p.k) as f32, 0x7EE787, 1.0);
            p.text(x + 34.0, y, w - 500.0, 52.0, "Read only: never opens the game or reads its memory, injects nothing, installs no drivers.",
                   Face::Medium, 12.0, 0x7EE787, LEFT);
            p.button(x + w - 386.0, y + 12.0, 200.0, 28.0, "SAVE MY SENSOR LIST", false, 11.0, Act::SensorList);
            p.button(x + w - 176.0, y + 12.0, 160.0, 28.0, "OPEN DEBUG LOG", false, 11.0, Act::OpenLog);
            // hardware changes, folded to one line until asked for
            let y = y + 66.0;
            if HW_SHOW.load(std::sync::atomic::Ordering::Relaxed) {
                hw_log_card(p, x, y, w);
                p.button(x + w - 96.0, y + 10.0, 80.0, 24.0, "HIDE", false, 11.0, Act::HwShow);
            } else {
                let log = crate::hwchange::log();
                card(p, y, 44.0);
                p.text(x + 16.0, y, 200.0, 44.0, "Hardware changes", Face::Semi, 14.0, TEXT, LEFT);
                let t = match log.first() {
                    Some(c) => format!("{} \u{b7} last: {}, {}", log.len(), c.part.to_lowercase(), history::day_text(c.t)),
                    None => "none yet".into(),
                };
                p.text(x + 190.0, y, w - 420.0, 44.0, &t, Face::Medium, 12.0, FAINT, LEFT);
                p.text(x + w - 216.0, y, 200.0, 44.0, "show \u{203a}", Face::Medium, 12.5, MUTED, RIGHT);
                p.hit(x, y, w, 44.0, Act::HwShow);
            }
        }
        9 => {
            // recognising the game
            let np = now_playing();
            let now = if np.game.is_empty() { "No game in front right now".to_string() } else { format!("In front now: {} \u{b7} {}", np.game, np.exe) };
            p.text(x, y, w, 22.0, &now, Face::Semi, 13.0, if np.game.is_empty() { FAINT } else { 0x7EE787 }, LEFT);
            y += 32.0;
            p.text(x, y, w, 20.0, "RECOGNISING THE GAME", Face::Bold, 11.5, lime(), LEFT);
            y += 26.0;
            game_detection_card(p, st, ed, x, y, w, 560.0);
            y += 578.0;
            p.text(x, y, 300.0, 20.0, "READING ABOUT THE GAME", Face::Bold, 11.5, lime(), LEFT);
            y += 26.0;
            let x = x;
            // games' settings files: what's read, and the settings log
            const SET_INFO: &str = "Shows your frame limit, V-Sync, window mode and quality from each game's own settings file. **Read only: never changed, never sent.**";
            const SET_MORE: &str = "Looks in AppData, Documents, My Games and Saved Games, and Unity games' registry key. Files kept only in OneDrive's cloud are skipped. Off: no game files are read; the tech chips still show. A beta: each game saves its settings its own way, so more games are read with each report.";
            const LOG_INFO: &str = "Notes what each game's settings file says beside what the frames showed, in FrameLens's own folder. **Account and install IDs are never written.**";
            const LOG_MORE: &str = "If a game's settings aren't read, REPORT A GAME and paste that game's file.";
            let pw = w - 32.0;
            let h1 = p.para_h(pw, SET_INFO, 11.5) + 4.0 + p.para_h(pw, SET_MORE, 11.5);
            let h2 = p.para_h(pw, LOG_INFO, 11.5) + 4.0 + p.para_h(pw, LOG_MORE, 11.5);
            let ch = 72.0 + h1 + 14.0 + 1.0 + 14.0 + 28.0 + h2 + 16.0 + 34.0 + 18.0;
            card(p, y, ch);
            let head = "GAMES' SETTINGS FILES \u{b7} WHAT FRAMELENS READS";
            p.heading(x + 16.0, y + 12.0, head);
            let hw = p.width(head, Face::Semi, 12.0);
            beta(p, x + 26.0 + hw, y + 12.0);
            p.tick(x + 16.0, y + 42.0, 18.0, st.read_settings);
            p.text(x + 44.0, y + 40.0, 400.0, 22.0, "Read games' settings files", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, y + 36.0, 300.0, 30.0, Act::ReadSettings);
            let mut yy = y + 72.0;
            yy += p.para(x + 16.0, yy, pw, SET_INFO, 11.5, MUTED) + 4.0;
            yy += p.para(x + 16.0, yy, pw, SET_MORE, 11.5, FAINT) + 14.0;
            p.fill(x + 16.0, yy, w - 32.0, 1.0, LINE3);
            yy += 15.0;
            p.tick(x + 16.0, yy + 2.0, 18.0, st.set_log);
            p.text(x + 44.0, yy, 400.0, 22.0, "Keep a settings log", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, yy - 4.0, 260.0, 30.0, Act::SetLog);
            yy += 28.0;
            yy += p.para(x + 16.0, yy, pw, LOG_INFO, 11.5, MUTED) + 4.0;
            yy += p.para(x + 16.0, yy, pw, LOG_MORE, 11.5, FAINT) + 16.0;
            let (n, kb) = crate::upmode::log_size();
            let acts = [("OPEN FOLDER", Act::SetLogOpen), ("REPORT A GAME", Act::SetLogReport), ("CLEAR", Act::SetLogClear)];
            for (i, (lab, act)) in acts.into_iter().enumerate() {
                p.button(x + 16.0 + i as f64 * 176.0, yy, 164.0, 34.0, lab, false, 11.5, act);
            }
            let sz = if n == 0 { "Empty".to_string() } else { format!("{n} game{} \u{b7} {kb} KB", if n == 1 { "" } else { "s" }) };
            p.text(x + w - 236.0, yy + 6.0, 220.0, 22.0, &sz, Face::Medium, 11.5, FAINT, RIGHT);
            // NVIDIA Control Panel's V-Sync choice
            let y = y + ch + 12.0;
            const NV_INFO: &str = "Lets FrameLens say when the Control Panel forces V-Sync on or off for a game. **Read only, through NVIDIA's own driver interface: nothing is changed.**";
            let nh = p.para_h(pw, NV_INFO, 11.5);
            card(p, y, 72.0 + nh + 16.0);
            p.heading(x + 16.0, y + 12.0, "V-SYNC \u{b7} NVIDIA CONTROL PANEL");
            p.tick(x + 16.0, y + 42.0, 18.0, st.nv_vsync);
            p.text(x + 44.0, y + 40.0, 600.0, 22.0, "Read NVIDIA Control Panel's V-Sync setting", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, y + 36.0, 420.0, 30.0, Act::NvVsync);
            p.para(x + 16.0, y + 70.0, pw, NV_INFO, 11.5, MUTED);
            // game pictures, and what's looked up online for Epic, Xbox and GOG games
            let y = y + 72.0 + nh + 16.0 + 12.0;
            const ART_INFO: &str = "Covers and banners on each game's page in Games and on a session's page in History: from Steam, Xbox games or the game's own icon.";
            const ON_INFO: &str = "First from the store the game came from (Epic's own catalog copy, GOG, the Microsoft Store), then Steam's store by the game's name. **Only the game's name or store number is sent: nothing about you or your PC.**";
            const ON_MORE: &str = "Pictures need Game pictures set to PC + STEAM ONLINE above.";
            let ah = p.para_h(pw, ART_INFO, 11.5);
            let oh = p.para_h(pw, ON_INFO, 11.5) + 4.0 + p.para_h(pw, ON_MORE, 11.5);
            let pc = 66.0 + ah + 10.0 + 30.0 + oh + 16.0 + 34.0 + 18.0;
            card(p, y, pc);
            p.heading(x + 16.0, y + 12.0, "GAME PICTURES AND REQUIREMENTS");
            p.text(x + 16.0, y + 36.0, 140.0, 30.0, "Game pictures", Face::Semi, 13.5, TEXT, LEFT);
            let mut bx = x + 160.0;
            for (i, l) in ["OFF", "THIS PC", "PC + STEAM ONLINE"].iter().enumerate() {
                let bw = p.width(l, Face::Semi, 10.5) + 22.0;
                p.button(bx, y + 38.0, bw, 26.0, l, st.game_art == i as i32, 10.5, Act::GameArt(i as i32));
                bx += bw + 4.0;
            }
            p.button(x + w - 186.0, y + 38.0, 170.0, 26.0, "FIND PICTURES AGAIN", false, 10.5, Act::ArtAgain);
            let mut yy = y + 70.0;
            yy += p.para(x + 16.0, yy, pw, ART_INFO, 11.5, MUTED) + 10.0;
            p.tick(x + 16.0, yy + 2.0, 18.0, st.online_look);
            p.text(x + 44.0, yy, 600.0, 22.0, "Look up missing pictures and requirements online", Face::Semi, 13.5, TEXT, LEFT);
            p.hit(x + 12.0, yy - 4.0, 420.0, 30.0, Act::OnlineLook);
            yy += 30.0;
            yy += p.para(x + 16.0, yy, pw, ON_INFO, 11.5, MUTED) + 4.0;
            yy += p.para(x + 16.0, yy, pw, ON_MORE, 11.5, FAINT) + 16.0;
            let y = yy - 122.0;
            p.button(x + 16.0, y + 122.0, 300.0, 34.0, "CLEAR LOOKED UP MATCHES", false, 11.5, Act::OnlineClear);
            let nm = crate::online::count();
            let t = if nm == 0 { "None matched yet".to_string() } else { format!("{nm} game{} matched", if nm == 1 { "" } else { "s" }) };
            p.text(x + w - 236.0, y + 128.0, 220.0, 22.0, &t, Face::Medium, 11.5, FAINT, RIGHT);
                }
        3 => {
            key_box(p, y, "Show / hide overlay", st.hotkey, *ed == Editing::Hotkey, Act::EditHotkey, "");
            y += 70.0;
            key_box(p, y, "Peek at the full overlay (hold)", st.peek_key, *ed == Editing::PeekKey, Act::EditPeek, "");
            y += 70.0;
            key_box(p, y, "Reset frame figures (Average FPS and the lows start again)", st.reset_key, *ed == Editing::ResetKey, Act::EditReset, "");
            y += 70.0;
            // the Game settings section's keys, for changing the label mid recording
            for (j, l) in ["Game settings: next upscaler mode", "Game settings: previous upscaler mode",
                           "Game settings: next preset", "Game settings: show / hide the section"].iter().enumerate() {
                key_box(p, y, l, st.gs_keys[j], *ed == Editing::GsKey(j as u8), Act::EditGsKey(j as u8), "");
                y += 70.0;
            }
            card(p, y, 58.0);
            p.text(x + 16.0, y + 12.0, 500.0, 34.0, "Start / stop a benchmark", Face::Semi, 14.0, TEXT, LEFT);
            p.text(x + w - 236.0, y + 14.0, 220.0, 30.0, "Ctrl + Shift + B (fixed)", Face::Mono, 13.0, MUTED, LEFT);
            if HK_TAKEN[2].load(std::sync::atomic::Ordering::Relaxed) {
                p.text(x + w - 736.0, y + 14.0, 488.0, 30.0, "Taken by another app: use START RUN instead", Face::Semi, 12.0, 0xFF6B6B, RIGHT);
            }
        }
        11 => hardware_page(p, st, ed, x, y, w),
        4 => {
            card(p, y, 112.0);
            match crate::polish::note_text() {
                Some(n) => p.text(x + 16.0, y + 14.0, w - 32.0, 20.0, &n, Face::Medium, 12.5, lime(), LEFT),
                None => p.text(x + 16.0, y + 14.0, w - 32.0, 20.0, "Save everything to one file, or restore it on this or another PC.", Face::Medium, 12.5, MUTED, LEFT),
            }
            let acts = vec![("SAVE BACKUP", Act::BackupSave), ("RESTORE", Act::BackupLoad)];
            for (n, (lab, act)) in acts.into_iter().enumerate() {
                p.button(x + 16.0 + n as f64 * 216.0, y + 54.0, 200.0, 36.0, lab, false, 12.5, act);
            }
            let y = y + 124.0;
            const KEEP_INFO: &str = "Older sessions keep their totals and averages as one line each, so **History's weeks, months, years and day cards stay the same.**";
            const KEEP_MORE: &str = "Only a single session's minute graph goes, and it can't be brought back: copy the history folder in %APPDATA%\\FrameLens FPS first if you want it.";
            let kh = p.para_h(w - 32.0, KEEP_INFO, 11.5) + 4.0 + p.para_h(w - 32.0, KEEP_MORE, 11.5);
            card(p, y, 82.0 + kh + 14.0);
            p.heading(x + 16.0, y + 12.0, "GAME HISTORY \u{b7} KEEP MINUTE BY MINUTE DETAIL");
            choices(p, y + 36.0, &["FOREVER", "2 YEARS", "1 YEAR", "6 MONTHS"], st.hist_keep.clamp(0, 3) as usize, Act::HistKeep);
            let k1 = p.para(x + 16.0, y + 82.0, w - 32.0, KEEP_INFO, 11.5, MUTED);
            p.para(x + 16.0, y + 86.0 + k1, w - 32.0, KEEP_MORE, 11.5, FAINT);
            reset_card(p, x, y + 82.0 + kh + 14.0 + 12.0, w);
        }
        _ => {
            card(p, y, 262.0);
            p.text(x + 16.0, y + 14.0, w - 32.0, 26.0, &format!("{APP} {VERSION}"), Face::Bold, 18.0, TEXT, LEFT);
            // updates: looked for once a day on GitHub, never downloaded by themselves
            p.tick(x + 16.0, y + 216.0, 18.0, st.update_check);
            p.text(x + 44.0, y + 214.0, 420.0, 22.0, "Look for a newer version once a day", Face::Semi, 13.0, TEXT, LEFT);
            p.hit(x + 12.0, y + 210.0, 330.0, 30.0, Act::UpdateCheck);
            // a newer version: one click fetches it from GitHub, checks it and
            // puts it in place; then RESTART NOW
            let ph = crate::update::phase();
            match (crate::update::newer(), ph) {
                (_, crate::update::Phase::Ready(v)) => {
                    p.text(x + 400.0, y + 214.0, 360.0, 22.0, &format!("{v} is in place: restart to use it"), Face::Bold, 13.0, lime(), LEFT);
                    p.button(x + w - 166.0, y + 210.0, 150.0, 30.0, "RESTART NOW", true, 11.0, Act::UpdateRestart);
                }
                (_, crate::update::Phase::Busy(t)) => {
                    p.text(x + 400.0, y + 214.0, w - 420.0, 22.0, &t, Face::Semi, 12.5, lime(), LEFT);
                }
                (Some((v, _)), ph) => {
                    let failed = if let crate::update::Phase::Failed(e) = ph { Some(e) } else { None };
                    match &failed {
                        Some(e) => p.text(x + 400.0, y + 214.0, w - 900.0, 22.0, e, Face::Medium, 11.5, 0xF2A65A, LEFT),
                        None => p.text(x + 400.0, y + 214.0, 200.0, 22.0, &format!("{v} is out"), Face::Bold, 13.0, lime(), LEFT),
                    }
                    p.button(x + w - 470.0, y + 210.0, 150.0, 30.0, if failed.is_some() { "TRY AGAIN" } else { "UPDATE NOW" }, true, 11.0, Act::UpdateInstall);
                    p.button(x + w - 314.0, y + 210.0, 170.0, 30.0, "DOWNLOAD PAGE", false, 11.0, Act::UpdateGet);
                    p.button(x + w - 138.0, y + 210.0, 122.0, 30.0, "LATER", false, 11.0, Act::UpdateLater);
                }
                (None, _) => {
                    let t = crate::update::status();
                    p.text(x + 400.0, y + 214.0, w - 580.0, 22.0, &t, Face::Medium, 11.5, FAINT, LEFT);
                    p.button(x + w - 156.0, y + 210.0, 140.0, 30.0, "CHECK NOW", false, 11.0, Act::UpdateNow);
                }
            }
            // a game drawing frames now says so; otherwise PresentMon's own state
            let (fs, _, status) = crate::frames::current(0.0);
            let status = match fs {
                Some(f) => format!("running \u{b7} timing {}", f.exe),
                None if status.is_empty() => "running".to_string(),
                None => status,
            };
            p.text(x + 16.0, y + 48.0, w - 32.0, 20.0, &format!("PresentMon: {status}"), Face::Medium, 12.5, MUTED, LEFT);
            p.text(x + 16.0, y + 76.0, w - 32.0, 20.0, "Frame timing comes from PresentMon (Windows event tracing); sensors from the drivers and Windows.",
                   Face::Medium, 12.5, MUTED, LEFT);
            p.text(x + 16.0, y + 98.0, w - 32.0, 20.0, "FrameLens never opens, injects into or reads the memory of a game. Its settings are read like Notepad, never changed.", Face::Medium, 12.5, TEXT, LEFT);
            p.text(x + 16.0, y + 132.0, w - 32.0, 20.0, "Fonts are under the SIL Open Font License; their licences are in the fonts folder of the source.",
                   Face::Medium, 11.5, FAINT, LEFT);
            p.text(x + 16.0, y + 152.0, w - 32.0, 20.0, "PresentMon is made by Intel and shared under the MIT License; its licence comes with FrameLens.",
                   Face::Medium, 11.5, FAINT, LEFT);
            p.text(x + 16.0, y + 172.0, w - 32.0, 20.0, "FrameLens is open source under the MIT License: github.com/nyessien/FrameLensFPS",
                   Face::Medium, 11.5, FAINT, LEFT);
            // this window's own look (the overlay keeps its styles)
            let y = y + 276.0;
            card(p, y, 58.0);
            p.text(x + 16.0, y, 260.0, 58.0, "This window", Face::Bold, 15.5, TEXT, LEFT);
            p.text(x + 150.0, y, 120.0, 58.0, "Theme", Face::Semi, 13.0, MUTED, LEFT);
            let ui_t = settings::get_normal().ui_theme;
            let mut bx = x + 220.0;
            for (j, l) in ["DARK", "LIGHT", "FOLLOW WINDOWS"].iter().enumerate() {
                let bw = p.width(l, Face::Semi, 10.5) + 34.0;
                p.button(bx, y + 14.0, bw, 30.0, l, ui_t == j as i32, 10.5, Act::UiTheme(j as i32));
                bx += bw + 6.0;
            }
            // the welcome tour and the getting started checklist, again
            let y = y + 72.0;
            card(p, y, 58.0);
            p.text(x + 16.0, y, 260.0, 58.0, "Getting started", Face::Bold, 15.5, TEXT, LEFT);
            p.button(x + 220.0, y + 14.0, 160.0, 30.0, "SHOW THE TOUR", false, 10.5, Act::TourGo(0));
            p.button(x + 386.0, y + 14.0, 200.0, 30.0, "SHOW TIPS AGAIN", false, 10.5, Act::TipsShow);
            // questions answered, and a problem to report: both open in the browser
            p.button(x + 616.0, y + 14.0, 90.0, 30.0, "FAQ", false, 10.5, Act::OpenFaq);
            p.button(x + 712.0, y + 14.0, 150.0, 30.0, "REPORT A BUG", false, 10.5, Act::ReportBug);
            p.text(x + 876.0, y, w - 892.0, 58.0, "Both open in your browser. Nothing is sent unless you press Submit.",
                   Face::Medium, 11.0, FAINT, LEFT);
            // what FrameLens itself uses, live
            let y = y + 72.0;
            card(p, y, 318.0);
            p.text(x + 16.0, y + 12.0, 400.0, 24.0, "What FrameLens uses", Face::Bold, 15.5, TEXT, LEFT);
            p.text(x + w - 316.0, y + 12.0, 300.0, 24.0, "live \u{b7} the last 60 seconds", Face::Medium, 12.0, MUTED, RIGHT);
            let u = crate::selfuse::now().unwrap_or_default();
            let ram = crate::sensors::hardware().lock().unwrap().ram_gb.unwrap_or(0.0);
            let gmax = u.gpu.iter().cloned().fold(0.0f32, f32::max);
            let rows: [(&str, String, &str, String, String, &Vec<f32>, f32, u32); 3] = [
                ("MEMORY", format!("{:.0}", u.mb()), "MB",
                 match u.pm_mb { Some(pm) => format!("FrameLens {:.0} \u{b7} PresentMon {pm:.0}", u.fl_mb), None => format!("FrameLens {:.0} \u{b7} PresentMon off", u.fl_mb) },
                 if ram > 0.0 { format!("Most this session {:.0} MB \u{b7} your PC has {ram:.0} GB, so this is {:.1}%", u.peak_mb, u.mb() / (ram * 1024.0) * 100.0) }
                 else { format!("Most this session {:.0} MB", u.peak_mb) },
                 &u.mem, (u.peak_mb as f32 * 1.25).max(50.0), 0x7DD3FC),
                ("CPU", format!("{:.1}", u.cpu_pct()), "%",
                 match u.pm_cpu { Some(pm) => format!("FrameLens {:.1} \u{b7} PresentMon {pm:.1}", u.fl_cpu), None => format!("FrameLens {:.1}", u.fl_cpu) },
                 format!("Of the whole processor, all {} threads \u{b7} the line's top is {}%",
                         std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
                         if u.cpu.iter().cloned().fold(0.0f32, f32::max) > 2.0 { 10 } else { 2 }),
                 &u.cpu, if u.cpu.iter().cloned().fold(0.0f32, f32::max) > 2.0 { 10.0 } else { 2.0 }, lime()),
                ("GPU", u.gpu_pct().map_or("--".into(), |g| format!("{g:.1}")), "%",
                 match (u.fl_gpu, u.pm_gpu) {
                     (Some(f), Some(pm)) => format!("FrameLens {f:.1} \u{b7} PresentMon {pm:.1}"),
                     (Some(f), None) => format!("FrameLens {f:.1}"),
                     _ => "Windows doesn't say on this PC".into(),
                 },
                 format!("Its busiest GPU engine, as Task Manager shows per app \u{b7} the line's top is {}%", if gmax > 2.0 { 10 } else { 2 }),
                 &u.gpu, if gmax > 2.0 { 10.0 } else { 2.0 }, 0xCE93D8),
            ];
            for (k, (lab, val, unit, split, note, hist, top, rgb)) in rows.iter().enumerate() {
                let ry = y + 44.0 + k as f64 * 82.0;
                p.fill(x + 16.0, ry, w - 32.0, 1.0, LINE3);
                p.text(x + 16.0, ry + 10.0, 160.0, 14.0, lab, Face::Semi, 10.5, FAINT, LEFT);
                let vw = p.width(val, Face::Mono, 26.0);
                p.text(x + 16.0, ry + 24.0, vw + 4.0, 34.0, val, Face::Mono, 26.0, TEXT, LEFT);
                p.text(x + 22.0 + vw, ry + 34.0, 40.0, 20.0, unit, Face::Medium, 12.5, MUTED, LEFT);
                p.text(x + 16.0, ry + 58.0, 260.0, 18.0, split, Face::Medium, 11.5, MUTED, LEFT);
                // the last 60 seconds
                let (gx, gy, gw, gh) = (x + 290.0, ry + 12.0, w - 306.0, 44.0);
                p.fill_a(gx, gy + gh / 2.0, gw, 1.0, 0xFFFFFF, 0.05);
                p.fill_a(gx, gy + gh, gw, 1.0, 0xFFFFFF, 0.1);
                let pts: Vec<(f64, f64)> = hist.iter().enumerate()
                    .map(|(i, v)| (gx + gw - (hist.len() - 1 - i) as f64 * gw / 59.0, gy + gh - (v / top).min(1.0) as f64 * gh)).collect();
                p.line(&pts, 1.8, *rgb, 1.0);
                p.text(gx, ry + 58.0, gw, 18.0, note, Face::Medium, 11.5, FAINT, LEFT);
            }
            let fy = y + 44.0 + 3.0 * 82.0;
            p.fill(x + 16.0, fy, w - 32.0, 1.0, LINE3);
            p.text(x + 16.0, fy + 2.0, w - 200.0, 26.0, "Measured by Windows for FrameLens and PresentMon only. FrameLens never opens the game.",
                   Face::Medium, 11.5, FAINT, LEFT);
            p.button(x + w - 146.0, fy + 4.0, 130.0, 22.0, "COPY FIGURES", false, 10.5, Act::CopyUse);
        }
    }
}

/// RESET: three ways to start fresh, each saying what goes and what stays.
fn reset_card(p: &mut P, x: f64, y: f64, w: f64) {
    let done = crate::polish::reset_done();
    let armed = crate::polish::reset_armed();
    let undo = crate::polish::can_undo();
    let rows: [(&str, &str, Act, bool, &str, &str, &str); 3] = [
        ("Show tips again", "SHOW TIPS", Act::TipsShow, false,
         "Tips you've already seen: the welcome tour, the getting started checklist and the \"right click\" note on boxes.",
         "Everything else. Nothing you've set changes.",
         "Tips are back"),
        ("Clear saved lookups", "CLEAR LOOKUPS", Act::LookupsClear, false,
         "What FrameLens worked out and saved: game tags (DLSS, FSR, Anti-Lag 2 and the rest), game pictures and the list of other apps. Found again over the next few minutes.",
         "Your settings, game history, benchmarks and profiles, and Reflex or XeLL already seen in use.",
         "Cleared: looking again"),
        ("Reset settings", if armed { "CLICK AGAIN TO RESET" } else { "RESET SETTINGS" }, Act::SettingsReset, true,
         "All settings back to how a new install starts: overlay, look, place, sensors, alerts, hotkeys and box order. Your current settings are kept aside first.",
         "Your game history, benchmarks and game profiles. UNDO RESET brings your old settings back.",
         "Settings reset"),
    ];
    let col = (w - 32.0 - 240.0 - 24.0) / 2.0;
    let gx = x + 16.0 + 240.0;
    let kx = gx + col + 24.0;
    // heights first, so the card fits its rows
    let intro = "Fix something that looks wrong without starting from scratch. Each one says what goes and what stays.";
    let mut hs = Vec::new();
    for r in &rows {
        let h = 18.0 + p.para_h(col, r.4, 11.5).max(p.para_h(col, r.5, 11.5)).max(if undo && r.3 { 92.0 } else { 58.0 });
        hs.push(h + 14.0);
    }
    let total = 60.0 + hs.iter().sum::<f64>() + 4.0;
    p.card(x, y, w, total, CARD, LINE);
    p.heading(x + 16.0, y + 12.0, "RESET");
    p.text(x + 16.0, y + 32.0, w - 32.0, 18.0, intro, Face::Medium, 12.0, MUTED, LEFT);
    let mut ry = y + 60.0;
    for (n, r) in rows.iter().enumerate() {
        if n > 0 {
            p.fill(x + 16.0, ry - 7.0, w - 32.0, 1.0, LINE);
        }
        p.text(x + 16.0, ry, 230.0, 20.0, r.0, Face::Semi, 14.0, TEXT, LEFT);
        let (bw, bx, by) = (200.0, x + 16.0, ry + 26.0);
        if r.3 {
            // red, and filled while it waits for the second click
            p.fill(bx, by, bw, 32.0, if armed { 0xFF6B6B } else { 0x1A1214 });
            p.border(bx, by, bw, 32.0, 0xFF6B6B);
            p.text(bx, by, bw, 32.0, r.1, Face::Bold, 11.0, if armed { 0x07090C } else { 0xFF6B6B }, CENTRE);
            p.hit(bx, by, bw, 32.0, r.2.clone());
        } else {
            p.button(bx, by, bw, 32.0, r.1, false, 11.0, r.2.clone());
        }
        p.text(gx, ry, col, 14.0, "GOES", Face::Bold, 10.0, 0xFF8A65, LEFT);
        p.para(gx, ry + 17.0, col, r.4, 11.5, 0xC9D1D9);
        p.text(kx, ry, col, 14.0, "KEEPS", Face::Bold, 10.0, 0x7EE787, LEFT);
        p.para(kx, ry + 17.0, col, r.5, 11.5, 0xC9D1D9);
        // UNDO RESET under the reset button after a reset, then the done line
        let line_y = if n == 2 && undo { by + 72.0 } else { by + 36.0 };
        if done == Some(n as u8 + 1) {
            p.text(bx, line_y, 240.0, 16.0, r.6, Face::Semi, 10.5, lime(), LEFT);
        } else if n == 2 && done == Some(4) {
            p.text(bx, line_y, 240.0, 16.0, "Your old settings are back", Face::Semi, 10.5, lime(), LEFT);
        }
        if n == 2 && undo {
            p.button(bx, by + 38.0, bw, 30.0, "UNDO RESET", false, 11.0, Act::SettingsUndo);
        }
        ry += hs[n];
    }
}
