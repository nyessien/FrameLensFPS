# Changelog

Every version of FrameLens FPS, oldest first (the newest is at the bottom).

## 1.0

```text
New sensors. Frame: GPU busy, CPU busy, bottleneck (GPU BOUND, CPU BOUND
or CAPPED) and the session average and 1% low. GPU: clock, memory clock,
fan, limit reason (TEMP, POWER and so on) and 16-pin power and voltage
(HWiNFO). CPU: busiest thread and clock. System: whole PC power estimate
and a clock. New Cooling section: AIO pump, radiator fans and case fans
(HWiNFO, from the motherboard fan headers). SSD: free space on the
Windows drive. New alerts: 16-pin voltage low, pump slow or stopped, free
space low. Rings show clocks in GHz.

HWiNFO needs Shared Memory Support on for 16-pin, CPU clock, pump and
fans. Fan names come from your motherboard headers: a header named PUMP,
AIO or OPT counts as the pump, CPU as the radiator fans, SYS or CHA as
case fans.

1.4 (built on 1.0)
Apps that never count as the game (Sources tab): Chrome, Edge, Firefox,
Discord, Spotify, Steam's helper, OBS and Explorer to start with. Type in
any other, or click Ignore beside an app drawing frames now. Clicking on
an ignored app keeps the game on the overlay.
GPU power draw and 16-pin voltage are separate sensors.
Limit reason removed.
VRAM and RAM: show as GB and / or %.
HWiNFO64 is the first source for every reading it has; change the order
on the Sources tab.
FPS beside the other frame figures: on their left, between them or on
their right (Look tab). FPS size 75% to 300%; the figures stay centred
on it.
Everything centres in its panel: across when stacked, up and down when
side by side.
The frame time graph panel on the Sensors tab is gone; the overlay's
graph lines (shown, rendered, both) are set under Frame time.
12 accent colours, including light blue, blue, white and grey.
Overlay font: Chakra Petch, JetBrains Mono, Unispace, Verdana, Rockwell,
Rockwell Condensed, Rockwell Extra Bold and every Bahnschrift variant.
The debug log notes crashes and says "alive" every minute.

1.6 (built on 1.4)
This window uses Bahnschrift (SemiLight text, SemiBold titles) and is 25%
larger. Every Bahnschrift variant is in the overlay font list.
16-pin power removed (it repeats Power draw); 16-pin voltage stays.

```

## 1.7

```text
Side by side, each panel is only as tall as what it holds (centred on the
row), instead of every panel taking the tallest one's height.
Frame panel position (Look tab): first, after GPU, after CPU, after
System, after Cooling, or last.

```

## 1.8

```text
Frame generation fixes: with it on, GPU busy and CPU busy (and so the
bottleneck tag) come from the game's own frames only; before, the quick
generated frames pulled them down and a GPU bound game could show CAPPED.
The FG tag now clears about 3 seconds after frame generation is turned off
(it took about 10).

```

## 1.9

```text
Sensors you've turned off now show on the overlay, in amber or red, for as
long as they are past a warning or critical limit, in their own section.
They go again once the reading is back to normal. This works with the
pop-ups and Windows notifications off.

```

## 1.10

```text
Each reading keeps room only for what it shows: VRAM and RAM with GB only
or % only no longer leave a gap for the part turned off, in every style.

```

## 1.11

```text
CPU clock: show as Fastest core (the highest "Core N Clock" in HWiNFO64,
your real boost) and / or Average (HWiNFO64's "Core Clocks (avg)", or the
cores' average). The effective clock, which counts sleeping time and read
low, is no longer used.

```

## 1.12

```text
Three new overlay styles: G Retro LCD (green-grey LCD panels, dark digits
in the VT323 font, built in), H Light (light grey panels, dark numbers, for
bright games) and I Underline (no panel, each value with a thin bar under
it). Pick them for everything or per section on the Look tab.
VT323 is under the SIL Open Font Licence (see the fonts licence folder).

```

## 1.13

```text
Frame time graph: smoother and clean at both ends. Frames are placed by
PresentMon's own timestamps, the graph is drawn just far enough behind to
cover how late frames arrive, the line is cut exactly at both edges, the
scale eases instead of jumping, and it redraws about 64 times a second.
New graph styles (Sensors tab, under Frame time > Graph): Lines, Filled
(real frames as a soft area), Lanes (shown on top, real below, each on its
own scale) and Bars (one bar per frame). With frame generation on, shown
frames are blue and real frames orange.

```

## 1.14

```text
Frame time graph redone the way RivaTuner and CapFrameX draw it: the last
300 frames across, one step per frame, newest at the right. PresentMon's
batches wait in a short queue and are let out at each frame's own time, so
the graph moves on frame by frame. New Scale row (Sensors tab, under Frame
time): Auto, 20, 33, 50 or 100 ms. Auto uses steady steps and only drops a
step after about 3 seconds, so the graph no longer grows and shrinks.
Frames above the top of the scale get a red mark.

```

## 1.15

```text
New History tab: every game you play is logged minute by minute, one
continuous record per game. Play a game today and again in two weeks and the
new session joins the same record.
  Game list: play time, sessions, last played and real FPS trend.
  Totals: shown and real FPS, 1% low, stutters an hour, latency, with the
  change from first to last session. Last session, 30 days or all.
  Chart: every minute of play side by side (days between left out), with
  driver updates marked and a before and after summary.
  Sessions: click a row to open it (minute by minute chart, stutters marked,
  this session against your average, PC details and sensors). Click PRESET
  to say which in-game settings you used.
  Export CSV saves every minute as a spreadsheet file. Delete game asks for a
  second click.
Saved in %APPDATA%\FrameLens FPS\history, one text file per game. Each
session keeps the game, GPU, CPU, RAM, driver, resolution, frame generation
and your preset: the record the community feature will compare later.
Nothing is shared. Sessions shorter than a minute aren't saved.

```

## 1.16

```text
Split overlay (Place tab > Position > Split): each section (Frames, GPU,
CPU, System, Cooling, SSD) goes to its own spot on the screen, any of the
nine. Pick a section on the right, then click a spot on the screen picture,
or use its < > buttons. Each section has its own style next to it (A to I).
Sections in the same spot stack together, down or across (Direction). The
game name and pop-ups go with the Frames section. One panel puts everything
back together.

```

## 1.17

```text
Game patches, driver updates and Windows updates in the game history.
Each session now keeps the game's version and the Windows build.
  Game version: read from the launcher's own files (Steam build number,
  Epic, Xbox app and GOG versions) and the game's exe file details, read from
  disk. The game itself is never touched.
  Patch notes: for Steam games, Steam's public news for the game is checked
  (at most every 6 hours a game, only the game's Steam number is sent). A
  version change with a patch note from around that time shows as PATCH
  CONFIRMED; without one it shows as PATCH. Turn this off with the STEAM
  PATCH NOTES button on the History tab.
  Windows: the build number (as in Settings > About), so updates show up.
On the chart: green for game patches, purple for drivers, blue for Windows,
with the latest two changes summarised below it (before and after) and a
PATCH NOTES button that opens the notes. A session shows its game version and
Windows build under PC and game, and both are in the CSV export.

```

## 1.18

```text
Frame time graph no longer stops for a moment. PresentMon hands frames over
in batches; the graph is drawn behind live by the latest a batch has arrived
in the last 4 seconds (it used to shrink to the average within a second, so
the graph caught up and waited for the next batch). When that delay changes,
the graph runs slightly faster or slower for a moment instead of stopping.

```

## 1.19

```text
Frame time graph, smoother again:
  Even speed: the graph slides smoothly between frames by their own times,
  instead of jumping a whole step each time a batch of frames is let out.
  In step with the screen: redraws wait for the monitor's refresh, about
  100 a second at most (every 2nd refresh at 180 Hz). If that isn't
  available it falls back to the 15 ms timer.
  Cheaper: when only the graph moves, the rest of the panel is kept and
  only the graph lines are drawn again.
  More headroom: the delay behind live covers the longest batch gap of the
  last 10 seconds, plus a margin, and changes gently.
The debug log now has a "graph:" line every minute: redraws a second, whether
they're in step with the screen, the longest gap and the slowest redraw.

```

## 1.20

```text
The frame time graph is gone. In its place: a vertical frame time bar beside
the frame figures, as tall as the section. Half height is your recent average
frame time and the top is twice that, so it reads the same at any FPS and needs
no scale. Each redraw takes the slowest frame since the last one, so spikes
aren't missed; a white tick holds the slowest recent frame for a second.
Four looks (Sensors tab > Frame time > Bar):
  Real + shown (default): blue for shown frames, orange for real ones (red at
  the top); one bar in green, amber or red without frame generation.
  Marks: labels for 0, your average and twice the average.
  LED: twelve segments, green, amber, red.
  Number: the frame time in ms above a bar fading green to red.
All four work stacked, side by side (horizontal) and in the pill style.
Removed: the graph's Lines, Graph and Scale settings. The debug log line is
now "frame time bar:".

```

## 1.21

```text
Frame generation tag shows the multiplier in use now (2x, 3x, 4x, up to 8x)
and never "Dynamic": with dynamic frame generation it follows the game within
about two seconds of a change.
FG tag and Real FPS can each be turned on or off (Sensors tab > FPS > Show as).
Accent lines (Look tab, under the colours): on the left (as before), on both
sides, or none.

```

## 1.22

```text
Sources tab: "Apps that have drawn frames" keeps every app that has drawn
frames, even after it stops or closes, remembered between restarts
(%APPDATA%\FrameLens FPS\apps.txt). Each shows whether it's drawing frames
now or when it was last seen, and has an Ignore button (click Ignored to undo).
An ignored app with a game history gets a Delete history button (click twice).
Clear old removes apps that aren't drawing frames now.

```

## 1.23

```text
New logo (the B lens), in the settings window, the tray and the app icon.

Game profiles (Profiles tab). Click + New profile for the game in front:
it starts as a copy of your normal settings. Tick which parts it controls
(overlay on or off, sensors, look, position, alert limits, frame time bar);
unticked parts use your normal settings. Click Edit in the other tabs and
change things on the Sensors, Look, Place and Alerts tabs as usual: the
changes go into the profile (a banner at the top says so; click Done to
stop). A profile can also set a target FPS (the Profiles tab shows the
share of the last 30 days' play at or above it), a default preset that
tags its sessions in History, and a benchmark length.

Benchmark mode (Benchmark tab, or Ctrl + Shift + B in a game). Start run,
or Run 3 times in a row. Pick the look while recording: A top strip,
B progress edge, C corner card, D keep the overlay with a REC badge,
E lower third, F just a dot. The countdown can be none, big in the middle,
or in a strip; results show for 10 seconds as a corner card or a bottom
band, with the change against your last run with the same label. Lengths:
30, 60, 90, 120 seconds, or stop it yourself. Give each run a label
(e.g. Ultra, DLSS Quality). Each run saves average, real FPS, 1% and 0.1%
lows, 99th percentile, stutters, latency, GPU bound share, GPU power, top
temperatures and FPS per watt, plus every frame time. Tick two runs to
see their frame times on one chart and compare them side by side. Like
everything else, it only reads PresentMon: nothing touches the game.

```

## 1.24

```text
Game pictures. Now playing (Sensors tab) shows the game's banner; Profiles
and History show each game's cover in the list and its wide picture behind
the title; Benchmark shows the wide picture behind the title, and the
lower third overlay (style E) shows the game's logo. Pictures come from the
ones Steam has saved on this PC, the images an Xbox / Game Pass game
installs, or the icon in the game's exe; a game with none gets its
initials. Choose Off, From this PC, or This PC + Steam online (fetches
missing Steam pictures from Steam's public image server, asking only for
the game's Steam number) at the bottom of the Profiles tab. Find pictures
again clears the saved copies and looks again. Nothing touches the game.
Game pictures belong to their publishers and are never included with
FrameLens: they are only shown from your own PC.

```

## 1.25

```text
Seven themed overlay styles (Look tab, J to P): Sci-fi, Horror, Cartoon,
Drama, Medieval, Arcade and Military. Each has its own panel, fonts and
colours, its own alert colours and its own FG badge. Fancy fonts are used
for names; figures stay easy to read. Use one for everything or mix them
by section. The frame time bar is unchanged. The Look tab's style tiles
are now two rows and its preview is narrower to make room.
Game profiles: while a game's profile is on, the top of the window says so
and a tab the profile controls (Sensors, Look, Place, Alerts) shows a
"Locked" card with Edit the profile here, Come out of the profile, and
Open profiles. Coming out of a profile gives you your normal settings
until that game stops; Go back in turns it on again. Each profile also has
Switch on by itself: on or off.
Scrolling (mouse wheel, arrows and a scroll bar): the History game list,
the Profiles list, the ignored apps (three rows at a time) and the apps
that have drawn frames.
The themed styles' fonts are carried inside the app (SIL Open Font
License or Apache 2.0, licences in the source's fonts\themes folder).

```

## 1.26

