# FrameLens FPS

A free tool for understanding how your games run on your PC, for Windows 10 and 11. It shows how smooth a game really is (frame times, 1% and 0.1% lows, stutters and their likely cause), what the graphics card and CPU are doing, and ping in multiplayer games. Built in Rust.

**[Download the latest version](https://github.com/nyessien/FrameLensFPS/releases/latest/download/FrameLensFPS.zip)** · [Website](https://nyessien.github.io/FrameLensFPS/) · [What's new](CHANGELOG.md)

## Read only, from outside the game

FrameLens never opens the game's process, reads or changes its memory, injects anything, hooks graphics calls or installs drivers. It reads:

- frame timing from Windows' own event tracing, through Intel's open source [PresentMon](https://github.com/GameTechDev/PresentMon) (included in the download)
- graphics card readings from NVIDIA's driver (NVML), AMD's driver (ADL and ADLX), Intel's driver (IGCL) or Windows' own GPU counters
- games' own files read from disk, never changed (to spot DLSS, FSR, XeSS and AMD Anti-Lag 2)
- HWiNFO's shared sensor data, if HWiNFO is running (optional, for CPU temperature and power)
- Windows' list of network connections and its standard ping (for the ping reading)

Nothing is sent anywhere: no account, no tracking.

## Features

- Average FPS, 1% and 0.1% lows over the last 30 seconds or the whole session, frame time graph, stutter counter, and a note with the likely cause of each stutter
- Real and shown FPS with DLSS or FSR frame generation, and latency
- GPU clock that says why it drops: HOT, PWR (power limit) or LIM (NVIDIA)
- Ping, shown only while the game is online
- Your screen's refresh rate and VRR range, with a frame cap note
- Benchmark runs (Ctrl + Shift + B), compared as numbers, bars or frame times
- Game history, per-game profiles, and alerts with limits that suit each PC
- Graphics card power cables found by themselves (16-pin, 8-pin or 6-pin), and whole PC power from your own idle figure
- 31 overlay styles, vertical or horizontal, on the game screen or a second screen
- GPU TEMPS: core, hotspot, memory and the hottest right now, tagged with which one; temperatures in °C or °F
- Hardware (beta): tells when your GPU, CPU or RAM is overclocked, undervolted or at stock, and learns your own stock in about 5 minutes with any game running (MSI Afterburner's settings are read too)
- Latency from NVIDIA Reflex or Intel XeLL, how much frame generation adds, and an optional tag saying what lowers it (REFLEX, XELL or AL2)
- AMD Anti-Lag 2 found in games that have it, and the AMD driver's Anti-Lag setting (beta)
- Intel Arc temperatures, power and clocks straight from Intel's driver, no HWiNFO needed
- Sensors boxes you can rearrange (right click and hold), a welcome tour, a getting started checklist, and a Reset card that says what goes and what stays
- NVIDIA, AMD and Intel graphics and CPUs; laptops with two graphics chips; handhelds

## Install

1. Download `FrameLensFPSSetup.exe` from [Releases](https://github.com/nyessien/FrameLensFPS/releases) and run it (it installs for you only, no admin rights needed for the install). Or download the portable `FrameLensFPS.zip` and unzip it anywhere.
2. Run `FrameLens FPS.exe`. It asks for administrator rights, because Windows only lets PresentMon read frame timing with them.
3. Start a game.

FrameLens isn't code signed yet, so Windows SmartScreen may warn that it doesn't recognise the app: click **More info**, then **Run anyway**.

## Build from source

FrameLens builds with Rust's GNU target and MinGW-w64 (for `windres`, which adds the icon, version and manifest from `app.rc` and `app.manifest`).

On Windows, install [Rust](https://rustup.rs) and MinGW-w64 (for example through MSYS2), with its `bin` folder on your PATH. On Linux, install `mingw-w64`. Then:

```
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The app is `target/x86_64-pc-windows-gnu/release/framelensfps.exe`.

Test builds add `--features testhooks`, which turns on the `FLFPS_` test switches (fake readings, opening on a given tab and so on). Release builds leave it off, so the app never reads them.

Each release carries three files: `FrameLensFPS.zip`, `FrameLensFPSSetup.exe` (built with NSIS from `installer/FrameLensFPS.nsi`) and `FrameLensFPS.sha256`, the zip's SHA-256. The app's one-click update only installs a zip that matches that checksum. Put `PresentMon-2.6.1-x64.exe` from [PresentMon's releases](https://github.com/GameTechDev/PresentMon/releases) next to it.

## Questions and bug reports

- **Questions:** the [FAQ](https://nyessien.github.io/FrameLensFPS/faq.html), in 27 languages.
- **Found a bug?** Use the [bug report form](https://docs.google.com/forms/d/e/1FAIpQLSd3lvsl8_toFToMR9cJ_uJhUn8JCZzhT57xHeXQfsajP9XPvw/viewform). You don't need an account. In the app, App settings > About > REPORT A BUG opens it with your version, Windows and hardware filled in.
- **Ideas for features:** open an issue here on GitHub.

## Using FrameLens in a video?

You're welcome to, free, in any video, sponsored or not. A mention or a link to this page in the description helps the project grow. Result cards carry a small FrameLens mark; it can be turned off in App settings, Overlay.

## Folders

- `src` the app (overlay, settings window, sensors, benchmarks, history)
- `fonts`, `assets` the overlay fonts (SIL Open Font Licence) and pictures
- `docs` the website (served by GitHub Pages)
- `parked` screen recording code that was taken out in 1.86 and isn't built; kept for later

## Credits

Created by Nyeneime Ibokessien. Uses Intel PresentMon (MIT licence) and fonts under the SIL Open Font Licence: see [THIRD-PARTY.md](THIRD-PARTY.md).

## Licence

FrameLens FPS is open source under the [MIT License](LICENSE).
