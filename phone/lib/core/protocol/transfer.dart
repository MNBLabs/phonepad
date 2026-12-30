/// Moving a document (the layout library, an edited layout) over the session.
///
/// The Dart half of `companion/crates/pp-protocol/src/transfer.rs`, with the
/// same rules: parts of at most [kPartPayload] bytes, acknowledgements that say
/// which have arrived, and only the missing ones resent. Pure state; the caller
/// owns the socket and the clock.
library;

import 'dart:math' as math;
import 'dart:typed_data';

const int kPartPayload = 1000;
const int kMaxDocument = 512 * 1024;
const int kMaxParts = (kMaxDocument + kPartPayload - 1) ~/ kPartPayload;

const int _window = 8;
const int _resendAfterMs = 120;
const int _maxResends = 25;

/// A document on its way out.
class OutgoingDocument {
  OutgoingDocument(this.id, this._data, int nowMs)
      : assert(_data.isNotEmpty && _data.length <= kMaxDocument),
        count = (_data.length + kPartPayload - 1) ~/ kPartPayload,
        _lastActivityMs = nowMs;

  final int id;
  final Uint8List _data;
  final int count;

  /// Parts the PC is known to have.
  late final List<bool> _held = List.filled(count, false);

  /// Everything before this has arrived.
  int _acked = 0;

  /// Everything before this has been sent at least once.
  int _sent = 0;
  int _lastActivityMs;
  int _resends = 0;

  bool get isDone => _acked >= count;
  bool get hasFailed => _resends > _maxResends;

  /// Which parts to put on the wire now.
  List<int> poll(int nowMs) {
    if (isDone || hasFailed) return const [];
    final out = <int>[];
    if (_sent > _acked && nowMs - _lastActivityMs >= _resendAfterMs) {
      // Only what is missing. Resending the whole window would repeat the same
      // burst, and a loss pattern that lined up with it would drop the same
      // part every time.
      for (var i = _acked; i < _sent; i++) {
        if (!_held[i]) out.add(i);
      }
      _resends++;
    }
    final end = math.min(_acked + _window, count);
    for (; _sent < end; _sent++) {
      out.add(_sent);
    }
    if (out.isNotEmpty) _lastActivityMs = nowMs;
    return out;
  }

  Uint8List part(int index) => Uint8List.sublistView(
        _data,
        index * kPartPayload,
        math.min((index + 1) * kPartPayload, _data.length),
      );

  /// What the PC has: every part before [next], and part `next + 1 + i` for
  /// each bit `i` of [beyond].
  void onAck(int id, int next, int beyond, int nowMs) {
    if (id != this.id || next < _acked || next > count) return;
    var news = next > _acked;
    _acked = next;
    _sent = math.max(_sent, next);
    for (var i = 0; i < 16; i++) {
      final part = next + 1 + i;
      if (beyond & (1 << i) != 0 && part < _sent && !_held[part]) {
        _held[part] = true;
        news = true;
      }
    }
    if (!news) return;
    _lastActivityMs = nowMs;
    _resends = 0;
  }
}

/// Reassembles documents arriving from the PC, one at a time.
///
/// Ids only go up: a newer document replaces an unfinished older one, and a
/// finished one is never delivered twice, however often it is replayed.
class IncomingDocument {
  int _id = 0;
  List<Uint8List?> _parts = const [];
  int _doneId = 0;
  int _doneCount = 0;

  /// Returns what to acknowledge with (see [OutgoingDocument.onAck]), or a null
  /// `next` to stay silent, and the document if this part completed it.
  ({int? next, int beyond, Uint8List? document}) onPart(
    int id,
    int index,
    int count,
    Uint8List payload,
  ) {
    const ignored = (next: null, beyond: 0, document: null);
    final shapeOk = count > 0 &&
        count <= kMaxParts &&
        index < count &&
        payload.isNotEmpty &&
        payload.length <= kPartPayload &&
        (index + 1 == count || payload.length == kPartPayload);
    if (!shapeOk || id == 0) return ignored;
    if (id == _doneId) return (next: _doneCount, beyond: 0, document: null);
    if (id < _doneId || id < _id) return ignored;
    if (id > _id || _parts.isEmpty) {
      _id = id;
      _parts = List.filled(count, null);
    }
    if (_parts.length != count) return ignored;
    // A copy: the datagram's buffer is not ours to keep.
    _parts[index] ??= Uint8List.fromList(payload);

    final gap = _parts.indexWhere((p) => p == null);
    if (gap >= 0) {
      var beyond = 0;
      for (var i = 0; i < 16; i++) {
        final part = gap + 1 + i;
        if (part < count && _parts[part] != null) beyond |= 1 << i;
      }
      return (next: gap, beyond: beyond, document: null);
    }

    final whole = BytesBuilder(copy: false);
    for (final p in _parts) {
      whole.add(p!);
    }
    _parts = const [];
    _doneId = id;
    _doneCount = count;
    return (next: count, beyond: 0, document: whole.takeBytes());
  }
}
