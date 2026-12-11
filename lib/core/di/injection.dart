import 'dart:async';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'package:path_provider/path_provider.dart';

import 'package:landc_note/core/data/services/note_service.dart';
import 'package:landc_note/core/data/services/todo_service.dart';
import 'package:landc_note/core/data/services/sync_service.dart';
import 'package:landc_note/core/data/services/reminder_service.dart';

class ServiceLocator {
  static final ServiceLocator _instance = ServiceLocator._internal();
  factory ServiceLocator() => _instance;
  ServiceLocator._internal();

  NoteService? _noteService;
  TodoService? _todoService;
  SyncService? _syncService;
  ReminderService? _reminderService;

  NoteService get noteService {
    _ensureInitialized();
    return _noteService!;
  }

  TodoService get todoService {
    _ensureInitialized();
    return _todoService!;
  }

  SyncService get syncService {
    _ensureInitialized();
    return _syncService!;
  }

  ReminderService get reminderService {
    _ensureInitialized();
    return _reminderService!;
  }

  void _ensureInitialized() {
    _noteService ??= NoteService();
    _reminderService ??= ReminderService();
    // TodoService 必须复用 NoteService 的 NoteApp 句柄：
    // 各开一个 NoteApp 会得到两份独立内存副本，交叉写入互相覆盖。
    //
    // 任务写入后立刻对齐一次提醒排期 —— 这是提醒唯一的主干入口。放在这里而不是
    // 每个页面里，是因为写路径分散在待办页/详情页/未来的 CLI/MCP，漏一处就是
    // 「改了提醒时间但系统里还是旧的」，而界面上完全看不出来。
    _todoService ??= TodoService(
      _noteService!,
      onTasksChanged: () => unawaited(_reminderService!.syncTasks(_todoService!.tasks)),
    );
    _syncService ??= SyncService();
  }

  /// 同步初始化（不打开资料库），仅装配服务对象。
  void init() {
    _ensureInitialized();
  }

  /// 启动时调用：装配服务 + 打开 Rust 资料库。
  ///
  /// 资料库落在应用私有目录，Android 是 `/data/data/<pkg>/files/...`，
  /// Windows 是 `%APPDATA%/<pkg>/...`；两端读的是同一个 JSON 结构。
  ///
  /// `library` 仅供测试注入 native 库路径，生产调用不传。
  Future<void> initAsync({String? storagePath, ExternalLibrary? library}) async {
    _ensureInitialized();
    final path = storagePath ?? await _defaultStoragePath();
    await _noteService!.init(path, library: library);
    // 笔记与待办共用同一个 NoteApp，这里补一次待办快照。
    await _todoService!.refresh();
  }

  Future<String> _defaultStoragePath() async {
    final dir = await getApplicationSupportDirectory();
    return '${dir.path}/landc_note.json';
  }
}

final locator = ServiceLocator();
