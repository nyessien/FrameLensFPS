//! Tuning: the Hardware page in App settings (stock figures, what's tuned now)
//! and the chip on the Sensors cards. All read only.

use super::*;
use crate::tuning::{Part, Row, Src, Tune};

/// A state chip ("OVERCLOCKED", "LIKELY UNDERVOLTED", "EXPO ON"): its width.
pub(super) fn tune_chip(p: &mut P, x: f64, y: f64, part: &Part, profile: &str, px: f64) -> f64 {
    let t = part.label(profile);
    let w = p.width(&t, Face::Bold, px) + 14.0;
    let h = px + 9.0;
    let c = part.colour();
    p.fill(x, y, w, h, 0x0A0F15);
    if part.sure {
        p.border(x, y, w, h, c);
    } else {
        // inferred: a broken outline
        let mut dx = 0.0;
        while dx < w {
            let seg = 5.0f64.min(w - dx);
            p.fill(x + dx, y, seg, 1.0, c);
            p.fill(x + dx, y + h - 1.0, seg, 1.0, c);
            dx += 9.0;
        }
        let mut dy = 0.0;
        while dy < h {
            let seg = 4.0f64.min(h - dy);
            p.fill(x, y + dy, 1.0, seg, c);
            p.fill(x + w - 1.0, y + dy, 1.0, seg, c);
            dy += 8.0;
        }
    }
    p.text(x, y, w, h, &t, Face::Bold, px, c, CENTRE);
    w
}

/// The Sensors cards' chip for the GPU (1), CPU (2) or RAM (3): its part.
pub(super) fn card_part(t: &Tune, which: usize) -> Option<&Part> {
    match which {
        1 => Some(&t.gpu),
        2 => Some(&t.cpu),
        3 => Some(&t.ram),
        _ => None,
    }
}

const SRC_AUTO: u32 = 0x8BE08B;
const LEARNED: u32 = 0x7FDBFF;

fn src_tag(src: Src) -> (&'static str, u32) {
    match src {
        Src::Auto => ("AUTO", SRC_AUTO),
        Src::Yours => ("YOURS", lime()),
        Src::Learned => ("LEARNED", LEARNED),
        Src::NotRead => ("NOT READ", AMBER),
        Src::Info => ("", FAINT),
    }
}

