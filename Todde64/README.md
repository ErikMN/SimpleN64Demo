# Todde64: Laser Chase

A small arcade game project for the Nintendo 64 using NuSystem.
The aim is to chase a laser dot around a 3D kitchen as Todde the cat.

Press Start to begin a 30-second round.
Move Todde with the analog stick or D-pad and catch the laser dot to earn 100 points.
Collect the golden fish treat for 200 bonus points when it appears during the round.
Press C-Up to cycle through far, medium and close camera views.
The medium and close views follow Todde, and the medium view is selected by default.
Press Start during a round to open the pause menu.
Use the D-pad or analog stick to select Resume, How to play or Quit, then press A to confirm.
How to play shows the controls and objectives while the round is paused.
Press B to return to the pause menu or Start to resume directly.
Quit returns to the title screen.
Press Start again after the round ends to play another round.
The best completed round is remembered until the game is restarted.

## Build and run

Build from the repository root using the exported Linux toolchain:

```bash
make build-todde64
```

Or build in a container on Linux or macOS:

```bash
make docker-build-todde64
```

See the [main README](../README.md#build-your-first-rom) for toolchain setup.

Open `Todde64/Todde64.n64` in an emulator.
On Linux, use the included Gopher64 emulator:

```bash
source tools/init_n64_env.sh
make -C Todde64 run
```
