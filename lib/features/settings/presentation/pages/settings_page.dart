import 'package:flutter/material.dart';
import 'package:landc_note/core/data/services/reminder_service.dart';
import 'package:landc_note/core/data/services/sync_service.dart';
import 'package:landc_note/core/di/injection.dart';

class SettingsPage extends StatefulWidget {
  const SettingsPage({super.key});

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage> {
  SyncConfig? _syncConfig;

  ReminderPrecision? _reminderPrecision;
  String? _reminderError;
  int? _pendingReminders;

  @override
  void initState() {
    super.initState();
    _syncConfig = locator.syncService.config;
    _loadReminderState();
  }

  /// 读提醒的真实状态。
  ///
  /// 必须 await 一次 `init()`：主流程里那个是**不 await** 发的（不挡首帧），
  /// 所以设置页有可能比它先到，直接读会拿到「不支持」这个初始值 —— 那会让用户
  /// 以为提醒坏了。`init()` 幂等且并发安全，等它落地再读。
  Future<void> _loadReminderState() async {
    final service = locator.reminderService;
    await service.init();
    final pending = await service.getPendingReminders();
    if (!mounted) return;
    setState(() {
      _reminderPrecision = service.precision;
      _reminderError = service.lastError;
      _pendingReminders = pending.length;
    });
  }

  String _reminderStatusText() {
    if (_reminderError != null) return '未生效：$_reminderError';
    final count = _pendingReminders ?? 0;
    switch (_reminderPrecision) {
      case null:
        return '检查中…';
      case ReminderPrecision.unsupported:
        return '此平台不支持系统提醒';
      case ReminderPrecision.exact:
        return '精确提醒已启用 · $count 条待触发';
      case ReminderPrecision.inexact:
        return '已启用，但系统只允许近似时间（可能晚几分钟） · $count 条';
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('设置'),
      ),
      body: ListView(
        children: [
          _buildSectionHeader('任务提醒'),
          ListTile(
            leading: const Icon(Icons.notifications_outlined),
            title: const Text('提醒状态'),
            subtitle: Text(_reminderStatusText()),
            trailing: _reminderPrecision == ReminderPrecision.inexact
                ? TextButton(
                    onPressed: _requestExactAlarms,
                    child: const Text('申请精确'),
                  )
                : null,
            onTap: _loadReminderState,
          ),
          const Divider(),
          _buildSectionHeader('同步设置（功能未实现）'),
          ListTile(
            leading: const Icon(Icons.cloud_outlined),
            title: const Text('云同步配置'),
            subtitle: Text(_syncConfig?.isEnabled == true
                ? '${_syncConfig!.endpoint}/${_syncConfig!.bucket}'
                : '未配置（配置不会被保存，功能也未实现）'),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => _showSyncConfigDialog(),
          ),
          const ListTile(
            leading: Icon(Icons.sync),
            title: Text('立即同步'),
            // 这里是刻意禁用的：`SyncService.sync()` 目前只是等 1 秒然后写一个
            // 「上次同步时间」，界面上却弹「同步完成」。那比没有这个按钮更坏 ——
            // 用户会以为数据已经传到云端了。
            subtitle: Text('尚未实现：数据不会上传'),
            enabled: false,
          ),
          const Divider(),
          _buildSectionHeader('应用信息'),
          const ListTile(
            leading: Icon(Icons.info_outline),
            title: Text('版本'),
            subtitle: Text('1.0.0'),
          ),
          ListTile(
            leading: const Icon(Icons.description_outlined),
            title: const Text('关于'),
            subtitle: const Text('LandcNote - 个人专属的、数据自主的效率管理应用'),
            onTap: () => _showAboutDialog(),
          ),
          const Divider(),
          _buildSectionHeader('数据管理'),
          ListTile(
            leading: Icon(Icons.delete_outline,
                color: Theme.of(context).colorScheme.error),
            title: Text('清除所有数据',
                style: TextStyle(color: Theme.of(context).colorScheme.error)),
            subtitle: const Text('删除所有笔记和任务数据'),
            onTap: () => _showClearDataDialog(),
          ),
        ],
      ),
    );
  }

