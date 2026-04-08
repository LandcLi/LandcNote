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

  void init() {
    _ensureInitialized();
  }
}

final locator = ServiceLocator();
