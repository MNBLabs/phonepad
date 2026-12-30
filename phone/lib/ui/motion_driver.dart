/// Feeds the motion sensors to the touch router, and stops when it should.
///
/// Everything that could leave the wheel turned with nobody turning it is
/// handled here: the controller being paused, backgrounded or disconnected,
/// motion being switched off, and the sensor simply going quiet. In each case
/// motion is taken out of the state at once rather than left at its last value.
library;

import 'dart:async';

import 'package:flutter/foundation.dart';

import '../model/motion.dart';
import '../platform/phonepad_platform.dart';
import 'touch_router.dart';

class MotionDriver {
  MotionDriver(this._router, {Stream<MotionSample> Function({required bool gyro})? samples})
      : _samples = samples ?? PhonePadPlatform.motionSamples;

  final TouchRouter _router;
  final Stream<MotionSample> Function({required bool gyro}) _samples;

  StreamSubscription<MotionSample>? _sub;
  bool? _withGyro;
  Timer? _quiet;
  bool _heard = false;
  Stopwatch? _sinceShown;

  /// Readings come every 5 ms, so this long without one means they stopped.
  static const quietAfter = Duration(milliseconds: 100);

  /// The left stick's position from -1 to 1, for drawing. Updated at screen
  /// pace, not sensor pace.
  final ValueNotifier<double> shown = ValueNotifier(0);

  /// The one way in. Called whenever anything it depends on may have changed.
  void update({required MotionSpec spec, required bool playing, required double centre}) {
    _router.motion
      ..spec = spec
      ..centre = centre;
    if (!playing || spec.mode == MotionMode.off) {
      stop();
      return;
    }
    final gyro = spec.mode.aims;
    if (_sub != null && _withGyro == gyro) return;
    stop();
    _withGyro = gyro;
    _sinceShown = Stopwatch()..start();
    _sub = _samples(gyro: gyro).listen(
      _onSample,
      onError: (Object e) {
        debugPrint('PhonePad: motion sensor: $e');
        stop();
      },
    );
    _quiet = Timer.periodic(quietAfter ~/ 2, (_) => _checkQuiet());
  }

  int _missed = 0;

  void _onSample(MotionSample s) {
    _heard = true;
    _router.onMotion(s);
    final t = _sinceShown;
    if (t != null && t.elapsedMilliseconds >= 33) {
      t.reset();
      shown.value = _router.state.lx / 32767;
    }
  }

  void _checkQuiet() {
    if (_heard) {
      _heard = false;
      _missed = 0;
      return;
    }
    if (++_missed < 2) return;
    _router.clearMotion();
    shown.value = 0;
  }

  void stop() {
    _sub?.cancel();
    _sub = null;
    _withGyro = null;
    _quiet?.cancel();
    _quiet = null;
    _heard = false;
    _missed = 0;
    _router.clearMotion();
    shown.value = 0;
  }

  void dispose() {
    stop();
    shown.dispose();
  }
}
