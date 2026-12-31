/// Settings for tilt steering and gyro aim, used by the pause menu and the
/// layout editor. Night ground only: both are.
library;

import 'package:flutter/material.dart';

import '../model/motion.dart';
import '../platform/phonepad_platform.dart';
import 'theme.dart';

class MotionPanel extends StatefulWidget {
  const MotionPanel({
    super.key,
    required this.spec,
    required this.onChanged,
    this.onSetCentre,
  });

  /// Edited in place; [onChanged] says when.
  final MotionSpec spec;

  /// [done] is false while a slider is still moving.
  final void Function({required bool done}) onChanged;

  /// Absent where the sensors are not running, such as the editor.
  final VoidCallback? onSetCentre;

  @override
  State<MotionPanel> createState() => _MotionPanelState();
}

class _MotionPanelState extends State<MotionPanel> {
  /// Assume the best until told otherwise, so nothing flickers disabled.
  ({bool steer, bool aim}) _support = (steer: true, aim: true);

  @override
  void initState() {
    super.initState();
    PhonePadPlatform.motionSupport().then((s) {
      if (mounted) setState(() => _support = s);
    });
  }

  void _change(void Function(MotionSpec s) f, {bool done = true}) {
    setState(() => f(widget.spec));
    widget.onChanged(done: done);
  }

  static const _note = TextStyle(color: kNightInk2, fontSize: 13, height: 1.4);

  @override
  Widget build(BuildContext context) {
    final s = widget.spec;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        SegmentedButton<MotionMode>(
          showSelectedIcon: false,
          segments: [
            const ButtonSegment(value: MotionMode.off, label: Text('Off')),
            ButtonSegment(
              value: MotionMode.steer,
              label: const Text('Steering'),
              enabled: _support.steer,
            ),
            ButtonSegment(
              value: MotionMode.aim,
              label: const Text('Aim'),
              enabled: _support.aim,
            ),
            ButtonSegment(
              value: MotionMode.steerAim,
              label: const Text('Both'),
              enabled: _support.aim,
            ),
          ],
          selected: {s.mode},
          onSelectionChanged: (v) => _change((s) => s.choose(v.first)),
        ),
        const SizedBox(height: 10),
        Text(
          switch (s.mode) {
            MotionMode.off when !_support.steer =>
              'This phone has no motion sensor.',
            MotionMode.off when !_support.aim =>
              'Steer by tilting the phone. Aim needs a gyroscope, which this '
                  'phone does not have.',
            MotionMode.off =>
              'Steer by tilting the phone like a wheel, or aim by turning it.',
            MotionMode.steer =>
              'Tilt the phone like a steering wheel. It moves the left '
                  'stick. If it pulls to one side, hold the phone the way you '
                  'play and press and hold Tilt at the top.',
            MotionMode.aim => 'Turn the phone to look around. It moves the '
                'right stick, on top of your thumb.',
            MotionMode.steerAim =>
              'Tilt to steer. Hold the button below and the phone aims '
                  'instead, until you let go. For games that drive and shoot.',
          },
          style: _note,
        ),
        if (s.mode.steers) ...[
          const SizedBox(height: 12),
          _slider(
            'Full lock at ${s.steerRange.round()}°',
            s.steerRange,
            MotionSpec.minSteerRange,
            MotionSpec.maxSteerRange,
            (s, v) => s.steerRange = v.roundToDouble(),
          ),
          if (widget.onSetCentre != null)
            OutlinedButton.icon(
              onPressed: widget.onSetCentre,
              icon: const Icon(Icons.straighten, size: 18),
              label: const Text('Set centre'),
            ),
        ],
        if (s.mode.aims) ...[
          const SizedBox(height: 12),
          const Text('Aim while holding', style: _note),
          const SizedBox(height: 6),
          SegmentedButton<AimWhen>(
            showSelectedIcon: false,
            segments: const [
              ButtonSegment(value: AimWhen.always, label: Text('Nothing')),
              ButtonSegment(value: AimWhen.leftBumper, label: Text('LB')),
              ButtonSegment(value: AimWhen.leftTrigger, label: Text('LT')),
              ButtonSegment(value: AimWhen.rightStick, label: Text('Stick')),
            ],
            selected: {s.aimWhen},
            onSelectionChanged: (v) => _change((s) => s.aimWhen = v.first),
          ),
          const SizedBox(height: 12),
          _slider(
            'Sensitivity ${s.aimSensitivity.toStringAsFixed(1)}',
            s.aimSensitivity,
            MotionSpec.minAimSensitivity,
            MotionSpec.maxAimSensitivity,
            (s, v) => s.aimSensitivity = v,
          ),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            dense: true,
            title: const Text('Invert up and down'),
            value: s.invertY,
            onChanged: (v) => _change((s) => s.invertY = v),
          ),
        ],
      ],
    );
  }

  Widget _slider(
    String label,
    double value,
    double min,
    double max,
    void Function(MotionSpec s, double v) apply,
  ) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label, style: const TextStyle(color: kNightInk2, fontSize: 13)),
        Slider(
          value: value.clamp(min, max),
          min: min,
          max: max,
          onChanged: (v) => _change((s) => apply(s, v), done: false),
          onChangeEnd: (_) => widget.onChanged(done: true),
        ),
      ],
    );
  }
}

/// The switch that sits on the controller itself: the stick's position as the
/// phone tilts, and a tap to stop tilting for a moment.
///
/// Needed because a tilted phone is a held stick, and a held stick scrolls
/// straight through a game's menu.
class MotionChip extends StatelessWidget {
  const MotionChip({
    super.key,
    required this.mode,
    required this.on,
    required this.shown,
    required this.onTap,
    this.onLongPress,
  });

  final MotionMode mode;
  final bool on;
  final ValueNotifier<double> shown;
  final VoidCallback onTap;

  /// Centre the wheel on the way the phone is held right now.
  final VoidCallback? onLongPress;

  @override
  Widget build(BuildContext context) {
    final label = mode.steers ? 'Tilt' : 'Gyro';
    return Semantics(
      button: true,
      toggled: on,
      label: switch (mode) {
        MotionMode.steerAim => 'Tilt steering and gyro aim',
        MotionMode.aim => 'Gyro aim',
        _ => 'Tilt steering',
      },
      excludeSemantics: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        onLongPress: onLongPress,
        child: Padding(
          // The chip is small so the controller stays clear; the target is not.
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 10),
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: BoxDecoration(
              color: kNightHi.withValues(alpha: 0.85),
              borderRadius: BorderRadius.circular(999),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  on ? label : '$label off',
                  style: TextStyle(
                    color: on ? kNightInk : kNightInk3,
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                if (on && mode.steers) ...[
                  const SizedBox(width: 8),
                  RepaintBoundary(
                    child: CustomPaint(
                      size: const Size(30, 10),
                      painter: _TiltPainter(shown),
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _TiltPainter extends CustomPainter {
  _TiltPainter(this.shown) : super(repaint: shown);

  final ValueNotifier<double> shown;

  @override
  void paint(Canvas canvas, Size size) {
    final y = size.height / 2;
    final line = Paint()
      ..color = kNightInk3
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(Offset(0, y), Offset(size.width, y), line);
    canvas.drawCircle(
      Offset(size.width / 2 * (1 + shown.value.clamp(-1.0, 1.0)), y),
      3.5,
      Paint()..color = kNightInk,
    );
  }

  @override
  bool shouldRepaint(_TiltPainter old) => old.shown != shown;
}
