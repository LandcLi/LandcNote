enum Priority { none, low, medium, high }

extension PriorityExtension on Priority {
  int get value {
    switch (this) {
      case Priority.none:
        return 0;
      case Priority.low:
        return 1;
      case Priority.medium:
        return 2;
      case Priority.high:
        return 3;
    }
  }

  static Priority fromValue(int value) {
    return Priority.values.firstWhere(
      (p) => p.value == value,
      orElse: () => Priority.none,
    );
  }

  String get displayName {
    switch (this) {
      case Priority.none:
        return '无';
      case Priority.low:
        return '低';
      case Priority.medium:
        return '中';
      case Priority.high:
        return '高';
    }
  }
}

class TaskList {
  final String id;
  final String name;
  final String color;
  final DateTime createdAt;
  final int sortOrder;
  final bool isDefault;

  TaskList({
    required this.id,
    required this.name,
    this.color = '#4CAF50',
    required this.createdAt,
    this.sortOrder = 0,
    this.isDefault = false,
  });

  TaskList copyWith({
    String? id,
    String? name,
    String? color,
    DateTime? createdAt,
    int? sortOrder,
    bool? isDefault,
  }) {
    return TaskList(
      id: id ?? this.id,
      name: name ?? this.name,
      color: color ?? this.color,
      createdAt: createdAt ?? this.createdAt,
      sortOrder: sortOrder ?? this.sortOrder,
      isDefault: isDefault ?? this.isDefault,
    );
  }

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'name': name,
      'color': color,
      'createdAt': createdAt.toIso8601String(),
      'sortOrder': sortOrder,
      'isDefault': isDefault,
    };
  }

  factory TaskList.fromJson(Map<String, dynamic> json) {
    return TaskList(
      id: json['id'] as String,
      name: json['name'] as String,
      color: json['color'] as String? ?? '#4CAF50',
      createdAt: DateTime.parse(json['createdAt'] as String),
      sortOrder: json['sortOrder'] as int? ?? 0,
      isDefault: json['isDefault'] as bool? ?? false,
    );
  }
}

class Task {
  final String id;
  final String listId;
  final String? parentId;
  final String title;
  final String description;
  final DateTime? dueDate;
  final DateTime? reminderTime;
  final Priority priority;
  final bool isCompleted;
  final DateTime? completedAt;
  final DateTime createdAt;
  final DateTime updatedAt;
  final int sortOrder;

  Task({
    required this.id,
    required this.listId,
    this.parentId,
    required this.title,
    this.description = '',
    this.dueDate,
    this.reminderTime,
    this.priority = Priority.none,
    this.isCompleted = false,
    this.completedAt,
    required this.createdAt,
    required this.updatedAt,
    this.sortOrder = 0,
  });

  Task copyWith({
    String? id,
    String? listId,
    String? parentId,
    String? title,
    String? description,
    DateTime? dueDate,
    DateTime? reminderTime,
    Priority? priority,
    bool? isCompleted,
    DateTime? completedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
    int? sortOrder,
  }) {
    return Task(
      id: id ?? this.id,
      listId: listId ?? this.listId,
      parentId: parentId ?? this.parentId,
      title: title ?? this.title,
      description: description ?? this.description,
      dueDate: dueDate ?? this.dueDate,
      reminderTime: reminderTime ?? this.reminderTime,
      priority: priority ?? this.priority,
      isCompleted: isCompleted ?? this.isCompleted,
      completedAt: completedAt ?? this.completedAt,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      sortOrder: sortOrder ?? this.sortOrder,
    );
  }

  /// 逾期 = 截止的**那一天**已经过去（不含今天）。
  ///
  /// `dueDate` 只有「日」粒度：它来自 `showDatePicker`，拿到的永远是当天 00:00。
  /// 早先这里写的是 `dueDate!.isBefore(DateTime.now())`，按时间点比较 ——
  /// 于是「今天到期」的任务在 00:00 之后的每一秒都算逾期，文字标红；
  /// 而 `_formatDueDate` 同时把它显示成「今天」、`getTodayTasks()` 也按日期
  /// 把它归进「今天」。同一条任务既属于今天又标着逾期，用户看到的是自相矛盾的界面。
  ///
  /// 2026-11-28 定为「今天不算逾期」：逾期意味着「已经错过了那一天」，而今天还没过完；
  /// 而且 `isDueToday` 本来就用日期比较，两个判断应当用同一把尺子。
  ///
  /// 边界：若将来 `dueDate` 开始承载具体时刻（例如「今天 18:00」），
  /// 这里必须重新定义为「时刻已过」，不能沿用日期比较 —— 那时两者不再等价。
  bool get isOverdue {
    if (dueDate == null || isCompleted) return false;
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    final due = DateTime(dueDate!.year, dueDate!.month, dueDate!.day);
    return due.isBefore(today);
  }