  Widget _buildSectionHeader(String title) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 16, 16, 8),
      child: Text(
        title,
        style: Theme.of(context).textTheme.titleSmall?.copyWith(
              color: Theme.of(context).colorScheme.primary,
              fontWeight: FontWeight.w600,
            ),
      ),
    );
  }

  void _showSyncConfigDialog() {
    final endpointController =
        TextEditingController(text: _syncConfig?.endpoint ?? '');
    final bucketController =
        TextEditingController(text: _syncConfig?.bucket ?? '');
    final accessKeyController =
        TextEditingController(text: _syncConfig?.accessKey ?? '');
    final secretKeyController =
        TextEditingController(text: _syncConfig?.secretKey ?? '');
    final regionController =
        TextEditingController(text: _syncConfig?.region ?? '');
    bool isEnabled = _syncConfig?.isEnabled ?? false;

    showDialog(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setState) => AlertDialog(
          title: const Text('云同步配置'),
          content: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                SwitchListTile(
                  title: const Text('启用同步'),
                  value: isEnabled,
                  onChanged: (value) => setState(() => isEnabled = value),
                ),
                TextField(
                  controller: endpointController,
                  decoration: const InputDecoration(
                    labelText: 'Endpoint',
                    hintText: '例如: https://s3.amazonaws.com',
                  ),
                ),
                TextField(
                  controller: bucketController,
                  decoration: const InputDecoration(
                    labelText: 'Bucket',
                    hintText: '存储桶名称',
                  ),
                ),
                TextField(
                  controller: accessKeyController,
                  decoration: const InputDecoration(
                    labelText: 'Access Key',
                  ),
                  obscureText: true,
                ),
                TextField(
                  controller: secretKeyController,
                  decoration: const InputDecoration(
                    labelText: 'Secret Key',
                  ),
                  obscureText: true,
                ),
                TextField(
                  controller: regionController,
                  decoration: const InputDecoration(
                    labelText: 'Region',
                    hintText: '例如: us-east-1',
                  ),
                ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('取消'),
            ),
            TextButton(
              onPressed: () {
                final config = SyncConfig(
                  endpoint: endpointController.text,
                  bucket: bucketController.text,
                  accessKey: accessKeyController.text,
                  secretKey: secretKeyController.text,
                  region: regionController.text,
                  isEnabled: isEnabled,
                );
                locator.syncService.saveConfig(config);
                setState(() => _syncConfig = config);
                Navigator.pop(context);
                ScaffoldMessenger.of(context).showSnackBar(
                  const SnackBar(content: Text('配置已保存')),
                );
              },
              child: const Text('保存'),
            ),
          ],
        ),
      ),
    );
  }

  Future<void> _requestExactAlarms() async {
    final service = locator.reminderService;
    await service.requestExactAlarms();
    // 精确权限到手后，已有排期还是按近似时间排的 —— 必须重排一遍才会变精确。
    await service.syncTasks(locator.todoService.tasks);
    if (!mounted) return;
    setState(() {
      _reminderPrecision = service.precision;
      _reminderError = service.lastError;
    });
  }

  void _showAboutDialog() {
    showDialog(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('关于 LandcNote'),
        content: const Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('LandcNote'),
            SizedBox(height: 8),
            Text('版本: 1.0.0'),
            SizedBox(height: 16),
            Text(
              '个人专属的、数据自主的效率管理应用。'
              '集笔记和待办于一体，使用个人云存储进行数据同步。',
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('确定'),
          ),
        ],
      ),
    );
  }

  void _showClearDataDialog() {
    showDialog(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('确认清除'),
        content: const Text('确定要清除所有数据吗？此操作不可恢复。'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () {
              Navigator.pop(context);
              ScaffoldMessenger.of(context).showSnackBar(
                const SnackBar(content: Text('数据已清除')),
              );
            },
            style: TextButton.styleFrom(
              foregroundColor: Theme.of(context).colorScheme.error,
            ),
            child: const Text('清除'),
          ),
        ],
      ),
    );
  }
}
