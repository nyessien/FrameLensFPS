# Changelog

Every version of FrameLens FPS, oldest first (the newest is at the bottom).

## 1.0

```text
The first release of FrameLens FPS: an overlay for FPS, frame times, latency and your PC's sensors, on top of your games, with a settings app to choose what shows and how. Read only: it never opens or touches a game, and nothing about you or your PC is sent anywhere.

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
- Show or hide with a hotkey, hold a key to see the full overlay, quiet mode, and only in games or on the desktop too.
- Optional OC / UV tag after the GPU or CPU name.

Sensors tab
- Click a box to put a reading on the overlay; the buttons along its bottom choose how it shows.
- Right click and hold to move boxes within a card; RESET ORDER puts it back.
- Now playing, with the game's picture and play time.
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
- LEARN MY STOCK: play any game for about 5 minutes at stock and FrameLens saves what your own hardware does.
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
