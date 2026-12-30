/// Tilt steering and gyro aim.
///
/// Pure maths over sensor readings, so every orientation can be tested without
/// a phone. [MotionInput] turns readings into stick values; the touch router
/// adds them to whatever the fingers are doing.
///
/// ## Frames
///
/// Android reports both sensors in the *device's* axes: x to the right and y up
/// with the phone held upright, z out of the screen. The player sees the
/// screen's axes, which are the device's turned by the display rotation, so
/// every reading is turned the same way first ([MotionSample.toScreen]) and
/// nothing after that knows which way round the phone is.
library;

import 'dart:math' as math;

import 'layout.dart';

enum MotionMode {
  off,

  /// The phone is a steering wheel: its tilt is the left stick.
  steer,

  /// Turning the phone turns the view: its rate of turn is the right stick.
  aim,

  /// Both, for games that drive and shoot: the phone is a wheel until the aim
  /// button is held, and then it is a gun until it is let go.
  ///
  /// One at a time, though the two turns are different ones and could be told
  /// apart. The first person to play with both at once could not keep them
  /// apart in their hands: turning to aim put a quarter of full lock on the
  /// wheel without their meaning to.
  steerAim;

  bool get steers => this == steer || this == steerAim;
  bool get aims => this == aim || this == steerAim;
}

/// When aiming is listening.
enum AimWhen {
  always,

  /// While the left trigger is held, which in most games is "aim".
  leftTrigger,

  /// While the left bumper is held. The one that suits driving, where the left
  /// trigger is the brake.
  leftBumper,

  /// While a thumb is on the right stick. Lifting it lets the player turn the
  /// phone back without the view following.
  rightStick,
}

/// Per-layout motion settings: a racing layout steers, a shooter's aims.
class MotionSpec {
  MotionSpec({
    this.mode = MotionMode.off,
    this.steerRange = kSteerRange,
    this.aimWhen = AimWhen.always,
    this.aimSensitivity = 1.0,
    this.invertY = false,
  });

  static const double kSteerRange = 45;
  static const double minSteerRange = 15;
  static const double maxSteerRange = 80;
  static const double minAimSensitivity = 0.2;
  static const double maxAimSensitivity = 4.0;

  MotionMode mode;

  /// Change mode the way a person choosing it means it. Steering and aiming all
  /// the time swings the view on every corner, so with both on, aiming waits for
  /// the bumper until told otherwise.
  void choose(MotionMode to) {
    if (to == MotionMode.steerAim && aimWhen == AimWhen.always) {
      aimWhen = AimWhen.leftBumper;
    }
    mode = to;
  }

  /// Degrees of tilt for full lock.
  double steerRange;
  AimWhen aimWhen;
  double aimSensitivity;
  bool invertY;

  MotionSpec copy() => MotionSpec(
        mode: mode,
        steerRange: steerRange,
        aimWhen: aimWhen,
        aimSensitivity: aimSensitivity,
        invertY: invertY,
      );

  Map<String, dynamic> toJson() => {
        'mode': mode.name,
        'steerRange': steerRange,
        'aimWhen': aimWhen.name,
        'aimSensitivity': aimSensitivity,
        'invertY': invertY,
      };

  /// Tolerant of anything: this also reads files strangers made and edits made
  /// on the PC. What it does not understand becomes the default.
  static MotionSpec fromJson(Object? raw) {
    if (raw is! Map) return MotionSpec();
    T pick<T extends Enum>(Object? v, List<T> values, T fallback) =>
        values.where((e) => e.name == v).firstOrNull ?? fallback;
    double number(Object? v, double lo, double hi, double fallback) =>
        v is num && v.isFinite ? v.toDouble().clamp(lo, hi) : fallback;
    return MotionSpec(
      mode: pick(raw['mode'], MotionMode.values, MotionMode.off),
      steerRange: number(
        raw['steerRange'],
        minSteerRange,
        maxSteerRange,
        kSteerRange,
      ),
      aimWhen: pick(raw['aimWhen'], AimWhen.values, AimWhen.always),
      aimSensitivity: number(
        raw['aimSensitivity'],
        minAimSensitivity,
        maxAimSensitivity,
        1.0,
      ),
      invertY: raw['invertY'] == true,
    );
  }
}

/// One reading: which way is up, and how fast the phone is turning (rad/s).
class MotionSample {
  const MotionSample({
    required this.up,
    required this.turn,
    required this.rotation,
  });

  final (double, double, double) up;
  final (double, double, double) turn;

  /// Android's `Display.getRotation()`: 0 upright, 1 turned left, 3 turned
  /// right.
  final int rotation;

  (double, double, double) toScreen((double, double, double) v) {
    final (x, y, z) = v;
    return switch (rotation) {
      1 => (-y, x, z),
      2 => (-x, -y, z),
      3 => (y, -x, z),
      _ => (x, y, z),
    };
  }
}

/// What motion adds to the sticks. Same units as [ControllerState].
typedef MotionOutput = ({StickValue left, StickValue right});

const MotionOutput kNoMotion = (left: StickValue.zero, right: StickValue.zero);

/// Tilt below this is a hand being still, not a hand steering.
const double _steerDeadDegrees = 1.2;

