/// Application state: storage, layouts, settings and the connection.
///
/// Held above the widget tree and passed down. Note that this notifies for
/// *structural* changes only — connecting, switching layout, editing. Touch
/// input never routes through here; it goes straight from the touch router to
/// the transport, which is what keeps the hot path free of rebuilds.
library;

import 'dart:ui' show Size;

import 'package:flutter/foundation.dart';

import 'core/demo.dart';
import 'core/layout_sync.dart';
import 'core/net/connection.dart';
import 'core/store.dart';
import 'model/layout.dart';
import 'model/presets.dart';
import 'platform/phonepad_platform.dart';

class AppController extends ChangeNotifier {
  AppController._(this.store, this.connection) {
    connection.addListener(notifyListeners);
    connection.onLayoutsWanted = shareLayouts;
    connection.onDocument = _onDocument;
    _loadLayouts();
  }

  final Store store;
  final PhonePadConnection connection;

  final List<ControllerLayout> layouts = [];
  DisplayInfo display = const DisplayInfo();
  LinkInfo link = LinkInfo.empty;

  AppSettings get settings => store.data.settings;
  AppData get data => store.data;

  static Future<AppController> create() async {
    final store = await Store.open();

    // Name ourselves after the actual handset, so the PC's device list reads
    // "Galaxy S24 Ultra" rather than "Android phone".
    final name = demoOr(await PhonePadPlatform.deviceName(), kDemoDeviceName);
    if (store.data.deviceName != name) {
      store.data.deviceName = name;
      await store.save();
    }

    final controller = AppController._(store, PhonePadConnection(store));
    await controller.refreshPlatformInfo();
    return controller;
  }

  Future<void> refreshPlatformInfo() async {
    display = await PhonePadPlatform.displayInfo();
    link = await PhonePadPlatform.linkInfo();
    notifyListeners();
  }

  // --- layouts ---------------------------------------------------------------

  void _loadLayouts() {
    layouts
      ..clear()
      ..addAll(builtInLayouts());

    for (final raw in store.data.layouts) {
      try {
        final l = ControllerLayout.fromJson(raw);
        // A saved layout with a built-in id is an edited copy of that preset;
        // it takes the pristine version's place in the list. Its *place*
        // matters: a player who never picked a layout is on the first one, and
        // moving an edited Standard to the end used to put them on Racing at
        // the next launch.
        final i = layouts.indexWhere((existing) => existing.id == l.id);
        if (i >= 0) {
          layouts[i] = l;
        } else {
          layouts.add(l);
        }
      } catch (e) {
        debugPrint('PhonePad: skipping unreadable layout: $e');
      }
    }
  }

  ControllerLayout get activeLayout {
    final id = settings.activeLayoutId;
    return layoutById(id) ?? layouts.first;
  }

  ControllerLayout? layoutById(String? id) =>
      layouts.where((l) => l.id == id).firstOrNull;

  // --- editing from the PC ---------------------------------------------------

  /// A layout being edited on the PC, shown on the controller but not kept.
  ControllerLayout? _preview;

  /// What the controller should be showing.
  ControllerLayout get playedLayout => _preview ?? activeLayout;

  Size _viewport = const Size(915, 412);
  int _revision = 0;

  /// The controller's area on screen, so the PC draws this phone's proportions.
  void setViewport(Size size) {
    if (size == _viewport || size.isEmpty) return;
    _viewport = size;
    shareLayouts();
  }

  /// [notify] is false when a screen is being torn down, where telling the rest
  /// of the tree to rebuild is not allowed.
  void endPreview({bool notify = true}) {
    if (_preview == null) return;
    _preview = null;
    if (notify) notifyListeners();
  }

  /// Describe every layout to the companion, if there is one that listens.
  void shareLayouts() {
    if (!connection.layoutsSupported) return;
    connection.sendDocument(encodeLibrary(
      layouts: layouts,
      activeId: activeLayout.id,
      viewport: _viewport,
      revision: ++_revision,
    ));
  }

  void _onDocument(Uint8List document) {
    final request = LayoutRequest.parse(document);
    if (request != null) applyLayoutRequest(request);
  }

