//! The Place tab: where the overlay sits.

use super::*;

pub(super) fn tab_place(p: &mut P, st: &Settings, ed: &Editing) {
    // the screen the overlay goes on (the main one, or a second screen),
    // drawn to its real shape
    let scrs = crate::overlay::screens();
    let cur = if st.show_on == 1 && scrs.len() > 1 { (st.show_mon.max(1) as usize).min(scrs.len() - 1) } else { 0 };
    let (sw, sh) = match scrs.get(cur) {
        Some((_, r)) => (((r.right - r.left).max(1)) as f64, ((r.bottom - r.top).max(1)) as f64),
        None => unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as f64, GetSystemMetrics(SM_CYSCREEN).max(1) as f64) },
    };
    let mw = 960.0;
    let mh = (mw * sh / sw).min(520.0);
    let mx = 32.0 + (1012.0 - mw) / 2.0;
    let my = 130.0;
    p.fill(mx - 10.0, my - 10.0, mw + 20.0, mh + 20.0, 0x1A2028);
    p.scene(mx, my, mw, mh);
    let pad = 14.0;
    let (cw, ch) = ((mw - 2.0 * pad) / 3.0, (mh - 2.0 * pad) / 3.0);
    for i in 0..9 {
        let (c, r) = ((i % 3) as f64, (i / 3) as f64);
        let (x0, y0) = (mx + pad + c * cw, my + pad + r * ch);
        let (bw, bh) = (90.0, 56.0);
        let ax = match i % 3 { 0 => x0, 1 => x0 + (cw - bw) / 2.0, _ => x0 + cw - bw };
        let ay = match i / 3 { 0 => y0, 1 => y0 + (ch - bh) / 2.0, _ => y0 + ch - bh };
        if st.split {
            let here: Vec<usize> = (0..6).filter(|&g| st.split_at[g] == i).collect();
            let sel = SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed);
            if here.is_empty() {
                let (dx, dy) = (ax + bw / 2.0 - 11.0, ay + bh / 2.0 - 11.0);
                let k = p.k;
                p.cv.ring(((dx + 11.0) * k) as f32, ((dy + 11.0) * k) as f32, (9.0 * k) as f32, (2.0 * k) as f32, 1.0,
                          0xFFFFFF, 0, 0.0);
                p.fill_a(dx + 5.0, dy + 5.0, 12.0, 12.0, INK, 0.35);
            } else {
                let rows = here.len() as f64;
                let rh = ((bh + 8.0) / rows).min(22.0);
                let top = ay + (bh - rh * rows) / 2.0;
                for (j, g) in here.iter().enumerate() {
                    let ry = top + j as f64 * rh;
                    let on = *g == sel;
                    p.fill_a(ax - 8.0, ry, bw + 16.0, rh - 2.0, if on { lime() } else { 0x0C1016 }, if on { 1.0 } else { 0.8 });
                    p.text(ax - 8.0, ry, bw + 16.0, rh - 2.0, &SPLIT_NAMES[*g], Face::Bold, 10.5, if on { ink() } else { TEXT }, CENTRE);
                }
            }
        } else if st.place == i {
            p.fill_a(ax, ay, bw, bh, 0x0C1016, 0.75);
            p.fill(ax, ay, 3.0, bh, lime());
            p.text(ax + 10.0, ay + 4.0, 70.0, 22.0, "144", Face::Mono, 18.0, 0x7EE787, LEFT);
            p.fill(ax + 10.0, ay + 30.0, 66.0, 4.0, 0x4FC3F7);
            p.fill(ax + 10.0, ay + 38.0, 48.0, 4.0, 0xFF8A80);
            p.fill(ax + 10.0, ay + 46.0, 30.0, 4.0, 0xCE93D8);
        } else {
            let (dx, dy) = (ax + bw / 2.0 - 11.0, ay + bh / 2.0 - 11.0);
            let k = p.k;
            p.cv.ring(((dx + 11.0) * k) as f32, ((dy + 11.0) * k) as f32, (9.0 * k) as f32, (2.0 * k) as f32, 1.0,
                      0xFFFFFF, 0, 0.0);
            p.fill_a(dx + 5.0, dy + 5.0, 12.0, 12.0, INK, 0.35);
        }
        p.hit(ax, ay, bw, bh, Act::Place(i));
    }
    let k = p.k as f32;
    let cx = mx + mw / 2.0;
    let stand = [((cx - 36.0) as f32 * k, (my + mh + 10.0) as f32 * k), ((cx + 36.0) as f32 * k, (my + mh + 10.0) as f32 * k),
                 ((cx + 60.0) as f32 * k, (my + mh + 44.0) as f32 * k), ((cx - 60.0) as f32 * k, (my + mh + 44.0) as f32 * k)];
    p.cv.fill_poly(&stand, 0x1A2028, 1.0);
    let d = unsafe { GetDpiForSystem() } as f64 / 96.0;
    let which = if cur == 0 { "MAIN SCREEN".to_string() } else { format!("SCREEN {}", cur + 1) };
    let label = format!("{which} \u{b7} {:.0} \u{d7} {:.0}", sw * d, sh * d);
    let lw2 = p.width(&label, Face::Bold, 13.0) + 28.0;
    let ly = my + mh + 58.0;
    p.text(cx - lw2 / 2.0 - 116.0, ly, 70.0, 34.0, "SCREEN", Face::Semi, 13.0, MUTED, RIGHT);
    p.fill(cx - lw2 / 2.0, ly, lw2, 34.0, lime());
    p.text(cx - lw2 / 2.0, ly, lw2, 34.0, &label, Face::Bold, 13.0, ink(), CENTRE);
    // more than one screen: step through them (a second screen keeps the
    // game screen clear)
    if scrs.len() > 1 {
        let n = scrs.len() as i32;
        p.button(cx - lw2 / 2.0 - 40.0, ly, 34.0, 34.0, "<", false, 13.0, Act::ShowScreen((cur as i32 - 1).rem_euclid(n)));
        p.button(cx + lw2 / 2.0 + 6.0, ly, 34.0, 34.0, ">", false, 13.0, Act::ShowScreen((cur as i32 + 1).rem_euclid(n)));
        if cur > 0 {
            let mut bx = cx + lw2 / 2.0 + 52.0;
            for (i, nm) in ["AS SET", "LARGER", "LARGEST"].iter().enumerate() {
                let bw = p.width(nm, Face::Semi, 10.5) + 18.0;
                p.button(bx, ly + 4.0, bw, 26.0, nm, st.show_size == i as i32, 10.5, Act::ShowSize(i as i32));
                bx += bw + 4.0;
            }
        }
    } else {
        // one screen: the arrows show there's more here with a second one
        p.off = Some("Only one screen is connected: plug in a second to show the overlay there".into());
        p.button(cx - lw2 / 2.0 - 40.0, ly, 34.0, 34.0, "<", false, 13.0, Act::ShowScreen(0));
        p.button(cx + lw2 / 2.0 + 6.0, ly, 34.0, 34.0, ">", false, 13.0, Act::ShowScreen(0));
        p.off = None;
    }
    let hint = if cur > 0 {
        format!("The overlay shows on screen {}, so the game screen stays clear. Click a spot to place it there.", cur + 1)
    } else if st.split {
        format!("Split: pick a section on the right, then click a spot on the screen to move {} there.",
                SPLIT_NAMES[SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed)])
    } else {
        "Click a spot on the screen, or a button on the right, to move the overlay there.".to_string()
    };
    p.text(32.0, my + mh + 100.0, 1012.0, 20.0, &hint, Face::Medium, 13.0, MUTED, CENTRE);

    // controls
    let x = 1068.0;
    let w = 500.0;
    let mut y = 116.0;
    let ch = if st.split { 306.0 } else { 216.0 };
    p.fill(x, y, w, ch, CARD);
    p.border(x, y, w, ch, LINE);
    p.heading(x + 16.0, y + 12.0, "POSITION");
    let hw = (w - 36.0) / 2.0;
    p.button(x + 16.0, y + 38.0, hw, 32.0, "ONE PANEL", !st.split, 12.5, Act::Split(false));
    p.button(x + 20.0 + hw, y + 38.0, hw, 32.0, "SPLIT", st.split, 12.5, Act::Split(true));
    if !st.split {
        let bw = (w - 32.0 - 12.0) / 3.0;
        for i in 0..9 {
            let (c, r) = ((i % 3) as f64, (i / 3) as f64);
            p.button(x + 16.0 + c * (bw + 6.0), y + 80.0 + r * 44.0, bw, 38.0, &PLACES[i as usize].to_uppercase(),
                     st.place == i, 12.0, Act::Place(i));
        }
    } else {
        // each section: where it goes and its style
        let sel = SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed);
        p.text(x + 16.0, y + 76.0, 120.0, 22.0, "SECTION", Face::Semi, 10.5, FAINT, LEFT);
        p.text(x + 150.0, y + 76.0, 200.0, 22.0, "WHERE", Face::Semi, 10.5, FAINT, LEFT);
        p.text(x + 356.0, y + 76.0, 130.0, 22.0, "STYLE", Face::Semi, 10.5, FAINT, LEFT);
        for g in 0..6usize {
            let ry = y + 98.0 + g as f64 * 34.0;
            let on = g == sel;
            if on {
                p.fill(x + 8.0, ry, w - 16.0, 32.0, 0x121A23);
                p.fill(x + 8.0, ry, 3.0, 32.0, lime());
            }
            p.text(x + 16.0, ry, 130.0, 32.0, SPLIT_NAMES[g], Face::Bold, 13.0, if on { lime() } else { TEXT }, LEFT);
            p.hit(x + 8.0, ry, 136.0, 32.0, Act::SplitSel(g));
            let spot = st.split_at[g];
            p.button(x + 150.0, ry + 4.0, 26.0, 24.0, "<", false, 12.0, Act::SplitPlace(g, (spot + 8) % 9));
            p.text(x + 178.0, ry, 146.0, 32.0, &PLACES[spot as usize].to_uppercase(), Face::Semi, 12.0, TEXT, CENTRE);
            p.button(x + 326.0, ry + 4.0, 26.0, 24.0, ">", false, 12.0, Act::SplitPlace(g, (spot + 1) % 9));
            let sty = st.style_of(g);
            let order = settings::shown_styles();
            let n = order.len();
            let at = order.iter().position(|&v| v == sty).unwrap_or(0);
            p.button(x + 360.0, ry + 4.0, 26.0, 24.0, "<", false, 12.0, Act::SplitStyle(g, order[(at + n - 1) % n]));
            let name = format!("{} {}", settings::style_letter(sty), STYLES[sty as usize].to_uppercase());
            p.text(x + 388.0, ry, 82.0, 32.0, &name, Face::Semi, 10.5, TEXT, CENTRE);
            p.button(x + w - 34.0, ry + 4.0, 26.0, 24.0, ">", false, 12.0, Act::SplitStyle(g, order[(at + 1) % n]));
        }
    }
    y += ch + 12.0;
    // fine position: how far from the edge, and a nudge of a few pixels
    p.fill(x, y, w, 122.0, CARD);
    p.border(x, y, w, 122.0, LINE);
    p.heading(x + 16.0, y + 12.0, "FINE POSITION");
    p.text(x + w - 216.0, y + 10.0, 200.0, 20.0, &format!("{} px from the edge", st.gap), Face::Mono, 12.0, lime(), RIGHT);
    p.text(x + 16.0, y + 34.0, 120.0, 30.0, "From the edge", Face::Semi, 12.0, MUTED, LEFT);
    p.slider(x + 130.0, y + 49.0, w - 146.0, st.gap.min(300), 0, 300, Slider::Gap);
    let ny = y + 70.0;
    p.text(x + 16.0, ny, 120.0, 40.0, "Nudge", Face::Semi, 12.0, MUTED, LEFT);
    let arrows: [(&str, i32, i32, f64); 4] = [("L", -2, 0, 196.0), ("R", 2, 0, 234.0), ("U", 0, -2, 336.0), ("D", 0, 2, 374.0)];
    p.text(x + 120.0, ny, 70.0, 40.0, &format!("X {:+}", st.nudge_x), Face::Mono, 13.0, TEXT, RIGHT);
    p.text(x + 260.0, ny, 70.0, 40.0, &format!("Y {:+}", st.nudge_y), Face::Mono, 13.0, TEXT, RIGHT);
    for (d, dx, dy, ax) in arrows {
        p.border(x + ax, ny + 4.0, 32.0, 32.0, LINE2);
        let (cx2, cy2) = (x + ax + 16.0, ny + 20.0);
        let tri: Vec<(f64, f64)> = match d {
            "L" => vec![(cx2 + 5.0, cy2 - 7.0), (cx2 - 6.0, cy2), (cx2 + 5.0, cy2 + 7.0)],
            "R" => vec![(cx2 - 5.0, cy2 - 7.0), (cx2 + 6.0, cy2), (cx2 - 5.0, cy2 + 7.0)],
            "U" => vec![(cx2 - 7.0, cy2 + 5.0), (cx2, cy2 - 6.0), (cx2 + 7.0, cy2 + 5.0)],
            _ => vec![(cx2 - 7.0, cy2 - 5.0), (cx2, cy2 + 6.0), (cx2 + 7.0, cy2 - 5.0)],
        };
        let k = p.k;
        let t: Vec<(f32, f32)> = tri.iter().map(|(a, b)| ((a * k) as f32, (b * k) as f32)).collect();
        p.cv.fill_poly(&t, TEXT, 1.0);
        p.hit(x + ax, ny + 4.0, 32.0, 32.0, Act::Nudge(dx, dy));
    }
    if st.nudge_x != 0 || st.nudge_y != 0 {
        p.button(x + w - 96.0, ny + 6.0, 80.0, 28.0, "RESET", false, 10.5, Act::Nudge(-st.nudge_x, -st.nudge_y));
    }
    y += 134.0;
    p.fill(x, y, w, 82.0, CARD);
    p.border(x, y, w, 82.0, LINE);
    p.heading(x + 16.0, y + 12.0, "DIRECTION");
    let hw = (w - 36.0) / 2.0;
    p.button(x + 16.0, y + 38.0, hw, 34.0, "VERTICAL", !st.horizontal, 13.0, Act::Horizontal(false));
    p.button(x + 20.0 + hw, y + 38.0, hw, 34.0, "HORIZONTAL", st.horizontal, 13.0, Act::Horizontal(true));
    // the thread panel: how and where it shows (its switch is in Sensors, CPU);
    // while it's off, one line saying where to turn it on
    y += 82.0 + 12.0;
    let thr = st.thr_panel && st.on[settings::metric("cpu")];
    if !thr {
        off_line(p, x, y, w, "Thread panel");
    } else {
        p.border(x, y, w, 128.0, LINE);
        p.heading(x + 16.0, y + 12.0, "THREAD PANEL");
        p.text(x + w - 316.0, y + 10.0, 300.0, 20.0, if thr { "on" } else { "off \u{b7} tick it in Sensors, CPU" },
               Face::Medium, 11.0, if thr { MUTED } else { FAINT }, RIGHT);
        if !thr {
            p.off = Some("The thread panel is off: tick it in Sensors, under CPU".into());
        } else if !st.horizontal {
            p.off = Some("In the vertical layout the thread panel sits in the CPU box: SHOW and SPOT are for the horizontal layout".into());
        }
        let hw2 = (w - 96.0 - 16.0 - 6.0) / 2.0;
        p.text(x + 16.0, y + 38.0, 80.0, 34.0, "SHOW", Face::Semi, 11.0, MUTED, LEFT);
        p.button(x + 96.0, y + 38.0, hw2, 34.0, "DOWN", !st.thr_across, 12.0, Act::ThrAcross(false));
        p.button(x + 102.0 + hw2, y + 38.0, hw2, 34.0, "ACROSS", st.thr_across, 12.0, Act::ThrAcross(true));
        p.text(x + 16.0, y + 82.0, 80.0, 34.0, "SPOT", Face::Semi, 11.0, MUTED, LEFT);
        let si = st.thr_spot.clamp(0, 8);
        let sw3 = w - 96.0 - 16.0;
        p.button(x + 96.0, y + 82.0, 34.0, 34.0, "<", false, 13.0, Act::ThrSpot(si - 1));
        p.fill(x + 134.0, y + 82.0, sw3 - 76.0, 34.0, 0x0A0D11);
        p.border(x + 134.0, y + 82.0, sw3 - 76.0, 34.0, LINE2);
        p.text(x + 134.0, y + 82.0, sw3 - 76.0, 34.0, &PLACES[si as usize].to_uppercase(), Face::Semi, 12.0, if thr && p.off.is_none() { lime() } else { MUTED }, CENTRE);
        p.button(x + 96.0 + sw3 - 34.0, y + 82.0, 34.0, 34.0, ">", false, 13.0, Act::ThrSpot(si + 1));
        p.off = None;
    }
    // below the screen, side by side: the arrangement and the frame pacing
    // panel, so the right-hand column only says where the overlay goes
    let _ = y;
    let (x, w) = (32.0, 500.0);
    let y = my + mh + 132.0;
    p.fill(x, y, w, 178.0, CARD);
    p.border(x, y, w, 178.0, LINE);
    p.heading(x + 16.0, y + 12.0, "ARRANGEMENT");
    p.text(x + 16.0, y + 36.0, 170.0, 34.0, "FRAME PANEL", Face::Semi, 11.0, MUTED, LEFT);
    let slots = ["FIRST", "AFTER GPU", "AFTER CPU", "AFTER SYSTEM", "AFTER COOLING", "LAST"];
    let fs_i = st.frame_slot.clamp(0, 5);
    let bx = x + 190.0;
    let bw = w - 190.0 - 16.0;
    p.button(bx, y + 36.0, 34.0, 34.0, "<", false, 13.0, Act::FrameSlot((fs_i - 1).max(0)));
    p.fill(bx + 38.0, y + 36.0, bw - 76.0, 34.0, 0x0A0D11);
    p.border(bx + 38.0, y + 36.0, bw - 76.0, 34.0, LINE2);
    p.text(bx + 38.0, y + 36.0, bw - 76.0, 34.0, slots[fs_i as usize], Face::Semi, 12.0, lime(), CENTRE);
    p.button(bx + bw - 34.0, y + 36.0, 34.0, 34.0, ">", false, 13.0, Act::FrameSlot((fs_i + 1).min(5)));
    p.text(x + 16.0, y + 82.0, 170.0, 34.0, "FPS BESIDE FIGURES", Face::Semi, 11.0, MUTED, LEFT);
    if st.combined_now() {
        p.text(bx, y + 82.0, bw, 34.0, "Set by the overlay's position (vertical)", Face::Medium, 12.0, FAINT, LEFT);
    } else {
        let w3 = (bw - 12.0) / 3.0;
        for (i, l) in ["LEFT", "MIDDLE", "RIGHT"].iter().enumerate() {
            p.button(bx + i as f64 * (w3 + 6.0), y + 82.0, w3, 34.0, l, st.fps_pos == i as i32, 12.0, Act::FpsPos(i as i32));
        }
    }
    // the frame time graph's panel: where it sits among the others (its
    // switch is in Sensors, Frame time)
    p.text(x + 16.0, y + 128.0, 170.0, 34.0, "FRAME TIME GRAPH", Face::Semi, 11.0, MUTED, LEFT);
    let g_on = st.ftg_on && st.on[settings::metric("ft")];
    if !g_on {
        p.off = Some("The frame time graph is off: tick GRAPH in Sensors, under Frame time".into());
    }
    let gslots = ["FIRST", "AFTER FRAME", "AFTER GPU", "AFTER CPU", "AFTER SYSTEM", "AFTER COOLING", "AFTER SSD"];
    let gi = st.ftg_slot.clamp(0, 6);
    p.button(bx, y + 128.0, 34.0, 34.0, "<", false, 13.0, Act::FtgSlot((gi - 1).max(0)));
    p.fill(bx + 38.0, y + 128.0, bw - 76.0, 34.0, 0x0A0D11);
    p.border(bx + 38.0, y + 128.0, bw - 76.0, 34.0, LINE2);
    p.text(bx + 38.0, y + 128.0, bw - 76.0, 34.0, gslots[gi as usize], Face::Semi, 12.0, if g_on { lime() } else { MUTED }, CENTRE);
    p.button(bx + bw - 34.0, y + 128.0, 34.0, 34.0, ">", false, 13.0, Act::FtgSlot((gi + 1).min(6)));
    p.off = None;
    // the frame pacing panel: its own size and spot
    let (x, w) = (32.0 + 512.0, 500.0);
    if !st.pace_on {
        off_line(p, x, y, w, "Frame pacing panel");
    } else {
        p.fill(x, y, w, 178.0, CARD);
        p.border(x, y, w, 178.0, LINE);
        p.heading(x + 16.0, y + 12.0, "FRAME PACING PANEL");
        p.text(x + w - 316.0, y + 10.0, 300.0, 20.0, if st.pace_on { "on" } else { "off \u{b7} tick it in Sensors, Frame time" },
               Face::Medium, 11.0, if st.pace_on { MUTED } else { FAINT }, RIGHT);
        if !st.pace_on {
            p.off = Some("The frame pacing panel is off: tick it in Sensors, under Frame time".into());
        }
        p.text(x + 16.0, y + 36.0, 80.0, 34.0, "SIZE", Face::Semi, 11.0, MUTED, LEFT);
        let w4 = (w - 96.0 - 16.0 - 18.0) / 4.0;
        for (i, l) in ["SMALL", "NORMAL", "LARGE", "XL"].iter().enumerate() {
            p.button(x + 96.0 + i as f64 * (w4 + 6.0), y + 36.0, w4, 34.0, l, st.pace_size == i as i32, 12.0, Act::PaceSize(i as i32));
        }
        p.text(x + 16.0, y + 82.0, 80.0, 34.0, "SPOT", Face::Semi, 11.0, MUTED, LEFT);
        let si = st.pace_spot.clamp(0, 8);
        let sw2 = w - 96.0 - 16.0;
        p.button(x + 96.0, y + 82.0, 34.0, 34.0, "<", false, 13.0, Act::PaceSpot((si + 8) % 9));
        p.fill(x + 134.0, y + 82.0, sw2 - 76.0, 34.0, 0x0A0D11);
        p.border(x + 134.0, y + 82.0, sw2 - 76.0, 34.0, LINE2);
        p.text(x + 134.0, y + 82.0, sw2 - 76.0, 34.0, &PLACES[si as usize].to_uppercase(), Face::Semi, 12.0, if st.pace_on { lime() } else { MUTED }, CENTRE);
        p.button(x + 96.0 + sw2 - 34.0, y + 82.0, 34.0, 34.0, ">", false, 13.0, Act::PaceSpot((si + 1) % 9));
        p.off = None;
    }
    let _ = (y, ed);
}

/// A panel that's off: one line, and a link to where it's turned on.
fn off_line(p: &mut P, x: f64, y: f64, w: f64, name: &str) {
    p.fill(x, y, w, 46.0, CARD);
    p.border(x, y, w, 46.0, LINE);
    p.text(x + 16.0, y, 240.0, 46.0, name, Face::Semi, 13.0, TEXT, LEFT);
    let link = "TICK IT IN SENSORS \u{203a}";
    let lw = p.width(link, Face::Bold, 11.0) + 6.0;
    p.text(x + w - 16.0 - lw, y, lw, 46.0, link, Face::Bold, 11.0, lime(), RIGHT);
    p.text(x + w - 26.0 - lw - 40.0, y, 40.0, 46.0, "off", Face::Medium, 12.0, FAINT, RIGHT);
    p.hit(x + w - 20.0 - lw, y + 8.0, lw + 8.0, 30.0, Act::Tab(0));
}