/// One card of stock figures: its height.
fn stock_card(p: &mut P, ed: &Editing, x: f64, y: f64, w: f64, kind: &str, name: &str, rows: &[Row]) -> f64 {
    let rh = 38.0;
    let h = 92.0 + rows.len() as f64 * rh + 10.0;
    p.fill(x, y, w, h, CARD);
    p.border(x, y, w, h, LINE);
    p.fill(x, y, w, 2.0, lime());
    p.text(x + 16.0, y + 12.0, w - 32.0, 16.0, kind, Face::Semi, 11.0, MUTED, LEFT);
    p.text(x + 16.0, y + 28.0, w - 32.0, 22.0, name, Face::Bold, 16.0, TEXT, LEFT);
    let (c1, c2) = (x + 16.0, x + 186.0);
    let c3 = c2 + 206.0;
    let hy = y + 62.0;
    p.text(c1, hy, 180.0, 18.0, "SETTING", Face::Semi, 10.5, FAINT, LEFT);
    p.text(c2, hy, 200.0, 18.0, "STOCK", Face::Semi, 10.5, FAINT, LEFT);
    p.text(c3, hy, w - (c3 - x) - 16.0, 18.0, "WHERE IT COMES FROM", Face::Semi, 10.5, FAINT, LEFT);
    p.fill(x + 12.0, hy + 22.0, w - 24.0, 1.0, LINE);
    for (k, r) in rows.iter().enumerate() {
        let ry = y + 88.0 + k as f64 * rh;
        p.text(c1, ry, 180.0, rh, r.name, Face::Medium, 13.0, 0xC9D1D9, LEFT);
        let typing = matches!((ed, r.slot), (Editing::Stock(i, _), Some(s)) if *i as usize == s);
        let shown = match ed {
            Editing::Stock(_, t) if typing => format!("{t}|"),
            _ => r.value.clone(),
        };
        let bw = 120.0;
        if let Some(slot) = r.slot {
            let edge = if typing { lime() } else if r.src == Src::Yours { lime() } else if r.src == Src::Learned { LEARNED } else { LINE2 };
            p.fill(c2, ry + 6.0, bw, rh - 12.0, if typing { 0x121A23 } else { 0x0A0D11 });
            p.border(c2, ry + 6.0, bw, rh - 12.0, edge);
            let col = if r.src == Src::Yours || typing { lime() } else if r.src == Src::Learned { LEARNED } else if r.src == Src::NotRead { FAINT } else if r.src == Src::Info { MUTED } else { TEXT };
            p.text(c2 + 8.0, ry + 6.0, bw - 12.0, rh - 12.0, &shown, Face::Mono, 12.5, col, LEFT);
            p.hit(c2, ry + 6.0, bw, rh - 12.0, Act::EditStock(slot as u8));
        } else {
            p.text(c2, ry, 220.0, rh, &shown, Face::Mono, 12.5, if r.src == Src::NotRead { FAINT } else { TEXT }, LEFT);
        }
        let (tag, tc) = src_tag(r.src);
        if !tag.is_empty() {
            p.text(c2 + bw + 8.0, ry, 76.0, rh, tag, Face::Bold, 10.5, tc, LEFT);
        }
        p.text(c3, ry, w - (c3 - x) - 16.0, rh, &r.from, Face::Medium, 12.0, MUTED, LEFT);
        p.fill(x + 12.0, ry + rh - 1.0, w - 24.0, 1.0, LINE3);
    }
    h
}

