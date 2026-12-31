/// The controller itself.
///
/// The whole point of this screen's structure: touch events go
/// `Listener → TouchRouter → ControllerState → socket`, and the only thing that
/// repaints is one `CustomPaint` inside a `RepaintBoundary`. There is no
/// `setState` anywhere on that path, so pressing a button costs a repaint of a
/// single layer — no build, no layout, no diff.
///
/// A raw [Listener] is used rather than any gesture detector on purpose: the
/// gesture arena introduces disambiguation delay and would let controls steal
/// each other's pointers.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../app_controller.dart';
import '../core/net/connection.dart';
import '../core/protocol/packets.dart';
import '../model/layout.dart';
import '../model/motion.dart';
import '../platform/phonepad_platform.dart';
import 'controller_surface.dart';
import 'diagnostics_screen.dart';
import 'motion_driver.dart';
import 'motion_panel.dart';
import 'theme.dart';
import 'touch_router.dart';

class PlayScreen extends StatefulWidget {
  const PlayScreen({super.key, required this.controller});

  final AppController controller;

  @override
  State<PlayScreen> createState() => _PlayScreenState();
}

class _PlayScreenState extends State<PlayScreen> with WidgetsBindingObserver {
  AppController get c => widget.controller;

  late final TouchRouter _router;
  Size _viewport = Size.zero;
  bool _wasLandscape = true;
  bool _overlayVisible = false;
  bool _busyControl = false;
  bool _wasConnected = true;

  late final MotionDriver _motion;

  /// The chip on the controller. Not saved: it is a pause, not a setting.
  bool _motionOn = true;
  bool _resumed = true;

