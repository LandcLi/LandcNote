import 'package:landc_note/core/domain/entities/notebook.dart';
import 'package:landc_note/core/domain/entities/document.dart';

class NoteService {
  final List<Notebook> _notebooks = [];
  final List<Document> _documents = [];
  final List<Folder> _folders = [];
  
  static const int maxFolderDepth = 3;

  List<Notebook> get notebooks => List.unmodifiable(_notebooks);
  List<Document> get documents => List.unmodifiable(_documents);
  List<Folder> get folders => List.unmodifiable(_folders);

  NoteService() {
    _notebooks.add(Notebook(
      id: 'default',
      name: '默认笔记本',
      createdAt: DateTime.now(),
      updatedAt: DateTime.now(),
      isExpanded: true,
    ));
  }

  Future<Notebook> createNotebook(String name) async {
    final now = DateTime.now();
    final notebook = Notebook(
      id: _generateId(),
      name: name,
      createdAt: now,
      updatedAt: now,
      isExpanded: true,
    );
    _notebooks.add(notebook);
    return notebook;
  }

  Future<void> updateNotebook(Notebook notebook) async {
    final index = _notebooks.indexWhere((n) => n.id == notebook.id);
    if (index != -1) {
      _notebooks[index] = notebook.copyWith(updatedAt: DateTime.now());
    }
  }

  Future<void> deleteNotebook(String id) async {
    _notebooks.removeWhere((n) => n.id == id);
    _documents.removeWhere((d) => d.notebookId == id);
    _folders.removeWhere((f) => f.notebookId == id);
  }

  Notebook? getNotebook(String id) {
    try {
      return _notebooks.firstWhere((n) => n.id == id);
    } catch (_) {
      return null;
    }
  }

  Future<Folder> createFolder({
    required String notebookId,
    required String name,
    String? parentId,
  }) async {
    if (parentId != null) {
      final parentDepth = _getFolderDepth(parentId);
      if (parentDepth >= maxFolderDepth) {
        throw Exception('已达到最大层级限制（${maxFolderDepth + 1}层）');
      }
    }
    
    final now = DateTime.now();
    final folder = Folder(
      id: _generateId(),
      notebookId: notebookId,
      name: name,
      parentId: parentId,
      createdAt: now,
      updatedAt: now,
    );
    _folders.add(folder);
    return folder;
  }

  int _getFolderDepth(String folderId) {
    int depth = 0;
    String? currentId = folderId;
    while (currentId != null && depth < 10) {
      final folder = _folders.where((f) => f.id == currentId).firstOrNull;
      if (folder == null) break;
      depth++;
      currentId = folder.parentId;
    }
    return depth;
  }

  Future<void> updateFolder(Folder folder) async {
    final index = _folders.indexWhere((f) => f.id == folder.id);
    if (index != -1) {
      _folders[index] = folder.copyWith(updatedAt: DateTime.now());
    }
  }

  Future<void> deleteFolder(String id, {bool recursive = true}) async {
    if (recursive) {
      _deleteFolderRecursive(id);
    } else {
      _folders.removeWhere((f) => f.id == id);
      _documents.removeWhere((d) => d.folderId == id);
    }
  }

  void _deleteFolderRecursive(String folderId) {
    final childFolders = _folders.where((f) => f.parentId == folderId);
    for (final child in childFolders) {
      _deleteFolderRecursive(child.id);
    }
    _documents.removeWhere((d) => d.folderId == folderId);
    _folders.removeWhere((f) => f.id == folderId);
  }

  List<Folder> getFoldersByNotebook(String notebookId, {String? parentId}) {
    return _folders.where((f) {
      if (f.notebookId != notebookId) return false;
      return f.parentId == parentId;
    }).toList();
  }

  List<Folder> getChildFolders(String parentId) {
    return _folders.where((f) => f.parentId == parentId).toList();
  }

  Future<Document> createDocument({
    required String notebookId,
    required String title,
    String content = '',
    String? folderId,
  }) async {
    final now = DateTime.now();
    final document = Document(
      id: _generateId(),
      notebookId: notebookId,
      title: title,
      content: content,
      createdAt: now,
      updatedAt: now,
      folderId: folderId,
    );
    _documents.add(document);
    return document;
  }

  Future<void> updateDocument(Document document) async {
    final index = _documents.indexWhere((d) => d.id == document.id);
    if (index != -1) {
      _documents[index] = document.copyWith(updatedAt: DateTime.now());
    }
  }

  Future<void> deleteDocument(String id) async {
    _documents.removeWhere((d) => d.id == id);
  }

  Document? getDocument(String id) {
    try {
      return _documents.firstWhere((d) => d.id == id);
    } catch (_) {
      return null;
    }
  }

  List<Document> getDocumentsByNotebook(String notebookId) {
    return _documents.where((d) => d.notebookId == notebookId).toList();
  }

  List<Document> getDocumentsByFolder(String? folderId, String notebookId) {
    return _documents.where((d) {
      if (d.notebookId != notebookId) return false;
      return d.folderId == folderId;
    }).toList();
  }

  List<NotebookItem> getNotebookItems(String notebookId, {String? parentFolderId, int depth = 0}) {
    final items = <NotebookItem>[];
    
    final folders = getFoldersByNotebook(notebookId, parentId: parentFolderId);
    for (final folder in folders) {
      items.add(NotebookItem(
        item: folder,
        isFolder: true,
        depth: depth,
      ));
    }
    
    final documents = getDocumentsByFolder(parentFolderId, notebookId);
    for (final doc in documents) {
      items.add(NotebookItem(
        item: doc,
        isFolder: false,
        depth: depth,
      ));
    }
    
    return items;
  }

  List<Document> searchDocuments(String query, {String? notebookId}) {
    if (query.isEmpty) return [];
    final lowerQuery = query.toLowerCase();
    return _documents.where((d) {
      if (notebookId != null && d.notebookId != notebookId) return false;
      return d.title.toLowerCase().contains(lowerQuery) ||
          d.content.toLowerCase().contains(lowerQuery);
    }).toList();
  }

  String _generateId() {
    return DateTime.now().millisecondsSinceEpoch.toString();
  }
}
