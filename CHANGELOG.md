# Changelog

Every version of FrameLens FPS, oldest first (the newest is at the bottom).

## 1.0

```text
The first release of FrameLens FPS: a way to understand how your games run on your PC, with FPS, frame times, latency and your PC's sensors shown as an overlay and kept in a history, and a settings app to choose what shows and how. Read only: it measures from outside and never opens or touches a game, and nothing about you or your PC is sent anywhere.

Frames and latency
- FPS, 1% and 0.1% lows, and frame time as a number, a graph or both.
- Frame generation: shown FPS and the game's real FPS side by side, with the multiplier.
- How much latency frame generation adds, on the Sensors tab, in History, and on the overlay in front of the latency (LAT +24 ms | 46 ms).
- Latency from NVIDIA Reflex or Intel XeLL when the game has them (LAT), or PresentMon's estimate (LAT*), always saying which.
- GPU busy, CPU busy and a bottleneck reading (GPU, CPU or capped).
- Stutter warning: a count on the overlay and a flash when a frame spikes, with gentle, normal or strict sensitivity and a likely cause.
- Animation error, session time and a frame pacing panel.

Hardware readings
- GPU: utilisation, GPU TEMPS (core, hotspot, memory and the hottest now, tagged with which one), VRAM, power draw, 12V cable voltage, GPU clock, memory clock and fans.
- CPU: utilisation as a percentage or per thread, the busiest thread, a thread panel, CPU clock (fastest or average), temperature and power.
- System: RAM use, temperature, read and write speed, system power with your idle watts, ping, battery, clock, and what FrameLens itself uses.
- SSD: temperature with the drive's own limits, read and write speed, activity and free space.
- Readings from HWiNFO64, with GPU-Z, MSI Afterburner, RTSS and the NVIDIA driver as backups, and Windows' own counters.
- Temperatures in °C or °F, everywhere.

The overlay
- 31 styles in six groups (Clean, Glass, Space, Fun, Racing, Textiles), one for all or mixed by section.
- Vertical, or horizontal as one slim line along an edge.
- Any of nine places on any screen, with distance from the edge and fine nudging.
- Background glass, clear or solid, with tint; accent colours, per sensor colours and a colour-blind safe palette.
- Size, FPS size, fonts, and units as normal or superscript.
- Names above, before, where needed or off; game name; full, short or GPU / CPU hardware names.
- Show or hide with a hotkey, hold a key to see the full overlay, quiet mode, and only while a game runs or on the desktop too.
- Optional OC / UV tag after the GPU or CPU name.

Sensors tab
- Click a box to put a reading on the overlay; the buttons along its bottom choose how it shows.
- Right click and hold to move boxes within a card; RESET ORDER puts it back.
- Now playing, with the game's picture and time recorded.
- Getting started checklist until everything is working.

Alerts
- Limits for every reading, even ones not on the overlay, with automatic limits that suit this PC's CPU and graphics card.
- Pop-ups on the overlay, Windows notifications, amber or red numbers, and sound.

History
- Every game session, minute by minute, kept by itself.
- Totals by year, month and day, most played, and a heatmap.
- Game patches, driver updates and Windows updates marked.
- Each session keeps its quality, frame generation and latency source.
- Export to CSV.

Benchmark
- Start and stop runs with a hotkey, with labels for your settings.
- Results, a result card and comparisons between runs, with every frame saved to CSV.
- Each run keeps how the hardware was tuned; the TUNING view compares tuned runs with your stock runs.

Hardware (beta)
- Tells when your GPU, CPU or RAM is overclocked, undervolted, at stock, running EXPO / XMP, or tuned beyond it.
- Rated figures for desktop and laptop CPUs and for RTX 30 to 50 and RX 6000 to 9000 graphics cards.
- LEARN MY STOCK: run any game for about 5 minutes at stock and FrameLens saves what your own hardware does.
- Reads MSI Afterburner's clock offsets and power limit while it runs.

Games
- Every game seen, with its cover, banner and icon from Steam, Xbox, Epic, GOG or the game itself.
- Technologies in use: DLSS, FSR, XeSS and their versions, frame generation, NVIDIA Reflex and Intel XeLL.
- Frame limit, V-Sync, window mode and quality read from the game's own settings file, and NVIDIA Control Panel's V-Sync.
- System requirements.
- Game profiles: a game's own Sensors, Look and Place, applied whenever it runs.

The app
- A welcome and an optional six step tour on first start.
- Dashboard: your readings in their own window, for a second screen.
- Dark, light or follow Windows.
- Backup and restore of your settings and game profiles in one file.
- Built in update check.
- Runs in the tray, keeping the overlay running when the window is closed.
```

