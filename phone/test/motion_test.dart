/// Tilt steering and gyro aim, in every way a phone can be held.
library;

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter_test/flutter_test.dart';
import 'package:phonepad/core/protocol/packets.dart';
import 'package:phonepad/model/layout.dart';
import 'package:phonepad/model/motion.dart';
import 'package:phonepad/model/presets.dart';
import 'package:phonepad/ui/motion_driver.dart';
import 'package:phonepad/ui/touch_router.dart';

const g = 9.81;
double rad(double d) => d * math.pi / 180;

/// The inverse of [MotionSample.toScreen]: what the sensor reads, in device
/// axes, for a vector given in screen axes.
(double, double, double) device((double, double, double) v, int rotation) {
  final (x, y, z) = v;
  return switch (rotation) {
    1 => (y, -x, z),
    2 => (-x, -y, z),
    3 => (-y, x, z),
    _ => (x, y, z),
  };
}

/// The phone turned [degrees] clockwise like a wheel, leaning [lean] back from
/// upright (0) to flat on its back (90).
MotionSample held(double degrees, {double lean = 0, int rotation = 1}) {
  final t = rad(degrees), l = rad(lean);
  // "Up", seen from a screen turned clockwise by t, swings to its left.
  final up = (
    -g * math.sin(t),
    g * math.cos(t) * math.cos(l),
    g * math.cos(t) * math.sin(l),
  );
  return MotionSample(
    up: device(up, rotation),
    turn: (0, 0, 0),
    rotation: rotation,
  );
}

MotionInput steering() =>
    MotionInput()..spec = MotionSpec(mode: MotionMode.steer);

int steer(MotionInput m, MotionSample s) {
  m.onSample(s);
  return m.output(aiming: true, leftHeld: false, rightHeld: false).left.x;
}

