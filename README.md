# FrameLensFPS

A lightweight performance overlay and monitor for Windows, built in Rust.

FrameLensFPS shows your FPS, frame times, real and generated frames, latency, and bottlenecks on-screen while you play, alongside GPU, CPU, memory, cooling, and SSD sensors. A frame time bar shows stutters at a glance, and a History tab logs every game session minute by minute, so you can see how a game performs over weeks, and what changed after a game patch, a driver update or a Windows update.

## Safe by design

FrameLensFPS never touches your games.

* It doesn't inject code, hook into games or read their memory.
* It never opens a game's process and installs no drivers.
* Frame data comes from Intel's PresentMon, which uses Windows' own event tracing.
* Sensors come from NVIDIA's driver library, Windows, and the shared data that HWiNFO64, GPU-Z and MSI Afterburner publish.
* Game versions come from your launchers' own files (Steam, Epic, Xbox app, GOG).
* The overlay is an ordinary click-through window on top of the game, like Discord or the Xbox Game Bar.

No tool can promise how every anti-cheat will behave, but FrameLensFPS does none of the things anti-cheat systems look for.

## Features

**Frames**
* FPS, frame time, 1% and 0.1% lows, PC latency
* Frame generation detection (DLSS, FSR, XeSS, AFMF), showing the multiplier in use and your real FPS
* GPU-bound, CPU-bound, CPU bound or capped, from how busy the GPU and CPU are on each frame
* A vertical frame time bar in four looks (real and shown, marks, LED, number)

**Sensors**
* GPU: load, temperature, hotspot, memory temperature, VRAM, power, 16-pin voltage, clocks, fan
* CPU: load, busiest core, temperature, power, fastest or average core clock
* System: RAM, total power; Cooling: pump and fans; SSD: temperature, activity, read and write speed, free space

**Overlay**
* Nine styles, from a glass pill to a retro LCD, one style for everything or a style per section
* Stacked, side by side, or split, with each section in its own spot on the screen
* Twelve accent colours, 19 fonts, accent lines on the left, both sides or none, adjustable size
* Amber and red alerts for any sensor, even ones you've hidden, with optional pop-ups and Windows notifications

**Game history**
* One continuous record per game: play today and again in two weeks, and the sessions join up
* Real and shown FPS, lows, stutters, latency and temperatures, minute by minute
* Game patches, driver updates and Windows updates marked on the chart, with before and after figures
* Game patches confirmed against Steam's patch notes
* Export any game's history as a CSV spreadsheet

## Getting started

1. Download the latest portable zip from [Releases](../../releases) and unzip it anywhere.
2. Download PresentMon from [Intel's PresentMon releases](https://github.com/GameTechDev/PresentMon/releases) (the console version, for example `PresentMon-2.x.x-x64.exe`) and put it in the same folder as `FrameLens FPS.exe`.
3. Optional but recommended: install [HWiNFO64](https://www.hwinfo.com/), open its Settings and tick **Shared Memory Support**. This adds CPU temperature and power, GPU hotspot and memory temperature, and more.
4. Run `FrameLens FPS.exe`. It asks for administrator rights, because PresentMon needs them to see frames.

The settings window opens. Closing it keeps the overlay running; click the tray icon next to the clock to reopen it, or right-click it to exit. **Ctrl + Shift + O** toggles the overlay (you can change the key on the Place tab).

Windows may show "Windows protected your PC" the first time, because the app isn't code-signed. Click **More info**, then **Run anyway**.

## The tabs

| Tab | What it's for |
|---|---|
| Sensors | Choose what the overlay shows, see where each reading comes from, frame time bar settings |
| Look | Colours, accent lines, fonts, overlay styles, size, game name, hardware names, live preview |
| Place | Where the overlay sits, split layout, direction, when to show it, show or hide key |
| Alerts | Warning and critical limits for every sensor, pop-ups, notifications, sound |
| Sources | Which data sources are running, their order, apps to ignore, the debug log |
| History | Every game you've played, session by session, with patches and updates marked |

## Requirements

* Windows 10 or 11, 64 bit
* PresentMon (free, from Intel)
* HWiNFO64 recommended for the deeper sensors; GPU-Z or MSI Afterburner work as backups
* NVIDIA GPUs get the most sensors through NVIDIA's driver; other GPUs work through HWiNFO64

## Your data

Settings, the game history and the debug log are saved on your PC in `%APPDATA%\FrameLens FPS`. The history is small: about 7 KB for every hour of play.

Nothing is shared. The only thing FrameLensFPS sends over the internet is a request to Steam's public news service for a game's patch notes, which only includes the game's Steam number. You can turn that off on the History tab.

## Building from source

FrameLensFPS is written in Rust and built for the `x86_64-pc-windows-gnu` target with the MinGW-w64 toolchain (its `windres` compiles the app's icon and manifest).

```
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The app is in `target/x86_64-pc-windows-gnu/release/`.

## How it was made

FrameLensFPS was designed and tested by me and written with the help of AI (Anthropic's Claude). All source code is here for anyone to read and check.

## Credits

* [PresentMon](https://github.com/GameTechDev/PresentMon) by Intel, for frame data
* Fonts: Chakra Petch, JetBrains Mono and VT323, under the SIL Open Font License (see the `fonts licence` folder)

## Licence

To be decided. Until a licence is added, all rights are reserved.

Created by Nyeneime Ibokessien.