## 1.0.1

```text
Average FPS, AMD Anti-Lag and direct Intel Arc readings, read only like everything else in FrameLens: it never opens or touches a game.

Average FPS
- A new Average FPS reading, on the Sensors tab, the overlay (AVG) and the Dashboard. Off until you tick it.
- Choose 30 S (the last 30 seconds, the same frames as the lows) or SESSION (since the game started, the same figure as the summary card).
- The 1% and 0.1% lows get the same two buttons. A small SES after a figure means it covers the whole session.
- A new alert, Average FPS drops below (off to start with), using the 30 second average.

AMD Anti-Lag 2
- A new ANTI-LAG 2 tag on the Games tab for games built with it, next to DLSS, FSR, XeSS, Reflex and XeLL.
- Found by reading the game's own exe from disk, the way Explorer would, and looking for the ID of the driver connection Anti-Lag 2 uses (DirectX 12 games). Checked once, and again after the game updates.
- Counter-Strike 2, Dota 2 and Ghost of Tsushima are on a small built-in list too, for when a game's file can't be read.
- The game card shows AMD Anti-Lag 2 under Tech in this game, and On now when the game's settings file says it's on.
- Unreal Engine's r.AMD.AntiLag2 setting is now read from the game's settings files.

Low latency tag (off by default)
- A new TAG button on the Latency box puts a small tag after the latency figure saying what's lowering it: REFLEX or XELL when seen in the frames, or AL2 when the game's settings say Anti-Lag 2 is on.
- It explains the number and changes nothing. Off until you switch it on.

Driver Anti-Lag (AMD cards, beta)
- The Anti-Lag switch in AMD Software (Off, Anti-Lag or Anti-Lag Next) shows on the game card.
- Read from AMD's own driver library (ADLX). FrameLens only asks whether it's on and which level: it never changes it.

Intel Arc and Intel graphics
- Temperature, memory temperature, power, load, GPU and memory clocks, fan and voltage now come straight from Intel's own driver library (IGCL), like NVML does for NVIDIA. HWiNFO64 is no longer needed for them.
- Read only, and only opened when the main card is an Intel one. The Sources page shows ControlLib.dll (Intel IGCL) when it's connected.
- Without it (older drivers), Intel cards are read through Windows as before.

History
- Each session now keeps its low latency settings (Reflex, XeLL, Anti-Lag 2 and the AMD driver's Anti-Lag), shown under Low latency in the session's details.

Reset (App settings > Backup, restore and reset)
- Show tips again: brings back the welcome tour, the getting started checklist, the "right click" note on boxes and What's new. Nothing else changes.
- Clear saved lookups: forgets game tags, game pictures and the list of other apps, so they're found again. Settings, history, benchmarks and profiles stay.
- Reset settings: back to how a new install starts, with two clicks. Your current settings are kept aside, and UNDO RESET brings them back. History, benchmarks and profiles stay.
- Each one says what goes and what it keeps. The About page's SHOW THE CHECKLIST is now SHOW TIPS AGAIN.

Wording
- The app now describes itself as a way to understand how your games run on your PC. Text that said "play" where it meant a game running now says "run a game", and the safety banners now say "Read only". Nothing it does has changed.
- The Frame cap tip is now the Frame cap note, and the session summary lists alerts "during the session".

Small fixes
- Windows' file properties now show "FrameLens FPS" as the description (it said Rust test).
- Tags on the Games tab are sized for their capital letters, so REFLEX and ANTI-LAG 2 no longer sit tight against their borders.
```

