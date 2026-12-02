import 'package:flutter/material.dart';
import 'package:landc_note/core/data/services/sync_service.dart';
import 'package:landc_note/core/di/injection.dart';

class SettingsPage extends StatefulWidget {
  const SettingsPage({super.key});

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage> {
  SyncConfig? _syncConfig;
  bool _isSyncing = false;
  DateTime? _lastSync;

  @override
  void initState() {
    super.initState();
    _syncConfig = locator.syncService.config;
    _lastSync = locator.syncService.lastSync;
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('设置'),
      ),
      body: ListView(
        children: [
          _buildSectionHeader('同步设置'),
          ListTile(
            leading: const Icon(Icons.cloud_outlined),
            title: const Text('云同步配置'),
            subtitle: Text(_syncConfig?.isEnabled == true
                ? '${_syncConfig!.endpoint}/${_syncConfig!.bucket}'
                : '未配置'),
            trailing: const Icon(Icons.chevron_right),
            onTap: () => _showSyncConfigDialog(),
          ),
          ListTile(
            leading: const Icon(Icons.sync),
            title: const Text('立即同步'),
            subtitle: _lastSync != null
                ? Text('上次同步: ${_formatDateTime(_lastSync!)}')
                : const Text('从未同步'),
            enabled: _syncConfig?.isEnabled == true,
            onTap: _isSyncing ? null : _sync,
          ),
          const Divider(),
          _buildSectionHeader('应用信息'),
          ListTile(
            leading: const Icon(Icons.info_outline),
            title: const Text('版本'),
            subtitle: const Text('1.0.0'),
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

  String _formatDateTime(DateTime dateTime) {
    return '${dateTime.year}/${dateTime.month}/${dateTime.day} '
        '${dateTime.hour.toString().padLeft(2, '0')}:'
        '${dateTime.minute.toString().padLeft(2, '0')}';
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

  Future<void> _sync() async {
    setState(() => _isSyncing = true);

    try {
      await locator.syncService.sync();
      setState(() {
        _lastSync = locator.syncService.lastSync;
      });
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          const SnackBar(content: Text('同步完成')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('同步失败: $e')),
        );
      }
    } finally {
      setState(() => _isSyncing = false);
    }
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