  /// Everything but a preview ends by describing the result, including a
  /// request that could not be honoured, so the PC never shows a wish as fact.
  Future<void> applyLayoutRequest(LayoutRequest request) async {
    switch (request) {
      case PreviewLayout(:final layout):
        // Only a layout this phone still has; it may have been deleted here
        // while being edited there.
        if (layoutById(layout.id) == null) break;
        _preview = layout;
        notifyListeners();
        return;
      case RevertPreview():
        endPreview();
      case ActivateLayout(:final id):
        _preview = null;
        if (layoutById(id) != null) await setActiveLayout(id);
      case SaveLayout(:final layout):
        _preview = null;
        if (layoutById(layout.id) != null) await saveLayout(layout);
      case AddLayout(:final layout):
        _preview = null;
        layout.id = 'layout-${DateTime.now().microsecondsSinceEpoch}';
        await saveLayout(layout);
        await setActiveLayout(layout.id);
      case RenameLayout(:final id, :final name):
        final layout = layoutById(id);
        if (layout != null) await renameLayout(layout, name);
    }
    shareLayouts();
  }

  Future<void> setActiveLayout(String id) async {
    settings.activeLayoutId = id;
    await store.save();
    notifyListeners();
    shareLayouts();
  }

  Future<void> saveLayout(ControllerLayout layout) async {
    // An edited built-in stops being pristine.
    layout.builtIn = false;

    final index = layouts.indexWhere((l) => l.id == layout.id);
    if (index >= 0) {
      layouts[index] = layout;
    } else {
      layouts.add(layout);
    }

    store.data.layouts
      ..removeWhere((raw) => raw['id'] == layout.id)
      ..add(layout.toJson());
    await store.save();
    notifyListeners();
    shareLayouts();
  }

  Future<ControllerLayout> duplicateLayout(
    ControllerLayout source,
    String name,
  ) async {
    final copy = source.copyWith(
      id: 'layout-${DateTime.now().microsecondsSinceEpoch}',
      name: name,
      builtIn: false,
    );
    await saveLayout(copy);
    await setActiveLayout(copy.id);
    return copy;
  }

  Future<void> renameLayout(ControllerLayout layout, String name) async {
    layout.name = name;
    await saveLayout(layout);
  }

  Future<void> deleteLayout(ControllerLayout layout) async {
    layouts.removeWhere((l) => l.id == layout.id);
    store.data.layouts.removeWhere((raw) => raw['id'] == layout.id);

    // Deleting the edited version of a preset restores the original rather
    // than leaving a gap.
    final preset = builtInLayouts().where((b) => b.id == layout.id).firstOrNull;
    if (preset != null) layouts.add(preset);

    if (settings.activeLayoutId == layout.id) {
      settings.activeLayoutId = layouts.isEmpty ? null : layouts.first.id;
    }
    await store.save();
    notifyListeners();
  }

  /// Throw away edits to a preset and reinstate the shipped arrangement.
  Future<void> resetLayout(ControllerLayout layout) async {
    final preset = builtInLayouts().where((b) => b.id == layout.id).firstOrNull;
    if (preset == null) return;
    layouts[layouts.indexWhere((l) => l.id == layout.id)] = preset;
    store.data.layouts.removeWhere((raw) => raw['id'] == layout.id);
    await store.save();
    notifyListeners();
  }

  // --- settings --------------------------------------------------------------

  Future<void> updateSettings(void Function(AppSettings s) change) async {
    change(settings);
    await store.save();
    notifyListeners();
  }

  Future<void> forgetPc(String serverId) async {
    store.data.forgetPc(serverId);
    await store.save();
    notifyListeners();
  }

  // --- connection ------------------------------------------------------------

  /// Discovery across every local link the phone has, including a hotspot or
  /// USB tethering it is providing itself. Re-read each time: turning the
  /// hotspot on is exactly the kind of change a search should notice.
  Future<List<DiscoveredPc>> discover() async {
    link = await PhonePadPlatform.linkInfo();
    notifyListeners();
    return connection.discover(link: link);
  }

  @override
  void dispose() {
    connection.removeListener(notifyListeners);
    connection.dispose();
    super.dispose();
  }
}
