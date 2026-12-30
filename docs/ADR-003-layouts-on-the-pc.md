# ADR-003 — Editing the phone's layouts from the PC

**Status:** Implemented in 1.2 · **Date:** 2026-12-30

## Context

The layout editor is on the phone, where the controls being moved are under the thumbs
moving them. People asked to do it from the PC: bigger, with a mouse, while holding the
phone to feel the result.

## Decision

**The phone owns the layouts and the PC edits a draft.** The phone describes its whole
library to the companion; the companion asks for changes; the phone checks, applies and
describes itself again. The PC keeps no copy of its own that could disagree.

**Edits are live, and kept only by Save.** Each change is sent as a *preview* that the
controller shows and does not store. That is the point of having the phone in hand: a
position can be tried before it is chosen. Leaving, reverting or disconnecting loses nothing
the player had.

**It travels over the session that already exists**, in two new messages, rather than over a
file, a second connection or HTTP. The session is authenticated, already works over Wi-Fi,
hotspot and tethering, and is only open while the controller is on screen, which is the only
time a live preview means anything.

**The input thread only copies bytes.** It verifies a part, stores it and acknowledges it.
Parsing JSON happens on another thread. The rule that nothing may delay the next input packet
is not relaxed for this.

## Consequences

- The companion draws the controller itself, so `pad.rs` is a port of
  `controller_painter.dart`. They are kept the same by hand, like the palette is.
- The PC's layout model carries fields it does not know, so an older companion cannot strip
  something a newer phone added.
- The layouts can only be edited while the controller is open on the phone. The companion
  says so, and shows the last ones it saw.
- Deleting stays on the phone. Everything the PC can do can be undone from the phone.

## Rejected

- **A web page served by the companion.** Another server, another port in the firewall, and
  the phone would still need a protocol.
- **Editing files and sending them across.** No live preview, which is the feature.
