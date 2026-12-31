# Engineering notes

The architecture, the invariants worth knowing, and the things that have
already bitten someone. Read this before changing anything in `phone/lib/ui`,
`companion/crates/pp-core` or `protocol/`.

## Layout

```
phone/       Flutter app (its own android/ inside, Kotlin for the platform channel)
companion/   Rust workspace, Windows only
protocol/    Wire spec + vectors.json, the fixture both codecs are tested against
site/        Astro static site, deployed to GitHub Pages
brand/       The mark, the icon layers and the fonts; see docs/design.md
tools/       Measurement scripts and the release sync
docs/        Design, ADR, benchmarks, acceptance checklist
```

Crates: `pp-protocol` (codec, MAC, pairing, replay, no I/O), `pp-core` (sockets,
sessions, watchdog, backends, no UI), `pp-companion` (the egui window),
`pp-fakephone` and `pp-vigem-probe` (test harnesses). `pp-fakephone --player 2`
is a second phone, and `--library` gives it layouts to describe.

## Commands

```powershell
cd companion
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo build --release --workspace

cd ..\phone
flutter test
dart analyze
flutter build apk --release --target-platform android-arm64

# Regenerating the shared vectors. Note the cwd: the path is relative.
cd companion
cargo run -p pp-protocol --example gen_vectors > ..\protocol\vectors.json
```

CI runs clippy with `-D warnings` on a newer toolchain than most machines
have. Run that exact command locally before pushing; plain `cargo clippy`
passes things CI rejects.

## The device

A phone reachable over both USB and Wi-Fi debugging shows up as two adb
transports, and a bare `adb shell` fails with "more than one device". Use
`-s <serial>`; `adb devices -l` is the source of truth and the Wi-Fi address
changes with the DHCP lease.

`sendevent` is blocked by SELinux on Samsung devices, so synthetic multi-touch
is not possible: `adb shell input` is single-pointer only, and multi-touch has
to be tested with `flutter test` (see `phone/test/controller_surface_test.dart`)
or by hand. `getevent -lt /dev/input/eventN` reads the real touchscreen, which
is how a reported touch bug gets confirmed rather than guessed at.

## Invariants

**Protocol.** Never emit `i16::MIN` for an axis: it has no positive
counterpart and breaks symmetric scaling, and the decoder rejects it. The MAC
covers a specific byte range per packet type; changing a field's position
changes what is authenticated. Input and control messages have **separate**
sequence counters, so neither stream can invalidate the other's replay state.
`protocol/vectors.json` is generated from fixed keys and is byte-stable; if it
changes, both codecs must change with it, and CI checks that it is not stale.

**Pairing.** No message may let a peer test a guess at the code offline: each
side commits before the other reveals, the PC retires the code on every reveal,
and the phone reveals last. Do not "simplify" PAIR_RESP back to carrying the
proof; that is exactly the 1.0.0 vulnerability, and the loopback tests that play
the attacker will fail. There is no v1 fallback, on purpose.

**Touch.** `TouchRouter` rebuilds the whole controller state from the set of
live pointers on every event. It never toggles incrementally. That is what makes
a stuck button structurally impossible, and it is worth preserving.

A dropped connection must **not** clear the pointer map. The fingers are still
on the glass; forgetting them leaves them dead until they are lifted. Nothing is
sent while disconnected and the PC watchdog releases within 120 ms, so nothing
can stick.

**Stick maths.** Exact neutral must return exactly zero *before* the
anti-deadzone floor is applied. Applying the floor unconditionally makes every
game read the pad as permanently deflected. There is a test for this; do not
delete it.

**The input thread must not sleep, or wait for Windows.** It drains the socket
and ticks the watchdog for every player. Re-attach needs a 400 ms gap in the
pad, and that gap is a deadline the loop honours, not a `thread::sleep`.
Plugging a pad in takes as long as Windows likes, so a thread of its own does
it; layout documents are only copied here and are parsed elsewhere.

**Everything the watchdog guarantees is per player.** One phone dying releases
its own controls within 120 ms and nobody else's. The test for it keeps the
other phone sending throughout, because a watchdog that ran only when the
socket was idle would pass without that.

**Motion is an input to the state, never an addition to it.** Tilt goes through
the same rebuild as fingers. Whatever stops it (pausing, backgrounding, losing
the PC, a sensor that goes quiet for 100 ms) clears it, and the next rebuild
does not have it. A tilted phone is a held stick; it must not outlive the
reading that caused it.

**The phone owns its layouts.** The companion edits a draft, and shows what the
phone says it has. Everything it sends is sanitised on arrival like a file from
a stranger. See `docs/ADR-003-layouts-on-the-pc.md`.

**The companion window is a reader.** It never sits in the input path. If the UI
froze completely the controller would keep working. Keep it that way.

**Identity.** `docs/design.md` is the source of truth for colour, type and
shape. The same values live in `phone/lib/ui/theme.dart`,
`companion/crates/pp-companion/src/brand.rs` and `site/src/styles/global.css`
by hand; when one changes, all three change. The mark is never redrawn: the
path data in `brand/mark.svg` is embedded verbatim in each. The controller is
drawn twice too: `controller_painter.dart` on the phone and `pad.rs` in the
companion, which has to look like the phone.

## Running the tests on Windows