/// Degrees past that over which the step past the game's own dead band is
/// phased in.
///
/// A thumb gets the whole step at once: it is either on the stick or it is not.
/// Hands holding a phone are never quite level. On the first real test they sat
/// 5 to 9 degrees off, and the phone lying on a table read 3 because of its
/// camera bump, which with the whole step was an 18% pull to one side that never
/// stopped.
const double _steerEaseDegrees = 4;

/// Turning faster than this is full stick at sensitivity 1: a brisk flick of
/// the wrist, about 170 degrees a second.
const double _aimFullRate = 3.0;

/// Below this is tremor and sensor noise.
const double _aimDeadRate = 0.035;

class MotionInput {
  MotionSpec spec = MotionSpec();

  /// The tilt that counts as straight ahead, in degrees. Set by "Set centre".
  double centre = 0;

  MotionSample? _last;

  void onSample(MotionSample s) => _last = s;

  /// Forget the last reading, so nothing it implied outlives it.
  void clear() => _last = null;

  bool get isActive => spec.mode != MotionMode.off && _last != null;

  /// How far the phone is turned like a wheel, in degrees; right is positive.
  ///
  /// The angle between the screen's horizontal edge and level, whichever way
  /// the screen itself is facing: the same turn of the hands gives the same
  /// answer with the phone upright, leaning back or nearly flat.
  double? get tilt {
    final s = _last;
    if (s == null) return null;
    final (x, y, z) = s.toScreen(s.up);
    final g = math.sqrt(x * x + y * y + z * z);
    // Weightless: the phone is falling, or the reading is broken.
    if (!g.isFinite || g < 1.0) return null;
    return math.asin((-x / g).clamp(-1.0, 1.0)) * 180 / math.pi;
  }

  /// Make the way the phone is held now straight ahead.
  void setCentre() => centre = (tilt ?? 0).clamp(-30.0, 30.0);

  /// [aiming] is whether the control [MotionSpec.aimWhen] names is held;
  /// [leftHeld] and [rightHeld] whether a thumb is already moving that stick.
  MotionOutput output({
    required bool aiming,
    required bool leftHeld,
    required bool rightHeld,
  }) {
    final s = _last;
    if (s == null) return kNoMotion;
    final gun = spec.mode == MotionMode.steerAim &&
        aiming &&
        spec.aimWhen != AimWhen.always;
    return (
      left: spec.mode.steers && !gun ? _steer(leftHeld) : StickValue.zero,
      right: spec.mode.aims && aiming ? _aim(s, rightHeld) : StickValue.zero,
    );
  }

  // Both go through [computeStick], the same as a thumb: level is exactly
  // zero, and anything past the noise starts beyond the game's own dead band.
  // A thumb already out there has crossed it, so motion then adds from zero
  // instead of jumping.

  StickValue _steer(bool stickHeld) {
    final t = tilt;
    if (t == null) return StickValue.zero;
    final past = (t - centre).abs() - _steerDeadDegrees;
    final eased = (past / _steerEaseDegrees).clamp(0.0, 1.0);
    return computeStick(
      dx: (t - centre) / spec.steerRange,
      dy: 0,
      radius: 1,
      deadzone: _steerDeadDegrees / spec.steerRange,
      antiDeadzone: stickHeld ? 0 : kStickAntiDeadzone * eased,
      saturation: 1,
      sensitivity: 1,
      circular: true,
      curve: 1,
    );
  }

  StickValue _aim(MotionSample s, bool stickHeld) {
    final (ux, uy, uz) = s.toScreen(s.up);
    final (wx, wy, wz) = s.toScreen(s.turn);
    final g = math.sqrt(ux * ux + uy * uy + uz * uz);
    if (!g.isFinite || g < 1.0) return StickValue.zero;

    // Turning left or right is measured about the world's vertical, not the
    // screen's, so it feels the same however far back the phone leans.
    // Counter-clockwise from above is left, which is negative on the stick.
    final yaw = -(wx * ux + wy * uy + wz * uz) / g;
    // Tipping the top edge towards you looks up.
    final pitch = spec.invertY ? -wx : wx;
    if (!yaw.isFinite || !pitch.isFinite) return StickValue.zero;

    final k = spec.aimSensitivity / _aimFullRate;
    return computeStick(
      dx: yaw * k,
      dy: -pitch * k, // computeStick takes screen-down
      radius: 1,
      deadzone: _aimDeadRate * k,
      antiDeadzone: stickHeld ? 0 : kStickAntiDeadzone,
      saturation: 1,
      sensitivity: 1,
      circular: true,
      curve: 1,
    );
  }
}

/// Add two stick values without leaving the circle a stick can reach.
StickValue addSticks(StickValue a, StickValue b) {
  var x = (a.x + b.x).toDouble();
  var y = (a.y + b.y).toDouble();
  final mag = math.sqrt(x * x + y * y);
  // A square-gated thumb stick may already be outside the circle on purpose;
  // motion must not pull it back in.
  final own = math.sqrt((a.x * a.x + a.y * a.y).toDouble());
  final limit = math.max(32767.0, own);
  if (mag > limit) {
    x *= limit / mag;
    y *= limit / mag;
  }
  return StickValue(
    x.round().clamp(-32767, 32767),
    y.round().clamp(-32767, 32767),
  );
}
