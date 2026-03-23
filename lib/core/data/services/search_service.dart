import 'package:landc_note/core/data/services/note_service.dart';
import 'package:landc_note/core/data/services/todo_service.dart';

class SearchResult {
  final String id;
  final String type;
  final String title;
  final String? preview;
  final DateTime updatedAt;

  SearchResult({
    required this.id,
    required this.type,
    required this.title,
    this.preview,
    required this.updatedAt,
  });
}

class SearchService {
  NoteService? _noteService;
  TodoService? _todoService;

  void init(NoteService noteService, TodoService todoService) {
    _noteService = noteService;
    _todoService = todoService;
  }

  List<SearchResult> search(String query) {
    if (query.isEmpty) return [];

    final results = <SearchResult>[];

    if (_noteService != null) {
      final documents = _noteService!.searchDocuments(query);
      for (final doc in documents) {
        results.add(SearchResult(
          id: doc.id,
          type: 'note',
          title: doc.title,
          preview: doc.getPreview(100),
          updatedAt: doc.updatedAt,
        ));
      }
    }

    if (_todoService != null) {
      final tasks = _todoService!.searchTasks(query);
      for (final task in tasks) {
        results.add(SearchResult(
          id: task.id,
          type: 'task',
          title: task.title,
          preview: task.description.isNotEmpty ? task.description : null,
          updatedAt: task.updatedAt,
        ));
      }
    }

    results.sort((a, b) => b.updatedAt.compareTo(a.updatedAt));

    return results;
  }

  List<SearchResult> searchByType(String query, String type) {
    final allResults = search(query);
    return allResults.where((r) => r.type == type).toList();
  }
}
