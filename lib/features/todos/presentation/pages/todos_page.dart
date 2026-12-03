import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/task.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/core/utils/core_error.dart';
import 'package:landc_note/features/todos/presentation/pages/task_detail_page.dart';

enum TaskFilter { all, today, upcoming, completed }

class TodosPage extends StatefulWidget {
  const TodosPage({super.key});

  @override
  State<TodosPage> createState() => _TodosPageState();
}

class _TodosPageState extends State<TodosPage> {
  /// 「所有清单」在菜单里的取值。
  ///
  /// 不能用 null 表示：PopupMenuButton 把 null 当成「没选中直接关掉」，
  /// 点「所有清单」这一项根本不会触发 onSelected。
  static const _allListsValue = '__all__';

  TaskFilter _filter = TaskFilter.all;
  final Set<String> _expandedTasks = {};
  bool _isSearching = false;
  final _searchController = TextEditingController();
  String _searchQuery = '';

  /// 当前清单。null 表示「所有清单」。
  String? _selectedListId;

  /// 当前清单对象；清单被删掉后自动退回 null，过滤随之失效，
  /// 不会留下一个指向不存在清单的空列表。
  TaskList? get _currentList {
    final id = _selectedListId;
    if (id == null) return null;
    for (final list in locator.todoService.taskLists) {
      if (list.id == id) return list;
    }
    return null;
  }

  @override
  void initState() {
    super.initState();
  }

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  void _toggleSearch() {
    setState(() {
      _isSearching = !_isSearching;
      if (!_isSearching) {
        _searchController.clear();
        _searchQuery = '';
      }
    });
  }

  void _toggleTask(String taskId) {
    _expandedTasks.contains(taskId)
        ? _expandedTasks.remove(taskId)
        : _expandedTasks.add(taskId);
  }

  // ---------- 清单管理 ----------
  //
  // createTaskList / updateTaskList / deleteTaskList 在 service 里一直都有，
  // 但 lib/ 下没有任何调用点，等于「删除整个清单」在 UI 上根本到不了，
  // V11 的清单级删除长期无法验证。这里补一个入口，三个动作都挂上。