`cargo test --workspace` runs `pp-core/tests/loopback.rs`, which binds real UDP
sockets. Windows Firewall prompts the first time each freshly built test binary
does that, so it reappears after most code changes.

**Decline it.** Windows Firewall does not filter loopback, so the tests pass
either way, and allowing it adds a rule for a throwaway binary that will never
be run again.

## Pitfalls already paid for

- Windows rounds `SO_RCVTIMEO` up to the ~15.6 ms scheduler tick, which caps a
  blocking sender at ~65 Hz however fast you ask it to go. `pp-fakephone` uses a
  non-blocking socket and `yield_now` because of this.
- Never wait for a datagram with `SO_RCVTIMEO`. On Windows a receive that times
  out can take an arriving datagram with it: 24 of 35,000 short exchanges on a
  busy PC, once for two seconds on end, against none in 84,000 waiting any other
  way. Players saw "The PC did not answer" now and then. `pp-core/src/listen.rs`
  waits with `WSAPoll` instead. It was first put down to ordinary packet loss
  and papered over with retries, until a test went unanswered five times running
  and that stopped being believable.
- A rate published on a periodic tick and divided by an assumed exactly-one
  second reads high; divide by the elapsed window.
- Re-measuring RTT against a *stale* echo makes it climb forever once sending
  stops.
- `XInputGetState` masks the Guide button. Only `XInputGetStateEx`
  (xinput1_4.dll, ordinal 100) reports it.
- Rumble is a driver *notification*, not a pollable value. It needs the
  `unstable_xtarget_notification` feature on `vigem-client`.
- egui applies no OpenType features and its bundled font has no U+25CF. The
  companion's UI fonts have tabular figures baked into the cmap for that
  reason, and bullets are painted circles.
- The default `flutter_test` surface is 800x600. A widget wider than that has
  its right-hand side off-screen and never hit-tested, which reads as a
  multi-touch failure that is really a viewport.
- Discovery has to probe every local link, not `activeNetwork`. When the phone
  is the hotspot or shares its data over USB, the PC is on a tethering
  interface that is never the default network, and `255.255.255.255` follows
  the default network out over mobile data. Carriers hand out private 10.x
  addresses, so cellular has to be excluded by transport, not by address.
- On Android 17 (S24 Ultra), when USB tethering was torn down and re-created
  mid-session, the app's existing UDP socket kept *sending* but never received
  another datagram, while a newly bound one worked at once. The reconnect loop
  rebinds from its second attempt for that reason.
- Windows identifies a wired network by its gateway's MAC. Phones that
  randomise the USB tethering MAC (the S24 does, every session) show up as a
  new public "Network N" each time, so "make it private" does not stick for USB
  tethering the way it does for a Wi-Fi hotspot.
- Answering Windows' first-run firewall prompt with only "Private" ticked
  writes a **block** rule for public networks, and block rules win over allow
  rules, so no extra allow rule (even one scoped to an adapter) gets PhonePad
  through on a public network. Only changing the network's category does.
- `Get-NetConnectionProfile` and the other `root\StandardCimv2` cmdlets fail
  with "Invalid namespace" on some machines, including the development PC.
  Network List Manager and the firewall policy are read through COM instead.
- Samsung's gesture navigation reports a **zero** navigation-bar inset and
  draws its hint over the app, so `SafeArea` alone puts a bottom strip on the
  home-swipe zone. The ad strip also clears `systemGestureInsets.bottom`.
- The release workflow's AdMob ids are repository variables; a build without
  them has no ad unit and never starts the ad SDK (the SDK no longer
  auto-initialises from a content provider, which was checked in the merged
  manifest).
- Samsung's launcher does not parallax adaptive icons, but others do: the icon's
  foreground layer is the whole designed tile and the background is only its
  edge continued outward, so any parallax reveals more field rather than a
  seam.

- An acknowledgement that says only "everything up to N" is not enough. The
  first layout transfer resent the whole window, and with one packet in three
  lost in a regular pattern it dropped the same part every time and never
  finished. The test that sweeps every regular loss pattern found it.
- egui draws an outline thinner than a pixel with bright specks along its
  curves, and a slider's trailing fill runs past its rail when corners are
  fully rounded. `pad.rs` keeps lines above a pixel and fades them instead.
- A tilt of zero is not how anyone holds a phone. The S24 lying on a table reads 3
  degrees because of its camera bump, and hands sat 5 to 9 off. Steering eases into
  the anti-deadzone over a few degrees where a thumb gets it at once.
- `Display.getRotation()` has to be read with each motion sample. Turning the
  phone from one landscape to the other is not a configuration change, so
  nothing announces it.
- One datagram is not a request. Asking for a session once meant that a single
  loss on the Wi-Fi was reported as "The PC did not answer". Anything that waits for a reply repeats itself, and the other side
  has to recognise the repeat.
- Do not run two copies of the loopback suite at once. On Windows a socket bound
  to 127.0.0.1 takes datagrams from one bound to 0.0.0.0 on the same port, so one
  suite's search for a free port steals the other's packets.
- A Wi-Fi broadcast is never retransmitted. One discovery probe per search
  meant one lost packet read as "No PC found"; there are three now.

## Conventions

Comments explain **why**. A comment that restates the line below it is noise; a
comment that records the failure which motivated the code is the most valuable
thing in the file. Several here name a specific bug; keep that habit.

Commits: a subject line that says what changed, then prose explaining why, in
paragraphs. No trailers.
