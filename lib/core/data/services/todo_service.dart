import 'package:landc_note/core/data/services/note_service.dart';
import 'package:landc_note/core/domain/entities/task.dart';
import 'package:landc_note/src/rust/api/note.dart' as rust;

/// 待办领域服务。
///
/// **这一层是薄壳**：清单、任务的层级上限、级联删除、完成态传播等规则
/// 全在 Rust 的 `core-note` crate 里，桌面端 Tauri 壳与 CLI 调的是同一份实现。
/// 这里只负责三件事：
///   1. 把 DTO 映射成 UI 用的实体；
///   2. 维护一份内存快照，让 UI 的同步 getter 直接可读（避免每帧跨 FFI）；
///   3. 写操作后刷新快照。
///
/// 与 `NoteService` 共用同一个 `NoteApp` 句柄（经构造函数注入），
/// 否则两个句柄各自持有一份内存副本，交叉写入会互相覆盖。
class TodoService {
  TodoService(this._notes, {this.onTasksChanged});

  final NoteService _notes;

  /// 任务写入之后的回调（新增/修改/完成/删除/删清单都算）。
  ///
  /// 用回调而不是直接依赖 `ReminderService`：TodoService 只管数据，单测不该因此
  /// 启动平台通知通道。装配在 `ServiceLocator` 一处完成。
  ///
  /// 回调不带参数是刻意的 —— 提醒要对齐的是「全量快照 vs 系统排期」，
  /// 传单个任务反而诱导出「只处理这一条」的实现，漏掉级联（删清单）的情况。
  final void Function()? onTasksChanged;

  /// 任务最大层级，与 Rust 侧 `MAX_TASK_DEPTH` 保持一致。
  static const int maxTaskDepth = 3;

  rust.NoteApp? get _app => _notes.app;
  bool get isReady => _app != null;

  List<TaskList> _taskLists = const [];
  List<Task> _tasks = const [];

  List<TaskList> get taskLists => List.unmodifiable(_taskLists);
  List<Task> get tasks => List.unmodifiable(_tasks);

  /// 从 core 拉一次全量快照。`NoteService.init` 之后调用一次，
  /// 之后每次写操作内部会自动刷新。
  ///
  /// 注意 FFI 的语义：`tasks()` 的两个可选参数一传就是「按父级取一层」，
  /// 不传 `parentId` 拿到的是**根任务**，不是全部任务。早先这里当「取全量」用，
  /// 结果子任务永远进不了缓存，列表里也就永远渲染不出层级。
  /// 这里照 `note-cli` 的 `print_task_tree` 递归展开，把整棵树都收进快照。
  Future<void> refresh() async {
    final app = _app;
    if (app == null) return;
    final lists = await app.taskLists();
    final roots = await app.tasks();

    final collected = <rust.TaskDto>[];
    final visited = <String>{};
    Future<void> walk(List<rust.TaskDto> level) async {
      for (final dto in level) {
        if (!visited.add(dto.id)) continue;
        collected.add(dto);
        final children = await app.tasks(listId: dto.listId, parentId: dto.id);
        if (children.isNotEmpty) await walk(children);
      }
    }

    await walk(roots);

    _taskLists = lists.map(_toTaskList).toList(growable: false);
    _tasks = collected.map(_toTask).toList(growable: false);
  }

  // ---------- 清单 ----------

  Future<TaskList> createTaskList(String name, {bool isDefault = false}) async {
    final app = _app;
    if (app == null) {
      throw StateError('资料库尚未初始化，请先调用 NoteService.init');
    }
    // 是否默认清单由 core 决定（首个清单自动为默认），isDefault 保留仅为兼容旧调用。
    final dto = await app.createTaskList(name: name);
    await refresh();
    return _toTaskList(dto);
  }

  Future<void> updateTaskList(TaskList taskList) async {
    final app = _app;
    if (app == null) return;
    // core 目前只支持改名；颜色字段留待后续扩展。
    await app.renameTaskList(id: taskList.id, name: taskList.name);
    await refresh();
  }

