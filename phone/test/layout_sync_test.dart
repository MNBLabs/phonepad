/// Layouts to and from the PC: the transfer, and what the PC may ask for.
library;

import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:phonepad/app_controller.dart';
import 'package:phonepad/core/layout_sync.dart';
import 'package:phonepad/core/protocol/transfer.dart';
import 'package:phonepad/model/layout.dart';
import 'package:phonepad/model/motion.dart';
import 'package:phonepad/model/presets.dart';

Uint8List doc(int n) => Uint8List.fromList(List.generate(n, (i) => i * 7 % 251));

List<Uint8List> run(Uint8List data, bool Function(int n) lose, {bool reverse = false}) {
  final out = OutgoingDocument(1, data, 0);
  final inc = IncomingDocument();
  final got = <Uint8List>[];
  var n = 0, now = 0;
  while (!out.isDone && !out.hasFailed) {
    var burst = out.poll(now);
    if (reverse) burst = burst.reversed.toList();
    for (final i in burst) {
      if (lose(++n)) continue;
      final r = inc.onPart(1, i, out.count, out.part(i));
      if (r.document != null) got.add(r.document!);
      if (r.next != null && !lose(++n)) out.onAck(1, r.next!, r.beyond, now);
    }
    now += 10;
  }
  return got;
}