  Future<void> _showTaskListManager() async {
    await showModalBottomSheet<void>(
      context: context,
      showDragHandle: true,
      builder: (sheetContext) {
        return StatefulBuilder(
          builder: (context, setSheetState) {
            final lists = locator.todoService.taskLists;
            return SafeArea(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Padding(
                    padding: EdgeInsets.fromLTRB(16, 0, 16, 8),
                    child: Row(
                      children: [
                        Text(
                          '任务清单',
                          style: TextStyle(
                            fontSize: 16,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (lists.isEmpty)
                    const ListTile(
                      leading: Icon(Icons.inbox_outlined),
                      title: Text('暂无清单'),
                    ),
                  for (final list in lists)
                    ListTile(
                      leading: Icon(
                        list.isDefault ? Icons.star : Icons.list_alt_outlined,
                        color: list.isDefault
                            ? Theme.of(context).colorScheme.tertiary
                            : null,
                      ),
                      title: Text(list.name),
                      subtitle: list.isDefault ? const Text('默认清单') : null,
                      // 点清单本身 = 切过去看它（并关掉弹窗）。
                      // 之前建出来的清单没有「进入」这个动作，等于建了也用不上。
                      selected: _selectedListId == list.id,
                      onTap: () {
                        setState(() => _selectedListId = list.id);
                        Navigator.pop(context);
                      },
                      trailing: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          IconButton(
                            icon: const Icon(Icons.edit_outlined),
                            tooltip: '改名',
                            onPressed: () async {
                              await _renameTaskList(list);
                              setSheetState(() {});
                              if (mounted) setState(() {});
                            },
                          ),
                          // 行内删除保持中性色：这是重复出现的次要入口，
                          // 危险色留到确认对话框一次出现，避免整列红点。
                          IconButton(
                            icon: const Icon(Icons.delete_outline),
                            tooltip: '删除',
                            onPressed: () async {
                              await _deleteTaskList(list);
                              setSheetState(() {});
                              if (mounted) setState(() {});
                            },
                          ),
                        ],
                      ),
                    ),
                  const Divider(height: 1),
                  ListTile(
                    leading: const Icon(Icons.add),
                    title: const Text('新建清单'),
                    onTap: () async {
                      await _createTaskList();
                      setSheetState(() {});
                      if (mounted) setState(() {});
                    },
                  ),
                ],
              ),
            );
          },
        );
      },
    );
    if (mounted) setState(() {});
  }

  /// 临时取一行文本。取消或留空返回 null。
  ///
  /// 这里刻意不 dispose controller：dialog 退场动画期间 TextField 仍可能引用它，
  /// 提前 dispose 会抛 "used after being disposed"。
  Future<String?> _promptListName({
    required String title,
    String initial = '',
  }) async {
    final controller = TextEditingController(text: initial);
    final result = await showDialog<String>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: Text(title),
        content: TextField(
          controller: controller,
          autofocus: true,
          decoration: const InputDecoration(hintText: '清单名称'),
          onSubmitted: (v) => Navigator.pop(dialogContext, v.trim()),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(dialogContext),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(dialogContext, controller.text.trim()),
            child: const Text('确定'),
          ),
        ],
      ),
    );
    final name = result?.trim() ?? '';
    return name.isEmpty ? null : name;
  }

  Future<void> _createTaskList() async {
    final name = await _promptListName(title: '新建清单');
    if (name == null || !mounted) return;
    try {
      await locator.todoService.createTaskList(name);
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('已创建清单「$name」')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(coreErrorMessage(e))),
        );
      }
    }
  }

  Future<void> _renameTaskList(TaskList list) async {
    final name = await _promptListName(title: '清单改名', initial: list.name);
    if (name == null || name == list.name || !mounted) return;
    try {
      await locator.todoService.updateTaskList(list.copyWith(name: name));
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('已改名为「$name」')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(coreErrorMessage(e))),
        );
      }
    }
  }

  /// 清单连同其下所有任务（含子任务）一并删除，由 core 负责级联。
  /// 删的是默认清单时，core 会把剩下的第一个清单转成默认；
  /// 删空了 core 会重建默认清单 —— 所以这里不需要拦默认清单。
  Future<void> _deleteTaskList(TaskList list) async {
    // getTasksByList 只返回顶层，这里要数的是会被级联删掉的**全部**。
    final count = locator.todoService.tasks
        .where((t) => t.listId == list.id)
        .length;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: const Text('删除清单'),
        content: Text(
          count == 0
              ? '确定删除清单「${list.name}」吗？'
              : '确定删除清单「${list.name}」吗？\n'
                  '该清单下的 $count 个任务（含子任务）会一并删除，无法恢复。',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(dialogContext, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(dialogContext, true),
            child: Text('删除', style: TextStyle(color: Theme.of(context).colorScheme.error)),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    try {
      await locator.todoService.deleteTaskList(list.id);
      if (mounted) {
        // 删的正好是当前查看的清单：退回「所有清单」，
        // 否则页面会停在一个已经不存在、永远为空的视图上。
        if (_selectedListId == list.id) {
          setState(() => _selectedListId = null);
        }
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('已删除清单「${list.name}」')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(coreErrorMessage(e))),
        );
      }
    }
  }

  List<Task> _getFilteredTasks() {
    final List<Task> base;
    switch (_filter) {
      case TaskFilter.today:
        base = locator.todoService.getTodayTasks();
        break;
      case TaskFilter.upcoming:
        base = locator.todoService.getUpcomingTasks();
        break;
      case TaskFilter.completed:
        base = locator.todoService.getCompletedTasks();
        break;
      case TaskFilter.all:
        base = locator.todoService.tasks
            .where((t) => t.parentId == null)
            .toList();
        break;
    }

    // 清单是与时间筛选正交的维度：先按时间筛，再按清单收窄。
    final listId = _currentList?.id;
    if (listId == null) return base;
    return base.where((t) => t.listId == listId).toList();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: _isSearching
            ? TextField(
                controller: _searchController,
                autofocus: true,
                decoration: const InputDecoration(
                  hintText: '搜索待办...',
                  border: InputBorder.none,
                ),
                onChanged: (value) {
                  setState(() => _searchQuery = value);
                },
              )
            : _buildListSelector(),
        actions: [
          IconButton(
            icon: const Icon(Icons.list_alt),
            tooltip: '任务清单',
            onPressed: _showTaskListManager,
          ),
          IconButton(
            icon: Icon(_isSearching ? Icons.close : Icons.search),
            onPressed: _toggleSearch,
          ),
          IconButton(
            icon: const Icon(Icons.add),
            onPressed: _createTask,
          ),
        ],
      ),
      body: _buildBody(),
    );
  }

  /// 标题即「当前清单」下拉。
  ///
  /// 之前页面上根本没有「当前清单」这个概念：三处新建入口全部硬编码
  /// `defaultTaskList`，用户建出来的清单除了改名和删除，装不了任何任务，
  /// 事实上是个空壳（R03 的 N6）。这里把清单变成可切换的上下文：
  /// 列表按它收窄，新建任务也落在它里面。
  Widget _buildListSelector() {
    final lists = locator.todoService.taskLists;
    final current = _currentList;
    return PopupMenuButton<String>(
      tooltip: '切换任务清单',
      initialValue: current?.id ?? _allListsValue,
      onSelected: (value) => setState(() {
        _selectedListId = value == _allListsValue ? null : value;
      }),
      itemBuilder: (context) => [
        const PopupMenuItem(value: _allListsValue, child: Text('所有清单')),
        for (final list in lists)
          PopupMenuItem(
            value: list.id,
            child: Row(
              children: [
                if (list.isDefault) ...[
                  const Icon(Icons.star, size: 16),
                  const SizedBox(width: 4),
                ],
                Text(list.name),
              ],
            ),
          ),
      ],
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Flexible(
            child: Text(
              current?.name ?? '待办',
              overflow: TextOverflow.ellipsis,
            ),
          ),
          const Icon(Icons.arrow_drop_down),
        ],
      ),
    );
  }

  Widget _buildFilterChips() {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Row(
          children: [
            _buildFilterChip(TaskFilter.all, '全部'),
            const SizedBox(width: 8),
            _buildFilterChip(TaskFilter.today, '今天'),
            const SizedBox(width: 8),
            _buildFilterChip(TaskFilter.upcoming, '即将到期'),
            const SizedBox(width: 8),
            _buildFilterChip(TaskFilter.completed, '已完成'),
          ],
        ),
      ),
    );
  }

  Widget _buildFilterChip(TaskFilter filter, String label) {
    final isSelected = _filter == filter;
    return GestureDetector(
      onTap: () {
        setState(() => _filter = filter);
      },
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
        decoration: BoxDecoration(
          color: isSelected
              ? Theme.of(context).colorScheme.primaryContainer
              : Colors.transparent,
          borderRadius: BorderRadius.circular(20),
        ),
        child: Text(
          label,
          style: TextStyle(
            color: isSelected
                ? Theme.of(context).colorScheme.onPrimaryContainer
                : Theme.of(context).colorScheme.onSurface,
            fontWeight: isSelected ? FontWeight.w500 : FontWeight.normal,
          ),
        ),
      ),
    );
  }

  Widget _buildBody() {
    if (_isSearching) {
      return _buildSearchResults();
    }

    final tasks = _getFilteredTasks();

    if (tasks.isEmpty) {
      return Column(
        children: [
          _buildFilterChips(),
          Expanded(
            child: Center(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Icon(
                    _filter == TaskFilter.completed
                        ? Icons.check_circle_outline
                        : Icons.task_alt_outlined,
                    size: 64,
                    color: Theme.of(context).colorScheme.onSurfaceVariant.withValues(alpha: 0.5),
                  ),
                  const SizedBox(height: 16),
                  Text(
                    _filter == TaskFilter.completed ? '暂无已完成任务' : '暂无待办任务',
                    style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant),
                  ),
                  const SizedBox(height: 8),
                  Text(
                    '点击右上角按钮创建新任务',
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.onSurfaceVariant,
                      fontSize: 12,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ],
      );
    }

    return Column(
      children: [
        _buildFilterChips(),
        Expanded(child: _buildTaskTree(tasks, 0)),
      ],
    );
  }

  Widget _buildSearchResults() {
    if (_searchQuery.isEmpty) {
      return const Center(child: Text('输入关键词搜索待办'));
    }

    final results = locator.todoService.searchTasks(_searchQuery);

    if (results.isEmpty) {
      return const Center(child: Text('未找到相关待办'));
    }

    return ListView.builder(
      itemCount: results.length,
      itemBuilder: (context, index) {
        final task = results[index];
        final list = locator.todoService.getTaskList(task.listId);
        return ListTile(
          leading: Checkbox(
            value: task.isCompleted,
            onChanged: (_) => _toggleTaskCompletion(task),
          ),
          title: Text(
            task.title,
            style: TextStyle(
              decoration: task.isCompleted ? TextDecoration.lineThrough : null,
              color: task.isCompleted ? Theme.of(context).colorScheme.onSurfaceVariant : null,
            ),
          ),
          subtitle: list != null ? Text(list.name) : null,
          onTap: () => _openTaskDetail(task),
        );
      },
    );
  }

  Widget _buildTaskTree(List<Task> tasks, int depth) {
    final items = <Widget>[];

    for (final task in tasks) {
      final hasChildren = locator.todoService.getChildTasks(task.id).isNotEmpty;
      final isExpanded = _expandedTasks.contains(task.id);
      final indent = depth * 16.0;

      items.add(
        Dismissible(
          key: Key(task.id),
          background: Container(
            color: Theme.of(context).colorScheme.error,
            alignment: Alignment.centerRight,
            padding: const EdgeInsets.only(right: 16),
            child: const Icon(Icons.delete, color: Colors.white),
          ),
          direction: DismissDirection.endToStart,
          onDismissed: (_) => _deleteTask(task),
          child: Container(
            padding: EdgeInsets.only(left: indent),
            decoration: depth > 0
                ? BoxDecoration(
                    border: Border(
                      left: BorderSide(
                        color: Theme.of(context).colorScheme.outlineVariant,
                        width: 1,
                      ),
                    ),
                  )
                : null,
            child: ListTile(
              leading: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (hasChildren)
                    IconButton(
                      icon: Icon(
                        isExpanded ? Icons.expand_more : Icons.chevron_right,
                        size: 20,
                      ),
                      onPressed: () {
                        setState(() => _toggleTask(task.id));
                      },
                    )
                  else
                    const SizedBox(width: 48),
                  Checkbox(
                    value: task.isCompleted,
                    onChanged: (_) => _toggleTaskCompletion(task),
                  ),
                ],
              ),
              title: Text(
                task.title,
                style: TextStyle(
                  decoration:
                      task.isCompleted ? TextDecoration.lineThrough : null,
                  color: task.isCompleted ? Theme.of(context).colorScheme.onSurfaceVariant : null,
                ),
              ),
              subtitle: _buildSubtitle(task),
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (_buildPriorityIcon(task) != null)
                    _buildPriorityIcon(task)!,
                  PopupMenuButton<String>(
                    onSelected: (value) => _handleTaskAction(task, value),
                    itemBuilder: (context) => [
                      // 入口一律给出，不做客户端预判：层级上限是 core 的规则，
                      // 这里先拦掉的话 core 的拒绝原文永远不会出现，
                      // 「规则确实来自 Rust」这条判据也就无从验证。
                      // 真超层时由 TaskDetailPage 保存失败并原样展示 core 的文案。
                      const PopupMenuItem(
                          value: 'add_subtask', child: Text('添加子任务')),
                      const PopupMenuItem(value: 'edit', child: Text('编辑')),
                      const PopupMenuItem(value: 'delete', child: Text('删除')),
                    ],
                  ),
                ],
              ),
              onTap: () => _openTaskDetail(task),
            ),
          ),
        ),
      );

      if (hasChildren && isExpanded) {
        final children = locator.todoService.getChildTasks(task.id);
        items.add(_buildTaskTree(children, depth + 1));
      }
    }

    return Column(children: items);
  }

  Widget? _buildSubtitle(Task task) {
    if (task.dueDate == null && task.description.isEmpty) return null;

    final parts = <String>[];

    if (task.dueDate != null) {
      parts.add(_formatDueDate(task.dueDate!));
    }

    if (task.description.isNotEmpty) {
      parts.add(task.description);
    }

    return Text(
      parts.join(' · '),
      style: TextStyle(
        color: task.isOverdue ? Theme.of(context).colorScheme.error : null,
        fontSize: 12,
      ),
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
    );
  }

  Widget? _buildPriorityIcon(Task task) {
    if (task.priority == Priority.none) return null;

    return Icon(
      Icons.flag,
      color: _getPriorityColor(task.priority),
      size: 20,
    );
  }

  Color _getPriorityColor(Priority priority) {
    // 水墨丹青低饱和语义色，与桌面端 --danger/--warn/--info 对齐
    final colors = Theme.of(context).colorScheme;
    switch (priority) {
      case Priority.high:
        return colors.error;
      case Priority.medium:
        return colors.tertiary;
      case Priority.low:
        return colors.primary;
      case Priority.none:
        return colors.onSurfaceVariant;
    }
  }

  String _formatDueDate(DateTime date) {
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    final due = DateTime(date.year, date.month, date.day);
    final diff = due.difference(today).inDays;

    if (diff == 0) return '今天';
    if (diff == 1) return '明天';
    if (diff == -1) return '昨天';
    if (diff < 0) return '已过期 ${date.month}/${date.day}';
    if (diff < 7) return '$diff 天后';

    return '${date.month}/${date.day}';
  }

  Future<void> _toggleTaskCompletion(Task task) async {
    await locator.todoService.toggleTaskCompletion(task.id);
    setState(() {});
  }

  Future<void> _deleteTask(Task task) async {
    await locator.todoService.deleteTask(task.id);
    setState(() {});
  }

  void _openTaskDetail(Task task) {
    Navigator.push(
      context,
      MaterialPageRoute(
        builder: (context) => TaskDetailPage(taskId: task.id),
      ),
    ).then((_) => setState(() {}));
  }

  void _createTask({String? parentId}) {
    // 子任务必须落在父任务所在的清单里：core 的层级与级联都以同一清单为准，
    // 落到别的清单会变成「另起一棵树」，层级判断也就对不上了。
    // 顶层任务则落到当前选中的清单；没选（所有清单）时退到默认清单。
    final fallback = _currentList?.id ?? locator.todoService.defaultTaskList?.id;
    final listId = parentId != null
        ? (locator.todoService.getTask(parentId)?.listId ?? fallback)
        : fallback;
    if (listId == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('请先创建列表')),
      );
      return;
    }

    Navigator.push(
      context,
      MaterialPageRoute(
        builder: (context) => TaskDetailPage(
          listId: listId,
          parentId: parentId,
        ),
      ),
    ).then((_) => setState(() {}));
  }

  void _handleTaskAction(Task task, String action) {
    switch (action) {
      case 'add_subtask':
        _createTask(parentId: task.id);
        break;
      case 'edit':
        _openTaskDetail(task);
        break;
      case 'delete':
        _confirmDeleteTask(task);
        break;
    }
  }

  void _confirmDeleteTask(Task task) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('确认删除'),
        content: const Text('确定要删除这个任务吗？\n子任务也会被删除。'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text('删除', style: TextStyle(color: Theme.of(context).colorScheme.error)),
          ),
        ],
      ),
    );

    if (confirmed == true) {
      await _deleteTask(task);
    }
  }
}