  Future<void> deleteTaskList(String id) async {
    final app = _app;
    if (app == null) return;
    // core 会连同该清单下的所有任务（含子任务）一并删除。
    await app.deleteTaskList(id: id);
    await refresh();
    // 清单删除是级联的：下面的任务全没了，它们的提醒也必须一起撤掉。
    onTasksChanged?.call();
  }

  TaskList? getTaskList(String id) {
    for (final list in _taskLists) {
      if (list.id == id) return list;
    }
    return null;
  }

  TaskList? get defaultTaskList {
    for (final list in _taskLists) {
      if (list.isDefault) return list;
    }
    return _taskLists.isNotEmpty ? _taskLists.first : null;
  }

  // ---------- 任务 ----------

  Future<Task> createTask({
    required String listId,
    required String title,
    String description = '',
    DateTime? dueDate,
    DateTime? reminderTime,
    Priority priority = Priority.none,
    String? parentId,
  }) async {
    final app = _app;
    if (app == null) {
      throw StateError('资料库尚未初始化，请先调用 NoteService.init');
    }
    final dto = await app.createTask(
      listId: listId,
      title: title,
      note: description,
      priority: _priorityToRust(priority),
      dueAt: dueDate?.millisecondsSinceEpoch,
      reminderAt: reminderTime?.millisecondsSinceEpoch,
      parentId: parentId,
    );
    await refresh();
    onTasksChanged?.call();
    return _toTask(dto);
  }

  Future<void> updateTask(Task task) async {
    final app = _app;
    if (app == null) return;
    await app.updateTask(
      id: task.id,
      listId: task.listId,
      title: task.title,
      note: task.description,
      priority: _priorityToRust(task.priority),
      dueAt: task.dueDate?.millisecondsSinceEpoch,
      clearDue: task.dueDate == null,
      reminderAt: task.reminderTime?.millisecondsSinceEpoch,
      clearReminder: task.reminderTime == null,
    );
    await refresh();
    onTasksChanged?.call();
  }

  Future<void> toggleTaskCompletion(String taskId) async {
    final app = _app;
    if (app == null) return;
    final current = getTask(taskId);
    if (current == null) return;
    // 取消完成时 core 会把祖先链一并置为未完成，这里不再重复实现。
    await app.setTaskDone(id: taskId, done: !current.isCompleted);
    await refresh();
    // 完成会让提醒失效，取消完成要重新排期 —— 两个方向都由全量对齐兜住。
    onTasksChanged?.call();
  }

  /// [recursive] 保留参数是为了不改动 UI 调用；core 的删除语义本身就是级联的。
  Future<void> deleteTask(String id, {bool recursive = true}) async {
    final app = _app;
    if (app == null) return;
    await app.deleteTask(id: id);
    await refresh();
    onTasksChanged?.call();
  }

  Task? getTask(String id) {
    for (final task in _tasks) {
      if (task.id == id) return task;
    }
    return null;
  }

  List<Task> getTasksByList(String listId) {
    return _tasks
        .where((t) => t.listId == listId && t.parentId == null)
        .toList(growable: false);
  }

  List<Task> getChildTasks(String parentId) {
    return _tasks.where((t) => t.parentId == parentId).toList(growable: false);
  }

  List<Task> getTodayTasks() {
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    return _tasks.where((t) {
      if (t.isCompleted || t.parentId != null) return false;
      if (t.dueDate == null) return false;
      final due = DateTime(t.dueDate!.year, t.dueDate!.month, t.dueDate!.day);
      return today == due;
    }).toList(growable: false);
  }

  List<Task> getUpcomingTasks() {
    final now = DateTime.now();
    return _tasks.where((t) {
      if (t.isCompleted || t.parentId != null) return false;
      if (t.dueDate == null) return false;
      return t.dueDate!.isAfter(now);
    }).toList()
      ..sort((a, b) => a.dueDate!.compareTo(b.dueDate!));
  }

