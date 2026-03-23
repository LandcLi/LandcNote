import 'package:landc_note/core/data/services/note_service.dart';
import 'package:landc_note/core/data/services/todo_service.dart';
import 'package:landc_note/core/data/services/search_service.dart';
import 'package:landc_note/core/data/services/sync_service.dart';
import 'package:landc_note/core/data/services/reminder_service.dart';

class ServiceLocator {
  static final ServiceLocator _instance = ServiceLocator._internal();
  factory ServiceLocator() => _instance;
  ServiceLocator._internal();
  
  late final NoteService noteService;
  late final TodoService todoService;
  late final SearchService searchService;
  late final SyncService syncService;
  late final ReminderService reminderService;
  
  void init() {
    noteService = NoteService();
    todoService = TodoService();
    searchService = SearchService();
    syncService = SyncService();
    reminderService = ReminderService();
    
    searchService.init(noteService, todoService);
  }
}

final locator = ServiceLocator();