```text
Live stutter warning. A Stutters row on the overlay's frame section shows
how many stutters this session and how long ago the last one was (red for
a moment, then amber for a minute). When a stutter happens the frame
section flashes red and a STUTTER tag shows its size. A stutter is a real
frame (with frame generation, the game's own frame) over 2 times the
recent average and 10 ms more; loading screens, menus and the first 10
seconds are left out. Settings on the Alerts tab: Off, Count only or Count
and flash; Gentle, Normal or Strict; what flashes (frame section, whole
overlay or a red dot); Likely cause on or off; a soft click.
Why did it stutter? FrameLens keeps a few clues once a second (GPU load,
VRAM, GPU clock and slow-down reason, disk reads, and which other program
is using the most CPU, read by name from Windows' list) and names the
likely cause of each stutter: Loading or shader compiling, Another app
busy, VRAM nearly full, GPU slowing down, CPU limited or Unknown. A note
beside the overlay shows it for 4 seconds. In History, open a session and
click STUTTERS on the card under the chart: when each one happened, how
many of each cause, what FrameLens saw, and a tip. Only causes I can fix
hides loading and unknown ones.
Benchmark tab: a list of every game you have benchmarked on the left, with
its cover, runs and best average, a search box and scrolling. The back and
forward buttons are gone.

```

## 1.27

```text
CPU threads: a small bar for each CPU thread at the bottom of the CPU
section (16 bars on a 16 thread CPU), filling with how busy that thread
is: purple, amber from 70%, red from 90%. Turn it on or off on the
Sensors tab (CPU, "Each thread (bars)"). It uses Windows' own per
processor counters, updated with the other sensors; nothing touches the
game.

```

## 1.28

```text
The CPU thread bars now move like Steam's: each thread is checked four
times a second and its bar glides to the new height instead of jumping.
An idle thread shows as a small dot on the base line. The bars only make
the overlay redraw while they are moving, at most 24 times a second.

```

## 1.29

```text
CPU thread bars now look and move like Steam's overlay: a row of thin bars,
one per thread, drawn right where the Threads value goes (in every style
and layout), rising from a base line where idle threads show as dots.
Game profiles have been taken out: the Profiles tab is gone and profiles no
longer switch on. Profiles you saved are left in the profiles folder,
unused. The Game pictures setting moved to the bottom of the History
tab's game list.

```

## 1.30

```text
CPU utilisation: Show as PERCENT or EACH THREAD (Sensors tab, CPU), one or
the other. Each thread shows a bar per thread across the whole CPU section,
as tall as that style's other readings (taller in Rings), the bars sharing
out the section's width so they always fit side by side as other readings
are added or removed. On one line (Glass pill) they sit in the value's
place. The separate "Each thread (bars)" reading is gone.
Look tab sliders respond much faster: while you drag, the window and the
overlay are drawn at a steady rate with the newest position, and settings
are saved once when you let go.
Scrolling: any tab with more than fits in the window now scrolls with the
mouse wheel and shows a scroll bar on the right; lists inside a tab scroll
first when the mouse is over them.
Fixes: the CPU card on the Sensors tab no longer overlaps Cooling below
it. The older "Stutter spike" alert stays quiet while the Stutter warning
is on, so you don't get two warnings for the same stutter (the Alerts tab
marks it STUTTER WARNING ON).

```

## 1.31

```text
Seven new overlay styles on the Look tab, which now shows 21 styles in three
rows of seven (letters A to U), so nothing needs scrolling:
  O Liquid glass   see-through glass with a bright rim catching the light,
                   a shine across the top and a slight red and blue split at
                   the sides. With Background set to Glass, Windows blurs
                   the game behind it.
  P Glass light    the same glass with a milky white tint and dark text, for
                   bright games.
  Q Glass compact  every section side by side in one long capsule, with
                   thin lines between them.
  R Glass bubble   the FPS in a round glass bubble, the other frame readings
                   in glass beside it.
  S Starship       a steel console panel with an angled corner, an amber top
                   bar and small status lights.
  T Comic          a comic book panel: thick black outline, hard shadow,
                   halftone dots and big outlined yellow FPS.
  U Galaxy         deep space with a purple and teal nebula, stars and a
                   violet edge; the FPS glows.
In the glass styles a section that goes over a limit takes on the alert
colour (amber or red), not just its number. On one line they are capsules;
stacked they are rounded glass cards.
Drama and Medieval have been taken out. If you used them, that section goes
back to List; Arcade and Military keep their settings (now letters M and N).
Glass bubble shows the real FPS inside the bubble on one line and as its own
row when stacked, so it never shows twice.
The bending of the game at the glass's edges from the mockup is not included:
it would need FrameLens to capture the screen.
New fonts (SIL Open Font License, in "fonts licence"): Rajdhani, Bowlby One
SC, Audiowide and Manrope. Playfair, Cormorant, Cinzel and IM Fell are gone.

```

## 1.32

```text
Liquid glass, Glass light and Comic have been taken out. If you used them,
that section goes back to List. The Look tab now shows 18 styles in three
rows of six (letters A to R).
New COMPACT button beside Show names. It works with the nine styles marked
with a C on their tile: List, Light, Sci-fi, Horror, Cartoon, Arcade,
Military, Starship and Galaxy. Turned on, those styles become one slim line:
values only (section names stay when Show names is ticked), every section
side by side in a single panel of that style, with thin lines between the
sections. The panel sizes itself to exactly what is turned on, so adding or
removing a reading always fits. A section over a limit gets a soft amber or
red highlight. With Mix by section, sections next to each other in the same
compact style share one panel. When every section is compact the overlay
runs across the screen, whatever Direction is set to on the Place tab.
Glass compact and Glass bubble are unchanged.
Fix: the Arcade style's pixel font was drawn at sizes where rows of pixels
went missing, so headings looked cut in half. It now uses sharp sizes, and
falls back to the Arcade label font where a heading would not fit.

```

## 1.33

```text
Fixes from an animation and readings check:
Frame time now covers the same last second as the FPS, so the two always
agree (before, right after a stutter it could show 138 FPS beside 7.6 ms).
The frame time bar is unchanged.
The stutter flash outline now follows the panel's own shape: round on the
glass styles, Galaxy and the rounded panels, cut corners on Sci-fi and
Starship, round the bubble on Glass bubble. In compact it goes round the
whole shared panel.
The likely cause note beside the overlay now lines up with the frame
section, not the game name at the top, and stays on the screen.
Sci-fi showed a box instead of the dot in "1 · just now": its number font had
no middle dot, so one was added.

```

## 1.34

```text
New frame time graph: a line of the last 300 frames, like RivaTuner's graph,
in a panel of its own (not part of the frame panel).
On the Sensors tab, the new FRAME TIME GRAPH card has:
  ON / OFF   show the graph panel (on to start with).
  SOURCE     RTSS (the default) or PresentMon. The line under the card's
             name says where the figures are coming from right now.
  PANEL      where the panel sits: first, or after Frame, GPU, CPU, System,
             Cooling or SSD. With Split, it goes to the same screen spot as
             the section it follows.
The panel shows the average and worst frame time above the line, a scale on
the right that rises at once for a spike and settles two seconds later, and
spikes (over twice the average) in red. It takes the style of the section
before it, including the themed and compact styles. Stacked, it is as wide
as the widest panel; compact, it is as tall as the compact strip.
About RTSS: FrameLens only reads the frame times RTSS publishes for other
apps (its "RTSSSharedMemoryV2" shared memory, the same way it reads HWiNFO).
RTSS has to be running and showing the game. If it isn't, the graph uses
PresentMon and says so, e.g. "PRESENTMON · RTSS NOT RUNNING". Note that RTSS
itself works by hooking into the game to measure it; FrameLens does not.

```

## 1.35

```text
Three new System readings on the Sensors tab, all from HWiNFO64:
  RAM temperature  the hottest memory stick (DDR5 sticks report their own
                   temperature, "SPD Hub Temperature" in HWiNFO).
  RAM read         the memory's read bandwidth ("DRAM Read Bandwidth").
  RAM write        the memory's write bandwidth ("DRAM Write Bandwidth").
Read and write are shown with HWiNFO's own unit (it says "Gbps" on Ryzen),
so the figures match HWiNFO's window. They are rates, not totals.

```

## 1.36

```text
New alerts on the Alerts tab:
  RAM temperature     warn 55°C, critical 65°C (on). DDR5 sticks can get
                      unstable when hot, especially with EXPO or XMP.
  16-pin power        warn 550 W, critical 600 W (on). The GPU's 12V-2x6
                      connector is rated for 600 W. It colours the GPU power
                      reading.
  Radiator fans slow  warn 400 RPM, critical 150 RPM (on). An early warning
                      before the CPU overheats.
  1% low drops below  warn 45, critical 30 (off to start with).
Every limit can be changed by clicking it.
Fixes: the 16-pin voltage limits showed rounded (12V and 11V); they now
show 11.60V and 11.40V. "Pump slow or stopped" is now "Pump slow" so its
HIDDEN tag no longer runs into the limits. When two alerts colour the same
reading, the worse one now wins.

```

## 1.37

```text
Game profiles are back, redone to be simple.
  Your normal settings are what the Sensors, Look and Place tabs show and
  change. The app always opens on them, whatever game is running.
  APPLY TO GAME (top right of Sensors, Look and Place) saves your normal
  settings as a game's profile: tick one or more games FrameLens has found,
  then SAVE. It saves the sensors shown, the look and style, the place, and
  the frame time bar and graph.
  The new PROFILES tab shows your normal settings and each saved profile
  with a picture of its overlay, a summary, and a switch: when this game
  runs, use GAME PROFILE or NORMAL SETTINGS. Switching to normal settings
  keeps the profile for later. You can also replace a profile with your
  normal settings now, or delete it. Games without a profile are listed
  with a MAKE PROFILE button. The tab scrolls when it holds more.
  While a game with a profile switched on runs, only the overlay uses it.
  Changing your normal settings never changes a profile.
  Profiles saved before 1.29 come back set to normal settings.
Sources tab: new RTSS card (running or not, and whether it shows the game),
and new rows for the frame time graph, RAM temperature, read and write, and
16-pin power. Five cards to a row so it all still fits.

```

## 1.38

```text
Uninstalled games: FrameLens checks by itself 20 seconds after it starts and
then every half hour (or press CHECK FOR UNINSTALLED GAMES on the Profiles
tab). A game from Steam, Epic, GOG or Xbox counts as uninstalled when its
launcher no longer has it or its exe is gone. Its game profile is then taken
off, and it is no longer offered in Apply to game. Its History and Benchmark
runs are always kept. The profile file is moved to profiles\uninstalled in
FrameLens's folder rather than wiped, so reinstalling can't lose your work
by accident. Games from anywhere else can't be checked, so their profiles
always stay. A game that is running is never counted as uninstalled.
Four new accent colours: Iceberg, Independence, Seal brown and Japanese
violet. With a dark accent, text on accent buttons turns light so it stays
readable.

```

## 1.39

```text
Stutter counts fixed. History used to count every slow frame, so one hitch
counted several times and loading screens added thousands. It now counts
each hitch once, the same way the overlay does. Hitches during loading and
menus are counted separately: the first 30 seconds of a game, a few seconds
around a big jump in frame rate, and time when the frame rate sits away from
the game's usual level while the GPU draws much less power than usual. A
capped game (GPU mostly idle during play) still counts as gameplay.
With frame generation on, stutters are judged from the gaps between frames
on screen, so generated frames can no longer be mistaken for real ones.
Sessions recorded before 1.39 show "–" for stutters. Benchmarks count each
hitch once too.
The Profiles tab is now GAMES: every game on this PC from Steam, Epic, Xbox
and GOG, plus games you've played, with release date, size, play time and
profile. Open a game for its details, its Steam system requirements next to
its cover, ticks and crosses against your PC, links to its History and
Benchmarks, and its profile controls.
New hardware is noticed: a new GPU, CPU, RAM, monitor or drive (seen on two
checks a few minutes apart), or a GPU driver or Windows update. A card says
what changed, History marks the change between sessions, and the Sources tab
keeps a list of every change.

```

## 1.40

```text
Stutters are one simple total again: every stutter counts, including when a
game is starting, loading or in a menu, and at very low frame rates. The
overlay's counter and History count the same way. Each hitch still counts
once, and frame generation is still judged by the gaps between frames on
screen. Sessions from 1.39 have their loading stutters added back in;
sessions from before 1.39 still show "–".

```

## 1.41

```text
Profile previews are clearer. On a game's page the profile now sits under the
system requirements, using the full width, so its preview is about twice the
size, and the overlay inside it is drawn bigger so its style and sections can
be recognised. The preview follows the switch: Game profile shows the game's
saved setup, Normal settings shows your normal settings. Split overlays show
every part in its own spot (parts sharing a side are stacked, never on top of
each other), and vertical or horizontal layouts show as they really are. The
switch and buttons no longer sit on top of the preview.

```

## 1.42

```text
Game profiles no longer disappear after an update. The uninstalled-game check
runs 20 seconds after every start, and it decided a game was gone when it
couldn't find the game's exe, but its search stopped after 20,000 files, so
big games looked uninstalled and their profiles were moved to
"profiles\uninstalled". It now asks the launchers' own lists first (Steam,
Epic, Xbox app, GOG), only trusts a launcher list it could read, and a game
must be missing on two checks at least 5 minutes apart before its profile is
taken off, so a restart never removes one. Profiles taken off by mistake are
put back automatically when their game is still installed.
Xbox games no longer show twice in the GAMES tab. Their launch helper
(gamelaunchhelper.exe) was taken for the game, so the Xbox entry didn't match
the game you played. Every game in the list now has its own ID, so clicking a
row always opens that game.

```

## 1.43