  bool get isDueToday {
    if (dueDate == null) return false;
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    final due = DateTime(dueDate!.year, dueDate!.month, dueDate!.day);
    return today == due;
  }

  int get level => parentId == null ? 0 : 1;

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'listId': listId,
      'parentId': parentId,
      'title': title,
      'description': description,
      'dueDate': dueDate?.toIso8601String(),
      'reminderTime': reminderTime?.toIso8601String(),
      'priority': priority.value,
      'isCompleted': isCompleted,
      'completedAt': completedAt?.toIso8601String(),
      'createdAt': createdAt.toIso8601String(),
      'updatedAt': updatedAt.toIso8601String(),
      'sortOrder': sortOrder,
    };
  }

  factory Task.fromJson(Map<String, dynamic> json) {
    return Task(
      id: json['id'] as String,
      listId: json['listId'] as String,
      parentId: json['parentId'] as String?,
      title: json['title'] as String,
      description: json['description'] as String? ?? '',
      dueDate: json['dueDate'] != null
          ? DateTime.parse(json['dueDate'] as String)
          : null,
      reminderTime: json['reminderTime'] != null
          ? DateTime.parse(json['reminderTime'] as String)
          : null,
      priority: PriorityExtension.fromValue(json['priority'] as int? ?? 0),
      isCompleted: json['isCompleted'] as bool? ?? false,
      completedAt: json['completedAt'] != null
          ? DateTime.parse(json['completedAt'] as String)
          : null,
      createdAt: DateTime.parse(json['createdAt'] as String),
      updatedAt: DateTime.parse(json['updatedAt'] as String),
      sortOrder: json['sortOrder'] as int? ?? 0,
    );
  }
}

class SubTask {
  final String id;
  final String taskId;
  final String title;
  final bool isCompleted;
  final int sortOrder;
  final DateTime createdAt;

  SubTask({
    required this.id,
    required this.taskId,
    required this.title,
    this.isCompleted = false,
    this.sortOrder = 0,
    required this.createdAt,
  });

  SubTask copyWith({
    String? id,
    String? taskId,
    String? title,
    bool? isCompleted,
    int? sortOrder,
    DateTime? createdAt,
  }) {
    return SubTask(
      id: id ?? this.id,
      taskId: taskId ?? this.taskId,
      title: title ?? this.title,
      isCompleted: isCompleted ?? this.isCompleted,
      sortOrder: sortOrder ?? this.sortOrder,
      createdAt: createdAt ?? this.createdAt,
    );
  }

  Map<String, dynamic> toJson() {
    return {
      'id': id,
      'taskId': taskId,
      'title': title,
      'isCompleted': isCompleted,
      'sortOrder': sortOrder,
      'createdAt': createdAt.toIso8601String(),
    };
  }

  factory SubTask.fromJson(Map<String, dynamic> json) {
    return SubTask(
      id: json['id'] as String,
      taskId: json['taskId'] as String,
      title: json['title'] as String,
      isCompleted: json['isCompleted'] as bool? ?? false,
      sortOrder: json['sortOrder'] as int? ?? 0,
      createdAt: DateTime.parse(json['createdAt'] as String),
    );
  }
}

class TaskTreeNode {
  final Task task;
  final List<TaskTreeNode> children;
  final int level;

  TaskTreeNode({
    required this.task,
    this.children = const [],
    this.level = 0,
  });

  double get completionProgress {
    if (children.isEmpty) {
      return task.isCompleted ? 1.0 : 0.0;
    }
    final completedCount =
        children.where((c) => c.task.isCompleted).length;
    return completedCount / children.length;
  }
}
