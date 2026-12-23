# Parked: screen recording

`record.rs` is the screen recording, instant replay and video benchmark code from versions 1.84 and 1.85. It was taken out in 1.86 because it cut game FPS too much (about 100 down to 67) where Windows' Game Bar recorder costs 1 to 3 FPS. It isn't part of the build. The plan for coming back to it: Windows Graphics Capture, with every picture kept on the graphics card all the way to the encoder.