## 1.0.3

```text
New ways to start fresh, lows counted the same way as FrameView and CapFrameX, an FAQ on the website in 27 languages, a bug report form, and a careful check of the app's maths. Read only like everything else in FrameLens: it never opens or touches a game.

1% and 0.1% lows
- The lows are now the average of the slowest 1% and 0.1% of frames, the way FrameView and CapFrameX count "1% low". Before, they were the percentile (P1), which reads a little higher, so expect your lows to show lower than in 1.0.1. Your games haven't changed, only the counting.
- Live (30 S), SESSION, History and Benchmark all work the lows out in exactly the same way now.
- SESSION lows stay accurate to a fraction of a frame per second at any frame rate, and long freezes count in full (they were treated as 200 ms at most).
- History lows count every frame on screen, so with frame generation on they match what you saw live.
- Each session saves its own true lows, used by the Now playing card, the summary and History.

Reset figures (Sensors, Frame timing)
- A RESET FIGURES button starts Average FPS, 1% low and 0.1% low again from that moment, for looking at one part of a game. Each box shows "since 14:37".
- The × beside the time goes back to the whole session straight away. Nothing is lost: the whole session keeps counting alongside.
- An optional hotkey (none set) in App settings, Hotkeys. The overlay shows "Frame figures reset" for two seconds.
- History, the summary card and the session time always cover the whole session.

Reset numbers (History and Benchmark)
- RESET NUMBERS clears a game's recorded figures, or every game's, so it can start fresh.
- History keeps every session and your time in each game. Benchmark keeps the time spent benchmarking, and the stock comparison starts again from the next stock run.
- It says what goes and what stays first, and UNDO brings everything back for a minute afterwards.

Older records
- Sessions and runs recorded before 1.0.3 are kept exactly as they were. Their lows (and Benchmark's stutters) were counted the older way, so History marks them "older count" and Benchmark shows them faint.
- The stock and previous run comparisons only use runs counted the same way.

Help
- App settings, About FrameLens has two new buttons:
  - FAQ opens the questions page in the language Windows uses.
  - REPORT A BUG opens a short form in your browser with your version, Windows and hardware filled in. Nothing is sent unless you press Submit, and no account is needed.
- The FAQ is on the FrameLens website, in English and 26 other languages. The app itself is still in English.

Now playing card (Sensors)
- While a game runs: this session's average FPS and 1% low.
- After it closes: the last game, when, how long, and its average and 1% low.
- What's new no longer sits on the Sensors tab.

Look and overlay
- The style group you pick in the Look tab stays picked when you come back.
- The CPU thread panel follows your overlay style, side by side too.
- Overlay number colours follow the figure each box shows (30 S or SESSION).

Fixes
- The Games tab could close the app when a game's requirements were written in Japanese, Chinese or Korean. Fixed.
- History times now use the clock change in force on each date, so they won't move by an hour when the clocks change.
- Benchmark stutters are counted the same way as the live counter, so a loading section no longer changes the count. Long runs add up frame times more precisely, and every stutter's cause is counted.
- "i3" to "i9" in a game's requirements only count as an Intel CPU when they stand as their own word.
- The before and after patch comparison in History uses each session's own lows.
- Unused code removed.
```

## 1.0.5

