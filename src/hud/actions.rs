//! What each click does.

use super::*;

pub(super) fn run_act_on(act: Act) {
    let st = if UI.with(|u| u.borrow().tab) <= 2 { settings::get_for_tabs() } else { settings::get_normal() };
    match act {
        Act::Nothing => {}
        Act::TabScroll(d) => UI.with(|u| {
            let mut ui = u.borrow_mut();
            let t = ui.tab as usize;
            ui.scroll[t] = (ui.scroll[t] + d as f64 * 60.0).max(0.0);
        }),
        Act::IgnScroll(d) => {
            let v = IGN_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            IGN_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::Tab(t) => {
            UI.with(|u| u.borrow_mut().wy = 0);
            BENCH_BIG.store(false, std::sync::atomic::Ordering::Relaxed);
            LOOK_BIG.store(false, std::sync::atomic::Ordering::Relaxed);
            // the old Alerts and Sources tabs are App settings pages now
            let t = old_tab(t);
            // Games: read the launchers' lists again, so an uninstalled game
            // drops off as soon as the tab opens
            if t == 7 {
                crate::games::refresh();
            }
            UI.with(|u| u.borrow_mut().tab = t)
        }
        Act::GameOpen(k) => {
            *GAME_OPEN.lock().unwrap() = Some(k);
            // the list's place, for coming back to it
            UI.with(|u| {
                let mut u = u.borrow_mut();
                super::GAMES_LIST_SCROLL.with(|c| c.set(u.scroll[7]));
                u.scroll[7] = 0.0;
            });
        }
        Act::HwSeen => crate::hwchange::mark_seen(),
        Act::GameBack => {
            *GAME_OPEN.lock().unwrap() = None;
            UI.with(|u| u.borrow_mut().scroll[7] = super::GAMES_LIST_SCROLL.with(|c| c.get()));
        }
        Act::GamesGrid(on) => settings::update(|s| s.games_grid = on),
        Act::GamesSort => settings::update(|s| s.games_sort = (s.games_sort + 1) % 3),
        Act::GamesFilter(v) => settings::update(|s| s.games_filter = v),
        Act::GamesFeat => settings::update(|s| s.games_feat = (s.games_feat + 1) % 5),
        Act::GameMake(k) => {
            // set it up on the Sensors tab, with this game ticked in Apply to game
            UI.with(|u| u.borrow_mut().tab = 0);
            *APPLY.lock().unwrap() = Some(ApplyUi { picked: vec![k], first: 0 });
        }
        Act::GameHistory(k) => {
            let mut v = history::view().lock().unwrap();
            v.game = Some(k);
            v.sess = None;
            v.page = 0;
            v.fitted.clear();
            v.del = false;
            v.note.clear();
            drop(v);
            UI.with(|u| u.borrow_mut().tab = 5);
        }
        Act::GameBench(k) => {
            // the Benchmark tab names games by their exe; a game known only by
            // its launcher number is matched by its name instead
            let runs = crate::bench::games();
            let k = if runs.iter().any(|r| r.0 == k) { k } else {
                let title = crate::games::list().iter().find(|g| g.key == k).map(|g| g.title.clone()).unwrap_or_default();
                runs.iter().find(|r| crate::games::same_title(&r.1, &title)).map(|r| r.0.clone()).unwrap_or(k)
            };
            *BENCH_GAME.lock().unwrap() = Some(k);
            BENCH_PICK.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().tab = 6);
        }
        Act::Drop(id) => {
            let mut o = DROP_OPEN.lock().unwrap();
            *o = if *o == Some(id) { None } else { Some(id) };
        }
        Act::DropClose => *DROP_OPEN.lock().unwrap() = None,
        Act::UpdateInstall => crate::update::install(),
        Act::UpdateRestart => crate::update::restart(),
        Act::ShowUnavail(k) => UNAVAIL_SHOW.lock().unwrap().push(k),
        Act::TempF(f) => {
            // your normal settings only: one unit everywhere, History and alerts too
            settings::update(|s| s.temp_f = f);
            settings::TEMP_F.store(f, std::sync::atomic::Ordering::Relaxed);
        }
        Act::TourGo(n) => {
            if n == TOUR_OFF {
                // closed: not again, unless "Don't show again" was unticked
                TOUR.store(TOUR_OFF, std::sync::atomic::Ordering::Relaxed);
                if TOUR_DONT_SHOW.load(std::sync::atomic::Ordering::Relaxed) {
                    settings::update(|s| s.welcome_seen = true);
                }
            } else {
                TOUR.store(n, std::sync::atomic::Ordering::Relaxed);
                let t = tour_tab(n);
                UI.with(|u| { let mut u = u.borrow_mut(); u.tab = t; u.wy = 0; });
            }
        }
        Act::TourDontShow => {
            TOUR_DONT_SHOW.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::SetupShow(on) => settings::update(|s| s.setup_done = !on),
        Act::NewsClose => settings::update(|s| s.seen_version = crate::VERSION.to_string()),
        Act::ResetOrder(c) => {
            settings::update(|s| s.tile_order.retain(|o| o.0 != c));
        }
        Act::GroupTick(g) => {
            // on: off, remembering what was ticked; off: back to that (or its first)
            let ms = members(g);
            let cur = settings::get();
            let ticked: Vec<usize> = ms.iter().copied().filter(|&i| cur.on[i]).collect();
            let mut keep = GROUP_KEEP.lock().unwrap();
            if !ticked.is_empty() {
                keep.retain(|k| k.0 != g);
                keep.push((g, ticked));
                settings::update(|s| for &i in &ms { s.on[i] = false });
                *DROP_OPEN.lock().unwrap() = None;
            } else {
                let back = keep.iter().find(|k| k.0 == g).map(|k| k.1.clone()).filter(|v| !v.is_empty())
                    .unwrap_or_else(|| ms.first().copied().into_iter().collect());
                settings::update(|s| for &i in &back { s.on[i] = true });
                if let Some(&i) = back.first() {
                    *KEEP_IN_VIEW.lock().unwrap() = Some(i);
                }
            }
        }
        Act::Metric(i) => {
            settings::update(|s| s.on[i] = !s.on[i]);
            // a reading that grows its options when ticked stays in view
            *KEEP_IN_VIEW.lock().unwrap() = Some(i);
        }
        Act::FtNumber => settings::update(|s| s.ft_number = !s.ft_number),
        // one of the two always stays ticked
        Act::CbSafe(v) => settings::update(|s| s.cb_safe = v),
        Act::BackupSave => crate::polish::export_backup(),
        Act::BackupLoad => crate::polish::import_backup(),
        Act::TipsShow => {
            crate::polish::show_tips();
            // the welcome starts now; the checklist and box note follow it
            TOUR.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        Act::LookupsClear => crate::polish::clear_lookups(),
        Act::SettingsReset => crate::polish::reset_settings(),
        Act::SettingsUndo => crate::polish::undo_reset(),
        Act::UpdateNow => crate::update::check_now(),
        Act::BenchImage => {
            let key = BENCH_SHOWN_KEY.lock().unwrap().clone();
            let picked = BENCH_PICK.lock().unwrap().clone();
            if let Some(k) = key {
                crate::polish::bench_picture(&k, &picked);
            }
        }
        Act::LatFrom(v) => {
            settings::update(|s| s.lat_from = v);
            // REFLEX needs PresentMon tracking it: start it with tracking now if it isn't
            if v == 1 {
                crate::need_pcl_now("REFLEX chosen");
            }
        }
        Act::AnimAs(shown) => settings::update(|s| {
            if shown { s.anim_avg = !s.anim_avg } else { s.anim_real = !s.anim_real }
            if !s.anim_real && !s.anim_avg {
                if shown { s.anim_real = true } else { s.anim_avg = true }
            }
        }),

        Act::FgTag => settings::update(|s| s.fg_tag = !s.fg_tag),
        Act::RealFps => settings::update(|s| s.real_fps = !s.real_fps),
        Act::EdgeLines(m) => settings::update(|s| s.edge_lines = m),
        Act::Mix(b) => settings::update(|s| s.mix = b),
        Act::StyleGroup(i) => settings::update(|s| s.style_group = i as i32),
        Act::StyleAll(v) => settings::update(|s| {
            s.style_all = v;
            s.mix = false;
        }),
        Act::StyleSec(g, v) => settings::update(|s| {
            // (6 is the Game settings part)
            if g == 6 { s.gs_style = v; } else { s.style_sec[g] = v; }
            s.mix = true;
            *DROP_OPEN.lock().unwrap() = None;
        }),
        Act::Bg(v) => settings::update(|s| {
            // NONE clicked again: back to what it was before (glass if nothing)
            static BEFORE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
            if v == 3 && s.background == 3 {
                s.background = BEFORE.load(std::sync::atomic::Ordering::Relaxed).clamp(0, 2);
            } else {
                if v == 3 && s.background != 3 {
                    BEFORE.store(s.background, std::sync::atomic::Ordering::Relaxed);
                }
                s.background = v;
            }
        }),
        Act::Hud(b) => settings::update(|s| s.hud_colours = b),
        Act::GameName(b) => settings::update(|s| s.game_name = b),
        Act::HwNames(v) => settings::update(|s| s.hw_names = v),
        Act::NamesSet(v) => settings::update(|s| s.names = v),
        Act::CNames(v) => settings::update(|s| s.cnames = v),
        Act::FgAdded => settings::update(|s| s.fg_added = !s.fg_added),
        Act::LatTag => settings::update(|s| s.lat_tag = !s.lat_tag),
        Act::FontFigures => settings::update(|s| s.font_figures = !s.font_figures),
        Act::LookBig => {
            LOOK_BIG.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::Horizontal(b) => settings::update(|s| s.horizontal = b),
        Act::Place(v) => {
            if settings::get_normal().split {
                let g = SPLIT_SEL.load(std::sync::atomic::Ordering::Relaxed);
                // (6: Game settings)
                if g == 6 { settings::update(|s| s.gs_spot = v) } else { settings::update(|s| s.split_at[g.min(5)] = v) }
            } else {
                settings::update(|s| s.place = v);
            }
        }
        Act::Nudge(dx, dy) => settings::update(|s| {
            s.nudge_x += dx;
            s.nudge_y += dy;
        }),
        Act::AppMenu => UI.with(|u| {
            let mut u = u.borrow_mut();
            u.wy = 0;
            if u.tab == APP_TAB {
                u.tab = LAST_TAB.load(std::sync::atomic::Ordering::Relaxed);
            } else {
                LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                u.tab = APP_TAB;
            }
        }),
        Act::OpenSources => {
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.wy = 0;
                if u.tab != APP_TAB {
                    LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                    u.tab = APP_TAB;
                }
                u.scroll[APP_TAB as usize] = 0.0;
            });
            APP_PAGE.store(8, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HideNa => settings::update(|s| s.hide_na = !s.hide_na),
        Act::WinSize(n) => {
            settings::update(|s| s.win_size = n.clamp(0, 2));
            win_fit(true);
        }
        Act::AppPage(n) => {
            APP_PAGE.store(n, std::sync::atomic::Ordering::Relaxed);
            UI.with(|u| u.borrow_mut().scroll[APP_TAB as usize] = 0.0);
        }
        Act::GameMode(v) => settings::update(|s| s.game_mode = v),
        Act::DeskMode(v) => settings::update(|s| s.desk_mode = v),
        Act::QuietAlerts(v) => settings::update(|s| s.quiet_alerts = v),
        Act::QuietDrops => settings::update(|s| s.quiet_drops = !s.quiet_drops),
        Act::QuietHold => settings::update(|s| s.quiet_hold = !s.quiet_hold),
        Act::StripPart(b) => settings::update(|s| s.strip_parts ^= b),
        Act::DeskSummary => settings::update(|s| s.desk_summary = !s.desk_summary),
        Act::SummarySkip => settings::update(|s| s.summary_skip = !s.summary_skip),
        Act::SepPanels(b) => settings::update(|s| s.sep_panels = b),
        Act::LowSpan(v) => {
            settings::update(|s| s.low_span = v);
            *DROP_OPEN.lock().unwrap() = None;
            crate::overlay::refresh(true);
        }
        Act::ResetFigures => {
            *DROP_OPEN.lock().unwrap() = None;
            crate::frames::reset_figures();
            crate::overlay::refresh(true);
        }
        Act::ClearReset => {
            crate::frames::clear_reset();
            crate::overlay::refresh(true);
        }
        Act::EditReset => {
            HK_NOTE.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().edit = Editing::ResetKey)
        }
        Act::EditPeek => {
            HK_NOTE.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().edit = Editing::PeekKey)
        }
        Act::UnitsSup(v) => settings::update(|s| s.units_sup = v),
        Act::AlertAll => {
            ALERT_ALL.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::SrcEdit => {
            SRC_EDIT.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::SrcTable => {
            SRC_TABLE.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::SrcAll => {
            SRC_ALL.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HwShow => {
            HW_SHOW.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::Overlay => settings::update(|s| s.overlay = !s.overlay),
        Act::AlertOn(i) => settings::update(|s| s.limits[i].on = !s.limits[i].on),
        Act::EditLimit(i, crit) => {
            let hw = crate::sensors::hardware().lock().unwrap().clone();
            let (w, c) = alerts::limits(i, &st, &hw);
            let v = if crit { c } else { w };
            let v = if settings::ALERTS[i].unit == "\u{b0}C" && v > 0.0 { settings::temp(v) } else { v };
            UI.with(|u| u.borrow_mut().edit = Editing::Limit(i, crit, if v > 0.0 { format!("{v:.0}") } else { String::new() }));
        }
        Act::Notify(n) => settings::update(|s| match n {
            0 => s.notify_popup = !s.notify_popup,
            1 => s.notify_windows = !s.notify_windows,
            2 => s.notify_colour = !s.notify_colour,
            _ => s.notify_sound = !s.notify_sound,
        }),
        Act::Slide(..) => {}
        Act::EditHotkey => {
            HK_NOTE.lock().unwrap().clear();
            UI.with(|u| u.borrow_mut().edit = Editing::Hotkey)
        }
        Act::ShowAs(n) => settings::update(|s| {
            // one of each pair stays ticked
            match n {
                2 => s.vram_gb = !s.vram_gb || !s.vram_pct,
                3 => s.vram_pct = !s.vram_pct || !s.vram_gb,
                4 => s.ram_gb = !s.ram_gb || !s.ram_pct,
                5 => s.ram_pct = !s.ram_pct || !s.ram_gb,
                6 => s.clk_fast = !s.clk_fast || !s.clk_avg,
                8 => s.self_mb = !s.self_mb || !s.self_cpu,
                9 => s.self_cpu = !s.self_cpu || !s.self_mb,
                _ => s.clk_avg = !s.clk_avg || !s.clk_fast,
            }
        }),
        Act::Accent(i) => settings::update(|s| s.accent = i),
        Act::Font(i) => settings::update(|s| s.font = i),
        Act::FpsPos(i) => settings::update(|s| s.fps_pos = i),
        // GRAPH and VIEW take turns in the same panel: GRAPH puts the line
        // back (or hides it when it's showing); VIEW steps through the pacing
        // score, then off
        Act::FtgOn => settings::update(|s| {
            if s.ftg_on && s.ft_view == 0 {
                s.ftg_on = false;
            } else {
                s.ftg_on = true;
                s.ft_view = 0;
            }
        }),
        Act::LowAvg(on) => settings::update(|s| s.low_avg = on),
        // VIEW: the graph, DETAIL, the pacing score, then off
        Act::FtView => settings::update(|s| {
            if s.ftg_on && s.ft_view == 0 {
                s.ft_view = 2;
            } else if !s.ftg_on || s.ft_view == 2 {
                s.ftg_on = true;
                s.ft_view = 1;
            } else {
                s.ft_view = 0;
                s.ftg_on = false;
            }
        }),

        Act::FtCap(v) => settings::update(|s| s.ft_cap = v),
        Act::ThrPanel => settings::update(|s| s.thr_panel = !s.thr_panel),
        Act::CardScroll(c, n) => {
            let mut f = CARD_FIRST.lock().unwrap();
            let i = (c as usize).min(6);
            f[i] = (f[i] as i32 + n).max(0) as usize;
            if n > 0 {
                REVEAL.lock().unwrap()[i] = true;
            }
        }
        Act::ThrAcross(a) => settings::update(|s| s.thr_across = a),
        Act::ThrSpot(i) => settings::update(|s| s.thr_spot = i.rem_euclid(9)),
        Act::SrcMove(i, d) => settings::update(|s| {
            let j = i as i32 + d;
            if j >= 0 && (j as usize) < s.src_order.len() {
                s.src_order.swap(i, j as usize);
            }
        }),
        Act::Unignore(e) => settings::update(|s| s.ignore.retain(|x| *x != e)),
        Act::ClearApps => crate::apps::clear(&crate::frames::active_apps()),
        Act::AppsScroll(d) => {
            let v = APPS_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            APPS_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::AppHistDelete(k) => {
            let mut a = APP_DEL.lock().unwrap();
            if a.as_deref() == Some(k.as_str()) {
                history::delete(&k);
                *a = None;
            } else {
                *a = Some(k);
            }
        }
        Act::IgnoreApp(e) => settings::update(|s| {
            let e = e.to_ascii_lowercase();
            if !s.ignore.contains(&e) {
                s.ignore.push(e);
            }
        }),
        Act::EditIgnore => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::Ignore(..)) {
                ui.edit = Editing::Ignore(String::new());
            }
        }),
        Act::AddIgnore => {}
        Act::EditLabel => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::Label(..)) {
                let k = BENCH_SHOWN_KEY.lock().unwrap().clone().unwrap_or_default();
                ui.edit = Editing::Label(settings::get_normal().bench_labels.get(&k).cloned().unwrap_or_default());
            }
        }),
        Act::HistGame(k) => {
            let mut v = history::view().lock().unwrap();
            v.game = Some(k);
            v.sess = None;
            v.page = 0;
            v.fitted.clear();
            v.del = false;
            v.note.clear();
        }
        Act::Noop => {}
        Act::DashOpen => dash_open(),
        Act::Outline(o) => settings::update(|s| s.outline = o),
        Act::DashOn => {
            settings::update(|s| s.dash = !s.dash);
            if !settings::get_normal().dash {
                dash_close();
            }
        }
        Act::DashEdit => DASH.with(|d| {
            let mut d = d.borrow_mut();
            d.edit = !d.edit;
            d.pick = None;
        }),
        Act::DashDim => DASH.with(|d| {
            let mut d = d.borrow_mut();
            d.dim = !d.dim;
        }),
        Act::DashFull => {
            let h = DASH.with(|d| d.borrow().hwnd);
            if !h.is_null() {
                unsafe { dash_full(h) };
            }
        }
        Act::DashTick(i) => settings::update(|s| {
            if let Some(v) = s.dash_on.get_mut(i) {
                *v = !*v;
            }
        }),
        Act::DashPick(i) => DASH.with(|d| {
            let mut d = d.borrow_mut();
            d.pick = if d.pick == Some(i) { None } else { Some(i) };
        }),
        Act::DashCol(i, c) => {
            settings::update(|s| {
                if let Some(v) = s.dash_col.get_mut(i) {
                    *v = c;
                }
            });
            DASH.with(|d| d.borrow_mut().pick = None);
        }
        Act::DashOledOk => settings::update(|s| s.dash_oled_ok = true),
        Act::CopyUse => {
            if let Some(u) = crate::selfuse::now() {
                let gpu = match u.gpu_pct() {
                    Some(g) => format!(" and {g:.1}% GPU (FrameLens {:.1}, PresentMon {:.1})", u.fl_gpu.unwrap_or(0.0), u.pm_gpu.unwrap_or(0.0)),
                    None => String::new(),
                };
                let t = format!("FrameLens FPS {VERSION} uses {:.0} MB of memory (FrameLens {:.0}, PresentMon {:.0}), {:.1}% CPU (FrameLens {:.1}, PresentMon {:.1}){gpu}.",
                                u.mb(), u.fl_mb, u.pm_mb.unwrap_or(0.0), u.cpu_pct(), u.fl_cpu, u.pm_cpu.unwrap_or(0.0));
                crate::selfuse::copy(&t);
            }
        }
        Act::Popup(n) => {
            let cur = POPUP.load(std::sync::atomic::Ordering::Relaxed);
            POPUP.store(if cur == n { 0 } else { n }, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HistLevel(l) => {
            let Some(k) = current_hist_key() else { return };
            let dd = history::days(&k);
            let mut v = history::view().lock().unwrap();
            // the newest day played in what's shown now, else the newest of all
            let shown: Vec<usize> = hist_buckets(&dd, &v).iter().flat_map(|b| b.days.clone()).collect();
            let at = shown.iter().max().or(dd.days.len().checked_sub(1).as_ref()).copied().map(|i| (dd.days[i].y, dd.days[i].m, dd.days[i].d));
            match (l, at) {
                // an empty week opens the month it starts in
                (3, _) if v.level == 2 && shown.is_empty() => { v.year = v.wk.0; v.month = v.wk.1; }
                (3, Some((y, m, _))) => { v.year = y; v.month = m; }
                (2, Some((y, m, d))) => v.wk = history::monday_of(y, m, d),
                (1, Some((y, _, _))) if v.level != 3 || shown.is_empty() => v.year = y,
                _ => {}
            }
            v.level = l;
            v.sel = None;
            v.page = 0;
        }
        Act::HistPick(i) => {
            let Some(k) = current_hist_key() else { return };
            let dd = history::days(&k);
            let mut v = history::view().lock().unwrap();
            v.page = 0;
            if i == usize::MAX {
                v.sel = None;
                return;
            }
            let bk = hist_buckets(&dd, &v);
            let Some(b) = bk.get(i) else { return };
            if let Some((y, m)) = b.month {
                // a month opens on one click
                v.level = 3;
                v.year = y;
                v.month = m;
                v.sel = None;
            } else if let Some(&di) = b.days.first() {
                v.sel = if v.sel == Some(di) { None } else { Some(di) };
            }
        }
        Act::HistSPage(d) => {
            let Some(k) = current_hist_key() else { return };
            let dd = history::days(&k);
            let (Some(first), Some(_)) = (dd.days.first(), dd.days.last()) else { return };
            let (ty, tm, td, _, _, _) = history::local(history::unix_now());
            let mut v = history::view().lock().unwrap();
            // from the first month played up to today, no further
            match v.level {
                1 => v.year = (v.year + d).clamp(first.y, ty),
                2 => {
                    let (ly, lm, ld) = history::monday_of(first.y, first.m, first.d);
                    let lo = history::day_num(ly, lm, ld);
                    let (hy, hm, hd) = history::monday_of(ty, tm, td);
                    let hi = history::day_num(hy, hm, hd);
                    let (y, m, dy) = v.wk;
                    v.wk = history::date_of((history::day_num(y, m, dy) + 7 * d as i64).clamp(lo, hi));
                }
                3 => {
                    let t = (v.year * 12 + v.month as i32 - 1 + d).clamp(first.y * 12 + first.m as i32 - 1, ty * 12 + tm as i32 - 1);
                    v.year = t.div_euclid(12);
                    v.month = t.rem_euclid(12) as u32 + 1;
                }
                _ => {}
            }
            v.sel = None;
            v.page = 0;
        }
        Act::HistOpen(t) => {
            let mut v = history::view().lock().unwrap();
            v.sess = if t == 0 { None } else { Some(t) };
            v.del = false;
            v.note.clear();
        }
        Act::HistPage(d) => {
            // the day card's sessions (the card keeps the page within them)
            let ns = current_hist_key().map(|k| history::days(&k)).and_then(|dd| {
                let v = history::view().lock().unwrap();
                v.sel.and_then(|i| dd.days.get(i).map(|x| x.sess.len()))
            }).unwrap_or(0);
            let pages = ns.div_ceil(4).max(1);
            let mut v = history::view().lock().unwrap();
            v.page = (v.page as i32 + d).clamp(0, pages as i32 - 1) as usize;
        }
        Act::HistList(d) => {
            let n = hist_shown(&history::games(), &HIST_SEARCH.lock().unwrap().clone()).len();
            let mut v = history::view().lock().unwrap();
            let cur = v.list.min(n.saturating_sub(HIST_PER)) as i32;
            v.list = (cur + d).clamp(0, n.saturating_sub(HIST_PER) as i32) as usize;
        }
        Act::PaceOn => settings::update(|s| s.pace_on = !s.pace_on),
        Act::PaceMins(m) => settings::update(|s| s.pace_mins = m),
        Act::PaceSpot(v) => settings::update(|s| s.pace_spot = v.clamp(0, 8)),
        Act::PaceSize(v) => settings::update(|s| s.pace_size = v.clamp(0, 3)),
        Act::HistSort(n) => {
            HIST_SORT.store(n, std::sync::atomic::Ordering::Relaxed);
            history::view().lock().unwrap().list = 0;
        }
        Act::EditGamesSearch => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::GamesSearch(..)) {
                ui.edit = Editing::GamesSearch(GAMES_SEARCH.lock().unwrap().clone());
            }
        }),
        Act::EditHistSearch => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::HistSearch(..)) {
                ui.edit = Editing::HistSearch(HIST_SEARCH.lock().unwrap().clone());
            }
        }),
        Act::SetLog => {
            settings::update(|s| s.set_log = !s.set_log);
            if settings::get().set_log {
                crate::upmode::relog();
            }
        }
        Act::SetLogOpen => {
            if let Some(d) = crate::upmode::log_dir() {
                let _ = std::fs::create_dir_all(&d);
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&d.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::SetLogClear => crate::upmode::clear_log(),
        Act::ReadSettings => settings::update(|s| s.read_settings = !s.read_settings),
        Act::NvVsync => settings::update(|s| s.nv_vsync = !s.nv_vsync),
        Act::UpdateCheck => settings::update(|s| s.update_check = !s.update_check),
        Act::UpdateGet => {
            if let Some(n) = crate::update::newer() {
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&n.1).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::UpdateLater => {
            if let Some(n) = crate::update::newer() {
                settings::update(|s| s.update_skip = n.0.clone());
            }
        }
        Act::SetLogReport => report_game(&crate::upmode::last_log().map(|g| g.0).unwrap_or_else(|| "a game".into())),
        Act::ReportGame(g) => report_game(&g),
        Act::ReportBug => report_bug(),
        Act::GsTick(n) => settings::update(|s| s.gs_on[(n as usize).min(6)] = !s.gs_on[(n as usize).min(6)]),
        Act::GsRt(v) => {
            let n = crate::gamesettings::now();
            crate::gamesettings::set(&n.key, &n.exe, |p| p.rt = v.clamp(-1, 2));
        }
        Act::GsAlways => {
            let n = crate::gamesettings::now();
            let exe = n.exe.clone();
            crate::gamesettings::set(&n.key, &n.exe, |p| {
                let on = crate::gamesettings::always_on(p, &exe);
                p.always = if on { 2 } else { 1 };
                // marked always on: an Off pick no longer fits
                if !on && p.rt == 0 {
                    p.rt = -1;
                }
            });
        }
        Act::GsRes(i) => settings::update(|s| s.gs_res = i.clamp(0, 2)),
        Act::GsMaker(i) => {
            let n = crate::gamesettings::now();
            crate::gamesettings::set(&n.key, &n.exe, |p| {
                if p.maker != i {
                    p.maker = i;
                    // a new maker starts on its Quality mode
                    p.mode = crate::gamesettings::modes(i).iter().position(|m| m.0 == "Quality").map_or(-1, |q| q as i32);
                }
            });
        }
        Act::GsMode(i) => {
            let n = crate::gamesettings::now();
            crate::gamesettings::set(&n.key, &n.exe, |p| p.mode = i);
        }
        Act::GsPreset(i) => {
            let n = crate::gamesettings::now();
            crate::gamesettings::set(&n.key, &n.exe, |p| p.preset = i.clamp(-1, 6));
        }
        Act::EditGsCustom => {
            let n = crate::gamesettings::now();
            let (p, _) = crate::gamesettings::pick(&n.key, &n.exe);
            if n.game {
                UI.with(|u| u.borrow_mut().edit = Editing::GsCustom(if p.custom >= 20.0 { format!("{}", p.custom) } else { String::new() }));
            }
        }
        Act::EditGsName => {
            let n = crate::gamesettings::now();
            let (p, _) = crate::gamesettings::pick(&n.key, &n.exe);
            if n.game {
                UI.with(|u| u.borrow_mut().edit = Editing::GsName(p.name.clone()));
            }
        }
        Act::Layout(i) => settings::update(|s| match i {
            0 => { s.split = false; s.horizontal = false; }
            1 => { s.split = false; s.horizontal = true; }
            _ => s.split = true,
        }),
        Act::FineTune => {
            super::tab_place::toggle_fine();
            redraw();
        }
        Act::ResetSecOrder => settings::update(|s| {
            s.sec_order = [0, 1, 2, 3, 4, 5];
            s.ftg_slot = 1;
            s.gs_slot = 7;
            s.frame_slot = 0;
        }),
        // (started by the mouse: see the window's button handling)
        Act::PlaceDrag(..) => {}
        Act::GsShow => settings::update(|s| s.gs_show = !s.gs_show),
        Act::EditGsKey(j) => UI.with(|u| u.borrow_mut().edit = Editing::GsKey(j.min(3))),
        Act::OpenFaq => open_faq(),
        Act::SetSeen => settings::update(|s| s.set_seen = true),
        Act::OnlineYes(k) => crate::online::answer(&k, true),
        Act::OnlineNo(k) => crate::online::answer(&k, false),
        Act::OnlineLook => settings::update(|s| s.online_look = !s.online_look),
        Act::OnlineClear => crate::online::clear(),
        Act::SetMore => {
            settings::update(|s| s.set_seen = true);
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.wy = 0;
                if u.tab != APP_TAB {
                    LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                    u.tab = APP_TAB;
                }
                u.scroll[APP_TAB as usize] = 0.0;
            });
            APP_PAGE.store(9, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HistKeep(n) => {
            settings::update(|s| s.hist_keep = n.clamp(0, 3));
            history::TRIM_NOW.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::HistPreset(k, start) => {
            let cur = history::load(&k).iter().find(|s| s.start == start).map(|s| s.preset.clone()).unwrap_or_default();
            let i = history::PRESETS.iter().position(|p| *p == cur).unwrap_or(0);
            history::set_preset(&k, start, history::PRESETS[(i + 1) % history::PRESETS.len()]);
        }
        Act::HistExport => {
            let key = current_hist_key();
            if let Some(k) = key {
                let note = match history::export(&k) {
                    Some(p) => {
                        unsafe {
                            let arg = format!("/select,\"{}\"", p.to_string_lossy());
                            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide("explorer.exe").as_ptr(), wide(&arg).as_ptr(), null(), SW_SHOWNORMAL);
                        }
                        format!("Saved {}", p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())
                    }
                    None => "Couldn't save the file".into(),
                };
                history::view().lock().unwrap().note = note;
            }
        }
        Act::PatchNotes => settings::update(|s| s.patch_notes = !s.patch_notes),
        Act::ApplyOpen(k) => {
            let mut a = APPLY.lock().unwrap();
            *a = match a.take() {
                Some(_) => None,
                None => Some(ApplyUi { picked: k.into_iter().collect(), first: 0 }),
            };
        }
        Act::ApplyClose => *APPLY.lock().unwrap() = None,
        Act::ApplyDraft => {
            let name = settings::draft_info().map(|d| d.0).unwrap_or_default();
            ask(format!("APPLY TO {}?", short_name(&name, 30).to_uppercase()),
                format!("The settings shown now become the {} profile. They're used whenever it runs.", short_name(&name, 34)),
                summary_chips(&settings::get_for_tabs()), "APPLY".into(), Act::ApplyDraftNow);
        }
        Act::ApplyDraftNow => {
            *CONFIRM.lock().unwrap() = None;
            settings::apply_draft();
            crate::overlay::refresh(true);
        }
        Act::ConfirmNo => *CONFIRM.lock().unwrap() = None,
        Act::UiTheme(i) => settings::update(|s| s.ui_theme = i),
        Act::Autostart(on) => {
            let ok = crate::autostart::set(on);
            settings::update(|s| s.autostart = if ok { on } else { crate::autostart::is_on() });
            if !ok {
                *WHY.lock().unwrap() = Some(("Windows didn't let FrameLens change its shortcut in your Startup folder".into(), std::time::Instant::now()));
            }
        }
        Act::ApplyPick(k) => {
            if let Some(a) = APPLY.lock().unwrap().as_mut() {
                if let Some(i) = a.picked.iter().position(|x| *x == k) {
                    a.picked.remove(i);
                } else {
                    a.picked.push(k);
                }
            }
        }
        Act::ApplyScroll(d) => {
            let n = found_games().len();
            if let Some(a) = APPLY.lock().unwrap().as_mut() {
                a.first = (a.first as i32 + d).clamp(0, n.saturating_sub(APPLY_ROWS) as i32) as usize;
            }
        }
        Act::ApplySave => {
            let picked = APPLY.lock().unwrap().take().map(|a| a.picked).unwrap_or_default();
            let games = found_games();
            let list: Vec<(String, String)> = picked.iter()
                .filter_map(|k| games.iter().find(|g| &g.0 == k).map(|g| (g.0.clone(), g.1.clone()))).collect();
            if !list.is_empty() {
                let names: Vec<String> = list.iter().map(|g| short_name(&g.1, 30)).collect();
                let title = if list.len() == 1 { format!("APPLY TO {}?", names[0].to_uppercase()) } else { format!("APPLY TO {} GAMES?", list.len()) };
                let replacing: Vec<String> = list.iter().filter(|g| settings::profile_of(&g.0).is_some()).map(|g| short_name(&g.1, 30)).collect();
                let mut body = format!("Your normal settings are saved to {}.", names.join(", "));
                if list.len() == 1 && replacing.len() == 1 {
                    body.push_str(" This replaces its profile.");
                } else if !replacing.is_empty() {
                    body.push_str(&format!(" This replaces the profile of {}.", replacing.join(", ")));
                }
                ask(title, body, summary_chips(&settings::get_normal()), "APPLY".into(), Act::ApplySaveNow(list));
            }
        }
        Act::ApplySaveNow(list) => {
            *CONFIRM.lock().unwrap() = None;
            settings::save_to_games(&list);
            crate::overlay::refresh(true);
        }
        Act::GamesScan => {
            crate::games::refresh();
            let _ = crate::games::list();
            *super::GAMES_SCANNED.lock().unwrap() = Some(std::time::Instant::now());
        }
        Act::ProfRescan => {
            // the window redraws twice a second, so the result shows by itself
            std::thread::spawn(settings::rescan);
        }
        Act::ProfUse(k, on) => {
            settings::edit_profile(&k, |p| p.auto = on);
            crate::overlay::refresh(true);
        }
        Act::ProfReplace(k) => {
            let name = settings::profile_of(&k).map(|p| p.name).unwrap_or_default();
            ask(format!("APPLY TO {}?", short_name(&name, 30).to_uppercase()),
                format!("The {} profile is replaced with your normal settings.", short_name(&name, 34)),
                summary_chips(&settings::get_normal()), "APPLY".into(), Act::ProfReplaceNow(k));
        }
        Act::ProfReplaceNow(k) => {
            *CONFIRM.lock().unwrap() = None;
            let name = settings::profile_of(&k).map(|p| p.name).unwrap_or_default();
            settings::save_to_games(&[(k, name)]);
            crate::overlay::refresh(true);
        }
        Act::ProfDelete(k) => {
            let mut a = PROF_DEL.lock().unwrap();
            if a.as_deref() == Some(k.as_str()) {
                settings::delete_profile(&k);
                *a = None;
                crate::overlay::refresh(true);
            } else {
                *a = Some(k);
            }
        }
        Act::BenchGame(k) => {
            *BENCH_GAME.lock().unwrap() = Some(k);
            BENCH_PICK.lock().unwrap().clear();
        }
        Act::BenchStart(n) => {
            POPUP.store(0, std::sync::atomic::Ordering::Relaxed);
            crate::bench::start(n);
        }
        Act::BenchTimes(n) => BENCH_TIMES.store(n, std::sync::atomic::Ordering::Relaxed),
        Act::BenchRow(t) => {
            let mut r = BENCH_ROW.lock().unwrap();
            if popup_is(POP_ROW) && *r == Some(t) {
                POPUP.store(0, std::sync::atomic::Ordering::Relaxed);
            } else {
                *r = Some(t);
                POPUP.store(POP_ROW, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Act::BenchStop => crate::bench::stop(),
        Act::BenchFolder => {
            if let Some(d) = crate::bench::dir() {
                let _ = std::fs::create_dir_all(&d);
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&d.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::StutMode(v) => settings::update(|s| s.stutter_mode = v),
        Act::CpuAs(b) => settings::update(|s| s.cpu_threads = b),
        Act::StutSens(v) => settings::update(|s| s.stutter_sens = v),
        Act::StutFlash(v) => settings::update(|s| s.stutter_flash = v),
        Act::ShowScreen(i) => {
            // the screen kept by its identity too, so rearranging screens in
            // Windows doesn't move the overlay to another one
            let id = if i > 0 { crate::overlay::screens().get(i as usize).map(|(m, _)| crate::overlay::screen_id(*m)).unwrap_or_default() } else { String::new() };
            settings::update(|s| { s.show_on = if i > 0 { 1 } else { 0 }; if i > 0 { s.show_mon = i; s.show_mon_id = id; } })
        }
        Act::ShowSize(i) => settings::update(|s| s.show_size = i),
        Act::VrrTip => settings::update(|s| s.vrr_tip = !s.vrr_tip),
        Act::CreditMark => settings::update(|s| s.credit_mark = !s.credit_mark),
        Act::VrrMin(v) => settings::update(|s| s.vrr_min = v),
        Act::ClkWhy => settings::update(|s| s.clk_why = !s.clk_why),
        Act::PingTo(v) => settings::update(|s| s.ping_to = v),
        Act::EditStock(i) => {
            let v = settings::get_normal().stock[(i as usize).min(5)];
            UI.with(|u| u.borrow_mut().edit = Editing::Stock(i, if v > 0 { v.to_string() } else { String::new() }));
        }
        Act::TuneTag => settings::update(|s| s.tune_tag = !s.tune_tag),
        Act::LearnStart => crate::tuning::learn_start(),
        Act::LearnCancel => crate::tuning::learn_cancel(),
        Act::LearnClear => crate::tuning::learn_clear(),
        Act::OpenHardware => {
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.wy = 0;
                if u.tab != APP_TAB {
                    LAST_TAB.store(u.tab, std::sync::atomic::Ordering::Relaxed);
                    u.tab = APP_TAB;
                }
                u.scroll[APP_TAB as usize] = 0.0;
            });
            APP_PAGE.store(11, std::sync::atomic::Ordering::Relaxed);
        }
        Act::EditIdleW => {
            let v = settings::get_normal().pc_idle_w;
            UI.with(|u| u.borrow_mut().edit = Editing::IdleW(if v > 0 { v.to_string() } else { String::new() }));
        }
        Act::Why(t) => {
            *WHY.lock().unwrap() = Some((t, std::time::Instant::now()));
        }
        Act::IdleAuto => settings::update(|s| {
            s.pc_idle_w = 0;
            s.pc_idle_cg = 0.0;
        }),
        Act::PingOnline => settings::update(|s| s.ping_online = !s.ping_online),
        Act::StutWhy => settings::update(|s| s.stutter_why = !s.stutter_why),
        Act::StutSound => settings::update(|s| s.stutter_sound = !s.stutter_sound),
        Act::HistStutView(on) => HIST_STUT.store(on, std::sync::atomic::Ordering::Relaxed),
        Act::HistStutFix => { HIST_STUT_FIX.fetch_xor(true, std::sync::atomic::Ordering::Relaxed); HIST_STUT_FIRST.store(0, std::sync::atomic::Ordering::Relaxed); }
        Act::HistStutScroll(d) => {
            let v = HIST_STUT_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            HIST_STUT_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::BenchRunScroll(d) => {
            let v = BENCH_RUN_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            BENCH_RUN_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::BenchListScroll(d) => {
            let v = BENCH_LIST_FIRST.load(std::sync::atomic::Ordering::Relaxed) as i32 + d;
            BENCH_LIST_FIRST.store(v.max(0) as usize, std::sync::atomic::Ordering::Relaxed);
        }
        Act::EditBenchSearch => UI.with(|u| {
            let mut ui = u.borrow_mut();
            if !matches!(ui.edit, Editing::BenchSearch(..)) {
                ui.edit = Editing::BenchSearch(BENCH_SEARCH.lock().unwrap().clone());
            }
        }),
        Act::GameArt(v) => {
            settings::update(|s| s.game_art = v);
            crate::art::reset(false);
        }
        Act::ArtAgain => crate::art::reset(true),
        Act::BenchLen(v) => settings::update(|s| s.bench_len = v),
        Act::BenchView(v) => settings::update(|s| s.bench_view = v),
        Act::BenchMetric(v) => settings::update(|s| s.bench_metric = v),
        Act::BenchBig => {
            BENCH_BIG.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
        }
        Act::BenchPick(t) => {
            let mut p = BENCH_PICK.lock().unwrap();
            if let Some(i) = p.iter().position(|x| *x == t) {
                p.remove(i);
            } else if p.len() >= BENCH_MAX {
                // six at most: say so rather than dropping one they picked
                *BENCH_FULL.lock().unwrap() = Some(std::time::Instant::now());
            } else {
                p.push(t);
            }
        }
        Act::BenchDelete(t) => {
            let key = BENCH_GAME.lock().unwrap().clone()
                .or_else(|| { let np = now_playing(); (!np.exe.is_empty()).then(|| history::key_of(&np.exe)) })
                .or_else(|| crate::bench::games().first().map(|g| g.0.clone()));
            if let Some(k) = key {
                if let Some(r) = crate::bench::runs(&k).into_iter().find(|r| r.start == t) {
                    crate::bench::delete(&r);
                }
            }
        }
        Act::OpenUrl(u) => {
            if u.starts_with("https://") || u.starts_with("http://") {
                unsafe {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&u).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        }
        Act::NumArm(w) => crate::numbers::arm(w),
        Act::NumReset(w, k) => {
            crate::numbers::reset(w, k.as_deref());
            if w == crate::numbers::HIST {
                history::view().lock().unwrap().sess = None;
            }
        }
        Act::NumUndo(w) => crate::numbers::undo(w),
        Act::HistDelete => {
            let key = current_hist_key();
            let mut v = history::view().lock().unwrap();
            if v.del {
                if let Some(k) = key {
                    history::delete(&k);
                }
                v.del = false;
                v.game = None;
                v.sess = None;
                POPUP.store(0, std::sync::atomic::Ordering::Relaxed);
            } else {
                v.del = true;
            }
        }
        Act::SensorList => unsafe {
            // every reading FrameLens can see, in a file to send in
            if let Ok(a) = std::env::var("APPDATA") {
                let p = std::path::PathBuf::from(a).join("FrameLens FPS").join("sensor list.txt");
                if std::fs::write(&p, crate::sensors::sensor_list()).is_ok() {
                    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&p.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
                }
            }
        },
        Act::OpenLog => unsafe {
            if let Ok(a) = std::env::var("APPDATA") {
                let p = std::path::PathBuf::from(a).join("FrameLens FPS").join("debug.txt");
                ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&p.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
            }
        },
    }
    redraw();
}