Uint8List ask(Map<String, dynamic> m) => utf8.encode(jsonEncode(m));

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('transfer', () {
    test('arrives whole at every awkward size', () {
      for (final n in [1, 999, 1000, 1001, 8000, 8001, 60000]) {
        expect(run(doc(n), (_) => false), [doc(n)], reason: '$n bytes');
      }
    });

    test('loss and reordering are repaired, and it is delivered once', () {
      final d = doc(47321);
      expect(run(d, (n) => n % 3 == 0), [d]);
      expect(run(d, (_) => false, reverse: true), [d]);
      expect(run(d, (n) => n % 4 == 1, reverse: true), [d]);
    });

    // A sender that repeats itself can fall into step with a regular loss and
    // never get the same part through. The first version of this did.
    test('no regular loss pattern can starve a transfer', () {
      final d = doc(20500);
      // Not 1 in 2: parts and acks alternate, so that loses every ack, and
      // nothing can work over a link that never answers.
      for (var every = 3; every <= 20; every++) {
        for (var phase = 0; phase < every; phase++) {
          for (final reverse in [false, true]) {
            final got = run(d, (n) => n % every == phase, reverse: reverse);
            expect(got, [d], reason: '1 in $every, phase $phase, $reverse');
          }
        }
      }
    });

    test('a replay is acknowledged and not delivered; the past is ignored', () {
      final inc = IncomingDocument();
      final x = doc(3);
      expect(inc.onPart(5, 0, 1, x).document, x);
      expect(inc.onPart(5, 0, 1, x), (next: 1, beyond: 0, document: null));
      expect(inc.onPart(4, 0, 1, x), (next: null, beyond: 0, document: null));
      expect(inc.onPart(6, 0, 0, x).next, isNull);
      expect(inc.onPart(6, 3, 2, x).next, isNull);
      expect(inc.onPart(6, 0, 2, x).next, isNull, reason: 'a short middle part');
      expect(inc.onPart(6, 0, kMaxParts + 1, doc(1000)).next, isNull);
    });
  });

  test('the library describes every layout', () {
    final m = jsonDecode(utf8.decode(encodeLibrary(
      layouts: builtInLayouts(),
      activeId: 'builtin-wheel',
      viewport: const Size(915, 412),
      revision: 4,
    ))) as Map<String, dynamic>;
    expect(m['op'], 'library');
    expect(m['active'], 'builtin-wheel');
    expect((m['layouts'] as List).length, builtInLayouts().length);
    final wheel = (m['layouts'] as List).firstWhere((l) => l['id'] == 'builtin-wheel');
    expect(wheel['motion']['mode'], 'steer');
  });

  test('nonsense requests are ignored', () {
    for (final raw in <Uint8List>[
      Uint8List.fromList([0xFF, 0xFE]),
      utf8.encode('{'),
      utf8.encode('[]'),
      ask({'op': 'format-phone'}),
      ask({'op': 'activate'}),
      ask({'op': 'save', 'layout': 3}),
      ask({'op': 'save', 'layout': {'id': 'x', 'landscape': [], 'portrait': []}}),
      ask({'op': 'rename', 'id': 'x', 'name': '\u0000\n'}),
    ]) {
      expect(LayoutRequest.parse(raw), isNull);
    }
  });

  test('an edit from the PC is clamped like any stranger\'s file', () {
    final r = LayoutRequest.parse(ask({
      'op': 'preview',
      'layout': {
        'id': 'builtin-standard',
        'name': 'x' * 400,
        'motion': {'mode': 'steer', 'steerRange': -5},
        'landscape': [
          {
            'id': 'a',
            'type': 'button',
            'x': 9,
            'y': -9,
            'size': 40,
            'mapping': {'buttons': 0xFFFF},
          },
        ],
      },
    })) as PreviewLayout;
    final c = r.layout.landscape.single;
    expect((c.x, c.y, c.size), (1.0, 0.0, 0.6));
    expect(c.mapping.buttons, 0xF7FF);
    expect(r.layout.name.length, 48);
    expect(r.layout.motion.steerRange, MotionSpec.minSteerRange);
  });

  group('applied', () {
    late Directory dir;
    late AppController app;

    setUp(() async {
      dir = await Directory.systemTemp.createTemp('pp-sync');
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(
        const MethodChannel('plugins.flutter.io/path_provider'),
        (_) async => dir.path,
      );
      app = await AppController.create();
    });

    tearDown(() async {
      app.dispose();
      await dir.delete(recursive: true);
    });

    ControllerLayout edited() => standardLayout()..landscape.first.x = 0.33;
    LayoutRequest request(String op, ControllerLayout l) =>
        LayoutRequest.parse(ask({'op': op, 'layout': l.toJson()}))!;

    test('a preview is shown and never kept', () async {
      await app.applyLayoutRequest(request('preview', edited()));
      expect(app.playedLayout.landscape.first.x, 0.33);
      expect(app.activeLayout.landscape.first.x, isNot(0.33));
      expect(app.data.layouts, isEmpty);

      await app.applyLayoutRequest(const RevertPreview());
      expect(app.playedLayout, same(app.activeLayout));
    });

    test('a save is kept, across a restart', () async {
      await app.applyLayoutRequest(request('save', edited()));
      expect(app.activeLayout.landscape.first.x, 0.33);
      final again = await AppController.create();
      expect(again.activeLayout.landscape.first.x, 0.33);
      again.dispose();
    });

    test('a layout this phone no longer has cannot be brought back', () async {
      final gone = edited()..id = 'layout-deleted';
      await app.applyLayoutRequest(request('preview', gone));
      await app.applyLayoutRequest(request('save', gone));
      expect(app.layoutById('layout-deleted'), isNull);
      expect(app.playedLayout.id, app.activeLayout.id);
    });

    test('an added layout never replaces one of the player\'s own', () async {
      final before = app.layouts.length;
      await app.applyLayoutRequest(request('add', edited()));
      expect(app.layouts.length, before + 1);
      expect(app.layoutById('builtin-standard')!.builtIn, isTrue);
      expect(app.activeLayout.id, startsWith('layout-'));
    });

    test('switch and rename', () async {
      await app.applyLayoutRequest(const ActivateLayout('builtin-wheel'));
      expect(app.activeLayout.name, 'Wheel');
      await app.applyLayoutRequest(const RenameLayout('builtin-wheel', 'Forza'));
      expect(app.activeLayout.name, 'Forza');
      await app.applyLayoutRequest(const ActivateLayout('nope'));
      expect(app.activeLayout.name, 'Forza');
    });
  });
}
