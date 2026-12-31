/// Opening a session over a link that loses packets, against a PC played by a
/// real socket.
library;

import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:phonepad/core/net/connection.dart';
import 'package:phonepad/core/protocol/packets.dart';
import 'package:phonepad/core/store.dart';

void main() {
  late Directory dir;
  late Store store;
  late RawDatagramSocket pc;
  late PhonePadConnection phone;
  final token = Uint8List.fromList(List.filled(32, 7));

  /// Every session request the PC has been sent.
  final requests = <Uint8List>[];

  /// How many to ignore before answering.
  var deaf = 0;

  Uint8List answer() {
    final buf = Uint8List(kSessionRespLen)
      ..setAll(0, [kMagic, kVersion, Msg.sessionResp, 0, 0, 9, 0, 0, 0])
      ..setAll(9, List.filled(16, 3));
    return buf..setAll(25, mac8(token, Uint8List.sublistView(buf, 0, 25)));
  }

  setUp(() async {
    requests.clear();
    deaf = 0;
    dir = await Directory.systemTemp.createTemp('pp-session');
    store = await Store.openAt(File('${dir.path}/s.json'));
    pc = await RawDatagramSocket.bind(InternetAddress.loopbackIPv4, 0);
    pc.listen((e) {
      if (e != RawSocketEvent.read) return;
      for (var d = pc.receive(); d != null; d = pc.receive()) {
        if (peekType(d.data) != Msg.sessionReq) continue;
        requests.add(Uint8List.fromList(d.data));
        if (requests.length > deaf) pc.send(answer(), d.address, d.port);
      }
    });
    store.data.upsertPc(
      PairedPc(serverId: 'aa' * 16, hostname: 'PC', token: hex(token)),
    );
    phone = PhonePadConnection(store);
  });

  tearDown(() async {
    phone.dispose();
    pc.close();
    await dir.delete(recursive: true);
  });

  Future<bool> connect() => phone.connect(DiscoveredPc(
        address: InternetAddress.loopbackIPv4,
        inputPort: pc.port,
        serverId: 'aa' * 16,
        hostname: 'PC',
        backend: '',
        alreadyPaired: true,
        pairingMode: false,
      ));

  test('a lost request is asked again, word for word', () async {
    deaf = 2;
    expect(await connect(), isTrue);
    expect(phone.phase, ConnectionPhase.connected);
    expect(requests.length, 3);
    // The same nonce, so the PC can tell it is the same request.
    expect(requests[1], requests[0]);
    expect(requests[2], requests[0]);
  });

  test('a PC that never answers is reported, not waited on for ever', () async {
    deaf = 99;
    expect(await connect(), isFalse);
    expect(phone.phase, ConnectionPhase.failed);
    expect(requests.length, 4);
  });

  test('giving up mid-request does not connect afterwards', () async {
    deaf = 1;
    final attempt = connect();
    await Future<void>.delayed(const Duration(milliseconds: 200));
    await phone.disconnect();
    expect(await attempt, isFalse);
    await Future<void>.delayed(const Duration(milliseconds: 700));
    expect(phone.phase, ConnectionPhase.idle);
  });
}