```text
Uninstalled games leave the GAMES tab about 5 minutes after the app starts
(the second check now comes 5 minutes after the first, then every half hour).
They also leave the Apply to game list, so they can't be given a profile
while uninstalled. Their profile is put away, not deleted, and comes back
exactly as you left it when you reinstall the game (as soon as you run it, or
at the next check). History and Benchmarks keep everything throughout.

```

## 1.44

```text
Compact works vertically: with Vertical chosen in Place, compact sections
stack down the screen as small strips (they used to be forced side by side).
Vertical overlays, compact or normal, now fit their contents exactly: each
panel is only as wide and tall as what it shows, with no empty space, and it
grows or shrinks at once when you turn a sensor on or off. Panels line up on
the side of the screen they sit on: right-hand spots line up on the right,
left-hand spots on the left, and the centre spots are centred. Split parts
line up the same way, each by its own spot. The frame time graph keeps its
own width. Horizontal overlays are unchanged.

```

## 1.45

```text
In compact, every section has its own panel: Frame, GPU, CPU, System,
Cooling and SSD each sit in their own small box with a gap between them
(they used to be joined into one shared panel), across or down the screen.
The frame time graph keeps its own box too.

```

## 1.46

```text
Compact List panels have accent lines again, on every panel (they used to
show only on the frame time graph's panel). The Look tab's choice applies to
all of them: a line on the left, lines on both sides, or none.

```

## 1.47

```text
Profiles are kept safe across updates.
 * Only one FrameLens runs at a time. Starting a new version closes the old
   one, including one left running in the tray (two copies used to run side
   by side, fighting over PresentMon and writing over each other's files).
 * When a game has two profile files (an old "game.exe.txt" from before 1.37
   and a newer "game.txt"), the newest is used and the older one is moved to
   "profiles\old". The old one used to win, and saving then wrote its
   settings over the newer profile.
 * Old-style profile files are given their new name once, contents unchanged.
   A profile always saves back to its own file.
 * Profiles now carry Compact and the CPU per-thread bars.
 * Anything an older profile doesn't mention (a sensor or panel added in a
   later version) stays off instead of switching on.
 * The first time each new version starts, the profiles are backed up to
   "profiles\backups" (the last 5 versions are kept).
Fixes: uninstalled games no longer come back for 5 minutes after a restart
(that state is kept on disk); Open Benchmarks finds a game's runs when the
game is known only by its Steam number; Open History is greyed out for games
with no History; clearer stutter wording on the Alerts tab; shorter latency
source wording on the Sources tab.
AMD and Intel: the main graphics card is the one with the most video memory,
so built-in graphics is never taken for it; AMD Radeon readings come from
AMD's own driver library (ADL), like NVIDIA's NVML; any card gets Windows' own
readouts (utilisation, VRAM, temperature, memory clock) as a last resort;
HWiNFO's AMD and Intel reading names are understood; the driver version is
read for any make; wording says "GPU driver". New: SAVE MY SENSOR LIST on the
Sources tab writes every reading FrameLens can see to a file you can send in.

```

## 1.48

```text
- The frame time bar is gone (Real+shown, Marks, LED and Number styles). Frame time on Sensors is now SHOW AS: NUMBER and/or GRAPH.
- The graph settings moved into the Frame card where the bar used to be, with a PANEL stepper for where the graph panel sits. The separate Frame time graph card is removed.
- The graph now reads from RTSS only. Without RTSS running the graph panel says so (also in compact). Sources shows the reason in amber.
- Old bar and graph-source settings in your files are ignored, not deleted.
- Small text fixes on Alerts and Sources.

```

## 1.49

```text
- New: Animation error on the Frame line (Sensors, after Stutters). It's the worst frame of the last second, in ms, from PresentMon (MsAnimationError). Green: under 10% of the frame time. Amber: 10 to 25%. Red: over 25%. When it's amber or red, + means the frame was shown too soon and - means too late. Off until you tick it.
- New alert: Animation error (off by default; warns at 10%, critical at 25%).
- Compact: FPS, LAT and ANIM now have small names in front of their numbers, the same size as the GPU, CPU and SYSTEM names. They always show, even with SHOW NAMES off.
- Fix: Benchmark stutter counts now use the same sensitivity as the live warning (gentle, normal or strict).
- Sources notes that animation error is an estimate unless the game marks its own frames.

```

## 1.50

```text
- Fix: an alert no longer pops up again and again when a reading hovers right on its limit (for example FPS going 59, 61, 59 around a 60 limit). It now clears only once the reading is clearly back past the limit.
- Fix: a one-line (horizontal) overlay that's wider than the screen now wraps onto a second row instead of running off the edge (and off both edges when centred).
- Fix: in History, only the session that's actually running is marked "now". A session that ended a minute ago shows its start time.

```

## 1.51

```text
- Animation error now has SHOW AS: REAL and SHOWN (Sensors, under Animation error).
  REAL: the game's own frames only, compared with the game's own frame time. It stays comparable whatever the frame generation multiplier.
  SHOWN: every frame on screen, generated ones included, compared with the time each is on screen (what 1.49 and 1.50 showed). It rises as the multiplier goes up.
  Both ticked shows "real / shown" (for example 0.4 / +1.1 ms), coloured by the worse of the two. Without frame generation the two are the same, so one number shows.
  REAL is ticked by default; one of the two always stays ticked.
- The Animation error alert now follows REAL, so raising the frame generation multiplier doesn't set it off.

```

## 1.52

```text
- Debug log only (nothing on screen changes):
  The full list of PresentMon's columns is written (it was cut short before).
  Each frame type PresentMon reports (for example "application", "dlssg") is written once.
  Every 10 seconds while a game is in front, one "anim check" line: the frame generation multiplier, how many of the game's own and generated frames arrived, how many had an animation error value, their average and worst, and the game's frame time against the on-screen time.
- The log's "frame time bar" line is now called "overlay" (the bar was removed in 1.48; the redraws drive the frame time graph).

```

## 1.53

```text
- Animation error SHOW AS is now REAL and AVERAGE (SHOWN is gone).
  REAL: the worst error of the last second on the game's own frames, with + (shown too soon) or - (too late) when it's amber or red.
  AVERAGE: the usual size of the error over the last second.
  Both ticked shows "average / worst", for example 0.5 / -4.9 ms.
  Both are compared with the game's own frame time, so they stay fair whatever the frame generation multiplier.
  (Your logs showed PresentMon only gives animation error for the game's own frames, never for generated ones, so SHOWN only repeated REAL against a harsher yardstick.)
- Debug log: the "anim check" line's "game frame" figure now shows the game's own frame time when frames aren't labelled (it showed the on-screen time).

```

## 1.54

```text
- Fix: latency could stay blank for the rest of a session. One failed PresentMon start (another tool tracking at the same time, the PC waking up) switched PC latency tracking off until FrameLens was restarted. Now it only steps back after two failed starts in a row, and tries PC latency again 10 minutes later (only while no game is running).
- Fix: when the PC wakes from sleep, FrameLens starts PresentMon afresh with PC latency tracking.
- Fix: the backup latency never worked with PresentMon 2.x (it looked for a column 2.x doesn't write). Without PC latency, latency now comes from display latency: the CPU's work on the frame plus the wait until it is shown.
- Debug log: the "anim check" line now says where latency came from (PC latency, display latency or none), and PresentMon restarts give their reason.

```

## 1.55

```text
- Benchmark: compare up to 6 runs (was 2). Each ticked run has its own colour everywhere; the first ticked is the BASE. A seventh tick is refused with "6 runs at most".
- Benchmark: VIEW switch on the chart: FRAME TIMES (a line per run), BARS (horizontal bars for one measure at a time, picked from a row of buttons, with the number and % against the base at the end of each bar, best marked) and NUMBERS (a column per run, a row per measure, best highlighted, % against the base).
- Benchmark: the right panel shows the averages of the ticked runs ("AVERAGE OF 4 RUNS"), with the low and high of each. Each run counts the same. Different drivers across the ticked runs are pointed out.
- Benchmark: new 180 S length.

```

## 1.56

```text
- New: CPU thread panel (Sensors, CPU card, "Thread panel"). Every CPU thread's clock and use, for example "CPU 0  5216 MHz  87%", in its own panel separate from the rest of the overlay.
  From Windows' own counters, so it works on any AMD or Intel CPU without HWiNFO. The clock is how fast the thread ran while busy (Windows' "% Processor Performance" times the base speed); use is how busy it was. Updated once a second.
  SHOW: DOWN (one under another; two columns beyond 16 threads or when it would be too tall) or ACROSS (side by side, wrapping onto more rows if wider than the screen).
  SPOT: any of the nine spots (corners, edges, centre), separate from the overlay's own spot.
  Use colours: green, amber from 70%, red from 90%.

```

## 1.57

```text
- Sensors: all six boxes now end on one line. The tallest column sets it (up to the bottom of the window); in shorter columns the last box stretches to meet it.
- Sensors: each box has an accent line along its top, in your accent colour.
- Sensors: a box with more readings than fit scrolls on its own (mouse wheel, or drag), with a thin scroll bar.
- Everywhere that scrolls (whole tabs, Sensors boxes, game lists, the apps and ignore lists, History and Benchmark lists): hold the left button and drag to scroll. A click without moving still works as a click; sliders still slide.

```

## 1.58

```text
- Benchmark overlay: only the card is left, now at the top middle of the screen (Top strip, Progress edge, Keep overlay, Lower third and Just a dot are gone). The OVERLAY row is removed.
- Benchmark countdown: always the big one in the middle (None and In a strip are gone). The COUNTDOWN row is removed.
- Benchmark results: always a card at the top middle, where the recording card was, for 10 seconds (Bottom band is gone). The RESULTS row is removed.
- Your normal overlay stays hidden from the countdown until the results card goes, so nothing overlaps.
- Benchmark label: each game now has its own. Typing a label saves it for the game shown on the Benchmark tab only, and runs of that game use it. The old shared label isn't carried over.
- Benchmark tab: LENGTH and LABEL share one row. The chart is taller and wider, the runs list shows 10 runs, and the averages panel is 10% narrower.

```

## 1.59

```text
- Sensors tab, Now playing: a dark box like the sensor boxes, with the accent line on top only. Just the game's name, with nothing under it ("Waiting for a game" when none is running).
- Now playing shows the game's TOTAL PLAYTIME, with this session's time under it.
- Now playing has a GAME PROFILE ON/OFF switch. OFF uses your normal settings and keeps the profile. A game with no profile shows it greyed out with "No profile yet" (make one with APPLY TO at the top right).
- Renaming games is removed. FrameLens uses the names it finds itself everywhere (overlay, History, Benchmark, Games). Names you set before are kept in your settings file but no longer used.
- Look tab: the styles are in groups (CLEAN, GLASS, SPACE, FUN, RACING), one group at a time, with ALL to see every style. A dot marks the groups in use, and the tab opens on your current style's group. Choosing a style per section uses the same group.
- New RACING styles, each with Normal and Compact (the Compact button):
  Rev counter: the FPS inside a dial that turns red near your refresh rate; compact puts a small dial in front.
  Steering wheel: shift lights that fill with GPU load over a big FPS; compact puts five shift lights in front.
  Sector colours: figures on purple (best this session), green (better than the session's average) or yellow (worse) cells, like live timing. Used for FPS, the lows, frame time, latency and temperatures.
- Glass compact is removed. Sections that used it now use Glass pill.
- Glass bubble now has a Compact version: a small FPS bubble with a slim capsule beside it.
- Glass pill: the frame time graph is always slim, to match the pill.

```

## 1.60

```text
- Fixed: Reflex latency (PC latency) was being switched off while the PC sat on the desktop. With nothing drawing, PresentMon has no frames to send, and FrameLens took that quiet for PresentMon failing, so games started later only got PresentMon's latency. Now only PresentMon actually quitting counts as a failure.
- If Reflex tracking is ever off, it's tried again as soon as a new game starts (about a second's gap at the start, never mid game).
- Sensors tab, Latency: new FROM choice. AUTO uses Reflex when the game sends it, else PresentMon. REFLEX always uses Reflex, keeps tracking on whatever happens, and shows "--" if the game sends no Reflex markers. PRESENTMON always uses PresentMon's display latency.
- The overlay shows LAT (or Latency) for Reflex and LAT* (or Latency*) for PresentMon, so you can see which is in use.

```

## 1.61

```text
- New SUNKEN group on the Look tab, with three solid styles that look pressed into the screen instead of floating on it. Each has Normal and Compact (the Compact button).
  Soft inset: the panel is a soft hollow, shadow falling in from the top left and light catching the bottom right edge.
  Recessed wells: a flat plate with each figure sitting in its own sunken well, like the gauges on a dashboard.
  Carved slot: a deep dark slot with a hard shadow under the top edge and a thin light lip at the bottom. The most readable of the three.

```

## 1.62

```text
- The SUNKEN styles from 1.61 are removed (Soft inset, Recessed wells, Carved slot). Sections that used them now use Mini cards.
- New Mini cards style in the CLEAN group: every reading on its own small tile, its name on top and the figure under it, three to a row. FPS comes first, and frame generation gets its own tile. A reading past its limit gets an amber or red line along the bottom of its tile. With Compact (or a layout across the screen) the tiles sit in one row.
- The Look tab shows up to 8 styles in a row, so CLEAN still fits on one row.

```

## 1.63

