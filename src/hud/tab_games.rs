//! The Games tab: the library and each game's page.

use super::*;

pub(super) fn tab_games(p: &mut P, st: &Settings, ed: &Editing) {
    let open = GAME_OPEN.lock().unwrap().clone();
    let games = crate::games::list();
    if let Some(k) = open {
        if let Some(g) = games.iter().find(|g| g.key == k).cloned() {
            // the list's rows aren't on screen: no hint for them
            GAMES_ROWS.lock().unwrap().clear();
            *GAMES_HOVER.lock().unwrap() = None;
            game_page(p, st, &g);
            return;
        }
        if !games.is_empty() {
            *GAME_OPEN.lock().unwrap() = None;
        }
    }
    games_list(p, st, &games, ed);
}

pub(super) fn game_page(p: &mut P, st: &Settings, g: &crate::games::Game) {
    // Steam games: their own store page. Others: the store's own list (GOG),
    // else the Steam page matched by name
    let look = crate::online::lookup(g);
    let own = crate::online::own_details(g);
    let appid = if g.appid.is_empty() { look.appid().unwrap_or_default() } else { g.appid.clone() };
    let d = match &own {
        Some(o) => Some(Some(o.clone())),
        None => crate::games::details(&appid),
    };
    let det = d.clone().flatten();
    // back, and the game's picture behind its name
    p.button(32.0, 106.0, 130.0, 28.0, "\u{2039}  ALL GAMES", false, 11.0, Act::GameBack);
    let (bx, by, bw, bh) = (32.0, 142.0, 1536.0, 130.0);
    p.fill(bx, by, bw, bh, 0x0B0F14);
    p.game_backdrop(bx, by, bw, bh, &g.key);
    p.border(bx, by, bw, bh, LINE);
    p.text(bx + 24.0, by + 26.0, 1100.0, 40.0, &g.title, Face::Bold, 30.0, TEXT, LEFT);
    let mut bits: Vec<String> = Vec::new();
    if !g.launcher.is_empty() {
        bits.push(g.launcher.clone());
    }
    if let Some(d) = &det {
        if !d.release.is_empty() {
            bits.push(format!("Released {}", d.release));
        }
        if !d.developer.is_empty() {
            bits.push(d.developer.clone());
        }
    }
    if g.played > 0.0 {
        bits.push(format!("{} played", history::played(g.played)));
    }
    p.text(bx + 24.0, by + 72.0, 1100.0, 20.0, &bits.join("  \u{b7}  "), Face::Medium, 13.5, MUTED, LEFT);

    // system requirements, with the game's cover beside them
    let (rx, ry, rw) = (32.0, by + bh + 16.0, 1010.0);
    let rows = det.as_ref().map(|d| crate::games::rows(d)).unwrap_or_default();
    let img_w = 190.0;
    let tx = rx + 16.0 + img_w + 20.0;
    let tw = rx + rw - 16.0 - tx;
    let (c0, c1, c2, c3) = (tx, tx + 96.0, tx + 96.0 + (tw - 96.0 - 200.0) / 2.0, tx + tw - 200.0);
    let colw = (tw - 96.0 - 200.0) / 2.0 - 12.0;
    // measure first, so the card fits its rows
    let mut lay: Vec<(String, Vec<String>, Vec<String>, String, Option<bool>, f64)> = Vec::new();
    let mut th = 0.0;
    for (l, a, b) in &rows {
        let la = wrap_lines(p, a, Face::Medium, 12.0, colw);
        let lb = wrap_lines(p, b, Face::Medium, 12.0, colw);
        let need = if b.is_empty() { a } else { b };
        let (mine, ok) = crate::games::yours(l, need);
        let n = la.len().max(lb.len()).clamp(1, 6) as f64;
        let h = n * 17.0 + 14.0;
        th += h;
        lay.push((l.clone(), la, lb, mine, ok, h));
    }
    // a match found by name gets a button row: open its page, or say it's wrong
    let matched = g.appid.is_empty() && own.is_none() && appid.len() > 0;
    let extra = if matched { 44.0 } else { 0.0 };
    let ch = (58.0 + th.max(60.0) + 44.0 + extra).max(img_w * 1.5 + 80.0);
    p.card(rx, ry, rw, ch, CARD, LINE);
    p.text(rx + 16.0, ry + 14.0, 500.0, 18.0, "SYSTEM REQUIREMENTS", Face::Bold, 12.0, TEXT, LEFT);
    let found = if own.is_some() { "From GOG's store page \u{b7} compared with your PC" }
        else if matched { "From Steam's store page \u{b7} matched by name" }
        else { "From Steam's store page \u{b7} compared with your PC" };
    let src = match (&d, appid.is_empty() && own.is_none()) {
        (_, true) => match &look {
            crate::online::Look::Waiting => "Looking for it on Steam's store by name\u{2026}".to_string(),
            crate::online::Look::Close(..) => "Close match on Steam: check it".to_string(),
            crate::online::Look::Nothing => "Not found on Steam's store".to_string(),
            crate::online::Look::Rejected => "Not this game: none shown".to_string(),
            _ => "Not available for this launcher: only Steam publishes them".to_string(),
        },
        (None, _) => "Getting them from Steam\u{2026}".to_string(),
        (Some(None), _) => "Steam didn't send any (offline, or none listed)".to_string(),
        (Some(Some(_)), _) if rows.is_empty() => "Steam lists none for this game".to_string(),
        _ => found.to_string(),
    };
    let src_col = if matched || own.is_some() { 0x4FC3F7 } else if matches!(look, crate::online::Look::Close(..)) { AMBER } else { FAINT };
    p.text(rx + 220.0, ry + 14.0, rw - 246.0, 18.0, &src, Face::Medium, 11.5, src_col, RIGHT);
    // the cover (or the logo or icon when there's no cover)
    let ih = img_w * 1.5;
    p.game_thumb(rx + 16.0, ry + 46.0, img_w, ih, &g.key, &g.title, &[crate::art::Kind::Cover, crate::art::Kind::Logo]);
    p.border(rx + 16.0, ry + 46.0, img_w, ih, LINE2);
    if !lay.is_empty() {
        let hy = ry + 46.0;
        for (l, cx) in [("", c0), ("MINIMUM", c1), ("RECOMMENDED", c2), ("YOUR PC", c3)] {
            p.text(cx, hy, 200.0, 16.0, l, Face::Semi, 10.0, FAINT, LEFT);
        }
        let mut yy = hy + 22.0;
        for (l, la, lb, mine, ok, h) in &lay {
            p.fill(tx, yy, tw, 1.0, LINE3);
            p.text(c0, yy + 7.0, 94.0, 17.0, l, Face::Semi, 12.0, MUTED, LEFT);
            for (i, line) in la.iter().take(6).enumerate() {
                p.text(c1, yy + 7.0 + i as f64 * 17.0, colw, 17.0, line, Face::Medium, 12.0, TEXT, LEFT);
            }
            for (i, line) in lb.iter().take(6).enumerate() {
                p.text(c2, yy + 7.0 + i as f64 * 17.0, colw, 17.0, line, Face::Medium, 12.0, TEXT, LEFT);
            }
            if let Some(ok) = ok {
                mark(p, c3, yy + 9.0, *ok);
            }
            if !mine.is_empty() {
                p.text(c3 + 20.0, yy + 7.0, 180.0, 17.0, mine, Face::Semi, 12.0, if *ok == Some(false) { RED } else { TEXT }, LEFT);
            }
            yy += h;
        }
        p.text(tx, ry + ch - 30.0 - extra, tw, 16.0,
               "The tick compares the recommended spec (or the minimum when there is none). No mark: a different make of chip, so judge it yourself.",
               Face::Medium, 11.0, FAINT, LEFT);
    } else if let crate::online::Look::Close(cid, cname) = &look {
        // a near match: the user says whether it's the game
        p.text(tx, ry + 46.0, tw, 20.0, "Is this the game?", Face::Medium, 12.5, MUTED, LEFT);
        p.text(tx, ry + 68.0, tw, 24.0, &format!("\u{201c}{cname}\u{201d} on Steam"), Face::Bold, 15.0, TEXT, LEFT);
        p.text(tx, ry + 96.0, tw, 20.0, &format!("Your launcher calls it \u{201c}{}\u{201d}", g.title), Face::Medium, 12.0, FAINT, LEFT);
        p.button(tx, ry + 128.0, 150.0, 32.0, "YES, USE IT", true, 11.0, Act::OnlineYes(g.key.clone()));
        p.button(tx + 162.0, ry + 128.0, 90.0, 32.0, "NO", false, 11.0, Act::OnlineNo(g.key.clone()));
        p.button(tx + 264.0, ry + 128.0, 170.0, 32.0, "OPEN STORE PAGE", false, 11.0, Act::OpenUrl(format!("https://store.steampowered.com/app/{cid}")));
        p.text(tx, ry + 176.0, tw, 18.0, "Only the game's name was sent to Steam. Nothing about you or your PC.", Face::Medium, 11.0, FAINT, LEFT);
    } else {
        let msg = if !g.appid.is_empty() || matched { "" } else {
            match &look {
                crate::online::Look::Waiting => "Looking for this game on Steam's store by its name. Only the name is sent.",
                crate::online::Look::Nothing => "Not found on Steam's store (or it couldn't be reached), and Epic, Xbox and GOG don't publish requirements FrameLens can read. Looked for again later.",
                crate::online::Look::Rejected => "You said the Steam match wasn't this game, so none are shown. CLEAR LOOKED UP MATCHES in App settings, Games, looks again.",
                _ if !st.online_look => "Epic, Xbox and GOG don't publish requirements FrameLens can read. Online look up is off in App settings, Games.",
                _ => "Epic, Xbox and GOG don't publish requirements FrameLens can read.",
            }
        };
        let lines = wrap_lines(p, msg, Face::Medium, 12.5, tw);
        for (i, l) in lines.iter().take(4).enumerate() {
            p.text(tx, ry + 46.0 + i as f64 * 20.0, tw, 20.0, l, Face::Medium, 12.5, MUTED, LEFT);
        }
    }
    if matched {
        let by = ry + ch - 50.0;
        p.fill(tx, by - 8.0, tw, 1.0, LINE3);
        let name = match &look { crate::online::Look::Found(_, n, _) => n.clone(), _ => String::new() };
        p.text(tx, by + 6.0, tw - 340.0, 18.0, &format!("Steam page \u{201c}{name}\u{201d}"), Face::Medium, 11.5, FAINT, LEFT);
        p.button(tx + tw - 330.0, by, 170.0, 30.0, "OPEN STORE PAGE", false, 10.5, Act::OpenUrl(format!("https://store.steampowered.com/app/{appid}")));
        p.button(tx + tw - 150.0, by, 150.0, 30.0, "NOT THIS GAME", false, 10.5, Act::OnlineNo(g.key.clone()));
    }

    // details
    let (dx, dy, dw) = (rx + rw + 16.0, ry, 1568.0 - (rx + rw + 16.0));
    let mut info: Vec<(&str, String)> = vec![
        ("Launcher", if g.launcher.is_empty() { "\u{2013}".into() } else { g.launcher.clone() }),
        ("Version", if g.version.is_empty() { "\u{2013}".into() } else { g.version.clone() }),
    ];
    if let Some(d) = &det {
        if !d.release.is_empty() { info.push(("Released", d.release.clone())); }
        if !d.developer.is_empty() { info.push(("Developer", d.developer.clone())); }
        if !d.publisher.is_empty() && d.publisher != d.developer { info.push(("Publisher", d.publisher.clone())); }
    }
    info.push(("Size on disk", size_text(g.size_gb)));
    info.push(("Played", if g.played > 0.0 { history::played(g.played) } else { "Not yet with FrameLens".into() }));
    if g.last > 0 {
        info.push(("Last played", format!("{} \u{b7} {}", history::day_text(g.last), history::clock(g.last))));
    }
    if !g.folder.is_empty() {
        info.push(("Folder", g.folder.clone()));
    }
    let dh = 46.0 + info.len() as f64 * 26.0 + 8.0;
    p.card(dx, dy, dw, dh, CARD, LINE);
    p.text(dx + 16.0, dy + 14.0, 300.0, 18.0, "DETAILS", Face::Bold, 12.0, TEXT, LEFT);
    for (i, (l, v)) in info.iter().enumerate() {
        let yy = dy + 44.0 + i as f64 * 26.0;
        p.text(dx + 16.0, yy, 120.0, 20.0, l, Face::Medium, 12.0, MUTED, LEFT);
        p.text(dx + 136.0, yy, dw - 152.0, 20.0, v, Face::Semi, 12.0, TEXT, LEFT);
    }
    // links to its record
    let ly = dy + dh + 12.0;
    let has_hist = g.played > 0.0;
    let half = (dw - 10.0) / 2.0;
    if has_hist {
        p.button(dx, ly, half, 32.0, "OPEN HISTORY", false, 11.0, Act::GameHistory(g.key.clone()));
    } else {
        // nothing recorded yet: shown greyed, not clickable
        p.border(dx, ly, half, 32.0, LINE);
        p.text(dx, ly, half, 32.0, "NO HISTORY YET", Face::Semi, 11.0, FAINT, CENTRE);
    }
    p.button(dx + half + 10.0, ly, half, 32.0, "OPEN BENCHMARKS", false, 11.0, Act::GameBench(g.key.clone()));
    let ly = tech_card(p, g, dx, ly + 48.0, dw);

    // its profile, under the requirements, wide enough for a clear preview
    let (px, py, pw) = (rx, ry + ch + 16.0, rw);
    let pf = settings::profile_of(&g.key);
    let prev_w = 600.0;
    let ph = match &pf {
        Some(_) => {
            let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) };
            (prev_w * sh / sw).clamp(prev_w * 0.3, prev_w * 0.75) + 80.0
        }
        None => 120.0,
    };
    p.card(px, py, pw, ph, CARD, if pf.as_ref().map_or(false, |p| p.auto) { lime() } else { LINE });
    p.text(px + 16.0, py + 14.0, 300.0, 18.0, "PROFILE", Face::Bold, 12.0, TEXT, LEFT);
    match pf {
        None if crate::games::exe_unknown(&g.key) => {
            p.text(px + 16.0, py + 40.0, pw - 32.0, 18.0, "No profile: this game uses your normal settings.", Face::Medium, 12.5, MUTED, LEFT);
            p.text(px + 16.0, py + 64.0, pw - 32.0, 36.0, "Run it once with FrameLens open, then you can make it a profile.", Face::Medium, 12.0, FAINT, LEFT);
        }
        None => {
            p.text(px + 16.0, py + 40.0, pw - 32.0, 18.0, "No profile: this game uses your normal settings.", Face::Medium, 12.5, MUTED, LEFT);
            p.button(px + 16.0, py + 70.0, 150.0, 32.0, "MAKE PROFILE", false, 11.0, Act::GameMake(g.key.clone()));
        }
        Some(pf) => {
            let when = if pf.saved > 0 { format!("Saved {} at {}", history::day_text(pf.saved), history::clock(pf.saved)) } else { "Saved earlier".into() };
            p.text(px + 90.0, py + 14.0, pw - 106.0, 18.0, &when, Face::Medium, 11.5, FAINT, RIGHT);
            // the preview shows whichever the switch picks
            let (eff, id, what) = if pf.auto {
                let mut e = settings::get_normal();
                settings::apply(&mut e, &pf.s, pf.controls);
                (e, (pf.key.as_str(), pf.saved), "PREVIEW \u{b7} GAME PROFILE")
            } else {
                (settings::get_normal(), ("", 0), "PREVIEW \u{b7} NORMAL SETTINGS")
            };
            p.text(px + 16.0, py + 40.0, prev_w, 16.0, what, Face::Bold, 10.5, if pf.auto { lime() } else { MUTED }, LEFT);
            mini_screen(p, px + 16.0, py + 60.0, prev_w, &eff, id);
            // the controls beside it
            let cx = px + 16.0 + prev_w + 20.0;
            let cw = px + pw - 16.0 - cx;
            p.text(cx, py + 40.0, cw, 16.0, "WHEN THIS GAME RUNS, USE", Face::Bold, 10.5, MUTED, LEFT);
            let bw = cw / 2.0;
            p.button(cx, py + 60.0, bw, 32.0, "GAME PROFILE", pf.auto, 11.0, Act::ProfUse(pf.key.clone(), true));
            p.button(cx + bw, py + 60.0, bw, 32.0, "NORMAL SETTINGS", !pf.auto, 11.0, Act::ProfUse(pf.key.clone(), false));
            let cy = chips(p, cx, py + 108.0, cx + cw, &summary_chips(&eff));
            let by = cy.max(py + 140.0) + 8.0;
            let asked = PROF_DEL.lock().unwrap().as_deref() == Some(pf.key.as_str());
            let l1 = "REPLACE WITH NORMAL";
            let l2 = if asked { "CLICK AGAIN TO DELETE" } else { "DELETE PROFILE" };
            p.button(cx, by, cw, 30.0, l1, false, 10.5, Act::ProfReplace(pf.key.clone()));
            p.button(cx, by + 38.0, cw, 30.0, l2, false, 10.5, Act::ProfDelete(pf.key.clone()));
            if asked {
                p.border(cx, by + 38.0, cw, 30.0, RED);
            }
        }
    }
    let _ = st;
    p.maxy = p.maxy.max((py + ph).max(ly) + 16.0);
}