void main() {
  group('steering', () {
    test('level is exactly zero, and so is a hand holding still', () {
      final m = steering();
      for (final lean in [0.0, 30.0, 60.0, 85.0]) {
        expect(steer(m, held(0, lean: lean)), 0);
        expect(steer(m, held(1, lean: lean)), 0);
        expect(steer(m, held(-1, lean: lean)), 0);
      }
    });

    test('right is right in both landscapes, portrait and upside down', () {
      for (final rotation in [0, 1, 2, 3]) {
        final m = steering();
        final right = steer(m, held(20, rotation: rotation));
        final left = steer(m, held(-20, rotation: rotation));
        expect(right, greaterThan(5000), reason: 'rotation $rotation');
        expect(left, -right, reason: 'rotation $rotation');
      }
    });

    test('the same turn steers the same however far back the phone leans', () {
      final m = steering();
      final upright = steer(m, held(25));
      for (final lean in [20.0, 45.0, 70.0, 90.0]) {
        expect(steer(m, held(25, lean: lean)), closeTo(upright, 2));
      }
    });

    test('full lock arrives at the chosen angle and holds past it', () {
      final m = steering()..spec.steerRange = 30;
      expect(steer(m, held(30)), 32767);
      expect(steer(m, held(70)), 32767);
      expect(steer(m, held(-70)), -32767);
      expect(steer(m, held(15)), lessThan(32767 * 0.65));
    });

    test('more tilt never steers less', () {
      final m = steering();
      var last = 0;
      for (var d = 0.0; d <= 60; d += 0.5) {
        final v = steer(m, held(d));
        expect(v, greaterThanOrEqualTo(last), reason: '$d degrees');
        last = v;
      }
    });

    test('a deliberate tilt is past the game\'s dead band', () {
      expect(steer(steering(), held(6)), greaterThan(0.2 * 32767));
    });

    // Both numbers are from the first test on a real phone: 3 degrees is it
    // lying on a table on its camera bump. The whole step past the dead band at
    // once made that an 18% pull that never stopped.
    test('a hand not quite level does not pull to one side', () {
      expect(steer(steering(), held(3)), lessThan(0.12 * 32767));
      expect(steer(steering(), held(1.3)), lessThan(0.01 * 32767));
    });

    test('there is no jump anywhere in the travel', () {
      final m = steering();
      var last = steer(m, held(-60));
      for (var d = -60.0; d <= 60; d += 0.1) {
        final v = steer(m, held(d));
        expect((v - last).abs(), lessThan(0.01 * 32767), reason: '$d degrees');
        last = v;
      }
    });

    test('set centre makes the present hold straight ahead', () {
      final m = steering()..onSample(held(12));
      m.setCentre();
      expect(m.centre, closeTo(12, 0.01));
      expect(steer(m, held(12)), 0);
      expect(steer(m, held(30)), greaterThan(0));
      expect(steer(m, held(0)), lessThan(0));
    });

    test('a broken or weightless reading steers nowhere', () {
      final m = steering();
      for (final v in [
        (0.0, 0.0, 0.0),
        (double.nan, 1.0, 1.0),
        (double.infinity, 0.0, 0.0),
      ]) {
        expect(steer(m, MotionSample(up: v, turn: (0, 0, 0), rotation: 1)), 0);
      }
    });
  });

  group('aim', () {
    StickValue aim(
      (double, double, double) screenTurn, {
      double lean = 0,
      int rotation = 1,
      MotionSpec? spec,
      bool aiming = true,
      bool stickHeld = false,
    }) {
      final m = MotionInput()
        ..spec = (spec ?? MotionSpec(mode: MotionMode.aim));
      final l = rad(lean);
      m.onSample(
        MotionSample(
          up: device((0, g * math.cos(l), g * math.sin(l)), rotation),
          turn: device(screenTurn, rotation),
          rotation: rotation,
        ),
      );
      return m
          .output(aiming: aiming, leftHeld: false, rightHeld: stickHeld)
          .right;
    }

    test('turning the phone right looks right, in every orientation', () {
      for (final rotation in [0, 1, 2, 3]) {
        // Clockwise from above is negative about the vertical.
        final v = aim((0, -1.0, 0), rotation: rotation);
        expect(v.x, greaterThan(5000));
        expect(v.y, 0);
      }
    });

    test('tipping the top edge towards you looks up, and invert flips it', () {
      expect(aim((1.0, 0, 0)).y, greaterThan(5000));
      expect(
        aim((
          1.0,
          0,
          0,
        ), spec: MotionSpec(mode: MotionMode.aim, invertY: true)).y,
        lessThan(-5000),
      );
    });

    test('turning is about the room, not the screen', () {
      // Flat on its back, turning right is a spin of the screen itself.
      final flat = aim((0, 0, -1.0), lean: 90);
      expect(flat.x, closeTo(aim((0, -1.0, 0)).x, 2));
      // The same spin held upright is steering, not looking around.
      expect(aim((0, 0, -1.0)).x, 0);
    });

    test('still hands do not drift', () {
      expect(aim((0.01, 0.02, 0.01)).x, 0);
      expect(aim((0.01, 0.02, 0.01)).y, 0);
    });

    test('nothing when the chosen control is not held', () {
      expect(aim((0, -2.0, 0), aiming: false).x, 0);
    });

    test('sensitivity scales the rate, and the output stays legal', () {
      final slow = aim((
        0,
        -1.0,
        0,
      ), spec: MotionSpec(mode: MotionMode.aim, aimSensitivity: 0.5));
      final fast = aim((
        0,
        -1.0,
        0,
      ), spec: MotionSpec(mode: MotionMode.aim, aimSensitivity: 2));
      expect(fast.x, greaterThan(slow.x));
      expect(aim((99, -99, 0)).x, inInclusiveRange(-32767, 32767));
    });
  });

  test('adding sticks stays inside the circle and keeps direction', () {
    expect(
      addSticks(const StickValue(1000, 0), const StickValue(500, 0)).x,
      1500,
    );
    final v = addSticks(const StickValue(32767, 0), const StickValue(0, 32767));
    expect(math.sqrt(v.x * v.x + v.y * v.y), closeTo(32767, 2));
    expect(v.x, v.y);
    // A square gate's corner is not pulled in by motion that adds nothing.
    final corner = addSticks(const StickValue(32767, 32767), StickValue.zero);
    expect((corner.x, corner.y), (32767, 32767));
  });

  group('with fingers', () {
    late ControllerState state;
    late TouchRouter router;
    var sends = 0;

    setUp(() {
      sends = 0;
      state = ControllerState();
      router = TouchRouter(
        state: state,
        onStateChanged: () => sends++,
      )..updateGeometry(resolveGeometry(standardLayout().landscape, 1000, 500));
      router.motion.spec = MotionSpec(mode: MotionMode.steer);
    });

    Offset at(String id) {
      final c = router.geometry.firstWhere((e) => e.spec.id == id);
      return Offset(c.cx, c.cy);
    }

    test(
      'steering and buttons are sent together, and lifting leaves the tilt',
      () {
        router.onPointerDown(1, at('a'));
        router.onMotion(held(20));
        final x = state.lx;
        expect(x, greaterThan(0));
        expect(state.buttons, Btn.a);
        expect(router.motionContributing, isTrue);

        router.onPointerUp(1);
        expect(state.buttons, 0);
        expect(state.lx, x);
      },
    );

    test('clearing motion straightens the wheel and says so at once', () {
      router.onMotion(held(30));
      expect(state.lx, greaterThan(0));
      final before = sends;
      router.clearMotion();
      expect(state.isNeutral, isTrue);
      expect(router.motionContributing, isFalse);
      expect(sends, before + 1);
    });

    test('a thumb on the stick is added to, not replaced', () {
      router.onPointerDown(1, at('lstick'));
      router.onPointerMove(1, at('lstick') + const Offset(0, -40));
      final thumbY = state.ly;
      router.onMotion(held(15));
      expect(state.ly, closeTo(thumbY, 2));
      expect(state.lx, greaterThan(0));
    });

    test('aim listens only while its control is held', () {
      router.motion.spec = MotionSpec(
        mode: MotionMode.aim,
        aimWhen: AimWhen.leftTrigger,
      );
      final turning = MotionSample(
        up: device((0, g, 0), 1),
        turn: device((0, -2, 0), 1),
        rotation: 1,
      );
      router.onMotion(turning);
      expect(state.rx, 0);
      router.onPointerDown(1, at('lt'));
      router.onMotion(turning);
      expect(state.rx, greaterThan(0));
      expect(state.lt, 255);
      router.onPointerUp(1);
      expect(state.rx, 0);
    });
  });

  group('steering and aiming together', () {
    late ControllerState state;
    late TouchRouter router;

    setUp(() {
      state = ControllerState();
      router = TouchRouter(state: state)
        ..updateGeometry(resolveGeometry(arcadeLayout().landscape, 915, 412));
      router.motion.spec = arcadeLayout().motion.copy();
    });

    /// Tilted 20 degrees right and turning right at the same time.
    MotionSample both() {
      final s = held(20);
      return MotionSample(up: s.up, turn: device((0, -2, 0), 1), rotation: 1);
    }

    void press(int pointer, String id) {
      final c = router.geometry.firstWhere((e) => e.spec.id == id);
      router.onPointerDown(pointer, Offset(c.cx, c.cy));
    }

    test('the phone steers until the bumper is held, and then it aims', () {
      router.onMotion(both());
      final steer = state.lx;
      expect(steer, greaterThan(5000));
      expect((state.rx, state.ry), (0, 0));

      press(1, 'lb');
      router.onMotion(both());
      expect(state.lx, 0, reason: 'turning to aim must not steer');
      expect(state.rx, greaterThan(5000));
      expect(state.buttons, Btn.lb);

      router.onPointerUp(1);
      expect(state.rx, 0);
      expect(state.lx, steer);
    });

    test('aiming and firing with two thumbs', () {
      press(1, 'lb');
      press(2, 'rt');
      router.onMotion(both());
      expect(state.buttons, Btn.lb);
      expect(state.rt, 255);
      expect(state.lx, 0);
      expect(state.rx, greaterThan(5000));
      router.clearMotion();
      expect((state.lx, state.rx), (0, 0));
      expect(state.rt, 255);
    });

    test('asked to aim all the time, it does both at once', () {
      router.motion.spec.aimWhen = AimWhen.always;
      router.onMotion(both());
      expect(state.lx, greaterThan(5000));
      expect(state.rx, greaterThan(5000));
    });

    test('choosing both keeps the view still in corners', () {
      final s = MotionSpec()..choose(MotionMode.steerAim);
      expect(s.aimWhen, AimWhen.leftBumper);
      final own = MotionSpec(aimWhen: AimWhen.rightStick)
        ..choose(MotionMode.steerAim);
      expect(own.aimWhen, AimWhen.rightStick);
    });

    test('it survives being saved', () {
      final back = MotionSpec.fromJson(arcadeLayout().motion.toJson());
      expect(back.mode, MotionMode.steerAim);
      expect(back.aimWhen, AimWhen.leftBumper);
    });
  });

  group('driver', () {
    testWidgets('a sensor that goes quiet lets go of the wheel', (
      tester,
    ) async {
      final state = ControllerState();
      final router = TouchRouter(state: state);
      final sensor = StreamController<MotionSample>(sync: true);
      final driver = MotionDriver(
        router,
        samples: ({required gyro}) => sensor.stream,
      );
      final spec = MotionSpec(mode: MotionMode.steer);

      driver.update(spec: spec, playing: true, centre: 0);
      sensor.add(held(30));
      expect(state.lx, greaterThan(0));

      await tester.pump(const Duration(milliseconds: 60));
      sensor.add(held(30));
      await tester.pump(const Duration(milliseconds: 60));
      expect(state.lx, greaterThan(0), reason: 'readings are still arriving');

      await tester.pump(const Duration(milliseconds: 160));
      expect(state.isNeutral, isTrue, reason: 'nothing for over 100 ms');

      // And it picks up again by itself.
      sensor.add(held(30));
      expect(state.lx, greaterThan(0));
      driver.dispose();
      expect(state.isNeutral, isTrue);
      unawaited(sensor.close());
    });

    test('pausing stops listening and neutralises', () {
      final state = ControllerState();
      final router = TouchRouter(state: state);
      var listening = 0;
      final sensor = StreamController<MotionSample>.broadcast(
        sync: true,
        onListen: () => listening++,
        onCancel: () => listening--,
      );
      final driver = MotionDriver(
        router,
        samples: ({required gyro}) => sensor.stream,
      );
      final spec = MotionSpec(mode: MotionMode.steer);
      driver.update(spec: spec, playing: true, centre: 0);
      sensor.add(held(30));
      expect(listening, 1);
      driver.update(spec: spec, playing: false, centre: 0);
      expect(listening, 0);
      expect(state.isNeutral, isTrue);
      driver.dispose();
    });
  });

  test('settings from a stranger are pulled into range', () {
    final s = MotionSpec.fromJson({
      'mode': 'rocket',
      'steerRange': 1e9,
      'aimSensitivity': double.nan,
      'aimWhen': 7,
      'invertY': 'yes',
    });
    expect(s.mode, MotionMode.off);
    expect(s.steerRange, MotionSpec.maxSteerRange);
    expect(s.aimSensitivity, 1.0);
    expect(s.invertY, isFalse);
    expect(MotionSpec.fromJson('nonsense').mode, MotionMode.off);
  });

  test('only Wheel and Arcade move by themselves', () {
    for (final l in builtInLayouts()) {
      expect(l.motion.mode, switch (l.id) {
        'builtin-wheel' => MotionMode.steer,
        'builtin-arcade' => MotionMode.steerAim,
        _ => MotionMode.off,
      }, reason: l.name);
    }
  });

  for (final preset in [wheelLayout(), arcadeLayout()]) {
    test('nothing on the ${preset.name} preset overlaps', () {
      for (final (w, h) in [(915.0, 412.0), (800.0, 360.0), (640.0, 360.0)]) {
        final geo = resolveGeometry(preset.landscape, w, h);
        for (var i = 0; i < geo.length; i++) {
          final a = geo[i];
          expect(
            a.cx - a.width / 2,
            greaterThanOrEqualTo(0),
            reason: a.spec.id,
          );
          expect(a.cx + a.width / 2, lessThanOrEqualTo(w), reason: a.spec.id);
          expect(a.cy + a.height / 2, lessThanOrEqualTo(h), reason: a.spec.id);
          for (final b in geo.skip(i + 1)) {
            final gapX = (a.cx - b.cx).abs() - (a.width + b.width) / 2;
            final gapY = (a.cy - b.cy).abs() - (a.height + b.height) / 2;
            final round =
                a.spec.shape == ControlShape.circle &&
                b.spec.shape == ControlShape.circle;
            final clear = round
                ? math.sqrt(
                        math.pow(a.cx - b.cx, 2) + math.pow(a.cy - b.cy, 2),
                      ) >
                      a.radius + b.radius
                : gapX > 0 || gapY > 0;
            expect(
              clear,
              isTrue,
              reason: '${a.spec.id} and ${b.spec.id} at ${w}x$h',
            );
          }
        }
      }
    });
  }
}
