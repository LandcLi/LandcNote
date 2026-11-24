import 'package:path_provider/path_provider.dart';

import 'package:landc_note/core/data/services/note_service.dart';
import 'package:landc_note/core/data/services/todo_service.dart';
import 'package:landc_note/core/data/services/search_service.dart';
import 'package:landc_note/core/data/services/sync_service.dart';
import 'package:landc_note/core/data/services/reminder_service.dart';

class ServiceLocator {
  static final ServiceLocator _instance = ServiceLocator._internal();
  factory ServiceLocator() => _instance;
  ServiceLocator._internal();

  NoteService? _noteService;
  TodoService? _todoService;
  SearchService? _searchService;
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

  SearchService get searchService {
    _ensureInitialized();
    return _searchService!;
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
    _todoService ??= TodoService();
    _searchService ??= SearchService()..init(_noteService!, _todoService!);
    _syncService ??= SyncService();
    _reminderService ??= ReminderService();
  }

  /// 同步初始化（不打开资料库），仅装配服务对象。
  void init() {
    _ensureInitialized();
  }

  /// 启动时调用：装配服务 + 打开 Rust 资料库。
  ///
  /// 资料库落在应用私有目录，Android 是 `/data/data/<pkg>/files/...`，
  /// Windows 是 `%APPDATA%/<pkg>/...`；两端读的是同一个 JSON 结构。
  Future<void> initAsync({String? storagePath}) async {
    _ensureInitialized();
    final path = storagePath ?? await _defaultStoragePath();
    await _noteService!.init(path);
  }

  Future<String> _defaultStoragePath() async {
    final dir = await getApplicationSupportDirectory();
    return '${dir.path}/landc_note.json';
  }
}

final locator = ServiceLocator();
