import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/domain/entities/notebook.dart';
import 'package:landc_note/src/rust/api/note.dart' as rust;
import 'package:landc_note/src/rust/frb_generated.dart' show RustLib;

/// 笔记领域服务。
///
/// **这一层是薄壳**：所有数据规则（层级上限、级联删除、自动标题、搜索）
/// 都在 Rust 的 `core-note` crate 里，桌面端 Tauri 壳与 CLI 调的是同一份实现。
/// 这里只负责三件事：
///   1. 把 DTO 映射成 UI 用的实体；
///   2. 维护一份内存快照，让 UI 的同步 getter 直接可读（避免每帧跨 FFI）；
///   3. 写操作后刷新快照。
class NoteService {
  /// 文件夹最大层级，与 Rust 侧 `MAX_FOLDER_DEPTH` 保持一致。
  static const int maxFolderDepth = 3;

  rust.NoteApp? _app;

  List<Notebook> _notebooks = const [];
  List<Folder> _folders = const [];
  List<Document> _documents = const [];

  String? storagePath;
  bool get isReady => _app != null;

  /// 供同一进程内的其它服务（如 [TodoService]）复用同一个 Rust 句柄。
  /// 各自 `open` 会得到两份独立的内存副本，交叉写入会互相覆盖。
  rust.NoteApp? get app => _app;

  List<Notebook> get notebooks => List.unmodifiable(_notebooks);
  List<Folder> get folders => List.unmodifiable(_folders);
  List<Document> get documents => List.unmodifiable(_documents);

  /// 打开资料库。`path` 由宿主决定（Flutter 用 AppSupport 目录）。
  ///
  /// `library` 仅供测试注入：`flutter test` 里需要显式指定 native 库路径，
  /// 因为 Dart VM 的动态库搜索路径与打包后的 App 不同。生产调用不传，行为不变。
  Future<void> init(String path, {ExternalLibrary? library}) async {
    await RustLib.init(externalLibrary: library);
    _app = await rust.NoteApp.open(path: path);
    storagePath = path;
    await _refresh();
  }

  Future<void> _refresh() async {
    final snapshot = await _app!.snapshot();
    _notebooks = snapshot.notebooks.map(_toNotebook).toList(growable: false);
    _folders = snapshot.folders.map(_toFolder).toList(growable: false);
    _documents = snapshot.documents.map(_toDocument).toList(growable: false);
  }

  // ---------------- 笔记本 ----------------

  Future<Notebook> createNotebook(String name, {String? color}) async {
    final dto = await _app!.createNotebook(name: name, color: color);
    await _refresh();
    return _toNotebook(dto);
  }

  Future<void> updateNotebook(Notebook notebook) async {
    await _app!.renameNotebook(id: notebook.id, name: notebook.name);
    await _refresh();
  }

  Future<void> deleteNotebook(String id) async {
    await _app!.deleteNotebook(id: id);
    await _refresh();
  }

  Notebook? getNotebook(String id) {
    for (final n in _notebooks) {
      if (n.id == id) return n;
    }
    return null;
  }

  // ---------------- 文件夹 ----------------

  Future<Folder> createFolder({
    required String notebookId,
    required String name,
    String? parentId,
  }) async {
    final dto = await _app!.createFolder(
      notebookId: notebookId,
      name: name,
      parentId: parentId,
    );
    await _refresh();
    return _toFolder(dto);
  }

  Future<void> updateFolder(Folder folder) async {
    await _app!.renameFolder(id: folder.id, name: folder.name);
    await _refresh();
  }

  Future<void> deleteFolder(String id, {bool recursive = true}) async {
    await _app!.deleteFolder(id: id, recursive: recursive);
    await _refresh();
  }

  List<Folder> getFoldersByNotebook(String notebookId, {String? parentId}) {
    final list = _folders
        .where((f) => f.notebookId == notebookId && f.parentId == parentId)
        .toList();
    list.sort((a, b) => a.sortOrder != b.sortOrder
        ? a.sortOrder - b.sortOrder
        : a.name.compareTo(b.name));
    return list;
  }

  List<Folder> getChildFolders(String parentId) {
    return _folders.where((f) => f.parentId == parentId).toList();
  }

  int folderDepth(String folderId) {
    var depth = 0;
    Folder? cursor = _folder(folderId);
    while (cursor != null && depth < 16) {
      depth++;
      cursor = cursor.parentId == null ? null : _folder(cursor.parentId!);
    }
    return depth;
  }

  Folder? _folder(String id) {
    for (final f in _folders) {
      if (f.id == id) return f;
    }
    return null;
  }

  // ---------------- 文档 ----------------

  Future<Document> createDocument({
    required String notebookId,
    required String title,
    String content = '',
    String? folderId,
  }) async {
    final dto = await _app!.createDocument(
      notebookId: notebookId,
      title: title,
      content: content,
      folderId: folderId,
    );
    await _refresh();
    return _toDocument(dto);
  }

  /// 按字段差异分发到具体的原子操作，避免为了改收藏而整条覆盖。
  Future<void> updateDocument(Document document) async {
    final old = getDocument(document.id);
    if (old == null) return;
    if (old.title != document.title) {
      await _app!.renameDocument(id: document.id, title: document.title);
    }
    if (old.isFavorite != document.isFavorite) {
      await _app!.toggleFavorite(id: document.id);
    }
    if (old.folderId != document.folderId) {
      await _app!
          .moveDocument(id: document.id, folderId: document.folderId);
    }
    if (old.content != document.content) {
      await _app!
          .updateDocumentContent(id: document.id, content: document.content);
    }
    await _refresh();
  }

