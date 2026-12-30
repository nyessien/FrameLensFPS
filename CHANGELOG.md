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