```text
- Rev counter style removed. Sections that used it now use Steering wheel.
- Every style now has a Compact version except Glass pill (slim by design): Rings, Bars, Graph, No panel, Retro LCD and Underline join the others.
- Mini cards: section names (GPU, CPU and so on) sit at the side of their cards, not on top. Each card now fits its own name and figure, so a card that grows (for example CPU clock with both Fastest core and Average) no longer widens the others. New cards slot in as readings appear. A card waits 3 seconds before shrinking, so cards don't twitch as figures change.
- Fonts: Horror labels now use the typewriter font (easier to read), with bone coloured headings instead of red. Arcade headings are cyan instead of red. Cartoon labels use the rounded font. Galaxy labels use a plainer font. Red is now kept for alerts only in every theme. The pixel font's missing minus sign is fixed.
- Look tab, Number colours: new COLOUR-BLIND SAFE option. Green, amber and red become blue, yellow and orange on the overlay.
- Sources tab: new Backup card. SAVE puts your settings and every game profile in one file you choose; RESTORE puts them back (your current settings are kept as "settings before restore.txt" first).
- Benchmark tab: new SAVE PICTURE button. Saves the ticked runs (or the latest run) as a PNG card to share.
- Update check: built in, but hidden until FrameLens has a download address.

```

## 1.64

```text
- Bars style removed (it looked like Underline). Sections that used it now use Underline.
- Rings and Graph no longer have a Compact version: they keep their full look even when Compact is on.

```

## 1.65

```text
- New: one COMBINED panel for the vertical layout. Look tab, OVERLAY STYLES row: PANELS SEPARATE or COMBINED. Combined puts every section, the frame time graph and the CPU threads (if ticked on the Sensors tab, CPU box) in one panel, all in the style you pick, with thin lines between the parts and the figures lined up. Mix by section is set aside while combined is on (your mix comes back when you switch to SEPARATE). The horizontal layout always uses separate panels, and the Look tab says so.
- Underline keeps its thin bar under each figure in Compact, so it no longer looks like No panel.
- Benchmark tab, SAVE PICTURE: with 2 or more runs ticked, the picture adds an AVERAGE row (each figure averaged over the ticked runs).
- Latency set to REFLEX with a PresentMon that can't track it: FrameLens stops retrying after two tries (latency shows --) and tries again when a game starts or after 10 minutes, instead of every 30 seconds.
- Overlay pauses: the overlay now runs on its own thread, so a busy settings window or a dialog can't hold it up. The game's window title is read without waiting on the game (a game busy loading could stall it before). Any pause over 200 ms is written to the debug log with what caused it.
- Tidied up: leftover code from removed features is gone (no change to what you see).

```

## 1.66

```text
- The vertical layout (Place tab) is now always one combined panel in one style; the horizontal layout is always separate panels. The PANELS switch is gone. COMPACT and MIX BY SECTION only show (and only work) in the horizontal layout; your settings for them are kept.
- Every style is the same size in the vertical panel: the same padding, text sizes and FPS size, so switching styles doesn't change its size. Text is now measured in each style's own font, so nothing is squeezed or cut off.
- New installs start at 130% size. The size slider is unchanged, so you can still go smaller or bigger, and everything grows or shrinks together.
- Vertical frame part: the FPS with its FG tag under it, and every other frame figure (lows, latency, Real FPS, frame time, GPU and CPU busy, bottleneck, session, stutters) in one list beside it, on the side away from the screen's edge: to the left of the FPS on left spots, to the right on centre and right spots. With FPS on its own, it sits in the middle. FPS BESIDE THE OTHER FIGURES only applies to the horizontal layout now.
- CPU threads in the vertical panel: one column, CPU 0 down to the last, in the middle of the panel, with MHz and % lined up. Two columns only when one wouldn't fit on the screen.

```

## 1.67

```text
- Hardware names in their maker's colour, in every style and layout: NVIDIA green for GeForce, Radeon red, Ryzen orange for AMD CPUs, Intel Blue for Core and Xeon, Energy Blue for Arc, with a thin line in the true brand colour under the name. Only the names change colour; figures and alerts keep their own colours.
- Mini cards in the vertical panel: each section's name now sits on top of its cards (it was cut off at the panel's edge), with room around the cards, and the cards are a shade lighter so they show on the panel.
- CPU threads: room for the widest CPU number, so "CPU 10" and up no longer get cut short.
- Benchmark picture: the accent is now Iceberg (light blue).

```

## 1.68

```text
- Hardware names: the brand colour is now a bar in front of the name (8 px at 100%, growing with the size) instead of a line under it. The name itself is in the normal heading colour (each theme's own in themed styles). Works in every style and both layouts.
- Sensors tab: the GPU and CPU boxes show the same brand bar in front of their names. The boxes keep your accent colour on top.

```

## 1.69

```text
- Vertical panel: turning on the frame time graph no longer makes the panel wider. The graph now takes the width the other parts set (it only asks for its smallest readable width, 160 px at 100%), so it just adds height. Separate horizontal panels keep the graph's own width.

```

## 1.70

```text
- Mini cards in the vertical panel: the FPS is now a big card (the same FPS size as the other styles) with the FG tag inside it, beside the other frame cards: on the right of them on left spots, on the left of them on right and centre spots. Real FPS is one of the small cards. With FPS on its own, the card sits in the middle.

```

## 1.71

```text
- Game profiles on the Sensors, Look and Place tabs: while the running game's profile is ON (Sensors tab, Now playing), these tabs show that profile's ticks, style and placement, and the top of the window says "Showing the ... profile". Turn it OFF and they show your normal settings again.
- Changes made while a profile is shown are previewed on the overlay straight away, but are only saved into the profile when you press APPLY TO (the game). The button glows and "Unsaved changes" shows until you do. If you switch the profile off or close the game first, the changes are discarded (a short note says so). Your normal settings aren't touched.

```

## 1.72

```text
- While a game's profile shows on the Sensors, Look or Place tab, the ticks, selected buttons and slider fills use a profile colour (violet) instead of your accent, so you can tell you're changing the profile. If your accent is close to violet, cyan is used (or white if that's close too). With the profile off, your accent comes back.
- Fixed: SIZE, FPS SIZE, TINT and the gap slider couldn't be moved while a profile was showing. They now change the profile (previewed, saved with Apply) like the other controls.
- Fixed: closing a notice (like "New hardware detected") while a profile showed counted as an unsaved change. Only changes to the profile's sensors, look or place count now.

```

## 1.73

```text
- Four new styles in the SPACE group on the Look tab:
  Hull plate: a riveted metal panel with amber and black hazard stripes and stencil headings, like an engine room readout.
  Hologram: a see-through blue projection with cut corners, scan lines and glowing text; the FPS sits between two glowing arcs.
  Cockpit HUD: almost no background, just glowing green corner brackets and text, like a fighter's head-up display; the FPS sits in a sight.
  Retro shuttle: a cream 1970s cabin panel with amber, orange and brown stripes; the FPS glows amber in a dark window.
- All four work in the vertical panel and in the horizontal layout, including Compact and Mix by section. They are the same size as the other styles.

```

## 1.74

```text
- App settings: a new button (three dots) to the left of the logo opens a column of app-wide settings. Click it again (it turns into a cross) or any tab to go back.
  Overlay: the master switch (Overlay on) and the show / hide key.
  While gaming (quiet mode): FULL OVERLAY, SMALL FPS ONLY (just the FPS with a coloured dot) or NOTHING UNTIL A PROBLEM. In quiet mode a small card speaks up for alerts, big FPS drops and stutters, and fades 10 seconds after it settles. Windows notifications can wait until the game closes (critical ones still show).
  On the desktop (desktop mode): FULL OVERLAY, SENSORS STRIP (GPU, CPU, RAM and SSD, your pick) or HIDDEN, plus an optional summary card of the game that just closed (average FPS, 1% low, peak temperatures, stutters, latency) for 15 to 180 seconds. A game counts as closed once it has quit, told from Windows' list of running programs, never by opening the game.
  Peek key (Ctrl + Alt + Q to start with): hold it to see the full overlay in quiet or desktop mode.
  Hotkeys, Backup and restore, and About FrameLens.
- "When to show it" has moved from the Place tab to App settings, and Backup from the Sources tab.
- "Only while a game is running" is now On the desktop: HIDDEN. Your setting carries over; While gaming starts as FULL OVERLAY, so nothing changes until you choose.

```

## 1.75

```text
- Quiet mode: alerts are now a choice under SPEAK UP FOR:
  OFF: nothing shows for alerts while you play, but they are still checked (peek shows them, and the summary lists them).
  CRITICAL ONLY: only critical alerts show.
  CRITICAL AND LASTING WARNINGS: critical alerts show straight away; a warning only counts once it has lasted 10 seconds, and then turns the small FPS's dot amber (with NOTHING UNTIL A PROBLEM it shows the card).
  Readings bouncing on a limit (like latency) no longer keep flashing: an alert can show at most once a minute.
- The quiet mode card now sits beside the small FPS on the same line (to the left when the overlay is on the right of the screen, otherwise to the right), and the small FPS is 20% bigger.
- The stutter "likely cause" note only shows with the full overlay, not in quiet mode.
- The desktop summary card is now wide and short: the game's name on its own row, six figures in one line, and a new line with the alerts while you played (how many, and the worst).

```

## 1.76

```text
- New style: E-ink (CLEAN group), a calm off-white panel like an e-reader with a serif FPS (Libre Baskerville, SIL Open Font License). It follows the Look tab's BACKGROUND: SOLID is full paper, GLASS and CLEAR let the game show through (Clear keeps the tint a little stronger so the black text stays readable).
- Removed the styles Hull plate, Hologram, Cockpit HUD and Retro shuttle. Anywhere they were used (including game profiles and Mix by section) now uses Starship.
- Frame time graph: with Glass pill it now sits in a glass pill like the other sections. In every style its box lines up with the other rows' figures and takes the style's own corner shape, and the scale sits inside it.
- Frame time graph: the FRAME TIME name follows SHOW NAMES. With names off, the slim graph uses the name's space (its section keeps the same width) and the tall graph keeps its size, with the average and max still at the top right.
- Benchmark, BARS view: a new FPS GROUP (now the first and default choice) shows each ticked run's average FPS, 1% low and 0.1% low side by side in shades of the run's colour, with the % against the base run. The other measures still have their own buttons.
- Benchmark: an EXPAND button opens the chart over the whole settings window, with all its views and buttons; CLOSE or Esc goes back.

```

## 1.77

```text
- Frame time is now called FT in the overlay (the graph and the reading); the Sensors tab still says Frame time.
- Slim frame time graph: your frame time (the same displayed figure as the FT reading, in its colour) now sits on the left, hidden when the FT reading already shows. On the right: the graph's height in ms, or with frame generation on, the game's real frame time. The graph line itself still comes from RTSS, unchanged.
- Tall frame time graph: its top line now reads "shown · real · max": what you see (displayed frame time), the real frames' average and their worst.
- With frame generation, frame time figures use the displayed frame time (the gaps between frames on screen), never the tiny gaps between presents.
- Horizontal layout: the graph's box is 10% shorter, now that the long name has gone.
- New Numbers page in App settings: units can be NORMAL or SUPERSCRIPT (small and raised, like 7.0 with a raised ms) everywhere in the overlay.
- E-ink: text 15% bigger, semi-bold names and bold figures (Manrope, SIL Open Font License), and darker names, so it no longer drowns in the paper.

```

## 1.78

```text
- Slim frame time graph: no figures inside the graph any more, and no graph height. Frame generation off: FT, the graph, then your frame time on the right. Frame generation on: FT, the shown frame time on the left, the graph, then the real frame time on the right. Each figure has room for its full width (9.9, 13.0 or 113.0 ms), so nothing is cut off. When the FT reading already shows, the shown figure is left out (the real one stays).
- Superscript units: figures are now measured as they're drawn, so the spacing closes up around them, and adjusts by itself when a figure gains a digit (it shrinks back after the figure has stayed shorter for 2 seconds, so the overlay doesn't twitch).

```

## 1.79

```text
- The Alerts and Sources tabs have moved into App settings, so the tabs are now SENSORS, LOOK, PLACE, HISTORY, BENCHMARK and GAMES.
  Alerts (under OVERLAY, beside While gaming): how you're warned, the alerts that are on with their limits and the reading now, every reading's limits folded away (+ ADD AN ALERT or "show all" opens them), and stutter detection. Its tag shows how many alerts are on.
  Sources: a green dot for each source that's working, the source order as one line (CHANGE brings the arrows), where each reading comes from folded away, the anti-cheat note, SAVE MY SENSOR LIST, OPEN DEBUG LOG and the hardware changes. Its tag shows how many sources are running, amber if PresentMon isn't.
  Game detection: the game in front now, the apps that never count as the game, and every app that has drawn frames.
- Sensors tab: a small bell with its limits beside every reading that has an alert on (ticked or not). Click it to go straight to Alerts.

```

## 1.80

