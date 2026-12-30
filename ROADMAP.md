# Roadmap

No dates. This is a side project, and dates on a side project are fiction.

Things are listed in roughly the order they are likely to happen, and something
being absent is not a rejection — open a discussion.

## Next

- **A signed companion.** Windows warns about it on first run, and Smart App
  Control blocks it outright (#7). Both stop with a signature.
- **More than two players.** Two phones play at once since 1.2; XInput has room
  for four. The limit is one constant, and it moves once four real phones have
  been tried. See [`docs/ADR-002-multiplayer.md`](docs/ADR-002-multiplayer.md).
- **Per-game tuning profiles.** The right amount of deadzone compensation
  depends on the game, and nothing on the PC can measure it. A short calibration
  — ramp the output until the game just starts responding — plus a way to save
  the result per game.
- **Buttons that hold and repeat.** Tap once to keep a button down, for sprint
  or crouch, and hold to repeat it. Still plain data in a layout, not macros.
- **Volume keys as bumpers.** The one pair of real buttons every phone has.

## Later

- **Raw motion for emulators**, over the protocol Cemu and Dolphin
  already read, so motion games get the phone's own sensors.
- **Pairing by QR code**, the phone's battery shown on the PC, a tray icon, and
  a touchpad mode that moves the mouse.
- **Translations**, and listings where people look for apps: the Play Store, the
  Microsoft Store and winget.
- **A successor to ViGEmBus.** It is archived and works well, and the backend
  already sits behind a trait so replacing it touches one file.

## Not planned

- **An account system, or any server.** The controller talks to your PC over
  your own network and nothing else, and there is no account to make. That is a
  feature. (The ad and sponsor strips on the setup screens are the only things
  that reach the internet; the privacy policy says exactly what they send.)
- **Putting the controller behind a paywall.** The free app is the product. If
  paid extras ever appear they will be additions, such as themes for the
  on-screen controller, not a tax on what already works. Tilt steering, gyro
  aim, editing from the PC and playing with a second phone are free and stay
  free. Connecting matters most of all:
  hotspot and USB tethering are free, and will stay free, because a controller
  that cannot reach the PC is not a controller.
- **iOS.** Not for lack of interest; there is no way to ship this on iOS that
  works as well, and doing it badly is worse than not doing it.
