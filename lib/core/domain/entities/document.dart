class Folder {
  final String id;
  final String notebookId;
  final String name;
  final String? parentId;
  final DateTime createdAt;
  final DateTime updatedAt;
  final int sortOrder;
  final bool isExpanded;

  Folder({
    required this.id,
    required this.notebookId,
    required this.name,
    this.parentId,
    required this.createdAt,
    required this.updatedAt,
    this.sortOrder = 0,
    this.isExpanded = true,
  });

  Folder copyWith({
    String? id,
    String? notebookId,
    String? name,
    String? parentId,
    DateTime? createdAt,
    DateTime? updatedAt,
    int? sortOrder,
    bool? isExpanded,
  }) {
    return Folder(
      id: id ?? this.id,
      notebookId: notebookId ?? this.notebookId,
      name: name ?? this.name,
      parentId: parentId ?? this.parentId,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      sortOrder: sortOrder ?? this.sortOrder,
      isExpanded: isExpanded ?? this.isExpanded,
    );
  }

  int getDepth(List<Folder> allFolders) {
    int depth = 0;
    String? currentParentId = parentId;
    while (currentParentId != null && depth < 10) {
      depth++;
      final parent = allFolders.where((f) => f.id == currentParentId).firstOrNull;
      currentParentId = parent?.parentId;
    }
    return depth;
  }

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'notebookId': notebookId,
      'name': name,
      'parentId': parentId,
      'createdAt': createdAt.toIso8601String(),
      'updatedAt': updatedAt.toIso8601String(),
      'sortOrder': sortOrder,
      'isExpanded': isExpanded,
    };
  }

  factory Folder.fromJson(Map<String, dynamic> json) {
    return Folder(
      id: json['id'] as String,
      notebookId: json['notebookId'] as String,
      name: json['name'] as String,
      parentId: json['parentId'] as String?,
      createdAt: DateTime.parse(json['createdAt'] as String),
      updatedAt: DateTime.parse(json['updatedAt'] as String),
      sortOrder: json['sortOrder'] as int? ?? 0,
      isExpanded: json['isExpanded'] as bool? ?? true,
    );
  }
}

class Document {
  final String id;
  final String notebookId;
  final String title;
  final String content;
  final DateTime createdAt;
  final DateTime updatedAt;
  final bool isFavorite;
  final int sortOrder;
  final String? folderId;

  Document({
    required this.id,
    required this.notebookId,
    required this.title,
    this.content = '',
    required this.createdAt,
    required this.updatedAt,
    this.isFavorite = false,
    this.sortOrder = 0,
    this.folderId,
  });

  Document copyWith({
    String? id,
    String? notebookId,
    String? title,
    String? content,
    DateTime? createdAt,
    DateTime? updatedAt,
    bool? isFavorite,
    int? sortOrder,
    String? folderId,
  }) {
    return Document(
      id: id ?? this.id,
      notebookId: notebookId ?? this.notebookId,
      title: title ?? this.title,
      content: content ?? this.content,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      isFavorite: isFavorite ?? this.isFavorite,
      sortOrder: sortOrder ?? this.sortOrder,
      folderId: folderId ?? this.folderId,
    );
  }

  String getPreview([int maxLength = 100]) {
    final cleanContent = content
        .replaceAll(RegExp(r'<[^>]+>'), '')
        .replaceAll('&nbsp;', ' ')
        .trim();
    if (cleanContent.length > maxLength) {
      return '${cleanContent.substring(0, maxLength)}...';
    }
    return cleanContent;
  }

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'notebookId': notebookId,
      'title': title,
      'content': content,
      'createdAt': createdAt.toIso8601String(),
      'updatedAt': updatedAt.toIso8601String(),
      'isFavorite': isFavorite,
      'sortOrder': sortOrder,
      'folderId': folderId,
    };
  }

  factory Document.fromJson(Map<String, dynamic> json) {
    return Document(
      id: json['id'] as String,
      notebookId: json['notebookId'] as String,
      title: json['title'] as String,
      content: json['content'] as String? ?? '',
      createdAt: DateTime.parse(json['createdAt'] as String),
      updatedAt: DateTime.parse(json['updatedAt'] as String),
      isFavorite: json['isFavorite'] as bool? ?? false,
      sortOrder: json['sortOrder'] as int? ?? 0,
      folderId: json['folderId'] as String?,
    );
  }
}

class NotebookItem {
  final dynamic item;
  final bool isFolder;
  final int depth;
  final List<NotebookItem> children;

  NotebookItem({
    required this.item,
    required this.isFolder,
    this.depth = 0,
    this.children = const [],
  });
}