```text
- Slim frame time graph: the line now fills its box right to the end (no gap on the right), and there's one figure outside the box on the right: the frame time you see, matching FPS (left out when the FT reading already shows it).
- Tall frame time graph: its box ends where the line ends, with the scale (and "ms") outside it on the right. The top line reads "6.4 ms · max 20.4 ms" (the frame time you see and the worst recent frame), with RTSS beside FT. When RTSS is off, its message sits inside the empty graph.
- Alerts in App settings: "Alerts that are on" lists the 8 that matter most (temperatures first, each named with its part, like GPU core temp); SHOW ALL shows every reading.
- Superscript: figures are sized for their widest usual value again (measured with superscript units, so still snug), so the panel and the CPU thread box no longer change width as figures change. Turning superscript on or off now resizes the overlay straight away.
- Sensors tab: the alert bells are gone, and the small source line under each reading only shows when that reading needs something (like "needs HWiNFO64"); everything else is in App settings, Sources.

```

## 1.81

```text
- Six new styles on the Look tab, each with its own compact line:
  CLEAN: Slate card (a calm charcoal card with a thin line in your accent colour on top) and Accent line (just one line in your accent colour and a shadow fading out to the right).
  SPACE: Moonbase (lunar grey panels, a regolith strip along the bottom and a small moon in the corner).
  FUN: Comic (a comic book panel with a thick ink border, a hard shadow, yellow halftone dots, black caption headings and a red FPS with an ink shadow).
  RACING: Rally (a white livery with blue and orange stripes, along the bottom in the compact line) and Night endurance (black, a glowing yellow headlight and a yellow stripe, a yellow FPS).

```

## 1.82

```text
Look tab tidied up
  Options are in groups: STYLE, COLOUR, TEXT AND SIZE, and a PANEL column on the right.
  Only the options that apply to the chosen style show. TINT only shows for Glass or Clear,
  ACCENT LINES only for plain styles, and Compact and Mix by section only in horizontal.
  SIZE and FPS SIZE sit side by side.
  The preview is a strip along the bottom with an ENLARGE button (Esc closes it).
  FRAME PANEL order and FPS BESIDE FIGURES moved to the Place tab (new ARRANGEMENT card).
Fonts with themed styles
  When a style uses its own fonts, the font picker greys out and says so.
  New tick: "Use my font for figures". The style keeps its headings and FPS,
  and readings and names use your overlay font.
Benchmark tab
  The runs list is now a fifth of the tab (4 rows, scroll with the mouse wheel).
  The averages column is 20% narrower.
  The compare chart is bigger (about 890 x 520, was 808 x 330).

```

## 1.83

```text
Other hardware: AMD, Intel, laptops and handhelds
  Laptops with two graphics chips: the GPU readings now follow the chip the game
  actually draws on (read from Windows' own per program GPU counters, the ones
  Task Manager uses). The GPU heading changes name to match. It goes back to the
  usual card when the game closes.
  NVIDIA's driver library is only asked when an NVIDIA card is the one in use.
  On a laptop playing on its built in graphics this lets the NVIDIA chip sleep
  (better battery life).
  GPU names: a separate card of any make (NVIDIA, Radeon RX or Pro, Intel Arc)
  is now picked ahead of the processor's own graphics.
  New Battery reading in System: percent left, the drain in watts while
  unplugged, and an up arrow while charging. Turned on by default only on PCs
  with a battery. New alert: Battery low (unplugged), 20% warning, 10% critical.
  Intel 12th gen and later (and other processors with two kinds of core): the
  thread panel marks each thread P (performance) or E (efficiency).
  Short screens (handhelds, small laptops, high scaling): a vertical overlay that
  would be taller than the screen now shrinks itself to fit.
  AMD Radeon readings still come from AMD's own driver library, and Intel Arc
  and built in graphics from Windows' own counters. For temperatures and power
  on Intel and AMD processors, HWiNFO64 is still needed (Windows doesn't give them).

```

## 1.84

```text
Video recording (App settings, Recording)
  Records the screen with Windows' own screen capture (the way OBS's display
  capture works) and your graphics card's video encoder: NVIDIA NVENC, AMD AMF
  or Intel Quick Sync. Nothing touches the game: no hooks, no injection, no
  game memory.
  Start and stop with Ctrl + Alt + R (or the START RECORDING button). A red
  REC and the time show beside the game's name on the overlay.
  Instant replay: keeps the last 30 s, 60 s, 2 min or 5 min. Ctrl + Alt + S
  saves them. Both keys can be changed (Recording or Hotkeys).
  Size: Native, 1440 tall, 1080 tall, or a 16:9 1080p crop of the middle of a
  wide screen. The graphics card scales it; your screen stays as it is.
  Codec: AUTO (H.264, plays everywhere), AV1, HEVC or H.264. Codecs your
  graphics card can't encode are greyed out. Frame rate 60 or 30. Quality
  Standard, High or Max.
  In the video: the overlay (on or off; off keeps it on your screen but out of
  the video) and the PC's sound (not the microphone).
  Videos go to Videos\FrameLens FPS.
  Notes: a game in true exclusive fullscreen may record black (use borderless
  or windowed fullscreen); HDR screens record in SDR; recording costs about
  2 to 5% FPS while it runs. Needs Windows 10 (2004) or later.
Video benchmark
  New RECORD VIDEO tick on the Benchmark tab: runs are filmed as well.
  Filmed runs are marked VIDEO in the runs list.
  New VIDEO view beside FRAME TIMES, BARS and NUMBERS: the run's film, with its
  frame times as the timeline underneath (click to jump; spikes marked in red),
  the frame time and FPS at that moment over the picture, PLAY, step a frame
  back or forward, jump to the previous or next spike, speeds 0.25x, 0.5x and
  1x, and SAVE CLIP (the 10 s around where you are, saved without re-encoding).
  Tick two filmed runs to play them side by side, in step.
  Deleting a run deletes its film too.

```

## 1.85

```text
Recording no longer slows the game down
  The cause: each picture the recorder took held Windows (and so the game)
  back by about one game frame, because the recorder's work waited its turn
  behind the game on a busy graphics card. At 60 FPS recording a 100 FPS game
  fell to about 60 with 1% lows near 11.
  Fixes:
  The recorder's work is now sent to the graphics card straight away, and
  Windows' screen picture is handed back right after.
  The picture is scaled straight from Windows' own copy: one GPU step instead
  of two (it falls back to the old way if a driver won't allow it).
  The recorder's small jobs now go ahead of the game's on the graphics card
  (FrameLens's own priority only, as OBS does). If Windows refuses the
  highest setting, running FrameLens as administrator allows it.
  The recorder thread runs just above normal priority.
  New in debug.txt while recording: every 5 s, how many screen pictures were
  taken and written, and how long taking and writing them took.

```

## 1.86

```text
Recording removed for now
  Video recording, instant replay and the video benchmark (RECORD VIDEO tick,
  VIDEO view, Recording page, record and replay hotkeys) are taken out. They
  slowed games too much (about 100 FPS down to about 67) compared with
  Windows' own Game Bar recorder (97 to 99), and will come back later done
  Game Bar's way.
  Everything else is as in 1.83: the Look tab clean up, fonts, the Benchmark
  layout, and AMD, Intel, laptop and handheld support.
  The recorder's code is kept in source\parked\record.rs (not built into the
  app). Videos already filmed for benchmark runs stay in the benchmarks folder
  as .mp4 files; they can be deleted by hand.

```

## 1.87

```text
Ping for multiplayer games (Sensors tab, System)
  New readings: Ping (on by default), Jitter and Lost packets.
  AUTO pings the game's server when Windows' connection list shows it, else
  1.1.1.1 (and says so under the reading). ROUTER and 1.1.1.1 can be picked too.
  "Only while the game is online" (on by default) keeps them hidden in single
  player games.
  Ping is green under 50 ms, amber to 100, red above. New alert: Ping high.
  Uses Windows' own ping and connection list: the game's traffic is never read.
GPU clock says why it drops
  When the card is held back, MHz is swapped for HOT (too hot, red), PWR (at its
  power limit, normal under full load) or LIM (slowed by the card, amber).
  NVIDIA cards. Tick "Show why it drops" under GPU clock.
Your screen (App settings, Overlay)
  Your refresh rate (from Windows) and VRR range (from the monitor; the lowest
  rate can be set by hand).
  Frame cap tip: when FPS stays above the refresh rate for 8 s, a note beside the
  overlay suggests a cap (180 Hz: 171). Once a game. The summary card after a
  game adds a line when it spent 10% or more above the refresh rate.
Second screen (Place tab)
  With more than one screen, arrows beside SCREEN move the overlay to another
  screen so the game screen stays clear. AS SET, LARGER or LARGEST size there.
  Everything goes with it: panels, thread panel, notes, benchmark overlay.
Benchmarks
  New per run: GPU held back (% of the run), Above refresh (%), Ping, and
  stutter causes (shown under the averages).
  Cleaner: measures with no data in the ticked runs are hidden, in the
  averages, the numbers view and the BARS buttons. Older runs simply don't
  have the new figures.
Cleaner Sensors tab
  A reading's display options (SHOW AS, FROM, TO and so on) only show while the
  reading is ticked. Frame time and CPU keep theirs (the graph and the thread
  panel have their own switches there).
VRAM nearly full was already an alert (on by default at 90% and 97%).

```

## 1.88

```text
Alert limits that suit each PC
  CPU power, CPU temperature, GPU core temperature and GPU hotspot now set
  themselves from the hardware, shown as "auto" on the Alerts page.
  CPU power: the CPU's own power limit from its model (AMD PPT, Intel PL2), for
  desktop, laptop and handheld chips. 9800X3D 162 W, 9950X 230 W, 14700K 253 W,
  i5-12400 117 W, laptop HX 157 W, Ryzen Z1 30 W. Warning at 95%, critical at
  the limit. A CPU it doesn't know gets no power alert rather than a guess.
  CPU temperature: from the maker's maximum. Ryzen 7000 and 9000 90 and 95°C,
  Ryzen 7000 X3D 84 and 89°C, older Ryzen 85 and 90°C, Intel 95 and 100°C.
  GPU: NVIDIA core 83 and 88°C, AMD 90 and 100°C (hotspot 100 and 110°C),
  Intel Arc 95 and 100°C.
  Limits you set yourself are kept. The old fixed defaults count as automatic.
  Clearing a limit (click it, delete the number, Enter) goes back to auto.
```

## 1.89

```text
Frame time graph: the "RTSS" label beside FT is gone (the graph always comes
from RTSS, so it said nothing new). It was running into the figures in some
styles, such as the pixel ones.
The figures above the graph are measured in each style's own font. When a
wide font won't fit, they shorten (the second "ms" goes, then the max), so
they never spill past the panel.
```

## 1.90

```text
The overlay no longer twitches when a figure gains or loses a digit (9 to
10 FPS, 99 to 144, 6.9 to 12.0 ms, 7% to 70%), in every style, vertical and
across, the quiet mode pill and the alert cards.
Each figure keeps room by its shape: every digit counts as the widest digit
and a lone digit as two. When a figure truly needs more room (1000 FPS and
up) the overlay grows once, and it only shrinks again after the figure has
been narrower for 10 seconds.
```

## 1.91

```text
New: YOUR PC AT IDLE (Sensors, under System power). Type your whole PC's
idle power from a wall meter or smart plug. PC power then becomes your
PC's own: the rest of the PC (board, RAM, fans, drives) worked out from
your idle figure, plus the live CPU and GPU, with the power supply's loss.
At idle it reads your figure; in a game it rises with the real load. Type
it at the desktop, with no game running, so the CPU and GPU draw at idle
is noted too. AUTO goes back to the built-in estimate.
Hotkeys: a single key with no Ctrl, Shift or Alt can't be chosen any more
(Windows would take it from the game; F1 to F12 alone are fine). A key
already used by another FrameLens key is refused, with the reason beside
it. A key another app holds now says "Taken by another app".
History: a game's name is kept fresh until its first figures are saved, so
a game still loading no longer gets a made-up name from its file name. With
no window title yet, the launcher's name for the game is used.
About: PresentMon shows "running" while it times a game (it said "Waiting
for a game"). PresentMon's licence is credited.
A screen whose refresh rate Windows reports as 1 Hz ("default") is no
longer logged under Hardware changes as 1 Hz.
Settings, game profiles and the other saved lists are written safely: a
crash or power cut mid-save can't leave them empty.
Sensors: a box with more readings than fit says "N MORE BELOW" at its foot
(click or scroll).
Shorter notes where text was cut off (Ping, RAM temperature, HWiNFO64).
History graph: one date per day, today's always shown.
Tidied: test switches removed, the old Alerts and Sources tabs open their
App settings pages, an unused setting removed.
```

## 1.92

```text
Sensors: a box scrolls with the mouse wheel anywhere over it, its heading
and "MORE BELOW" line included (before, only over the list itself).
The second box in a column (SSD under System) gets more room, so it shows
three readings instead of one; the box above it scrolls for the rest.
```

## 1.93

```text
Three new glass styles (Look tab, GLASS):
  Lens: each section its own thick drop of glass, a bright top edge and a
  soft shade at its foot.
  Stained glass: a coloured pane for each section, set in dark lead.
  Rain: cool clear glass with rain drops and short streaks running down.
Side by side: the panels in a row line up along the top, so the FPS sits
at the top beside a tall frame time graph (it was centred on it).
Graphics card power cables are found by themselves: 16-pin (12V-2x6 and
12VHPWR), one or more 8-pin, 6-pin, or a mix. The reading is now "Power
cable voltage" (the lowest plug) with all plugs' power together, and the
overlay names the kind ("16-pin V", "8-pin V"). The Power cable load alert
follows the cables: 16-pin 550 / 600 W, 8-pin and 6-pin at their rating
(150 and 75 W a plug), then a fifth over. A laptop or built-in graphics
chip, with no power cable, hides the reading and says why. A card that
doesn't report its cables says so.
Controls that don't work with the current choice are greyed with stripes,
and clicking one says why at the bottom of the window: Speak up for (with
FULL OVERLAY), Sensors strip shows (without SENSORS STRIP), the summary's
length and skip (with the summary off), the overlay font (with a style
that uses its own fonts), COMPACT (with no style marked C), screen arrows
(one screen), VRR lowest (no refresh rate found), and START RUN, RUN 3
TIMES and SAVE PICTURE on the Benchmark tab (no game, no runs yet).
```