  List<Task> getCompletedTasks() {
    return _tasks.where((t) => t.isCompleted && t.parentId == null).toList()
      ..sort((a, b) => (b.completedAt ?? b.updatedAt)
          .compareTo(a.completedAt ?? a.updatedAt));
  }

  List<Task> getOverdueTasks() {
    return _tasks.where((t) => t.isOverdue && t.parentId == null).toList()
      ..sort((a, b) => a.dueDate!.compareTo(b.dueDate!));
  }

  /// 搜索任务：**匹配规则交给 core**（先 trim 查询词、大小写不敏感、标题 + 备注），
  /// 这里只把命中的 id 映射回缓存实体。
  ///
  /// 早先是 Dart 侧自己 `contains` 过滤，和桌面端/CLI 的搜索语义对不上
  /// （不 trim、不带片段、排序也不同），属于「同一条查询三端结果不一样」的重复实现。
  /// `listId` 只是视图范围，不是搜索规则，所以仍在本地按清单筛。
  List<Task> searchTasks(String query, {String? listId}) {
    if (query.trim().isEmpty) return const [];
    final app = _app;
    if (app == null) return const [];
    final results = <Task>[];
    for (final hit in app.search(query: query, notebookId: null)) {
      if (hit.kind != rust.SearchKindDto.task) continue;
      final task = getTask(hit.id);
      if (task == null) continue;
      if (listId != null && task.listId != listId) continue;
      results.add(task);
    }
    return results;
  }

  // ---------- 树 ----------

  List<TaskTreeNode> buildTaskTree(String listId) {
    final rootTasks = getTasksByList(listId);
    return rootTasks.map((t) => _buildNode(t, 0)).toList(growable: false);
  }

  TaskTreeNode _buildNode(Task task, int level) {
    final children = getChildTasks(task.id);
    return TaskTreeNode(
      task: task,
      level: level,
      children: children.map((c) => _buildNode(c, level + 1)).toList(),
    );
  }

  // ---------- DTO 映射 ----------

  static DateTime _time(int ms) => DateTime.fromMillisecondsSinceEpoch(ms);

  /// Dart 只有 none/low/medium/high 四档，core 多一个 Urgent。
  /// 映射规则：medium ↔ Normal（语义都是「中」），Urgent 读出时并入 high。
  static rust.PriorityDto _priorityToRust(Priority p) {
    switch (p) {
      case Priority.none:
        return rust.PriorityDto.none;
      case Priority.low:
        return rust.PriorityDto.low;
      case Priority.medium:
        return rust.PriorityDto.normal;
      case Priority.high:
        return rust.PriorityDto.high;
    }
  }

  static Priority _priorityFromRust(rust.PriorityDto p) {
    switch (p) {
      case rust.PriorityDto.none:
        return Priority.none;
      case rust.PriorityDto.low:
        return Priority.low;
      case rust.PriorityDto.normal:
        return Priority.medium;
      case rust.PriorityDto.high:
      case rust.PriorityDto.urgent:
        return Priority.high;
    }
  }

  static TaskList _toTaskList(rust.TaskListDto dto) => TaskList(
        id: dto.id,
        name: dto.name,
        color: dto.color,
        createdAt: _time(dto.createdAt),
        sortOrder: dto.sortOrder,
        isDefault: dto.isDefault,
      );

  static Task _toTask(rust.TaskDto dto) => Task(
        id: dto.id,
        listId: dto.listId,
        parentId: dto.parentId,
        title: dto.title,
        description: dto.note,
        dueDate: dto.dueAt == null ? null : _time(dto.dueAt!),
        reminderTime: dto.reminderAt == null ? null : _time(dto.reminderAt!),
        priority: _priorityFromRust(dto.priority),
        isCompleted: dto.done,
        completedAt: dto.completedAt == null ? null : _time(dto.completedAt!),
        createdAt: _time(dto.createdAt),
        updatedAt: _time(dto.updatedAt),
        sortOrder: dto.sortOrder,
      );
}
