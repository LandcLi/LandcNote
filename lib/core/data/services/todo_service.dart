import 'package:landc_note/core/domain/entities/task.dart';

class TodoService {
  final List<TaskList> _taskLists = [];
  final List<Task> _tasks = [];
  final List<SubTask> _subTasks = [];

  List<TaskList> get taskLists => List.unmodifiable(_taskLists);
  List<Task> get tasks => List.unmodifiable(_tasks);
  List<SubTask> get subTasks => List.unmodifiable(_subTasks);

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

  Future<Task> createTask({
    required String listId,
    required String title,
    String description = '',
    DateTime? dueDate,
    DateTime? reminderTime,
    Priority priority = Priority.none,
    String? parentId,
  }) async {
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
    }
  }

  Future<void> deleteTask(String id) async {
    _tasks.removeWhere((t) => t.id == id || t.parentId == id);
    _subTasks.removeWhere((s) => s.taskId == id);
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
    return _tasks.where((t) => t.isCompleted).toList()
      ..sort((a, b) => b.completedAt!.compareTo(a.completedAt!));
  }

  List<Task> getOverdueTasks() {
    return _tasks.where((t) => t.isOverdue && t.parentId == null).toList()
      ..sort((a, b) => a.dueDate!.compareTo(b.dueDate!));
  }

  List<Task> getSubTasks(String taskId) {
    return _tasks.where((t) => t.parentId == taskId).toList();
  }

  Future<SubTask> createSubTask({
    required String taskId,
    required String title,
  }) async {
    final subTask = SubTask(
      id: _generateId(),
      taskId: taskId,
      title: title,
      createdAt: DateTime.now(),
    );
    _subTasks.add(subTask);
    return subTask;
  }

  Future<void> updateSubTask(SubTask subTask) async {
    final index = _subTasks.indexWhere((s) => s.id == subTask.id);
    if (index != -1) {
      _subTasks[index] = subTask;
    }
  }

  Future<void> toggleSubTaskCompletion(String subTaskId) async {
    final index = _subTasks.indexWhere((s) => s.id == subTaskId);
    if (index != -1) {
      final subTask = _subTasks[index];
      _subTasks[index] = subTask.copyWith(isCompleted: !subTask.isCompleted);
    }
  }

  Future<void> deleteSubTask(String id) async {
    _subTasks.removeWhere((s) => s.id == id);
  }

  List<SubTask> getSubTasksByTask(String taskId) {
    return _subTasks.where((s) => s.taskId == taskId).toList();
  }

  List<Task> searchTasks(String query) {
    if (query.isEmpty) return [];
    final lowerQuery = query.toLowerCase();
    return _tasks.where((t) {
      return t.title.toLowerCase().contains(lowerQuery) ||
          t.description.toLowerCase().contains(lowerQuery);
    }).toList();
  }

  String _generateId() {
    return DateTime.now().millisecondsSinceEpoch.toString();
  }
}