## 1.94

```text
FrameLens is now open source under the MIT License (LICENSE, in the zip
and on GitHub). The About page says so.
A small FrameLens mark on result cards: the benchmark result card, the
summary after a game and saved benchmark pictures. It's faint, at the
bottom right, and never on the overlay while you play. Turn it off in
App settings, Overlay: "Show the FrameLens mark on result cards".
The website and the readme have a short "Using FrameLens in a video?"
note for creators.
```

## 1.95

```text
History, rebuilt to stay clean for years of play:
A strip above the graph picks what you see: years, months, weeks or
days (the YEARS, MONTHS, WEEKS and DAYS buttons). One click on a year
opens its months, one click on a month opens its days, and picking a
week or a day slides the graph across to it. A trail ("All time > 2026
> Dec > Tue 22 Dec") takes you back out.
ALL TIME is a heatmap: a square for every day you played, a row of
weeks per year. Colour it by real FPS (each day against its own
graphics card's average) or by hours played. Click a square to open
that day.
GO TO DATE opens a calendar with the days you played lit.
Each game opens on the view that suits its record: days for a few
weeks, months for a year, the heatmap beyond.
A new graphics card starts a new era: shaded on the graph and marked
NEW GPU, and real FPS compares with that card's own average.
One day shows its sessions side by side, minute by minute, with game
patches, driver and Windows updates marked; the table lists them, and
a click opens a session as before.
History files are read again only when they change, so long records
open quickly.
```

## 1.96

```text
Sensors: ticking a reading that opens options under it (Ping, System
power and others) scrolls its card so the reading and its options
show in full. Before, Ping could drop out of sight when ticked, leaving
a gap in the card.
Scrolling a card down goes on until the next reading shows whole, so a
tall reading never leaves an empty gap with "MORE BELOW" under it.
```

## 1.97

```text
Fixed a crash: turning Ping (or Jitter or Lost packets) off and back on
within a few seconds could close FrameLens. Ping now looks up where to
ping as soon as it's turned on again.
```

## 1.98

```text
What FrameLens itself uses: App settings, About has a live card with
its memory and CPU, FrameLens and PresentMon each and together, a line
for the last 60 seconds of each, the most memory used this session,
and COPY FIGURES to paste them anywhere. Windows measures these two
programs only, never the game.
Sensors, System: a new reading, "FrameLens itself" (off until ticked),
shown as MB, CPU % or both, so a benchmark video can show the monitor
isn't costing anything.
```

## 1.99

```text
The dashboard: a big view of your sensors for a second screen. Open it
with the DASHBOARD button beside the tabs; it's a window of its own, so
drag it to another monitor and press F11 (or FULL SCREEN) to fill it.
Esc or F11 again leaves full screen. The overlay keeps running.
FPS (with real FPS and 1% low) and the frame time graph lead; every
other reading is a big box. Frame time is the only graph. It fits any
shape: wide, ultra-wide, 1920 x 720 or portrait.
The dashboard has its own list: press EDIT and tick each box on or off,
and click a box's colour dot to give it a colour of your own (ITS OWN
goes back).
DIM darkens it. A note about OLED burn-in shows until you click GOT IT.
Turn the dashboard off in App settings, Overlay.
The frame time graph uses RTSS when it shows the game, else PresentMon.
```

## 2.00

```text
Switching Utilisation between PERCENT and EACH THREAD no longer leaves
the overlay wide for 10 seconds: when a reading changes format, its
room changes at once. Numbers changing within one format still hold
their room, so the overlay doesn't twitch.
```

## 2.01

```text
The STUTTER chip no longer widens the overlay: it shows under the
frame generation chip when there's room beside the list, or takes the
FG chip's place for those few seconds. In the horizontal layout it
uses the room the line leaves.
Thread bars stand on their own: no "Util" label beside them, in the
vertical and horizontal layouts. "Util" shows only with the percent.
Format switches (percent or thread bars, GB or %) resize the overlay
at once; numbers changing within one format still hold their room
(this replaces 2.00's way, which could let the Stutters reading move).
```

## 2.02

```text
The frame time graph costs less: it now moves in a small window of its
own, so only the graph is redrawn and handed to Windows as the line
moves, not the whole overlay. Glass styles gain the most.
Look, Panel: GRAPH SPEED: FULL (every redraw), 60 or 30 a second.
Fewer moves, less CPU.
Unticking Frame time in Sensors now turns the frame time graph off too.
Look, Panel: TEXT EDGE for No panel: SHADOW (as before) or OUTLINE, a
thin dark outline round the text that reads over bright scenes.
SOLID is now fully solid (it let a little of the game through).
For a solid panel with one edge: BACKGROUND SOLID with EDGE LINES LEFT.
```

## 2.03

```text
The CPU's thread bars cost less: they glide in a small window of their
own, so only the bars are redrawn as they move, not the whole overlay.
Before, every step of the bars (up to 24 a second) redrew everything.
```

## 2.04

```text
GRAPH SPEED keeps its pace: 60 a second now really is 60 on fast
monitors (it gave about 45 at 180 Hz, where FrameLens redraws every
11 ms), and 30 stays 30.
```

## 2.05

```text
The frame time graph moves a steady 60 times a second, so the GRAPH
SPEED row has gone from the Look tab.
Thread panel: SHOW and SPOT are greyed out in the vertical layout,
where the panel sits in the CPU box. They work in the horizontal layout.
```

## 2.06

```text
The CPU's thread bars glide just as smoothly with the frame time graph
off. Before, they only moved when new readings came in, so they looked
slower without the graph.
```

## 2.07

```text
The DASHBOARD button sits beside the page title on the left, away from
the tabs, so it's no longer hit by mistake when reaching for SENSORS.
```

## 2.08

```text
Fixes from a check of the whole app:
- Games tab: Steam requirements in some languages (Turkish, for one)
  could close FrameLens while comparing them with your PC. They can't now.
- Ping: with a game server that ignores pings, FrameLens kept going back
  to it every 5 seconds, so the reading blinked "--". It now stays on
  1.1.1.1 until the game moves to another server.
- COPY FIGURES can't crash if Windows refuses the clipboard.
- History export: names with quotes or commas no longer shift columns.
```

## 2.09

```text
Made for more PCs (from the Steam hardware survey):
- Readings with no data leave the overlay and dashboard (App settings,
  Overlay: Hide readings with no data, on to start). One that has never
  had data goes after 5 seconds; one that had data stays through a gap
  and goes after a minute. Both come back the moment there's data.
- Sensors tab: the foot says how many ticked readings need HWiNFO64,
  with a link to the Sources page.
- Power cable voltage is off to start (only 16-pin cards have it).
- This window: SMALL / NORMAL / LARGE (App settings, Overlay). On short
  screens it stays readable and scrolls instead of shrinking; drag its
  bottom edge to make it shorter or taller. It resizes when moved to a
  screen with other scaling.
- The overlay takes its size from the scaling of the screen it's on.
- Missing readings say why: "not on built-in graphics", "not on most
  laptops", "16-pin power plug only", or what they need.
- Laptop GPUs are named shorter: "RTX 4060 Laptop".
```

## 2.10

```text
- Frame pacing panel (Sensors, under Frame time): shown and real FPS,
  the real frames' time and PC latency on one timeline of 1, 2 or 5
  minutes, shaded where the GPU or the CPU holds the game back, each
  stutter marked through all three with its likely cause. Its own small
  window at a spot you pick, in your background style; it updates four
  times a second.
- What FrameLens uses: a GPU line too (FrameLens and PresentMon, from
  Windows' per app counters, as Task Manager shows them).
- History: search your games, and sort them by last played, most played
  or A to Z.
- History opens faster with long records: a file that has grown is read
  from where it left off, and each game's line in the list is kept until
  its file changes.
- App settings, Backup and restore: keep minute by minute detail forever,
  2 years, 1 year or 6 months. Older sessions keep their totals and
  averages as one line each, so years, months, days and the heatmap stay
  the same; only that session's minute graph goes.
- Thread bars glide in 30 steps a second.
```

## 2.11

```text
- Frame pacing panel: SIZE (Small, Normal, Large, XL) and SPOT on the
  Place tab. Its size is a share of the screen's height (12, 16, 21 or
  26%), so it looks the same on any resolution; never wider than 40% of
  the screen, and never so small its labels can't be read.
- Fixed: the frame time graph flickering in the vertical layout. Every
  half second FrameLens kept itself above the game by raising the panel,
  which put the panel's glass over the graph's own window until the next
  redraw. The small windows (graph, thread bars, stutter note, thread
  panel, frame pacing) now go back on top each time, and are shown before
  the panel so their spot is never empty for a moment.
- The glass blur on those small windows is set once, not on every redraw.
```

## 2.12

```text
- While gaming: SMALL FPS AND UTIL, after Small FPS only (quiet mode).
  Beside the FPS, ten thin GPU bars (10% each) and a CPU line under them
  with a mark for the busiest thread, together no taller than the FPS
  digits, with nothing behind. GPU bars: green fully GPU bound, amber
  when the CPU holds it back, blue when capped, cyan in between. CPU line:
  cyan, amber from 70%, red from 90%. Alerts still speak up beside it.
```

## 2.13

```text
- Small FPS and Util: the bars are fluid. The bar the level is in fills
  part way, and the GPU, CPU and busiest-thread levels glide to each new
  reading, 30 steps a second (only the small picture is drawn again).
- Fixed: the GPU bars stayed green with the frame rate capped. A capped
  GPU often runs slower to save power and fills most of the frame's time,
  so FrameLens read it as GPU bound. An even frame pace with time to spare
  now reads as capped (blue), and the bottleneck decides the colour first.
  The overlay's Bottleneck reading and History's GPU bound % benefit too.
- Small FPS only and Small FPS and Util always sit at the top right,
  15 px from the edges; an alert opens to their left.
- Place tab: Arrangement and the Frame pacing panel moved below the
  screen, so the right-hand column only says where the overlay goes.
```

## 2.14

```text
- The small FPS views sit 25 px from the right edge and 8 px from the top.
```

## 2.15

```text
Calculation fixes:
- Free space is in the units Windows Explorer uses (1024 x 1024 x 1024
  bytes a GB), so the two now agree; it read about 7% high before.
- With frame generation on, the 1% and 0.1% lows are of the frames shown
  (generated ones included), and now say so: "1% low shown" on the
  overlay and dashboard. History keeps the game's own frames.
- History's session page says its 1% low is the real frames' low,
  averaged over the session's minutes.
- The stutter detector keeps its running total in double precision, so
  it can't drift over hours of play.
```

## 2.16

```text
- Fixed: temperatures from HWiNFO64, GPU-Z or MSI Afterburner set to
  Fahrenheit were read as Celsius (a CPU at 49°C showed as 120°C, and
  readings over 150°F went missing). FrameLens now reads each app's unit
  and converts, so its readings stay in °C whatever those apps show.
```

## 2.17

```text
- The VRR range's top is never above the refresh rate the screen runs at
  now (a 240 Hz monitor set to 165 Hz showed "48 to 240 Hz").
- A short or broken monitor EDID in the registry can't close FrameLens
  at start any more.
```

## 2.18

```text
- Frame pacing panel: stutter tags name their cause clearly (LOADING,
  OTHER APP, VRAM, GPU SLOWING, CPU, UNKNOWN); "Another app busy" read
  as "ANOTHER" before.
- History: a game last played in an earlier year says the year too
  ("Dec 2025"), not just the month.
```

## 2.19

```text
- Game versions from Windows' list of installed apps (the one Settings >
  Apps shows), for games from other launchers (EA app, Ubisoft Connect,
  Battle.net, Riot, Rockstar) or their own installers: the entry whose
  folder holds the game's exe. Only used when the Steam, Epic, GOG or
  Xbox files don't give a version. Read only: nothing is changed.
```

## 2.20

```text
- Game tech: FrameLens now shows which upscalers and frame generation each
game ships (DLSS, DLSS Frame Generation, DLSS Ray Reconstruction, AMD FSR,
Intel XeSS) with their versions, as coloured chips on the Games tab and in a
new TECH IN THIS GAME card on each game's page.
- Found by looking for the libraries in the game's folder (nvngx_dlss.dll and
the like) and reading their version the way Explorer's Properties does.
Read only: nothing is written to the game's folder or to Windows, and the
game itself is never opened. Folders are looked through one at a time in
the background and remembered (tech.txt in FrameLens's own folder) until the
game's version changes.
- NVIDIA Reflex is added to a game's list once FrameLens has seen it in use.
While you play, the card marks frame generation and Reflex as ON NOW.
- The overlay's frame generation tag names whose it is when FrameLens can
tell: "DLSS FG 4x", "FSR FG 2x", "XeSS FG 2x", "AFMF 2x", or plain "FG 2x"
when it can't. The game's shipped libraries help decide.
```