/// App settings, Hardware.
pub(super) fn hardware_page(p: &mut P, st: &Settings, ed: &Editing, x: f64, y0: f64, w: f64) {
    let t = crate::tuning::now();
    let hw = crate::sensors::hardware().lock().unwrap().clone();
    let gap = 16.0;
    let half = ((w - gap) / 2.0).floor();
    let mut y = y0;
    y += learn_card(p, st, x, y, w) + gap;
    let gpu_name = if hw.gpu_full.is_empty() { "Graphics card".to_string() } else { hw.gpu_full.clone() };
    let cpu_name = if hw.cpu_full.is_empty() { "Processor".to_string() } else { hw.cpu_full.clone() };
    let h1 = stock_card(p, ed, x, y, half, "GPU \u{b7} STOCK", &gpu_name, &t.gpu_rows);
    let h2 = stock_card(p, ed, x + half + gap, y, half, if t.laptop { "CPU \u{b7} STOCK \u{b7} LAPTOP" } else { "CPU \u{b7} STOCK" }, &cpu_name, &t.cpu_rows);
    y += h1.max(h2) + gap;
    let h3 = stock_card(p, ed, x, y, half, "RAM \u{b7} STOCK", &t.ram_name, &t.ram_rows);

    // what FrameLens sees now
    let (nx, nw) = (x + half + gap, half);
    let rows: [(&str, &Part); 3] = [("GPU", &t.gpu), ("CPU", &t.cpu), ("RAM", &t.ram)];
    let rh: f64 = 56.0;
    let nh = (92.0 + 3.0 * rh + 10.0).max(h3);
    p.fill(nx, y, nw, nh, CARD);
    p.border(nx, y, nw, nh, LINE);
    p.fill(nx, y, nw, 2.0, lime());
    p.text(nx + 16.0, y + 12.0, nw - 32.0, 16.0, "WHAT FRAMELENS SEES NOW", Face::Semi, 11.0, MUTED, LEFT);
    p.text(nx + 16.0, y + 28.0, nw - 32.0, 22.0, "Against the stock figures", Face::Bold, 16.0, TEXT, LEFT);
    let hy = y + 62.0;
    p.text(nx + 16.0, hy, 60.0, 18.0, "PART", Face::Semi, 10.5, FAINT, LEFT);
    p.text(nx + 76.0, hy, 200.0, 18.0, "NOW", Face::Semi, 10.5, FAINT, LEFT);
    p.fill(nx + 12.0, hy + 22.0, nw - 24.0, 1.0, LINE);
    for (k, (name, part)) in rows.iter().enumerate() {
        let ry = y + 88.0 + k as f64 * rh;
        p.text(nx + 16.0, ry + 6.0, 60.0, 22.0, name, Face::Semi, 13.0, 0xC9D1D9, LEFT);
        // the chip on the right, the words take the rest
        let lab = part.label(t.profile);
        let cw = p.width(&lab, Face::Bold, 10.5) + 14.0;
        tune_chip(p, nx + nw - 16.0 - cw, ry + 7.0, part, t.profile, 10.5);
        p.text(nx + 76.0, ry + 6.0, nw - 108.0 - cw, 22.0, &part.now, Face::Mono, 12.0, TEXT, LEFT);
        p.text(nx + 76.0, ry + 28.0, nw - 92.0, 18.0, &part.why, Face::Medium, 11.0, FAINT, LEFT);
        p.fill(nx + 12.0, ry + rh - 1.0, nw - 24.0, 1.0, LINE3);
    }
    y += h3.max(nh) + gap;

    // the overlay tag, and how it's all read
    p.fill(x, y, w, 70.0, CARD);
    p.border(x, y, w, 70.0, LINE);
    p.tick(x + 16.0, y + 21.0, 16.0, st.tune_tag);
    p.text(x + 44.0, y + 14.0, w - 60.0, 24.0, "Tag a tuned GPU or CPU on the overlay (OC / UV)", Face::Semi, 14.0, TEXT, LEFT);
    p.text(x + 44.0, y + 36.0, w - 60.0, 18.0, "a short OC or UV after the hardware name, so screenshots and recordings show it was tuned; only when FrameLens is sure",
           Face::Medium, 11.5, FAINT, LEFT);
    p.hit(x + 10.0, y + 8.0, 620.0, 52.0, Act::TuneTag);
    y += 70.0 + gap;
    let lines = [
        "**Read only, like everything else: nothing is changed and nothing touches the game.** The driver's clock offsets and power limits, MSI Afterburner's own settings while it runs, the CPU's clocks and voltage from HWiNFO64, and the memory modules' speeds from the PC's firmware.",
        "Rated CPU figures come from AMD's and Intel's own spec pages. An undervolt set as a Curve Optimizer or offset in the BIOS can't be read from Windows: learn or type your stock so FrameLens can compare.",
        "Typed figures always win over read ones, and are marked YOURS. Clear one to go back to AUTO. Benchmark runs keep how the hardware was tuned (Benchmark, TUNING view).",
    ];
    let ch = 14.0 + lines.iter().map(|l| p.para_h(w - 32.0, l, 12.0) + 6.0).sum::<f64>() + 10.0;
    p.fill(x, y, w, ch, CARD);
    p.border(x, y, w, ch, LINE);
    let mut yy = y + 14.0;
    for l in lines {
        yy += p.para(x + 16.0, yy, w - 32.0, l, 12.0, MUTED) + 6.0;
    }
}

