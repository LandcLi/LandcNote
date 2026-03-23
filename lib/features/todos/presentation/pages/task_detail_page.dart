import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/task.dart';
import 'package:landc_note/core/di/injection.dart';

class TaskDetailPage extends StatefulWidget {
  final String? taskId;
  final String? listId;

  const TaskDetailPage({
    super.key,
    this.taskId,
    this.listId,
  });

  @override
  State<TaskDetailPage> createState() => _TaskDetailPageState();
}

class _TaskDetailPageState extends State<TaskDetailPage> {
  final _titleController = TextEditingController();
  final _descriptionController = TextEditingController();
  Task? _task;
  bool _isEditing = false;
  bool _hasChanges = false;
  DateTime? _dueDate;
  DateTime? _reminderTime;
  Priority _priority = Priority.none;
  String? _selectedListId;
  List<SubTask> _subTasks = [];

  @override
  void initState() {
    super.initState();
    _loadTask();
  }

  void _loadTask() {
    locator.init();
    if (widget.taskId != null && widget.taskId != 'new') {
      _task = locator.todoService.getTask(widget.taskId!);
      if (_task != null) {
        _titleController.text = _task!.title;
        _descriptionController.text = _task!.description;
        _dueDate = _task!.dueDate;
        _reminderTime = _task!.reminderTime;
        _priority = _task!.priority;
        _selectedListId = _task!.listId;
        _subTasks = locator.todoService.getSubTasksByTask(_task!.id);
        _isEditing = true;
      }
    } else {
      _selectedListId =
          widget.listId ?? locator.todoService.defaultTaskList?.id;
    }
    setState(() {});
  }