## 2.21

```text
- Fixed: the frame generation tag showed plain "FG" on NVIDIA cards when the
game's libraries weren't found. On an NVIDIA card it now reads "DLSS FG"
unless the game only ships FSR's or XeSS's frame generation.
- Fixed: Unreal Engine games keep DLSS under Engine\Plugins, a level above the
game's exe folder, so they showed no tech. FrameLens now uses the game's
folder from the Games list, or climbs to the folder holding "Engine".
- A game's folder is checked again each session, so a wrong one is corrected.
```

## 2.22

```text
- Upscaler mode: FrameLens now reads which mode a game is set to (DLSS
Quality, Balanced, Performance, Ultra Performance, DLAA; FSR and XeSS too)
from the game's own settings file, the same as opening it in Notepad.
Files are opened for reading only and shared, so the game can still save;
nothing is written and the game is never opened.
- The overlay tag shows it before frame generation: "DLSS Q · FG 4x", or just
"DLSS B" with frame generation off. It follows a change in the game's menu
within a few seconds of the game saving. The Sensors tick is now TECH TAG.
- The game page's TECH IN THIS GAME card shows the mode badge, the size the
game renders at, dynamic resolution, Reflex and Ray Reconstruction as set
in the file, and which file it came from and when it was saved.
- How it names the mode, most sure first:
recipes for Silent Hill f, Gears of War: E-Day, Oblivion Remastered and
Alan Wake 2; words the game writes (Stalker 2, Star Wars Zero Company,
Exodus and others); the upscaler's own scale or render size (0.667 is
Quality). A bare number with no recipe is never named, and games that
don't save it (Ace Combat 8, Phantom Blade Zero) say "mode not shown".
```

## 2.23

```text
- Fixed: on some Windows builds the History page showed numbers with the
digits spread apart (6 2 1 . 4 7). Plain Bahnschrift can come out with
digits much wider than its letters at some sizes. FrameLens now checks each
size once and swaps such a font for Bahnschrift SemiBold, everywhere in the
settings window, not only History.
- History: each new session notes the upscaler mode the game's settings file
says ("DLSS Quality"). Where you haven't set a preset, it fills the preset
box (in green) on the session list and the session page, with a note that
it came from the game's settings file. A preset you set yourself always
comes first. The CSV export uses it too.
```

## 2.24

```text
- Game settings: each game's page has a FROM THE GAME'S SETTINGS FILE card:
upscaler and mode, the size it renders at, overall quality (Epic, High...),
frame limit, V-Sync, window mode, resolution (noted when it's below your
screen), HDR, low latency (Reflex, Anti-Lag 2, XeLL), ray tracing, path
tracing, Ray Reconstruction and the DLSS model where the game says.
- Why it's capped: when the bottleneck reads CAPPED and the frame rate sits at
the game's own limit or at your refresh rate with V-Sync on, it says so:
"CAPPED · GAME LIMIT 60" or "CAPPED · V-SYNC". Otherwise plain CAPPED.
- History: the preset box fills with quality and upscaler where you haven't
set one, for example "EPIC · DLSS QUALITY".
- More games understood: Hogwarts Legacy, Cyberpunk 2077 (UserSettings.json),
Crimson Desert (XML), Remedy's games in any folder (Alan Wake 2, Control
Resonant), and games keeping settings in Documents\My Games, Documents or
Saved Games. Limits with an on/off switch, "no limit" written as -1 or
1000, and targets that aren't limits are all handled.
- recipes.txt beside FrameLens's exe: a recipe there teaches FrameLens a game
it doesn't know yet, without a new version. FrameLens only reads it.
- Settings log (App settings, Backup and restore; off unless you switch it
on): notes the upscaler, frame generation and display lines found in a
game's settings file, beside what the frames showed, in a "settings log"
folder in FrameLens's own folder. REPORT A GAME opens a GitHub issue for you
to paste a game's log into, so a recipe can be written. Nothing is sent
unless you paste it yourself.
- A one-time note on the Games tab says FrameLens now reads games' settings
files, with MORE leading to the explanation in App settings.

WHAT FRAMELENS READS FROM GAMES' SETTINGS FILES (2.22 and later)
- To show your upscaler mode and display settings, FrameLens reads each game's
own settings files in AppData\Local, Documents\My Games, Documents and Saved
Games, plus a few known places (Remedy, CD Projekt Red, Pearl Abyss).
- They are read like Notepad: opened for reading and shared, never changed,
never locked, never sent anywhere. Files kept only in OneDrive's cloud are
skipped, so nothing is downloaded. Save files and logs are never read.
- The game itself is never opened: no injection, no memory reading, nothing
anti-cheat looks for.
- The settings log, when you switch it on, keeps only upscaler, frame
generation and display lines. Lines naming a user, account or install (an
Xbox number, an install ID, an e-mail) are left out before anything is
written, and paths start at AppData or Documents, without your user name.
```

## 2.25

```text
- Checked 2.24 again and fixed:
- The settings log now does all its work on its own thread, so switching it
  on can never hold up the overlay or the frame readings.
- Switching the settings log on gives each game a first entry within a few
  seconds, rather than waiting for the game to save a change.
- Paths in the log are shortened safely for user names with any letters.
- A settings file with an unusual last character can no longer close
  FrameLens.
- Searching Documents is limited to 300 folders, so a big folder that
  happens to share a game's name can't slow anything down.
- A folder only counts as a game's when its name is close to the game's
  (not just a short word inside a long one), so another app's settings
  can't be shown as a game's.
```

## 2.26

```text
- Games that keep all their settings in one long line of nested brackets,
saving each choice as StoredValue (Tales of Kenzera: ZAU, and others built
the same way), are now read: upscaler and mode ("DLSS_Quality"), frame
limiter (unless the frame rate is unlocked), V-Sync and the rest. The lists
of options beside each choice are never mistaken for the choice.
- The settings log skips long option lists, so its entries stay short.
- Checked again: every settings file sent so far reads as before.
```

## 2.27

```text
- Epic, Xbox and GOG games (and games only seen played) can now show a cover
picture and system requirements, looked up online:
1. first from the store the game came from, by its store number: Epic's own
   catalog copy on your PC (read only), GOG's public games service, or the
   Microsoft Store catalog;
2. then Steam's store, by the game's name.
An exact name is used straight away and labelled "matched by name". A close
name (an edition or subtitle) asks "Is this the game?" with YES, USE IT and
NO. NOT THIS GAME clears a wrong match for good and the letters tile returns.
- Only the game's name or store number is sent, never anything about you or
your PC. Each game is looked up once and kept in FrameLens's own folder. A
game not found is looked for again after a week; when offline, a little later.
- App settings, Backup: "Look up missing pictures and requirements online"
(on by default) and CLEAR LOOKED UP MATCHES. Pictures also need GAME
PICTURES set to PC + STEAM ONLINE.
- Nothing here touches any game: these are web lookups only.
```

## 2.28

```text
- Fixed: a game held at your refresh rate by V-Sync (or by Reflex just under
it) could show "CPU BOUND". Many games wait for the screen inside their own
CPU work, so the CPU looked busy while it was only waiting, and FrameLens
judged "steady" from when frames arrived (PresentMon sends them in batches).
It now judges from each frame's own time and shows CAPPED · V-SYNC,
CAPPED · V-SYNC (DRIVER), CAPPED · REFLEX 171 or CAPPED · GAME LIMIT 120.
- V-Sync is now worked out from what really happens, best first: frames above
the refresh rate (then it's off), NVIDIA Control Panel forcing it (read
only, through NVIDIA's own interface; can be switched off in App settings,
Backup), what the game asks Windows for on every frame (from PresentMon),
the frames held at the refresh rate, and last the game's settings file.
The game page shows "V-SYNC NOW" while the game runs, and G-Sync as likely
on when Reflex holds the game just under the refresh rate.
- Games' settings reading is a beta: BETA tags on the game page and in App
settings, a "Read games' settings files" switch (off: no game files are
read), and how many games' modes are read so far. When a mode can't be
read, its row is hidden and a REPORT A GAME button shows instead.
- Unity games: settings read from the game's own registry key (found from its
app.info file), read only. Names, saves and account values are never read.
- FrameLens looks once a day for a newer version on GitHub and shows a small
DOWNLOAD note when there is one. About page: switch it off, CHECK NOW, or
LATER to skip that version. Nothing is downloaded by itself.
- Online fallback: games installed from Steam but only seen played (like
Tales of Kenzera: ZAU) are matched from Steam's own files in their folder,
and a short name like "Zau" now finds "Tales of Kenzera: ZAU" as a close
match to confirm. Games 2.27 couldn't find are looked for again.
```

## 2.29

```text
- Fixed: CAPPED · V-SYNC showed in a game's menus but not in gameplay. In
gameplay the game's own pace wobbles even though V-Sync still shows a frame
every refresh, so 2.28's check for an even pace failed. Now a game whose
frame rate averages your refresh rate (or Reflex's point just under it) over
two seconds, and is almost never shown faster than one refresh, counts as
held there, even with lows a few frames lower (say 180 with 1% lows of 176).
When PresentMon gives how long each frame stayed on screen, that is used, as
it stays locked to the refresh with V-Sync.
- Held at the refresh rate now shows CAPPED even with the GPU close to full:
it can't go faster than the screen, so the cap is what limits it.
```

## 2.30

```text
- Sensors tab: the box beside each card's name is outlined in the maker's
colour for the GPU and CPU (NVIDIA green, Radeon red, Arc light blue, Ryzen
orange, Intel blue; these never change with the accent), and in the accent
for cards with no maker. The small bar in front of the name is gone.
- Frame generation: the frame time shows the time each frame is on screen,
then the time between the game's own frames: "5.6 · 22.2 ms" at 4x. In the
compact row, the overlay's FT line, at the end of the compact graph and in
the tall graph's figures. The graphs themselves are drawn as before.
- Shorter CAPPED reasons on the overlay (CAPPED · V-SYNC, · REFLEX 171,
· LIMIT 120), so the panel no longer widens for a moment and takes seconds
to shrink back. Where V-Sync comes from (the game, the driver, NVIDIA
Control Panel) is still on the game page. The bottleneck keeps one width.
- New accent colour: Blue jeans.
```

## 2.31

```text
- Fixed: the outline round the box beside each Sensors card's name showed a
thin gap on some sides when the settings window is drawn larger than its
design size (as on big screens, or with the Large window size). It is now
drawn solid and the same thickness on every side at any window size.
- Fixed: with frame generation on, the compact frame time graph showed the
frame time twice, and the extra figure took room from the graph. Now its
one figure beside the graph shows both: "5.6 · 16.7 ms".
- Fixed: CAPPED · V-SYNC left empty space beside it. The bottleneck now takes
just the room of what it says, so the panel hugs it when it changes.
```

## 2.32

```text
- Compact frame time graph: the figure beside the graph is stacked. With
frame generation, the time each frame is on screen sits over the time
between the game's own frames, with a thin line between, using the row's
height so the graph keeps more of its width. Without it, one figure,
a little bigger. The room it takes hugs the figures as they change.
- Compact mode with REAL ticked and frame generation on: the FPS reads
"150 | 50", the frames shown, a thin divider, then the game's own frames.
- Frame time figures follow the superscript units setting everywhere,
including the "6.9 · 27.8 ms" form.
```

## 2.33

```text
- Overlay boxes now follow their figures at once in every style and mode:
they grow the moment a figure needs more room and shrink back half a
second after it needs less (was up to 10 seconds). Ordinary changes
(5.4 to 5.9 ms, 132 to 138 FPS) never resize anything, as every digit is
measured as the widest; the half second only stops a value flicking
across a boundary (999 and 1000 FPS) from making the box twitch.
```

## 2.34

```text
- App settings has a new Game info page with everything FrameLens reads
about your games: games' settings files (beta) and the settings log,
NVIDIA Control Panel's V-Sync, game pictures and the online lookups for
Epic, Xbox and GOG games. Backup and restore is just backup again.
- Sensors: 1% and 0.1% lows sit indented under FPS, GPU busy and CPU busy
under Frame time. A reading's options and sub-readings only show while
it's ticked on, on every card; switching it off also takes them off the
overlay, and switching it back on brings back what you had ticked.
- Network (ping, jitter, lost packets) has its own card; System keeps RAM,
power and the time.
- Place tab: the frame time graph's panel (in Arrangement) and the thread
panel's direction and spot (its own card) moved here; their switches stay
in Sensors, which points to Place.
- History: the game list shows seven games; game pictures moved to Game
info, with a line at the foot of the list that opens it. The "community:
soon" badge is gone until that exists.
- Look tab: the overlay font note is shorter.
```

## 2.35

```text
- Sensors tab: the SSD card sits under CPU and the Cooling card under System
(Cooling has only three readings, so it fits below System's longer list).
```

## 2.36

```text
- Apply asks first: pressing Apply (to a game, to the profile shown, or
Replace with normal on the Games tab) opens a small pop-up that says which
games and which profiles it changes and what gets saved, with APPLY and
DON'T APPLY. Clicking outside it is a no.
- Fixed: the CPU's thread bars ("each thread") could come away from the
overlay and stay where it used to be after you moved it to another spot,
in vertical and horizontal.
- Glass bubble in compact: with REAL ticked it now shows "144 | 36" and the
frame generation tag, as the other compact styles do.
```

