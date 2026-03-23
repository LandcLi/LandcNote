class Notebook {
  final String id;
  final String name;
  final DateTime createdAt;
  final DateTime updatedAt;
  final String color;
  final int sortOrder;
  final String? parentId;
  final bool isExpanded;

  Notebook({
    required this.id,
    required this.name,
    required this.createdAt,
    required this.updatedAt,
    this.color = '#2196F3',
    this.sortOrder = 0,
    this.parentId,
    this.isExpanded = true,
  });

  Notebook copyWith({
    String? id,
    String? name,
    DateTime? createdAt,
    DateTime? updatedAt,
    String? color,
    int? sortOrder,
    String? parentId,
    bool? isExpanded,
  }) {
    return Notebook(
      id: id ?? this.id,
      name: name ?? this.name,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      color: color ?? this.color,
      sortOrder: sortOrder ?? this.sortOrder,
      parentId: parentId ?? this.parentId,
      isExpanded: isExpanded ?? this.isExpanded,
    );
  }

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'name': name,
      'createdAt': createdAt.toIso8601String(),
      'updatedAt': updatedAt.toIso8601String(),
      'color': color,
      'sortOrder': sortOrder,
      'parentId': parentId,
      'isExpanded': isExpanded,
    };
  }

  factory Notebook.fromJson(Map<String, dynamic> json) {
    return Notebook(
      id: json['id'] as String,
      name: json['name'] as String,
      createdAt: DateTime.parse(json['createdAt'] as String),
      updatedAt: DateTime.parse(json['updatedAt'] as String),
      color: json['color'] as String? ?? '#2196F3',
      sortOrder: json['sortOrder'] as int? ?? 0,
      parentId: json['parentId'] as String?,
      isExpanded: json['isExpanded'] as bool? ?? true,
    );
  }
}

class NotebookNode {
  final Notebook notebook;
  final List<NotebookNode> children;
  final int depth;

  NotebookNode({
    required this.notebook,
    this.children = const [],
    this.depth = 0,
  });
}