fn mmss(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// LEARN MY STOCK: before, while learning, and done. Its height.
fn learn_card(p: &mut P, st: &Settings, x: f64, y: f64, w: f64) -> f64 {
    let learning = crate::tuning::learning();
    let done = st.learned.iter().any(|v| *v > 0);
    let h = if learning.is_some() { 196.0 } else if done { 132.0 } else { 176.0 };
    p.fill(x, y, w, h, CARD);
    p.border(x, y, w, h, LINE);
    p.fill(x, y, w, 2.0, if learning.is_some() { LEARNED } else { lime() });
    if let Some((secs, game, seen)) = learning {
        p.text(x + 16.0, y + 12.0, w - 32.0, 16.0, "LEARNING YOUR STOCK", Face::Semi, 11.0, LEARNED, LEFT);
        let t = if game.is_empty() { "Start a game: the count runs while it plays".to_string() } else { format!("Learning your stock \u{b7} {game}") };
        p.text(x + 16.0, y + 28.0, w - 32.0, 22.0, &t, Face::Bold, 16.0, TEXT, LEFT);
        let big = mmss(secs);
        let bw = p.width(&big, Face::Mono, 22.0);
        p.text(x + 16.0, y + 56.0, bw + 4.0, 30.0, &big, Face::Mono, 22.0, TEXT, LEFT);
        p.text(x + 24.0 + bw, y + 62.0, 80.0, 24.0, &format!("of {}", mmss(crate::tuning::LEARN_SECS)), Face::Mono, 13.0, MUTED, LEFT);
        // why it isn't counting now, else how it counts
        let wait = crate::tuning::learn_wait();
        if wait.is_empty() {
            p.text(x + 200.0, y + 62.0, w - 216.0, 24.0, "counts while a game runs and the graphics card is 90% busy or more; alt-tab or a menu pauses it, nothing is lost",
                   Face::Medium, 12.0, FAINT, RIGHT);
        } else {
            p.text(x + 200.0, y + 62.0, w - 216.0, 24.0, &wait, Face::Semi, 12.0, AMBER, RIGHT);
        }
        let frac = (secs / crate::tuning::LEARN_SECS).clamp(0.0, 1.0);
        p.fill(x + 16.0, y + 94.0, w - 32.0, 8.0, 0x141B23);
        p.fill(x + 16.0, y + 94.0, (w - 32.0) * frac, 8.0, lime());
        let f = |v: f64, d: usize, u: &str| if v > 0.0 { format!("{v:.d$} {u}") } else { "\u{2013}".into() };
        let rm = crate::tuning::ram();
        let parts = [
            ("GPU", format!("{} \u{b7} {} \u{b7} {}", f(seen[0], 0, "MHz"), f(seen[1], 3, "V"), f(seen[2], 0, "W"))),
            ("CPU", format!("{} \u{b7} {} \u{b7} {}", f(seen[3], 0, "MHz"), f(seen[4], 3, "V"), f(seen[5], 0, "W"))),
            ("RAM", if rm.running > 0 { format!("{} MT/s", rm.running) } else { "\u{2013}".into() }),
        ];
        p.text(x + 16.0, y + 112.0, 200.0, 18.0, "SEEN SO FAR", Face::Semi, 10.5, FAINT, LEFT);
        let cw = (w - 32.0) / 3.0;
        for (i, (k, v)) in parts.iter().enumerate() {
            let cx = x + 16.0 + i as f64 * cw;
            p.text(cx, y + 130.0, 40.0, 22.0, k, Face::Semi, 11.0, MUTED, LEFT);
            p.text(cx + 40.0, y + 130.0, cw - 48.0, 22.0, v, Face::Mono, 12.5, TEXT, LEFT);
        }
        p.button(x + 16.0, y + 160.0, 90.0, 26.0, "CANCEL", false, 11.0, Act::LearnCancel);
    } else if done {
        let auto_only = st.learned_at == 0;
        p.text(x + 16.0, y + 12.0, w - 32.0, 16.0, "STOCK LEARNED", Face::Semi, 11.0, LEARNED, LEFT);
        let t = if auto_only { "The graphics card's stock was learned by itself (no offsets, default power limit)".to_string() }
                else { format!("Stock learned \u{b7} {}, 5 min in {}", crate::history::short_day(st.learned_at), st.learned_game) };
        p.text(x + 16.0, y + 28.0, w - 32.0, 22.0, &t, Face::Bold, 16.0, TEXT, LEFT);
        let l = &st.learned;
        let v = |mv: i32| if mv > 0 { format!(" \u{b7} {:.3} V", mv as f64 / 1000.0) } else { String::new() };
        let mut bits = Vec::new();
        if l[0] > 0 { bits.push(format!("GPU {} MHz{}", l[0], v(l[1]))); }
        if l[3] > 0 { bits.push(format!("CPU {} MHz{}", l[3], v(l[4]))); }
        if l[6] > 0 { bits.push(format!("RAM {} MT/s{}", l[6], if st.learned_tim.is_empty() { String::new() } else { format!(" \u{b7} {}", st.learned_tim) })); }
        p.text(x + 16.0, y + 56.0, w - 32.0, 22.0, &bits.join("     "), Face::Mono, 13.0, LEARNED, LEFT);
        p.text(x + 16.0, y + 78.0, w - 32.0, 18.0, if auto_only { "Learn the CPU and RAM too: set them to stock and press LEARN MY STOCK." }
               else { "Every comparison uses your own card and chip: factory-overclocked cards are judged fairly, and an undervolt shows by itself." },
               Face::Medium, 12.0, MUTED, LEFT);
        let lw = p.width("LEARN AGAIN", Face::Semi, 11.0) + 24.0;
        p.button(x + 16.0, y + 100.0, lw, 24.0, if auto_only { "LEARN MY STOCK" } else { "LEARN AGAIN" }, auto_only, 11.0, Act::LearnStart);
        p.button(x + 24.0 + lw, y + 100.0, 70.0, 24.0, "CLEAR", false, 11.0, Act::LearnClear);
        let note = crate::tuning::learn_note();
        if !note.is_empty() {
            p.text(x + 110.0 + lw, y + 100.0, w - lw - 126.0, 24.0, &format!("Not started: {note}"), Face::Semi, 12.0, AMBER, LEFT);
        }
    } else {
        p.text(x + 16.0, y + 12.0, w - 32.0, 16.0, "LEARN MY STOCK", Face::Semi, 11.0, MUTED, LEFT);
        p.text(x + 16.0, y + 28.0, w - 32.0, 22.0, "Learn your stock figures: about 5 minutes with any game running", Face::Bold, 16.0, TEXT, LEFT);
        p.text(x + 16.0, y + 54.0, w - 32.0, 18.0, "First put everything back to stock, then press the button and run a game:", Face::Medium, 12.5, MUTED, LEFT);
        for (i, l) in ["Afterburner or the AMD app reset to default", "PBO, Curve Optimizer or undervolt off in the BIOS", "EXPO / XMP as you normally run it"].iter().enumerate() {
            let ly = y + 78.0 + i as f64 * 22.0;
            p.fill(x + 19.0, ly + 7.0, 6.0, 6.0, lime());
            p.text(x + 34.0, ly, w - 60.0, 20.0, l, Face::Medium, 13.0, 0xC9D1D9, LEFT);
        }
        let bw = p.width("LEARN MY STOCK", Face::Semi, 11.5) + 28.0;
        p.button(x + 16.0, y + 144.0, bw, 26.0, "LEARN MY STOCK", true, 11.5, Act::LearnStart);
        let note = crate::tuning::learn_note();
        if note.is_empty() {
            p.text(x + 28.0 + bw, y + 144.0, w - bw - 44.0, 26.0, "nothing is changed: FrameLens only reads the clocks, voltage and power while a game runs",
                   Face::Medium, 11.5, FAINT, LEFT);
        } else {
            p.text(x + 28.0 + bw, y + 144.0, w - bw - 44.0, 26.0, &format!("Not started: {note}"), Face::Semi, 12.0, AMBER, LEFT);
        }
    }
    h
}