## 2.37

```text
- Fixed: turning on the CPU's thread bars ("each thread") also widened the
GPU's Util card, and it never shrank back. Readings with the same name in
different sections (Util, Temp, Power, Clock) shared the room kept for
their figures; each section now keeps its own, in every style.
```

## 2.38

```text
- Light and dark theme for the settings window and dashboard: Look tab,
Colour card, WINDOW THEME: DARK, LIGHT or FOLLOW WINDOWS (follows your
Windows light or dark mode, read only). Light is soft grey with white
cards and near-black text; buttons and ticks keep the accent's bright
colour, accent and value text get deeper shades so they read on white.
The title bar follows too. The overlay keeps its own styles, and game
pictures, the overlay preview and brand colours never change.
- Start with Windows (App settings, Overlay): FrameLens opens in the tray
when you sign in, with the overlay on and no settings window. It's a
shortcut in your own Startup folder, nothing in the registry; untick it
and the shortcut is deleted. If you move FrameLens, the shortcut follows
the next time you open it.
- Tidied: about 410 lines of code nothing used any more were removed (the
old frame time bar from before 1.48, two layout ideas that were switched
off, and seven settings that did nothing). Nothing looks or works
differently; old settings files still load.
```

## 2.39

```text
- Sharper small text in the settings window and dashboard:
- The window's text now uses ClearType smoothing (the overlay keeps its
  grey smoothing, which its see-through background needs).
- New font: Barlow, which ships with FrameLens, so the window looks the
  same on every PC. Body text is at a normal weight instead of
  Bahnschrift SemiLight, which turned thin at small sizes. FrameLens
  includes it as "Barlow FL", with arrows and triangles added for its
  buttons (details in fonts\OFL-Barlow.txt).
- App settings: "Backup and restore" no longer gets cut short in the list.
```

## 2.40

```text
- New overlay font: Barlow Semi Condensed for names and headings, Roboto
Mono for figures. Clearer at small sizes, the same width as before, so no
panel changes size, and it matches the settings window's Barlow. It's the
overlay's own font, used by Glass pill, List, Rings, Graph, No panel,
Light, Underline, Mini cards and Retro LCD's figures; styles with their
own fonts (Galaxy, Starship and the rest) look as they did. Anyone on the
old default moves to it once; a font you picked yourself stays, and
Chakra Petch is still in the Look tab's font list. Fonts are now saved by
name.
- Cooling: each motherboard fan shows on its own under the name HWiNFO
gives it (CPU, System 2, System 4...; a fan you renamed in HWiNFO keeps
your name), up to six, instead of "Radiator fans" and an averaged "Case
fans". Only fans that spin show: empty fan headers are left out, and a fan
FrameLens has seen spin stays listed at 0 RPM when it rests (zero-RPM
modes). The pump keeps its own reading. If you had the radiator or case
fans ticked, all your fans are ticked.
- The slow fan alert is now "CPU fan slow": it watches the fan HWiNFO calls
CPU (or, without one, the slowest fan that's spinning), so a case fan
resting in a zero-RPM mode doesn't raise a false alarm.
```

## 2.41

```text
- Fans: only fans that have been detected, named exactly as the tool that
reports them shows them. No more guessing:
- The separate Pump reading is gone. A pump HWiNFO lists (say "AIO Pump")
  shows as a fan under that name, like any other.
- Without HWiNFO, fans come from AIDA64 (with its shared memory on) or
  LibreHardwareMonitor (with its web server on), read only, each under
  that tool's names. The Sources page shows which one is in use.
- Two devices with the same fan name ("Fan #1" on the board and on a fan
  hub) each show, with the device's name beside it.
- Up to eight fans. Graphics card fans stay with the GPU, and fan headers
  that have never spun are left out.
- When nothing reports fans, the Cooling card stays empty and says which
  tools can.
- The slow fan alert ("A fan slow") watches the slowest fan that's spinning.
It no longer picks a fan by its name; a fan at 0 RPM may be resting on
purpose, so a stopped fan doesn't alert.
```

## 2.42

```text
- Checked over:
- Fixed: the Sensors tab's footer counted fan readings that hadn't been
  detected, so it said more readings needed HWiNFO64 than really did.
- The footer now says "HWiNFO64 doesn't report ... readings on this PC"
  when HWiNFO64 is running but doesn't have them, instead of asking you
  to run it.
- The slow fan alert only warns near a stall (below 150 RPM, critical
  below 80): it watches the slowest spinning fan, and quiet fans idle
  around 300 RPM. The old radiator fan limits no longer carry over.
- Safer reading of outside data: a settings log starting with an unusual
  character, a drive or Windows answering with more than asked for, and a
  process name outside its buffer can no longer close FrameLens.
- Removed unused code (an old helper kept only for a test) and three
  one-off debugging switches.
```

## 2.43

```text
- Simpler layout. The show/hide key is now set only on the Hotkeys page; the Overlay page names the key and links there.
- The Numbers page has gone: the units choice (normal or superscript) is now in the Look tab's Text and size card.
- The game profile ON/OFF switch sits beside the Apply button at the top, instead of in the Now playing bar.
- The Frame card on Sensors is titled "Frame timing" (the game's name shows once, in the Now playing bar).
- The Text edge row on the Look tab shows only for the No panel style, where it does something.
```

## 2.45

```text
- With the Glass background, the frosted blur now sits only behind the panel and the alert pop-ups. Before, a pop-up wider than the panel (a long game name, say) made the blur fill the empty space beside the panel too.
- The red stutter frame (the "whole overlay" flash) now goes round each panel and pop-up.
- App settings is shorter: ten sidebar pages down to eight, with every setting kept.
- "When it shows" joins While gaming and On the desktop, side by side. The peek key is named there and set on the Hotkeys page.
- "Games" joins Game detection and Game info: recognising the game, then reading about it.
- Sources lists only the tools that are running; the optional ones that aren't fold into one line, and so does the hardware changes list. Its sidebar tag says ALL OK, or what needs a look.
- The test switches used while building FrameLens are no longer inside the release app.
- Under the hood: the settings window and overlay code are split into smaller files. Nothing changes in how the app works.
```

## 2.46

```text
- Four new overlay styles, making 33.
- Forgeplate (Fun): worn bronze plate with clipped corners, a brushed grain, brass rivets, stencil headings and amber figures; a hazard stripe across the top when a reading in it is critical.
- A new Textiles group, each style drawn from one cloth tradition, with the pattern along the top and down the side and the readings on a plain dark plate:
  Kente (Ghana): woven gold, green, red and black.
  Adire (Nigeria): indigo with pale resist-dye rings and zigzags.
  Bogolan (Mali): mud brown with cream painted marks.
- All four work with Compact (a thin pattern band along the bottom), Mix by section, and the Glass, Clear and Solid backgrounds.
```

## 2.47

```text
- One-click updates. When a newer FrameLens is out, UPDATE NOW (in the header, or App settings, About) downloads it from FrameLens's own GitHub releases, checks it against the release's SHA-256 checksum file, and puts it in place; RESTART NOW starts it. Only FrameLens's own exe in its own folder changes; settings, history and profiles stay. A download that doesn't match its checksum is never used.
- Sensors: readings with options have one small button beside the name saying what's chosen ("GB + %", "AUTO", "HOTSPOT + 2 MORE"); click it for the choices. Versions of one reading share a row: GPU temperatures, GPU power, GPU clocks, CPU utilisation (with busiest thread and clock), RAM (with temperature, read and write) and SSD speed. Thread panel, frame pacing panel, free space and CPU power draw keep their own rows.
- Sensors: every ticked reading shows its figures in labelled cells that hug them, beside the name when they fit, otherwise in a strip underneath.
- Sensors: a card where nothing works on this PC (and nothing is ticked) folds to its title, with "show" to open it anyway.
- Window theme moved to App settings, About ("This window").
- Look: only the styles that can't go compact are marked (1 LINE), instead of a C on nearly every tile.
- Place: Distance from the edge and Fine nudge are one Fine position card, with a reset for the nudge; the thread and frame pacing panels fold to one line while they're off.
- Dashboard is now the last tab.
- Games: Your normal settings is one slim row.
- Benchmark bars: measures sit in four groups (FPS, Smoothness, Power, Heat).
```

## 2.48

```text
- Side by side and not compact, every panel in the row is now the same height, in every style: the tallest sets it and the others grow to match, their contents in the middle. Tops and bottoms line up.
- The frame time graph's panel fits that height instead of being taller than the rest. Its figures (FT, the frame time and the max) stay on the line above the graph; the graph takes the rest, never less than a readable height, and its scale drops the middle number when there isn't room for three.
```

## 2.49

```text
- Glass: each panel and pop-up now has its own frosted pane, exactly its size and shape, just behind it. Nothing frosts the gaps between panels or the space under a shorter one. Glass on or off just shows or hides the panes, so switching Glass, Clear and Solid no longer flickers. If Windows ever won't keep a pane under its panel, FrameLens goes back to frosting the panel's window.
- Frame time graph: no more hole in the panel under the moving line. The panel keeps its own picture and the line is drawn over it, so a moment out of step can't flash. The overlay's windows are put back in order all at once (the panel never covers the graph for a moment), and the graph and thread bars no longer get their own blur.
- Horizontal is now always the slim line; the Compact button is gone. Vertical stays as it was. Glass pill keeps its own pill.
- Look: Names (horizontal): Above (the default, a small name over each figure), Before, Where needed (only figures that could be confused) or Off.
- Rings and Graph styles removed: Rings moves to Underline, Graph to List.
- Segments: readings with a top (use, temperatures, VRAM, RAM, power, fan, battery) can show ten slim segments after the figure, in the reading's alert colours (pick it in the reading's list on Sensors). In Underline they replace the thin bar.
- Sensors: rows no longer jump between beside and underneath, and buttons no longer change length, as figures change.
- Sensors: the frame pacing panel's length (1, 2 or 5 minutes) is picked from its button, so ticking it doesn't make the boxes grow.
- Sensors: the Network card is gone; Ping sits in System. Jitter and lost packets are no longer offered.
```

## 2.50

```text
- Sensors: every reading is now a tile, and the tile is its tick: click it to turn it on (outlined in the accent) or off (grey, its figure still shown dimmed). Each tile holds the reading's name, its live figure and, when it needs a tool, what it needs.
- Its options sit in a strip at the tile's foot, each its own click (Tag and Real on FPS, Number and Graph on frame time, GB and % on VRAM and RAM, Number and Segments on readings with a top). A choice of more than two (latency source, ping target) is one cell that steps to the next; anything that doesn't fit is behind a small arrow.
- Grouped readings (GPU temperatures, clocks, power, CPU, RAM, SSD speed) are now a tile each. The CPU clock's Fastest and Avg sit on its own tile; your PC's idle watts sit on System power's tile.
- Tiles are as wide as what they hold and don't change size as figures change.
```

## 2.51

```text
- Segments removed: no more ten bars after figures in the overlay, and no Number or Segments choice on the Sensors tiles (a reading with no other options has no strip at its foot). Underline keeps its thin bar under each figure. The bars in Small FPS and Util stay.
- Sensors: the boxes no longer move up and down as figures get longer or shorter. A tile only ever grows to fit its longest figure (and keeps a note's line once it has shown one), so the tiles never reflow.
```

## 2.52

```text
- Sensors: no more notes under figures ("needs HWiNFO64..."). A reading this PC doesn't give shows NA; which tool it needs is on App settings, Sources. Every tile is now as wide as its name or its figure, whichever is longer.
- Sensors: shorter names on the long tiles: RAM TEMP, CABLE V, BUSIEST, FRAME PACING, ANIM ERROR, FRAMELENS.
```

## 2.53

```text
- Sensors tiles: names, figures and option cells are a size bigger (GB, %, AUTO and the rest are easier to read).
- Every tile keeps room for the biggest figure its reading can show from the start (1000 FPS, 10.2 GB, 1000 ms, 1000 W, 10.0 GB/s, 4-digit clocks), so no box grows or moves later.
- Readings that can show one form or both (RAM and VRAM in GB and %, CPU clock fastest and average, FrameLens MB and CPU %, animation error real and average) keep room for both, so picking one doesn't change the box.
- CPU Utilisation always shows its % on Sensors; THREADS only changes the overlay.
```

## 2.54

```text
- Sensors layout: Frame, then GPU over Cooling, then CPU over SSD, then System. Cooling and SSD sit at the bottom, only as tall as their readings need (their tops on one line); GPU and CPU get the room above.
- Bottleneck: why it's capped (V-SYNC, V-SYNC (DRIVER), REFLEX, GAME LIMIT) sits on a small line under CAPPED, with room always kept for it, so the box no longer grows when it shows.
```

## 2.55

```text
- Tidy up: the drawing code for removed styles (Rings, Bars, Graph, Glass compact) and the helpers only they used are gone.
- Small writing is a little bigger across the whole window: the smallest sizes grow most, 12 and up stay as they are.
- Games: the list is bigger and easier to read (titles, details, tech tags, dates, play time, profile and OPEN).
- Look: the style tiles open on ALL; pick a group to narrow it down.
```

## 2.56

```text
- App settings: the sidebar stays put; only the page beside it scrolls.
- App settings, Games: apps that never count as the game and apps that have drawn frames sit side by side, each a tall list, so more of both show at once.
```