```text
Simpler History, Benchmark and Games tabs, a Game settings card and overlay section that show what's being tested, a tidier set of overlay styles, and Average FPS and the lows over the whole session. Read only like everything else in FrameLens: it never opens or touches a game.

Game settings (Sensors, and a section on the overlay)
- Shows what's being tested: the resolution the game renders at and shows at, the upscaler and its mode (DLSS, FSR, XeSS or TSR), the preset, ray tracing, frame generation, V-Sync and low latency.
- Read from the game's settings file where FrameLens can (read only, like Notepad), or picked by you and remembered for each game. The NVIDIA app's DLSS override counts when it's set.
- More games' settings files are read, including F1 25, Black Myth: Wukong, Cyberpunk 2077's path tracing and Resonance: A Plague Tale Legacy.
- Hotkeys for the next or previous mode, the next preset, and showing or hiding the section (none set to start with).
- While the section shows frame generation, the FPS box no longer repeats the FG tag.

History
- One chart: FPS as a line and the 1% low as a soft band under it, by week, month, year or all time, with arrows to step back and forward.
- Four figures for what's in view: FPS (with real FPS when frame generation is on), 1% low, stutters per hour and time played.
- Dots mark game patches, driver and Windows updates, and a new graphics card. Click a day for a card with its figures, what changed and its sessions. Click a month to open it.
- Steam patch notes, Export CSV, Reset numbers and Delete game are in one ⋯ menu.
- The games list is one line per game, with real FPS up or down since its first session.
- The day strip, heatmap, calendar and table are gone: the day card and each session's page hold their details.

Benchmark
- START RUN opens a small panel: the length, this game's label, and once or three times. Reset numbers, Open folder and Save picture are in the ⋯ menu.
- Four figures for the run ticked first: FPS, 1% low, stutters and GPU temperature.
- FRAME TIMES, drawn like the overlay's graph, and COMPARE for up to six runs side by side. MORE DETAILS has every figure and the BY TUNING view.
- The runs list shows the date, label, FPS and 1% low. Each run's ⋯ deletes it.
- The games list is one line per game, with its best FPS.

Games
- Only games installed on this PC are listed. Uninstalled games stay in History and Benchmark.
- One line per game: time played, when, and a PROFILE tag when it has one. Hover a game for its store, version, size and technologies. A search box, and Check for uninstalled games in the ⋯ menu.
- A game kept under two records (found running before its launcher listed it, say) shows once, with both records' time.

Overlay styles
- 14 styles in four groups: Clean (List, No panel, Accent line, Mono), Glass (Glass pill, Rain), Space (Sci-fi, Starship, Galaxy) and Fun (Retro LCD, Military, Comic, Sector colours, Rally).
- New: Mono, every word and figure in a fixed width font. Use my font for figures works with it.
- Removed: Underline, Textiles, Night endurance, Steering wheel, Cartoon, Forge plate, Horror, Arcade, Moonbase, Stained glass, E-ink, Slate card, Mini cards, Light, Lens and Glass bubble. A section that used one moves to the nearest kept style by itself. Their fonts are no longer in the app.
- The frame time graph has no box or shading: only its line, red stutter spikes and a faint dotted guide.
- The small SES, HOT and MEM tags are off the overlay. The Sensors tab still says which GPU temperature is the hottest.
- App settings, Alerts explains why figures turn amber and red.

Average FPS and the lows
- Average FPS, 1% low and 0.1% low now always cover the whole session (the 30 S choice is gone). RESET FIGURES still starts them again from that moment, and its × goes back to the whole session.

Place
- Drag the overlay, a section or a row of the order list to move it.

Sensors
- Each box is as wide as its name, its figure or its buttons, and keeps room for both forms its buttons can pick (VRAM, RAM, CPU clock), so a click never makes it grow.
- 1% and 0.1% lows share one LOWS box, each with its own button.
- Cooling is part of System: your fans sit after RAM, power, ping and the clock, on the Sensors tab and on the overlay. The Place and Look tabs no longer list Cooling.
- Game settings sits under GPU and CPU in smaller boxes, sized so every value and button fits (XeSS Ultra Quality Plus included). Its title reads Game, then Settings below.
- Upscaler modes are shortened to save room: Ultra Performance shows as Ultra Perf and Performance as Perf.

Fixes
- The gap after Highest temp on the overlay is gone.
- Unused code removed.
```

