import 'package:landc_note/core/domain/entities/task.dart';

class TodoService {
  final List<TaskList> _taskLists = [];
  final List<Task> _tasks = [];

  static const int maxTaskDepth = 3;

  List<TaskList> get taskLists => List.unmodifiable(_taskLists);
  List<Task> get tasks => List.unmodifiable(_tasks);

  TodoService() {
    _taskLists.add(TaskList(
      id: 'default',
      name: '默认列表',
      createdAt: DateTime.now(),
      isDefault: true,
    ));
  }

  Future<TaskList> createTaskList(String name, {bool isDefault = false}) async {
    final taskList = TaskList(
      id: _generateId(),
      name: name,
      createdAt: DateTime.now(),
      isDefault: isDefault,
    );
    _taskLists.add(taskList);
    return taskList;
  }

  Future<void> updateTaskList(TaskList taskList) async {
    final index = _taskLists.indexWhere((t) => t.id == taskList.id);
    if (index != -1) {
      _taskLists[index] = taskList;
    }
  }

  Future<void> deleteTaskList(String id) async {
    _taskLists.removeWhere((t) => t.id == id);
    _tasks.removeWhere((t) => t.listId == id);
  }

  TaskList? getTaskList(String id) {
    try {
      return _taskLists.firstWhere((t) => t.id == id);
    } catch (_) {
      return null;
    }
  }

  TaskList? get defaultTaskList {
    try {
      return _taskLists.firstWhere((t) => t.isDefault);
    } catch (_) {
      return _taskLists.isNotEmpty ? _taskLists.first : null;
    }
  }

  int _getTaskDepth(String taskId) {
    int depth = 0;
    String? currentId = taskId;
    while (currentId != null && depth < 10) {
      final task = _tasks.where((t) => t.id == currentId).firstOrNull;
      if (task == null) break;
      depth++;
      currentId = task.parentId;
    }
    return depth;
  }

  bool canCreateSubTask(String parentTaskId) {
    return _getTaskDepth(parentTaskId) < maxTaskDepth;
  }

  Future<Task> createTask({
    required String listId,
    required String title,
    String description = '',
    DateTime? dueDate,
    DateTime? reminderTime,
    Priority priority = Priority.none,
    String? parentId,
  }) async {
    if (parentId != null) {
      final parentDepth = _getTaskDepth(parentId);
      if (parentDepth >= maxTaskDepth) {
        throw Exception('已达到最大层级限制（${maxTaskDepth + 1}层）');
      }
    }

    final now = DateTime.now();
    final task = Task(
      id: _generateId(),
      listId: listId,
      parentId: parentId,
      title: title,
      description: description,
      dueDate: dueDate,
      reminderTime: reminderTime,
      priority: priority,
      createdAt: now,
      updatedAt: now,
    );
    _tasks.add(task);
    return task;
  }

  Future<void> updateTask(Task task) async {
    final index = _tasks.indexWhere((t) => t.id == task.id);
    if (index != -1) {
      _tasks[index] = task.copyWith(updatedAt: DateTime.now());
    }
  }

  Future<void> toggleTaskCompletion(String taskId) async {
    final index = _tasks.indexWhere((t) => t.id == taskId);
    if (index != -1) {
      final task = _tasks[index];
      _tasks[index] = task.copyWith(
        isCompleted: !task.isCompleted,
        completedAt: !task.isCompleted ? DateTime.now() : null,
        updatedAt: DateTime.now(),
      );

      if (!_tasks[index].isCompleted) {
        var parent = _tasks.where((t) => t.id == task.parentId).firstOrNull;
        while (parent != null) {
          final parentIndex = _tasks.indexWhere((t) => t.id == parent!.id);
          if (parentIndex != -1) {
            _tasks[parentIndex] = parent.copyWith(
              isCompleted: false,
              completedAt: null,
              updatedAt: DateTime.now(),
            );
          }
          parent = _tasks.where((t) => t.id == parent!.parentId).firstOrNull;
        }
      }
    }
  }

  Future<void> deleteTask(String id, {bool recursive = true}) async {
    if (recursive) {
      _deleteTaskRecursive(id);
    } else {
      _tasks.removeWhere((t) => t.id == id);
    }
  }

  void _deleteTaskRecursive(String taskId) {
    final childTasks = _tasks.where((t) => t.parentId == taskId);
    for (final child in childTasks) {
      _deleteTaskRecursive(child.id);
    }
    _tasks.removeWhere((t) => t.id == taskId);
  }

  Task? getTask(String id) {
    try {
      return _tasks.firstWhere((t) => t.id == id);
    } catch (_) {
      return null;
    }
  }

  List<Task> getTasksByList(String listId) {
    return _tasks
        .where((t) => t.listId == listId && t.parentId == null)
        .toList();
  }

  List<Task> getChildTasks(String parentId) {
    return _tasks.where((t) => t.parentId == parentId).toList();
  }

  List<Task> getTodayTasks() {
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    return _tasks.where((t) {
      if (t.isCompleted || t.parentId != null) return false;
      if (t.dueDate == null) return false;
      final due = DateTime(t.dueDate!.year, t.dueDate!.month, t.dueDate!.day);
      return today == due;
    }).toList();
  }

  List<Task> getUpcomingTasks() {
    return _tasks.where((t) {
      if (t.isCompleted || t.parentId != null) return false;
      if (t.dueDate == null) return false;
      return t.dueDate!.isAfter(DateTime.now());
    }).toList()
      ..sort((a, b) => a.dueDate!.compareTo(b.dueDate!));
  }

  List<Task> getCompletedTasks() {
    return _tasks.where((t) => t.isCompleted && t.parentId == null).toList()
      ..sort((a, b) => b.completedAt!.compareTo(a.completedAt!));
  }

  List<Task> getOverdueTasks() {
    return _tasks.where((t) => t.isOverdue && t.parentId == null).toList()
      ..sort((a, b) => a.dueDate!.compareTo(b.dueDate!));
  }

  List<Task> searchTasks(String query, {String? listId}) {
    if (query.isEmpty) return [];
    final lowerQuery = query.toLowerCase();
    return _tasks.where((t) {
      if (listId != null && t.listId != listId) return false;
      return t.title.toLowerCase().contains(lowerQuery) ||
          t.description.toLowerCase().contains(lowerQuery);
    }).toList();
  }

  List<TaskTreeNode> buildTaskTree(String listId) {
    final rootTasks = getTasksByList(listId);
    return rootTasks.map((t) => _buildNode(t, 0)).toList();
  }

  TaskTreeNode _buildNode(Task task, int level) {
    final children = getChildTasks(task.id);
    return TaskTreeNode(
      task: task,
      level: level,
      children: children.map((c) => _buildNode(c, level + 1)).toList(),
    );
  }

  String _generateId() {
    return DateTime.now().millisecondsSinceEpoch.toString();
  }
}
