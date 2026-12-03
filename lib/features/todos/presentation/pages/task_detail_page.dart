import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/task.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/core/utils/core_error.dart';

class TaskDetailPage extends StatefulWidget {
  final String? taskId;
  final String? listId;
  final String? parentId;

  const TaskDetailPage({
    super.key,
    this.taskId,
    this.listId,
    this.parentId,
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
  String? _parentId;

  @override
  void initState() {
    super.initState();
    _loadTask();
  }

  void _loadTask() {
    if (widget.taskId != null && widget.taskId != 'new') {
      _task = locator.todoService.getTask(widget.taskId!);
      if (_task != null) {
        _titleController.text = _task!.title;
        _descriptionController.text = _task!.description;
        _dueDate = _task!.dueDate;
        _reminderTime = _task!.reminderTime;
        _priority = _task!.priority;
        _parentId = _task!.parentId;
        _isEditing = true;
      }
    } else {
      _parentId = widget.parentId;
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
      onPopInvokedWithResult: (didPop, result) => _handlePop(didPop),
      child: Scaffold(
        appBar: AppBar(
          title: Text(_isEditing ? '编辑任务' : '新建任务'),
          actions: [
            if (_isEditing)
              IconButton(
                icon: Icon(
                  Icons.delete_outline,
                  color: Theme.of(context).colorScheme.error,
                ),
                onPressed: _deleteTask,
              ),
            IconButton(
              icon: const Icon(Icons.save),
              onPressed: _hasChanges
                  ? () async {
                      final error = await _saveTask();
                      if (error != null) _showMessage(error);
                    }
                  : null,
            ),
          ],
        ),
        body: SingleChildScrollView(
          padding: const EdgeInsets.all(16.0),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (_parentId != null) _buildParentTaskInfo(),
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
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildParentTaskInfo() {
    final parentTask = locator.todoService.getTask(_parentId!);
    if (parentTask == null) return const SizedBox.shrink();

    return Container(
      padding: const EdgeInsets.all(8),
      margin: const EdgeInsets.only(bottom: 16),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.primaryContainer,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Row(
        children: [
          Icon(Icons.subdirectory_arrow_right,
              size: 20, color: Theme.of(context).colorScheme.primary),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              '子任务: ${parentTask.title}',
              style: TextStyle(color: Theme.of(context).colorScheme.onPrimaryContainer),
            ),
          ),
        ],
      ),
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

  /// 处理系统返回键 / AppBar 返回按钮。
  ///
  /// 有未保存改动时先试着保存：存上了就直接退，存不上**也必须能出去**。
  ///
  /// 旧写法是 `await _saveTask()` 之后什么都不做：canPop 仍是 false，
  /// `_hasChanges` 也没复位，于是每按一次返回就重试一次同一个必然失败的请求，
  /// 页面永远退不出去，只能强杀 App（R03 的 N4）。
  /// 而且「标题为空」这条更常见：新建任务只填了描述，返回时连提示都没有。
  Future<void> _handlePop(bool didPop) async {
    if (didPop || !_hasChanges) return;

    final error = await _saveTask();
    if (!mounted) return;

    if (error == null) {
      Navigator.pop(context);
      return;
    }

    final discard = await _confirmDiscard(error);
    if (!mounted) return;

    if (discard == true) {
      // 必须先复位再 pop：canPop 由 _hasChanges 决定，不复位会再次被拦下。
      setState(() => _hasChanges = false);
      Navigator.pop(context);
    }
  }

  /// 保存任务。
  ///
  /// 返回 `null` 表示已保存；否则返回要展示给用户的失败原因
  /// （core 原文，或本地校验的提示）。
  ///
  /// 把失败原因返回给调用方而不是内部弹完 SnackBar 就 return，是因为
  /// 「保存按钮」和「返回键」对失败的处理完全不同：前者留在页面继续编辑，
  /// 后者必须给用户一条出去的路。旧写法里两者都拿不到结果，
  /// 于是返回键只能无条件重试 —— N4 的死锁就出在这里。
  Future<String?> _saveTask() async {
    final title = _titleController.text.trim();
    final description = _descriptionController.text;

    if (title.isEmpty) return '请先填写任务标题';

    if (_isEditing && _task != null) {
      _task = _task!.copyWith(
        title: title,
        description: description,
        dueDate: _dueDate,
        reminderTime: _reminderTime,
        priority: _priority,
        updatedAt: DateTime.now(),
      );
      try {
        await locator.todoService.updateTask(_task!);
      } catch (e) {
        return coreErrorMessage(e);
      }
    } else {
      final listId = widget.listId ?? locator.todoService.defaultTaskList?.id;
      if (listId == null) return '无法创建任务：没有可用的任务清单';

      try {
        _task = await locator.todoService.createTask(
          listId: listId,
          title: title,
          description: description,
          dueDate: _dueDate,
          reminderTime: _reminderTime,
          priority: _priority,
          parentId: _parentId,
        );
        _isEditing = true;
      } catch (e) {
        return coreErrorMessage(e);
      }
    }

    setState(() => _hasChanges = false);

    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('已保存')),
      );
    }
    return null;
  }

  /// 保存失败时给用户两个选择：继续编辑，或者明确放弃本次修改退出。
  Future<bool?> _confirmDiscard(String reason) {
    return showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('未能保存'),
        content: Text('$reason\n\n放弃本次修改并退出吗？'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('继续编辑'),
          ),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text('放弃退出', style: TextStyle(color: Theme.of(context).colorScheme.error)),
          ),
        ],
      ),
    );
  }

  /// 原样展示失败原因。
  ///
  /// 超层被拒时这里是唯一能让用户看见「参数错误：已达到最大层级限制（4层）」的出口，
  /// 所以必须逐字呈现 core 的原文，不能改写成 Dart 自己的说法。
  /// 传入的字符串已经是剥过壳的 core 原文（见 [_saveTask]），这里不再加工。
  void _showMessage(String message) {
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(message)),
    );
  }

  Future<void> _deleteTask() async {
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

    if (confirmed == true && _task != null) {
      await locator.todoService.deleteTask(_task!.id);
      if (mounted) {
        Navigator.pop(context);
      }
    }
  }
}
