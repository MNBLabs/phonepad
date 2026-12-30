/// The phone's half of editing layouts from the PC.
///
/// The phone owns the layouts. It describes them all to the companion, and the
/// companion asks for changes; every change is checked here exactly as a file
/// from a stranger would be, applied, and then described again, so what the PC
/// shows is always what the phone really has.
///
/// See "Layouts" in `protocol/PROTOCOL.md`.
library;

import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui' show Size;

import '../model/layout.dart';
import '../model/layout_file.dart';

/// Everything the companion needs to draw this phone's controller.
Uint8List encodeLibrary({
  required List<ControllerLayout> layouts,
  required String activeId,
  required Size viewport,
  required int revision,
}) =>
    utf8.encode(jsonEncode({
      'op': 'library',
      'revision': revision,
      'active': activeId,
      'width': viewport.width,
      'height': viewport.height,
      'layouts': [for (final l in layouts) l.toJson()],
    }));

/// What the PC asked for.
sealed class LayoutRequest {
  const LayoutRequest();

  /// Null for anything malformed or unknown. A newer companion may ask for
  /// something this version has never heard of; ignoring it is the answer.
  static LayoutRequest? parse(Uint8List document) {
    final Object? raw;
    try {
      raw = jsonDecode(utf8.decode(document));
    } on FormatException {
      return null;
    }
    if (raw is! Map<String, dynamic>) return null;
    final id = raw['id'];
    switch (raw['op']) {
      case 'revert':
        return const RevertPreview();
      case 'activate' when id is String:
        return ActivateLayout(id);
      case 'rename' when id is String && raw['name'] is String:
        final name = cleanLayoutName(raw['name'] as String);
        return name.isEmpty ? null : RenameLayout(id, name);
      case 'preview' || 'save' || 'add':
        final body = raw['layout'];
        if (body is! Map<String, dynamic>) return null;
        final layoutId = body['id'];
        final layout = sanitiseLayout(
          body,
          id: layoutId is String ? layoutId : '',
        );
        if (layout == null) return null;
        return switch (raw['op']) {
          'preview' => PreviewLayout(layout),
          'save' => SaveLayout(layout),
          _ => AddLayout(layout),
        };
    }
    return null;
  }
}

class ActivateLayout extends LayoutRequest {
  const ActivateLayout(this.id);
  final String id;
}

/// Show it on the controller; keep nothing.
class PreviewLayout extends LayoutRequest {
  const PreviewLayout(this.layout);
  final ControllerLayout layout;
}

class RevertPreview extends LayoutRequest {
  const RevertPreview();
}

class SaveLayout extends LayoutRequest {
  const SaveLayout(this.layout);
  final ControllerLayout layout;
}

/// Keep it as a new layout beside the others.
class AddLayout extends LayoutRequest {
  const AddLayout(this.layout);
  final ControllerLayout layout;
}

class RenameLayout extends LayoutRequest {
  const RenameLayout(this.id, this.name);
  final String id;
  final String name;
}