  @override
  void dispose() {
    _titleController.dispose();
    _descriptionController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: !_hasChanges,
      onPopInvokedWithResult: (didPop, result) async {
        if (!didPop && _hasChanges) {
          await _saveTask();
        }
      },
      child: Scaffold(
        appBar: AppBar(
          title: Text(_isEditing ? '编辑任务' : '新建任务'),
          actions: [
            if (_isEditing)
              IconButton(
                icon: const Icon(Icons.delete_outline),
                onPressed: _deleteTask,
              ),
            IconButton(
              icon: const Icon(Icons.save),
              onPressed: _hasChanges ? _saveTask : null,
            ),
          ],
        ),
        body: SingleChildScrollView(
          padding: const EdgeInsets.all(16.0),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              TextField(
                controller: _titleController,
                decoration: const InputDecoration(
                  hintText: '任务标题',
                  border: InputBorder.none,
                ),
                style: Theme.of(context).textTheme.headlineSmall,
                onChanged: (_) => setState(() => _hasChanges = true),
              ),
              const Divider(),
              const SizedBox(height: 8),
              _buildListSelector(),
              _buildDatePicker(),
              _buildReminderPicker(),
              _buildPrioritySelector(),
              const SizedBox(height: 16),
              TextField(
                controller: _descriptionController,
                decoration: const InputDecoration(
                  hintText: '添加描述...',
                  border: OutlineInputBorder(),
                ),
                maxLines: 3,
                onChanged: (_) => setState(() => _hasChanges = true),
              ),
              const SizedBox(height: 16),
              _buildSubTasks(),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildListSelector() {
    final lists = locator.todoService.taskLists;

    return ListTile(
      leading: const Icon(Icons.list),
      title: const Text('任务列表'),
      subtitle: Text(
        lists
            .firstWhere(
              (l) => l.id == _selectedListId,
              orElse: () => lists.first,
            )
            .name,
      ),
      onTap: () async {
        final selected = await showDialog<String>(
          context: context,
          builder: (context) => SimpleDialog(
            title: const Text('选择列表'),
            children: lists
                .map((list) => SimpleDialogOption(
                      onPressed: () => Navigator.pop(context, list.id),
                      child: Text(list.name),
                    ))
                .toList(),
          ),
        );

        if (selected != null) {
          setState(() {
            _selectedListId = selected;
            _hasChanges = true;
          });
        }
      },
    );
  }

  Widget _buildDatePicker() {
    return ListTile(
      leading: const Icon(Icons.calendar_today),
      title: const Text('截止日期'),
      subtitle: Text(_dueDate != null ? _formatDate(_dueDate!) : '未设置'),
      onTap: () async {
        final date = await showDatePicker(
          context: context,
          initialDate: _dueDate ?? DateTime.now(),
          firstDate: DateTime.now().subtract(const Duration(days: 365)),
          lastDate: DateTime.now().add(const Duration(days: 365 * 5)),
        );

        if (date != null) {
          setState(() {
            _dueDate = date;
            _hasChanges = true;
          });
        }
      },
      trailing: _dueDate != null
          ? IconButton(
              icon: const Icon(Icons.clear),
              onPressed: () {
                setState(() {
                  _dueDate = null;
                  _hasChanges = true;
                });
              },
            )
          : null,
    );
  }

  Widget _buildReminderPicker() {
    return ListTile(
      leading: const Icon(Icons.alarm),
      title: const Text('提醒时间'),
      subtitle:
          Text(_reminderTime != null ? _formatDateTime(_reminderTime!) : '未设置'),
      onTap: () async {
        final date = await showDatePicker(
          context: context,
          initialDate: _reminderTime ?? DateTime.now(),
          firstDate: DateTime.now(),
          lastDate: DateTime.now().add(const Duration(days: 365 * 5)),
        );

        if (date != null && mounted) {
          final time = await showTimePicker(
            context: context,
            initialTime:
                TimeOfDay.fromDateTime(_reminderTime ?? DateTime.now()),
          );

          if (time != null) {
            setState(() {
              _reminderTime = DateTime(
                date.year,
                date.month,
                date.day,
                time.hour,
                time.minute,
              );
              _hasChanges = true;
            });
          }
        }
      },
      trailing: _reminderTime != null
          ? IconButton(
              icon: const Icon(Icons.clear),
              onPressed: () {
                setState(() {
                  _reminderTime = null;
                  _hasChanges = true;
                });
              },
            )
          : null,
    );
  }

  Widget _buildPrioritySelector() {
    return ListTile(
      leading: Icon(
        Icons.flag,
        color: _getPriorityColor(_priority),
      ),
      title: const Text('优先级'),
      subtitle: Text(_getPriorityLabel(_priority)),
      onTap: () async {
        final selected = await showDialog<Priority>(
          context: context,
          builder: (context) => SimpleDialog(
            title: const Text('选择优先级'),
            children: Priority.values
                .map((p) => SimpleDialogOption(
                      onPressed: () => Navigator.pop(context, p),
                      child: Row(
                        children: [
                          Icon(Icons.flag, color: _getPriorityColor(p)),
                          const SizedBox(width: 8),
                          Text(_getPriorityLabel(p)),
                        ],
                      ),
                    ))
                .toList(),
          ),
        );

        if (selected != null) {
          setState(() {
            _priority = selected;
            _hasChanges = true;
          });
        }
      },
    );
  }

  Widget _buildSubTasks() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            const Text('子任务',
                style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold)),
            IconButton(
              icon: const Icon(Icons.add),
              onPressed: _addSubTask,
            ),
          ],
        ),
        const SizedBox(height: 8),
        if (_subTasks.isEmpty)
          const Text('暂无子任务', style: TextStyle(color: Colors.grey))
        else
          ...List.generate(_subTasks.length, (index) {
            final subTask = _subTasks[index];
            return ListTile(
              leading: Checkbox(
                value: subTask.isCompleted,
                onChanged: (_) => _toggleSubTask(index),
              ),
              title: Text(
                subTask.title,
                style: TextStyle(
                  decoration:
                      subTask.isCompleted ? TextDecoration.lineThrough : null,
                ),
              ),
              trailing: IconButton(
                icon: const Icon(Icons.delete_outline),
                onPressed: () => _deleteSubTask(index),
              ),
            );
          }),
      ],
    );
  }

  String _formatDate(DateTime date) {
    return '${date.year}/${date.month}/${date.day}';
  }

  String _formatDateTime(DateTime dateTime) {
    return '${dateTime.year}/${dateTime.month}/${dateTime.day} '
        '${dateTime.hour.toString().padLeft(2, '0')}:'
        '${dateTime.minute.toString().padLeft(2, '0')}';
  }

  String _getPriorityLabel(Priority priority) {
    switch (priority) {
      case Priority.high:
        return '高';
      case Priority.medium:
        return '中';
      case Priority.low:
        return '低';
      case Priority.none:
        return '无';
    }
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

  Future<void> _saveTask() async {
    final title = _titleController.text.trim();
    final description = _descriptionController.text;

    if (title.isEmpty) return;

    if (_isEditing && _task != null) {
      _task = _task!.copyWith(
        title: title,
        description: description,
        dueDate: _dueDate,
        reminderTime: _reminderTime,
        priority: _priority,
        listId: _selectedListId ?? _task!.listId,
        updatedAt: DateTime.now(),
      );
      await locator.todoService.updateTask(_task!);
    } else {
      if (_selectedListId == null) {
        if (mounted) {
          ScaffoldMessenger.of(context).showSnackBar(
            const SnackBar(content: Text('请选择任务列表')),
          );
        }
        return;
      }

      _task = await locator.todoService.createTask(
        listId: _selectedListId!,
        title: title,
        description: description,
        dueDate: _dueDate,
        reminderTime: _reminderTime,
        priority: _priority,
      );
      _isEditing = true;
    }

    setState(() => _hasChanges = false);

    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('已保存')),
      );
    }
  }

  Future<void> _deleteTask() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('确认删除'),
        content: const Text('确定要删除这个任务吗？'),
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

    if (confirmed == true && _task != null) {
      await locator.todoService.deleteTask(_task!.id);
      if (mounted) {
        Navigator.pop(context);
      }
    }
  }

  void _addSubTask() async {
    final controller = TextEditingController();
    final title = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('添加子任务'),
        content: TextField(
          controller: controller,
          decoration: const InputDecoration(labelText: '子任务标题'),
          autofocus: true,
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, controller.text),
            child: const Text('添加'),
          ),
        ],
      ),
    );

    if (title != null && title.isNotEmpty && _task != null) {
      final subTask = await locator.todoService.createSubTask(
        taskId: _task!.id,
        title: title,
      );
      setState(() {
        _subTasks.add(subTask);
      });
    }
  }

  void _toggleSubTask(int index) async {
    final subTask =
        _subTasks[index].copyWith(isCompleted: !_subTasks[index].isCompleted);
    await locator.todoService.updateSubTask(subTask);
    setState(() {
      _subTasks[index] = subTask;
    });
  }

  void _deleteSubTask(int index) async {
    await locator.todoService.deleteSubTask(_subTasks[index].id);
    setState(() {
      _subTasks.removeAt(index);
    });
  }
}