  /// 只改正文（编辑器保存走这里，标题由 Rust 侧自动补全）。
  Future<Document> saveContent(String id, String content) async {
    final dto = await _app!.updateDocumentContent(id: id, content: content);
    await _refresh();
    return _toDocument(dto);
  }

  /// 正文与标题一起保存。
  ///
  /// 标题留空时**不在 Dart 侧算标题**，而是先把标题清空、再写一次正文，
  /// 由 core 的 `auto_title` 去生成（它只在该文档标题为空时才动手）。
  /// 这样「取正文首行作为标题」这条规则在整个产品里只有一份实现，
  /// 桌面端、CLI、移动端不会各算各的。
  Future<Document> saveDocumentWithContent({
    required String id,
    required String title,
    required String content,
  }) async {
    if (title.trim().isEmpty) {
      await _app!.renameDocument(id: id, title: '');
      final dto = await _app!.updateDocumentContent(id: id, content: content);
      await _refresh();
      return _toDocument(dto);
    }
    await _app!.renameDocument(id: id, title: title);
    final dto = await _app!.updateDocumentContent(id: id, content: content);
    await _refresh();
    return _toDocument(dto);
  }

  /// 最近编辑过的文档，排序规则由 core 决定。
  Future<List<Document>> recentDocuments({int limit = 5}) async {
    final dtos = await _app!.recentDocuments(limit: limit);
    return dtos.map(_toDocument).toList(growable: false);
  }

  Future<void> deleteDocument(String id) async {
    await _app!.deleteDocument(id: id);
    await _refresh();
  }

  Document? getDocument(String id) {
    for (final d in _documents) {
      if (d.id == id) return d;
    }
    return null;
  }

  List<Document> getDocumentsByNotebook(String notebookId) {
    final list = _documents.where((d) => d.notebookId == notebookId).toList();
    list.sort((a, b) => b.updatedAt.compareTo(a.updatedAt));
    return list;
  }

  List<Document> getDocumentsByFolder(String? folderId, String notebookId) {
    final list = _documents
        .where((d) => d.notebookId == notebookId && d.folderId == folderId)
        .toList();
    list.sort((a, b) {
      if (a.sortOrder != b.sortOrder) return a.sortOrder - b.sortOrder;
      return b.updatedAt.compareTo(a.updatedAt);
    });
    return list;
  }

  List<NotebookItem> getNotebookItems(
    String notebookId, {
    String? parentFolderId,
    int depth = 0,
  }) {
    final items = <NotebookItem>[];
    for (final folder
        in getFoldersByNotebook(notebookId, parentId: parentFolderId)) {
      items.add(NotebookItem(item: folder, isFolder: true, depth: depth));
    }
    for (final doc in getDocumentsByFolder(parentFolderId, notebookId)) {
      items.add(NotebookItem(item: doc, isFolder: false, depth: depth));
    }
    return items;
  }

  // ---------------- 搜索 ----------------

  /// 搜索由 Rust 侧执行（大小写不敏感、含正文、带上下文片段），
  /// 这里把命中的 id 映射回缓存实体，保持 UI 的数据形状不变。
  ///
  /// 同步返回是刻意的：搜索是纯内存扫描，UI 在 build 里直接过滤即可，
  /// 不必为它引入 FutureBuilder。
  List<Document> searchDocuments(String query, {String? notebookId}) {
    if (query.trim().isEmpty) return const [];
    final hits = _app!.search(query: query, notebookId: notebookId);
    final results = <Document>[];
    for (final hit in hits) {
      if (hit.kind != rust.SearchKindDto.document) continue;
      final doc = getDocument(hit.id);
      if (doc != null) results.add(doc);
    }
    return results;
  }

  Future<rust.CoreStatsDto> stats() => _app!.stats();

  // ---------------- DTO -> 实体 ----------------

  /// `PlatformInt64` 在 io / 移动端就是 `int`，这里统一按毫秒时间戳转换。
  static DateTime _time(int ms) => DateTime.fromMillisecondsSinceEpoch(ms);

  static Notebook _toNotebook(rust.NotebookDto dto) => Notebook(
        id: dto.id,
        name: dto.name,
        createdAt: _time(dto.createdAt),
        updatedAt: _time(dto.updatedAt),
        color: dto.color,
        sortOrder: dto.sortOrder,
        parentId: dto.parentId,
        isExpanded: dto.isExpanded,
      );

  static Folder _toFolder(rust.FolderDto dto) => Folder(
        id: dto.id,
        notebookId: dto.notebookId,
        name: dto.name,
        parentId: dto.parentId,
        createdAt: _time(dto.createdAt),
        updatedAt: _time(dto.updatedAt),
        sortOrder: dto.sortOrder,
        isExpanded: dto.isExpanded,
      );

  static Document _toDocument(rust.DocumentDto dto) => Document(
        id: dto.id,
        notebookId: dto.notebookId,
        title: dto.title,
        content: dto.content,
        createdAt: _time(dto.createdAt),
        updatedAt: _time(dto.updatedAt),
        isFavorite: dto.isFavorite,
        sortOrder: dto.sortOrder,
        folderId: dto.folderId,
        preview: dto.preview,
      );
}
