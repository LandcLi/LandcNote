import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/task.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/features/todos/presentation/pages/task_detail_page.dart';

enum TaskFilter { all, today, upcoming, completed }

class TodosPage extends StatefulWidget {
  const TodosPage({super.key});

  @override
  State<TodosPage> createState() => _TodosPageState();
}

class _TodosPageState extends State<TodosPage> {
  TaskFilter _filter = TaskFilter.all;
  String? _selectedListId;
  List<TaskList> _taskLists = [];
  List<Task> _tasks = [];

  @override
  void initState() {
    super.initState();
    _loadData();
  }

  void _loadData() {
    locator.init();
    _taskLists = locator.todoService.taskLists;
    _tasks = _getFilteredTasks();
    setState(() {});
  }

  List<Task> _getFilteredTasks() {
    switch (_filter) {
      case TaskFilter.today:
        return locator.todoService.getTodayTasks();
      case TaskFilter.upcoming:
        return locator.todoService.getUpcomingTasks();
      case TaskFilter.completed:
        return locator.todoService.getCompletedTasks();
      case TaskFilter.all:
        if (_selectedListId != null) {
          return locator.todoService.getTasksByList(_selectedListId!);
        } else {
          return locator.todoService.tasks
              .where((t) => t.parentId == null)
              .toList();
        }
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('待办'),
        actions: [
          PopupMenuButton<TaskFilter>(
            initialValue: _filter,
            onSelected: (value) {
              setState(() {
                _filter = value;
                _tasks = _getFilteredTasks();
              });
            },
            itemBuilder: (context) => [
              const PopupMenuItem(value: TaskFilter.all, child: Text('全部任务')),
              const PopupMenuItem(value: TaskFilter.today, child: Text('今天')),
              const PopupMenuItem(
                  value: TaskFilter.upcoming, child: Text('即将到期')),
              const PopupMenuItem(
                  value: TaskFilter.completed, child: Text('已完成')),
            ],
          ),
          IconButton(
            icon: const Icon(Icons.playlist_add),
            onPressed: () => _showCreateListDialog(),
          ),
        ],
      ),
      drawer: _buildDrawer(),
      body: _buildTaskList(),
    );
  }

  Widget _buildDrawer() {
    return Drawer(
      child: ListView(
        children: [
          const DrawerHeader(
            decoration: BoxDecoration(color: Colors.green),
            child: Text(
              '任务列表',
              style: TextStyle(color: Colors.white, fontSize: 24),
            ),
          ),
          ListTile(
            leading: const Icon(Icons.list),
            title: const Text('全部任务'),
            selected: _selectedListId == null,
            onTap: () {
              setState(() {
                _selectedListId = null;
                _tasks = _getFilteredTasks();
              });
              Navigator.pop(context);
            },
          ),
          const Divider(),
          ..._taskLists.map((list) => ListTile(
                leading: Container(
                  width: 24,
                  height: 24,
                  decoration: BoxDecoration(
                    color: _parseColor(list.color),
                    borderRadius: BorderRadius.circular(4),
                  ),
                ),
                title: Text(list.name),
                trailing: PopupMenuButton<String>(
                  onSelected: (value) => _handleListAction(list, value),
                  itemBuilder: (context) => [
                    const PopupMenuItem(value: 'rename', child: Text('重命名')),
                    const PopupMenuItem(value: 'delete', child: Text('删除')),
                  ],
                ),
                selected: _selectedListId == list.id,
                onTap: () {
                  setState(() {
                    _selectedListId = list.id;
                    _tasks = _getFilteredTasks();
                  });
                  Navigator.pop(context);
                },
              )),
        ],
      ),
    );
  }

  Widget _buildTaskList() {
    if (_tasks.isEmpty) {
      return Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(
              _filter == TaskFilter.completed
                  ? Icons.check_circle_outline
                  : Icons.task_alt_outlined,
              size: 64,
              color: Colors.grey,
            ),
            const SizedBox(height: 16),
            Text(
              _filter == TaskFilter.completed ? '暂无已完成任务' : '暂无待办任务',
              style: const TextStyle(color: Colors.grey),
            ),
            const SizedBox(height: 8),
            const Text(
              '点击右下角按钮创建新任务',
              style: TextStyle(color: Colors.grey, fontSize: 12),
            ),
          ],
        ),
      );
    }

    return ListView.builder(
      itemCount: _tasks.length,
      itemBuilder: (context, index) {
        final task = _tasks[index];
        return Dismissible(
          key: Key(task.id),
          background: Container(
            color: Colors.red,
            alignment: Alignment.centerRight,
            padding: const EdgeInsets.only(right: 16),
            child: const Icon(Icons.delete, color: Colors.white),
          ),
          direction: DismissDirection.endToStart,
          onDismissed: (_) => _deleteTask(task),
          child: ListTile(
            leading: Checkbox(
              value: task.isCompleted,
              onChanged: (_) => _toggleTask(task),
            ),
            title: Text(
              task.title,
              style: TextStyle(
                decoration:
                    task.isCompleted ? TextDecoration.lineThrough : null,
                color: task.isCompleted ? Colors.grey : null,
              ),
            ),
            subtitle: _buildSubtitle(task),
            trailing: _buildPriorityIcon(task),
            onTap: () => _openTaskDetail(task),
          ),
        );
      },
    );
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
        color: task.isOverdue ? Colors.red : null,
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
    switch (priority) {
      case Priority.high:
        return Colors.red;
      case Priority.medium:
        return Colors.orange;
      case Priority.low:
        return Colors.blue;
      case Priority.none:
        return Colors.grey;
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

  Color _parseColor(String colorHex) {
    try {
      return Color(int.parse(colorHex.replaceFirst('#', 'FF'), radix: 16));
    } catch (_) {
      return Colors.green;
    }
  }

  Future<void> _toggleTask(Task task) async {
    await locator.todoService.toggleTaskCompletion(task.id);
    _loadData();
  }

  Future<void> _deleteTask(Task task) async {
    await locator.todoService.deleteTask(task.id);
    _loadData();
  }

  void _openTaskDetail(Task task) {
    Navigator.push(
      context,
      MaterialPageRoute(
        builder: (context) => TaskDetailPage(taskId: task.id),
      ),
    ).then((_) => _loadData());
  }

  void _showCreateListDialog() {
    final controller = TextEditingController();
    showDialog(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('新建任务列表'),
        content: TextField(
          controller: controller,
          decoration: const InputDecoration(
            labelText: '列表名称',
            hintText: '请输入列表名称',
          ),
          autofocus: true,
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () async {
              if (controller.text.isNotEmpty) {
                await locator.todoService.createTaskList(controller.text);
                Navigator.pop(context);
                _loadData();
              }
            },
            child: const Text('创建'),
          ),
        ],
      ),
    );
  }

  void _handleListAction(TaskList list, String action) async {
    if (action == 'delete') {
      if (list.isDefault) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('默认列表不能删除')),
        );
        return;
      }

      final confirmed = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('确认删除'),
          content: Text('确定要删除列表"${list.name}"吗？\n该列表下的所有任务都将被删除。'),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: const Text('取消'),
            ),
            TextButton(
              onPressed: () => Navigator.pop(context, true),
              child: const Text('删除', style: TextStyle(color: Colors.red)),
            ),
          ],
        ),
      );

      if (confirmed == true) {
        await locator.todoService.deleteTaskList(list.id);
        _loadData();
      }
    } else if (action == 'rename') {
      final controller = TextEditingController(text: list.name);
      final newName = await showDialog<String>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('重命名列表'),
          content: TextField(
            controller: controller,
            decoration: const InputDecoration(labelText: '列表名称'),
            autofocus: true,
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('取消'),
            ),
            TextButton(
              onPressed: () => Navigator.pop(context, controller.text),
              child: const Text('确定'),
            ),
          ],
        ),
      );

      if (newName != null && newName.isNotEmpty) {
        await locator.todoService.updateTaskList(list.copyWith(name: newName));
        _loadData();
      }
    }
  }
}