## 1.0.6

```text
New clean styles, simpler Look and App settings tabs that grey out what doesn't apply, a rolling span for Average FPS and the lows, clearer stutter causes, better game detection and more games' settings read. Read only like everything else in FrameLens: it never opens or touches a game.

Overlay styles
- New: Paper, a warm light card with dark figures, and Meter, the List style with a hairline bar under each reading showing how full it is (use, temperature, VRAM, RAM, frame rate against your screen).
- No panel is gone: it's now List with BACKGROUND set to NONE. A saved No panel opens exactly as before.
- BACKGROUND has a new NONE choice for styles that read without a panel. Click it again to go back.
- SECTIONS: ONE PANEL or SEPARATE. In the vertical layout every style can show each section as its own card.
- NAMES has a new BELOW choice: a small name under each figure, for every style.
- The Glass pill now names its frame rate, FPS 144, like every other style.
- MIX BY SECTION includes Game settings, so that part can have its own style too.
- In the vertical panel the frame time graph is 20% smaller, with its text scaled to match.

Look tab
- Simpler: MIX BY SECTION is one line of small lists (one per section) instead of a table, names have their own small card, and units sit with the size.
- One NAMES row: ABOVE, BELOW, BEFORE, NEEDED or OFF (the vertical panel and the Glass pill have ON or OFF).
- The preview always starts under the controls, with more room, and never covers them.
- Anything the picked style can't use is greyed out in its place instead of hidden, so nothing moves: background, tint, colours, numbers, accent lines, text edge and fonts. Hover a greyed choice to see why.
- The same greying is used across the app: on the Place tab (EACH SECTION, FPS BESIDE FIGURES, RESET) and on the Sensors tab, where boxes that sit under FPS or Frame time stay in place, greyed, while those are off.

App settings
- 9 pages down to 7. When it shows is part of Overlay; Hotkeys, the window's size and theme and Start with Windows are on a new General page; Backup and reset are part of About and backup.
- No more doubles (Show tips, the peek key, Hardware changes each have one home), and shorter notes.
- Games says how FrameLens picks your game.

Average FPS and the lows
- RESET FIGURES has a list: RESET NOW, or have Average FPS, the 1% low and the 0.1% low cover the whole session or the last 30 s, 1, 2, 5 or 15 min. The span rolls: older frames drop off, and picking a span never wipes the figures.
- The lows can be worked out two ways: PCTL (the percentile) or AVG (the average of the slowest frames, as FrameView and CapFrameX count). PCTL is now the default, closer to what the NVIDIA app shows, so your lows will read a little higher than in 1.0.5. Pick AVG on the Lows box to keep the stricter count. History and Benchmark save both.

Stutters
- Clearer likely causes: shader compiling, streaming the world, engine clean-up, Windows or a driver, VRAM full or spilling into system memory, another app, the GPU slowing down or the CPU.
- With frame generation on, stutters now get a cause (before, most showed as unknown).
- History shows the real count for the real time ("5 in 20 m") instead of stutters per hour.

Frame time
- The frame time box's VIEW now goes: the graph, DETAIL, the pacing score, then off. All from RivaTuner's frame times, as they arrive.
- DETAIL is the graph plus a dashed line at your screen's refresh (under it, a frame every refresh), uneven stretches in amber (the pacing score's rule) and, with frame generation on, a faint line of the game's real frames.
- TOP OF THE GRAPH: 20, 33 (the default), 50 or 100 ms, or AUTO to fit the frames. Only the drawing changes: a spike over the top is cut off with a red notch, and "max" still shows the real frame. Every figure still counts every frame in full.
- The pacing score is reworked: it judges how even the frames are and how fast they are against your screen.

Game settings (beta)
- Game settings is marked BETA (on the Sensors tab's Game settings card and the Games page in App settings): it reads each game's own settings file, and more games are still being added.
- Read from more games' settings files: Onimusha: Way of the Sword, Dragon's Dogma 2, Resident Evil Village and Resident Evil Requiem (RE Engine), Oblivion Remastered, The Witcher 3 and Hellraiser: Revival. Read only, skipping private lines such as IDs, tokens and telemetry.
- The render resolution shows with a ~ where it's worked out from the mode's scale rather than measured.

Games
- The Games tab is redesigned: picture cards, four a row, with each game's picture, launcher, play time and when you last played. The running game comes first, with a green border. Up to three feature tags per card (DLSS, FSR, XeSS, frame generation, Reflex and more): green when the last time you played used it.
- Filters (all, played, with a profile), a feature filter (DLSS, FSR, XeSS, frame generation) and a sort (last played, most played, A to Z). The top rows stay put while the games scroll, and going back from a game keeps your place. CARDS or LIST: the list is still there.
- The game in front is picked more reliably: FrameLens scores every app drawing frames (in front, sending frames straight to the screen, on a launcher's list, the game Steam says is running) so a browser or launcher isn't picked by mistake.
- The games list also reads Ubisoft Connect, Battle.net, EA and Game Pass games installed outside XboxGames.
- EA app games from any publisher (EA Originals and partner games such as Tales of Kenzera: ZAU) are found through the EA app's library folders and Windows' list of installed programs.
- A game you've played stays on the list while its folder is still on the PC, even if its launcher stops listing it.
- SCAN FOR GAMES on the Games tab reads every launcher's list again straight away, and says how many it found.

Other hardware
- CPU thread use reads every processor group, so PCs with more than 64 threads (Threadripper and the like) show all of them.
- Handhelds and mini PCs: power limits that fit the ROG Xbox Ally (Ryzen Z2 A) and Xbox Ally X (Ryzen AI Z2 Extreme), Legion Go, Ryzen HX mini PCs such as the Minisforum G1 Pro, and Ryzen AI MAX mini PCs, so their turbo modes don't set off warnings.
- On built-in graphics (handhelds and most mini PCs) the VRAM alert stays quiet: they borrow system memory as a game needs it, so a full slice is normal.
- Automatic CPU limits for more chips: Ryzen AI laptops, Threadripper, and Core Ultra 200S without K. Laptop and handheld Ryzen chips warn at 95°C and 100°C (they run to 100°C by design). Xeon and EPYC: off until you type a limit.
- GPU power alerts use the card's own limit when the driver gives it. A card whose limit can't be read (AMD, Intel) is off until you type one, instead of a 360 W guess that bigger cards pass in every game.

Fixes
- A game you've played no longer shows twice when its launcher names it differently (Zau and Tales of Kenzera ZAU), including Unreal games whose real exe sits deep in Binaries\Win64.
- Frame generation is no longer reported in games that can't generate frames (such as Tales of Kenzera: ZAU): FrameLens checks what the game ships first, and waits while it does.
- Game settings (beta): preset words in any case or spacing (Ultra, Very low, veryhigh), Reflex from the settings file when the frames carry no latency marks, and Unreal TSR's native mode.
- Hardware (beta): the graphics card is only called stock once its clocks under load have been compared with your stock.
- Uninstalled games no longer come back when only their saves are left in the folder.
- The Game settings card on the Sensors tab no longer says GAME twice, and RESET ORDER no longer covers the word Settings.
- Alerts step down through amber as a reading recovers, instead of jumping from red straight to normal. Alerts are now covered by the app's own tests.
- The stutter rule on the Alerts page says exactly what counts as a stutter.
- Nothing on the overlay shifts mid game: stutters, session time and the bottleneck keep room for their usual length.
- The Game settings part always uses the style's own panel and lettering, in Split and with SEPARATE too, so nothing is cut short.
- Retro LCD names always fit, and the resolution sits close to its arrow.
- RESET ORDER stays in place, greyed when there's nothing to reset.
```
