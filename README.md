<div align="center">

<img src="brand/icon/legacy-512.png" width="96" height="96" alt="">

# PhonePad

![GitHub Release](https://img.shields.io/github/v/release/MNBLabs/phonepad)
![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/MNBLabs/phonepad/total)
![GitHub License](https://img.shields.io/github/license/MNBLabs/phonepad)

**No controller? Use your phone.**

Turns an Android phone into a wireless Xbox-compatible controller for Windows,
over ordinary Wi-Fi, or over the phone's own hotspot or USB tethering when there
is no router. No Bluetooth. Nothing to buy.

[Download](https://github.com/MNBLabs/phonepad/releases/latest) ·
[Play](https://phonepad.dynshift.com/play/) ·
[Setup guide](https://phonepad.dynshift.com/setup/) ·
[Troubleshooting](https://phonepad.dynshift.com/troubleshooting/)

</div>

---

**Hold it like a wheel and it steers.** Two phones make two players. And the
whole controller can be rearranged from the PC while you hold it.

Windows sees a real Xbox 360 pad on an XInput slot, so anything that takes a
controller takes this: Steam, Game Pass, emulators, browser games, and **Xbox
Cloud Gaming**.

Measured on the development hardware — a Galaxy S24 Ultra and a Windows 11 PC on
the same home Wi-Fi:

| | |
|---|---|
| Round trip, phone → PC → phone | **4.9–8.0 ms**, typically ~5.2 ms |
| Packet rate | 249/sec |
| Packet loss | 0.0% across 42,805 consecutive packets |
| Jitter | 0.1–0.6 ms |

Those are real numbers from [`docs/benchmarks.md`](docs/benchmarks.md), not
targets.

## Setting it up

### 1. On the PC

Install the [ViGEmBus driver](https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0)
once — it is what lets a program create a virtual controller Windows can see.

Then run **`PhonePad-Companion.exe`** from the
[latest release](https://github.com/MNBLabs/phonepad/releases/latest). It is
self-contained: no .NET, no installer. Windows will ask to allow it through the
firewall — say yes for **private networks**. If Windows ever blocks PhonePad on a
network this PC is on, the companion says so under **Windows is blocking
PhonePad** and offers the fix.

You should see **Waiting for your phone**, and a six-digit pairing code.

### 2. On the phone

Install **`PhonePad-arm64.apk`** from the same release. Android will ask you to
allow installing from an unknown source; that is normal for an app not
distributed through the Play Store.

Open it. Your PC appears within a second or two. Tap it, type the six digits, and
you are on the controller.

After that first pairing, opening the app and tapping your PC connects straight
through — no code, no IP addresses.

### No Wi-Fi router? Use the phone's hotspot

Turn on the phone's **hotspot** and connect the PC to it, or plug the phone in
and turn on **USB tethering**. PhonePad finds the PC over either.

Windows treats any network it has not seen before as public and blocks phones
from reaching PhonePad there. The first time, the companion shows the network
under **Windows is blocking PhonePad** with a **Make private** button: it marks
that one network private, which is Windows' own way of saying "I trust this
network", and needs one administrator prompt. A Wi-Fi hotspot is remembered
after that. With USB tethering, many phones present a new network identity each
time tethering starts, so Windows may ask again.

PhonePad never opens its ports on public networks in general. That would include
every café, hotel and airport Wi-Fi the PC ever joins.

### 3. Check Windows sees it

Run `joy.cpl`. "Xbox 360 Controller for Windows" should be listed, and its
buttons and axes should light up as you touch the phone.

## Xbox Cloud Gaming

It works, with one thing to know.

**Launch the game first, then hold the XBOX button on the phone for a second.**

This is not a workaround for a bug. A cloud gaming client binds a controller to a
streaming session at the moment it observes one *arrive*. A pad that already
existed when the stream started produces no arrival event, so the session ends up
with no controller bound — even though the client can read the pad perfectly
well. The giveaway is very specific: **the Xbox app's own menus and the Guide
button respond, but the game itself ignores everything.**

Holding XBOX unplugs the virtual pad and plugs it back in, which produces a real
arrival event without disturbing your connection.

The companion can also do this for you — tick **"Do this automatically when a
cloud game starts"**. It is off by default because it works by noticing which
programs are running, which is a guess, and a wrong guess unplugs a controller
somebody may be using.

## Customising the controller

Nothing about the on-screen pad is hardcoded. **On the PC**, open the companion's
**Layouts** tab while the controller is open on the phone: it shows that phone's
controller and every layout on it. Drag things about with the mouse and the phone
follows; **Save on the phone** keeps it. You can also export a layout to a
`.phonepad` file, or add one somebody shared.

**On the phone**, **Layouts → Edit** gives you drag to
move, resize, rotate, opacity, shape, label, show/hide, duplicate, delete,
snap-to-grid and undo, plus per-control tuning.

Each layout stores a separate arrangement for **landscape and portrait** and
switches automatically when you rotate. Six presets ship:

- **Standard** — a normal pad
- **Racing** — larger left stick, finer steering near centre, taller analogue
  triggers, no D-pad
- **Wheel** — tilt steering on, with large pedals under both thumbs
- **Arcade** — tilt to steer, hold LB and turn the phone to aim, fire with RT
- **Precision** — smaller, quicker right stick for aiming
- **Southpaw** — sticks and D-pad swapped

### Steering and aiming by moving the phone

Each layout has a **Motion** setting, in the pause menu, the editor and the
companion:

- **Steering** — tilt the phone like a wheel to move the left stick. It works
  upright or nearly flat, whichever way round the phone is. Set how far is full
  lock. If it pulls to one side, hold the phone the way you play and press and hold
  **Tilt** at the top of the controller: that is straight ahead from then on.
- **Aim** — turn the phone to move the right stick, on top of your thumb. It can
  listen all the time, or only while you hold LB, LT or the stick, so you can turn
  the phone back without the view following.
- **Both** — tilt steers; hold LB and turning the phone aims instead, until you
  let go.

A tilted phone is a held stick, which scrolls through menus. Tap **Tilt** at the
top of the controller to pause it. Aim needs a gyroscope; steering does not.

### About the sticks

A physical stick needs an inner deadzone, because it has spring slop and sensor
drift to hide. A touchscreen has neither — your thumb is exactly where you put it
— and the game at the far end is already applying a deadzone of its own on the
same assumption.

PhonePad used to add one on top of that. The result was that roughly a quarter of
your thumb's travel did nothing at all, and then the response arrived all at
once. Steering felt like it was stuck, and then snapped.

It now does the opposite: the moment your thumb leaves centre, the output starts
just past the game's own dead band, and the rest of your travel is spent on the
range the game actually responds to. The before-and-after curves are in
[`docs/benchmarks.md`](docs/benchmarks.md).

If a game still feels twitchy or numb, the amount of compensation is adjustable
per control in the layout editor.

## Two players

Connect a second phone the same way as the first: **Pair a phone** on the PC, then
tap the PC on the phone. Each phone is its own controller, with its own layout,
and player 2's phone says so. If one phone drops out, its buttons are released and
the other player notices nothing. Two is the limit for now.

## Does everything work?

The companion's **Test** tab lights up each control as you press it and ticks it
off, tilt and rumble included, and says whether Windows is reporting the same thing
to games. If it is, and a game still ignores the controller, the problem is in the
game: see [Xbox Cloud Gaming](#xbox-cloud-gaming) or
[troubleshooting](https://phonepad.dynshift.com/troubleshooting/).

## Try it on something

[**One Bar Left**](https://phonepad.dynshift.com/play/) is a free retro game for
finding out whether a controller works by enjoying it: hotwire a van, drive it over
a bridge in the wind, swing across the rooftops by tilting in time with the rope,
and shoot down what is jamming the signal. It runs in the browser, reads the pad
through Windows like any other game, and takes a keyboard too. Choose the **Arcade**
layout for it. The source is in [`site/src/game`](site/src/game).

## How it works

```
Touch  ->  TouchRouter  ->  ControllerState  ->  UDP (40 bytes)
                                                      |
                                                   Wi-Fi
                                                      v
                              pp-core  ->  verify  ->  ViGEmBus  ->  XInput
```

- **Binary UDP, 40 bytes, up to 250 Hz** — about 10 KB/s.
- **Send on change plus an unconditional repeat**, so a lost packet self-heals in
  a few milliseconds without retransmission. That is why this is UDP: a resent
  *stale* input would be worse than a dropped one.
- **X25519 pairing** authenticated by the six-digit code, with each side
  committing to its proof before the other reveals one, so the code cannot be
  guessed offline and every wrong attempt retires it. Every packet carries a
  truncated HMAC plus a replay-window check. Nothing else on your network can
  inject controller input. See [SECURITY.md](SECURITY.md).
- **Watchdog**: no valid packet for 120 ms and every control snaps back to
  neutral; 2 s and the session is dropped. Measured on real hardware — killing
  the app mid-button-press released it in 131 ms.
- **The controller never leaves your network.** No account, no server, no
  telemetry. The phone's setup screens carry one ad strip and the companion one
  sponsor strip; exactly what those contact is in the
  [privacy policy](https://phonepad.dynshift.com/privacy/).

Full reasoning, including why ViGEmBus was chosen over VHF, GameInput and vJoy,
is in [`docs/ADR-001-architecture.md`](docs/ADR-001-architecture.md).

## Building from source

```powershell
cd companion
cargo test --workspace          # 138 tests
cargo build --release --workspace

cd ..\phone
flutter test                    # 146 tests
flutter build apk --release --target-platform android-arm64
```

A build from source carries no ads: the ad strip shows PhonePad's own placement
and the ad SDK is never started. Ads need an AdMob unit at build time
(`--dart-define=PHONEPAD_ADMOB_BANNER_ID=…`, plus `PHONEPAD_ADMOB_APP_ID` in the
environment for Gradle).

Release signing uses `phone/android/key.properties`, which is gitignored along
with the keystore. Without it the release build still compiles but is signed with
the debug key and logs a warning — deliberately not something you could
distribute by accident.

[`docs/engineering.md`](docs/engineering.md) has the architecture notes, the
invariants worth knowing, and the pitfalls already paid for.
[`docs/design.md`](docs/design.md) has the visual identity.

## Known limitations

- **A phone has one motor where a pad has two.** Game rumble reaches the phone,
  but strong and weak are combined into a single vibration.
- **Two phones at most.** XInput has room for four; two is what has been tested.
  See [`docs/ADR-002-multiplayer.md`](docs/ADR-002-multiplayer.md).
- **The companion is not code-signed.** SmartScreen warns about it, and a PC with
  Smart App Control on will not run it at all.
- **ViGEmBus is end-of-life** (archived 2023). It works well and is what Parsec
  and DS4Windows use, but the backend sits behind a trait so a successor can
  replace it without touching anything else.

## Contributing

Bug reports and small fixes are the most useful things you can send. See
[CONTRIBUTING.md](CONTRIBUTING.md) — note that this repository is the *released*
source and merged changes are copied back into the working tree, and that commits
need a `-s` sign-off.

## Licence

[GPL-3.0-or-later](LICENSE). PhonePad is free software and stays that way: if you
distribute a modified version, you have to share the source.

The wire protocol under [`protocol/`](protocol/) is Apache-2.0 instead, so anyone
can write a compatible client or companion without their work becoming subject to
the GPL.

"PhonePad" and "DynShift" are trademarks and are not covered by either licence —
fork the code freely, but give your fork its own name. See
[TRADEMARK.md](TRADEMARK.md).

## Supporting it

PhonePad is free and open source, and the controller is not going behind a
paywall: hotspot and USB tethering included. It is paid for by one ad strip on
the phone's setup screens (never on the controller) and one sponsor strip in the
companion. If it saved you buying a controller, you can also support development
directly:

- [**GitHub Sponsors**](https://github.com/sponsors/MNBLabs) — if you already
  use GitHub and want to support open-source development directly through it
- [**Ko-fi**](https://ko-fi.com/nishanbhuinya) — a simple external option that
  takes PayPal and the other payment methods available to you

Neither unlocks anything. Details on the
[support page](https://phonepad.dynshift.com/support/).

## Who makes it

PhonePad is created and maintained by [Nishan Bhuinya](https://github.com/nishanbhuinya)
([@nishanbhuinya](https://www.instagram.com/nishanbhuinya/)) and published under
[DynShift](https://dynshift.com) ([@dynshift](https://www.instagram.com/dynshift/))
through the MNBLabs account. See [AUTHORS.md](AUTHORS.md).

---

<div align="center">
<sub>PhonePad by <b>DynShift</b> · not affiliated with Microsoft</sub>
</div>