  /// The layout the geometry was last built from.
  ControllerLayout? _drawn;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);

    _router = TouchRouter(
      state: c.connection.state,
      onStateChanged: c.connection.sendNow,
      onPressFeedback: _feedback,
      onLongPress: _onLongPress,
    );

    _motion = MotionDriver(_router);
    c.connection.motionContributing = () => _router.motionContributing;
    c.connection.addListener(_onConnectionChanged);
    c.addListener(_onLayoutChanged);
    c.connection.onRumble = _onRumble;
    _enterGameMode();
    PhonePadPlatform.haptic(HapticKind.connect, _hapticAmplitude);
    _updateMotion();
  }

  /// Motion runs only while the controller is being played: connected, in
  /// front, not paused, and not switched off on the chip.
  void _updateMotion() => _motion.update(
        spec: c.playedLayout.motion,
        centre: c.settings.steerCentre,
        playing: c.connection.isConnected &&
            _resumed &&
            !_overlayVisible &&
            _motionOn,
      );

  /// The PC changed the layout, or asked to see a different one.
  void _onLayoutChanged() {
    if (!mounted || identical(c.playedLayout, _drawn)) return;
    _layOut();
    setState(() {});
  }

  void _layOut() {
    if (_viewport == Size.zero) return;
    final layout = _drawn = c.playedLayout;
    _router.updateGeometry(
      resolveGeometry(
        layout.forOrientation(isLandscape: _wasLandscape),
        _viewport.width,
        _viewport.height,
      ),
    );
    _updateMotion();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    c.connection.removeListener(_onConnectionChanged);
    c.removeListener(_onLayoutChanged);
    c.connection.onRumble = null;
    c.connection.motionContributing = null;
    _motion.dispose();
    c.endPreview(notify: false);
    // Leaving with the motor running would keep the phone buzzing on a screen
    // that is no longer a controller.
    PhonePadPlatform.rumble(0, 0);
    _router.dispose();
    _exitGameMode();
    // Leaving the controller must release everything, not leave a button held.
    c.connection.state.reset();
    unawaited(c.connection.disconnect());
    super.dispose();
  }

  int get _hapticAmplitude =>
      (c.settings.hapticStrength.clamp(0, 100) * 255 / 100).round().clamp(
        1,
        255,
      );

  /// Holding the Guide button re-attaches the pad on the PC.
  ///
  /// This is the one repair a cloud game ever needs, and burying it behind the
  /// pause menu means finding it mid-session, over a fullscreen stream, with a
  /// game that is not responding. Guide is the right home for it: it is already
  /// the "something is wrong, get me out" button on a real pad.
  void _onLongPress(ControlSpec spec) {
    if (spec.mapping.buttons != Btn.guide) return;
    if (_busyControl || !c.connection.isConnected) return;
    PhonePadPlatform.haptic(HapticKind.connect, _hapticAmplitude);
    _runControl(
      ControlCommand.reattachPad,
      'Controller re-attached on the PC.',
    );
  }

  /// Play what the game asked the pad's motors to do.
  ///
  /// Gated on the same setting as press haptics: someone who turned vibration
  /// off meant all of it, not just the button clicks.
  void _onRumble(int large, int small) {
    if (!c.settings.hapticsEnabled) return;
    final scale = c.settings.hapticStrength.clamp(0, 100) / 100;
    PhonePadPlatform.rumble((large * scale).round(), (small * scale).round());
  }

  void _feedback(ControlSpec spec) {
    if (!c.settings.hapticsEnabled) return;
    // Sticks fire continuously while aiming; buzzing on every re-grab would be
    // noise rather than feedback.
    if (spec.type == ControlType.stick) return;
    PhonePadPlatform.haptic(HapticKind.press, _hapticAmplitude);
  }

  Future<void> _enterGameMode() async {
    await SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    await PhonePadPlatform.setKeepAwake(true);
    await PhonePadPlatform.setLowLatencyWifi(true);
    await PhonePadPlatform.setGestureExclusion(true);
  }

  Future<void> _exitGameMode() async {
    await SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    await PhonePadPlatform.setKeepAwake(false);
    await PhonePadPlatform.setLowLatencyWifi(false);
    await PhonePadPlatform.setGestureExclusion(false);
  }

  void _onConnectionChanged() {
    if (!mounted) return;
    final connected = c.connection.isConnected;

    // Deliberately does *not* forget the fingers that are down. Nothing is
    // transmitted while disconnected and the PC's watchdog releases the pad
    // within 120 ms, so nothing can stick — whereas clearing the pointer map
    // would leave thumbs that never left the glass dead until they were lifted
    // and put back. On a flapping link that happens repeatedly, and it reads as
    // multi-touch breaking.
    if (!connected) {
      c.connection.state.reset();
      PhonePadPlatform.rumble(0, 0);
    } else if (_wasConnected == false) {
      // Back again: whatever is still held takes effect immediately.
      _router.resync();
    }
    _wasConnected = connected;
    _updateMotion();
    setState(() {});
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // Backgrounding, a call, the power button: any of these can swallow the
    // pointer-up events, so release everything rather than trust them to come.
    _resumed = state == AppLifecycleState.resumed;
    _updateMotion();
    if (!_resumed) {
      _router.releaseAll();
      PhonePadPlatform.rumble(0, 0);
    } else {
      _enterGameMode();
    }
  }

  @override
  Widget build(BuildContext context) {
    final conn = c.connection;

    return Theme(
      data: buildNightTheme(),
      child: PopScope(
        // A stray back gesture mid-game should not silently disconnect.
        canPop: false,
        onPopInvokedWithResult: (didPop, _) {
          if (!didPop) _openMenu();
        },
        child: Scaffold(
          backgroundColor: kNight,
          body: LayoutBuilder(
            builder: (context, constraints) {
              final size = Size(constraints.maxWidth, constraints.maxHeight);
              final isLandscape = size.width >= size.height;

              // Recompute geometry only when it can actually have changed.
              if (size != _viewport || isLandscape != _wasLandscape) {
                _viewport = size;
                _wasLandscape = isLandscape;
                WidgetsBinding.instance.addPostFrameCallback((_) {
                  if (!mounted) return;
                  _layOut();
                  c.setViewport(size);
                });
              }

              return Stack(
                children: [
                  Positioned.fill(child: ControllerSurface(router: _router)),

                  // Top-left, not centred: the Guide button owns the centre of
                  // the top edge, and a readout sitting on top of a control is
                  // both unreadable and in the way of pressing it.
                  Positioned(
                    top: 8,
                    left: 10,
                    child: _StatusPill(connection: conn),
                  ),

                  if (c.playedLayout.motion.mode != MotionMode.off)
                    Positioned(
                      top: 0,
                      right: 46,
                      child: MotionChip(
                        mode: c.playedLayout.motion.mode,
                        on: _motionOn,
                        shown: _motion.shown,
                        onTap: () {
                          setState(() => _motionOn = !_motionOn);
                          _updateMotion();
                        },
                        onLongPress:
                            c.playedLayout.motion.mode.steers
                                ? _centreHere
                                : null,
                      ),
                    ),

                  Positioned(
                    top: 0,
                    right: 4,
                    child: IconButton(
                      icon: const Icon(Icons.more_horiz, color: kNightInk3),
                      onPressed: _openMenu,
                    ),
                  ),

                  if (_overlayVisible) _buildMenu(context),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  void _openMenu() {
    // The overlay covers the controls, so anything held would otherwise stay
    // held for as long as the menu is open.
    setState(() => _overlayVisible = true);
    _updateMotion();
    _router.releaseAll();
  }

  void _closeMenu() {
    setState(() => _overlayVisible = false);
    _updateMotion();
  }

  /// The same without a pause, for the hands that are already in position.
  void _centreHere() {
    if (_router.motion.tilt == null) return;
    _router.motion.setCentre();
    final centre = _router.motion.centre;
    PhonePadPlatform.haptic(HapticKind.connect, _hapticAmplitude);
    unawaited(c.updateSettings((s) => s.steerCentre = centre));
    ScaffoldMessenger.of(context).showSnackBar(
      const SnackBar(
        content: Text('This is straight ahead now.'),
        duration: Duration(seconds: 1),
      ),
    );
  }

  /// Centre on the way the phone is held at this moment. The sensors stop while
  /// the menu is open, so listen just long enough for one reading.
  Future<void> _setCentre() async {
    final messenger = ScaffoldMessenger.of(context);
    final probe = MotionInput();
    try {
      probe.onSample(
        await PhonePadPlatform.motionSamples(gyro: false)
            .first
            .timeout(const Duration(seconds: 1)),
      );
    } catch (_) {
      messenger.showSnackBar(
        const SnackBar(content: Text('The motion sensor did not answer.')),
      );
      return;
    }
    probe.setCentre();
    await c.updateSettings((s) => s.steerCentre = probe.centre);
    messenger.showSnackBar(
      SnackBar(
        content: Text(
          'Centre set to ${probe.centre.round()}° from level.',
        ),
        duration: const Duration(seconds: 2),
      ),
    );
  }

  /// Motion settings belong to the layout, so changing them saves it.
  void _onMotionChanged({required bool done}) {
    if (!done) return;
    // Only the motion. What is on screen may be somebody's unsaved edit on the
    // PC, and pausing to change the steering must not save that for them.
    final played = c.playedLayout;
    final kept = c.layoutById(played.id);
    if (kept == null) return;
    kept.motion = played.motion.copy();
    unawaited(c.saveLayout(kept));
  }

  Future<void> _runControl(ControlCommand command, String done) async {
    final messenger = ScaffoldMessenger.of(context);
    setState(() => _busyControl = true);
    await c.connection.sendControl(command);
    if (!mounted) return;
    setState(() => _busyControl = false);
    messenger.showSnackBar(
      SnackBar(content: Text(done), duration: const Duration(seconds: 3)),
    );
  }

  Widget _buildMenu(BuildContext context) {
    final conn = c.connection;
    return Positioned.fill(
      child: GestureDetector(
        onTap: _closeMenu,
        child: ColoredBox(
          color: kNight.withValues(alpha: 0.82),
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420, maxHeight: 560),
              // The controller is often held in landscape where vertical space
              // is tight, so this scrolls rather than overflowing.
              child: SingleChildScrollView(
                padding: const EdgeInsets.all(12),
                child: GestureDetector(
                  // Swallow taps inside the panel so they don't dismiss it.
                  onTap: () {},
                  child: Container(
                    padding: const EdgeInsets.fromLTRB(22, 20, 22, 22),
                    decoration: BoxDecoration(
                      color: kNightHi,
                      borderRadius: BorderRadius.circular(kRadiusL),
                    ),
                    child: Panel(
                      title: 'Paused',
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          StatRow('PC', conn.connectedPc?.hostname ?? 'none'),
                          if (conn.player > 0)
                            StatRow('Player', '${conn.player}'),
                          StatRow(
                            'Round trip',
                            conn.rttUs == 0
                                ? 'measuring'
                                : '${(conn.rttUs / 1000).toStringAsFixed(1)} ms',
                          ),
                          StatRow('Sending', '${conn.stats.sentPps} /sec'),
                          StatRow(
                            'PC accepting',
                            '${conn.stats.pcAcceptedPps} /sec',
                            color: conn.stats.pcAcceptedPps > 0
                                ? kNightGood
                                : kNightWarn,
                          ),

                          const SizedBox(height: 14),
                          FilledButton.icon(
                            onPressed: _closeMenu,
                            icon: const Icon(Icons.play_arrow),
                            label: const Text('Resume'),
                          ),

                          const Divider(height: 28),
                          const Align(
                            alignment: Alignment.centerLeft,
                            child: SectionLabel('Motion'),
                          ),
                          const SizedBox(height: 10),
                          MotionPanel(
                            key: ValueKey(c.playedLayout.id),
                            spec: c.playedLayout.motion,
                            onChanged: _onMotionChanged,
                            onSetCentre: _setCentre,
                          ),

                          const Divider(height: 28),
                          const Align(
                            alignment: Alignment.centerLeft,
                            child: SectionLabel('If the game ignores the pad'),
                          ),
                          const SizedBox(height: 8),
                          const Align(
                            alignment: Alignment.centerLeft,
                            child: Text(
                              'If Windows sees the pad but the game ignores it, the '
                              'game probably started before the controller existed. '
                              'Re-attaching makes it appear as a fresh plug-in '
                              'without touching this connection.',
                              style: TextStyle(
                                color: kNightInk2,
                                fontSize: 13,
                                height: 1.4,
                              ),
                            ),
                          ),
                          const SizedBox(height: 10),
                          const Align(
                            alignment: Alignment.centerLeft,
                            child: Text(
                              'You can also hold the XBOX button on the '
                              'controller to do this without pausing.',
                              style: TextStyle(
                                color: kNightInk2,
                                fontSize: 13,
                                height: 1.4,
                              ),
                            ),
                          ),
                          const SizedBox(height: 10),
                          OutlinedButton.icon(
                            onPressed: _busyControl || !conn.isConnected
                                ? null
                                : () => _runControl(
                                    ControlCommand.reattachPad,
                                    'Controller re-attached on the PC.',
                                  ),
                            icon: _busyControl
                                ? const SizedBox(
                                    width: 16,
                                    height: 16,
                                    child: CircularProgressIndicator(
                                      strokeWidth: 2,
                                    ),
                                  )
                                : const Icon(Icons.usb_rounded, size: 18),
                            label: const Text('Re-attach controller on PC'),
                          ),
                          const SizedBox(height: 8),
                          OutlinedButton.icon(
                            onPressed: _busyControl || !conn.isConnected
                                ? null
                                : () => _runControl(
                                    ControlCommand.releaseAll,
                                    'All controls released.',
                                  ),
                            icon: const Icon(
                              Icons.pan_tool_alt_outlined,
                              size: 18,
                            ),
                            label: const Text('Release all inputs'),
                          ),
                          const SizedBox(height: 8),
                          OutlinedButton.icon(
                            onPressed: () {
                              _closeMenu();
                              Navigator.of(context).push(
                                MaterialPageRoute(
                                  builder: (_) =>
                                      DiagnosticsScreen(controller: c),
                                ),
                              );
                            },
                            icon: const Icon(Icons.speed, size: 18),
                            label: const Text('Diagnostics'),
                          ),

                          const Divider(height: 28),
                          OutlinedButton.icon(
                            onPressed: () => Navigator.of(context).pop(),
                            icon: const Icon(Icons.logout, size: 18),
                            label: const Text('Disconnect'),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _StatusPill extends StatelessWidget {
  const _StatusPill({required this.connection});

  final PhonePadConnection connection;

  @override
  Widget build(BuildContext context) {
    final (text, colour) = switch (connection.phase) {
      ConnectionPhase.connected => (
        [
          // Player 1 on their own does not need telling.
          if (connection.player > 1) 'P${connection.player}',
          connection.rttUs == 0
              ? 'connected'
              : '${(connection.rttUs / 1000).toStringAsFixed(1)} ms',
        ].join('  '),
        kNightGood,
      ),
      ConnectionPhase.reconnecting => ('reconnecting', kNightWarn),
      ConnectionPhase.connecting => ('connecting', kNightWarn),
      _ => ('disconnected', kNightBad),
    };

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: kNightHi.withValues(alpha: 0.85),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            width: 7,
            height: 7,
            decoration: BoxDecoration(color: colour, shape: BoxShape.circle),
          ),
          const SizedBox(width: 7),
          Text(
            text,
            style: TextStyle(
              color: colour,
              fontSize: 12,
              fontWeight: FontWeight.w600,
              fontFeatures: kFigures,
            ),
          ),
        ],
      ),
    );
  }
}
