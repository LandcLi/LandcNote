// 提醒服务的行为测试：用假后端，不需要设备、不碰平台通道。
//
// 假后端**模拟了系统排期表**（schedule 写入、cancel 删除、pending 读回），
// 所以「同步两次是否幂等」这类断言量的是真实行为，而不是「函数被调用了几次」。
// 只数调用次数的话，一个每次都全量重排的实现也能通过。

import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/core/data/services/reminder_plan.dart';
import 'package:landc_note/core/data/services/reminder_service.dart';
import 'package:landc_note/core/domain/entities/task.dart' hide Priority;

Task makeTask({
  required String id,
  DateTime? reminder,
  bool done = false,
  String title = '默认任务',
}) {
  return Task(
    id: id,
    listId: 'list-1',
    title: title,
    reminderTime: reminder,
    isCompleted: done,
    createdAt: DateTime(2026, 1, 1),
    updatedAt: DateTime(2026, 1, 1),
  );
}

class FakeBackend implements NotificationBackend {
  FakeBackend({
    this.precision = ReminderPrecision.exact,
    this.permissionGranted = true,
  });

  /// 模拟系统排期表：id → 排期。
  final Map<int, PlannedReminder> table = {};

  ReminderPrecision precision;
  bool permissionGranted;

  int initializeCalls = 0;
  int permissionCalls = 0;
  int scheduleCalls = 0;
  int cancelCalls = 0;

  /// 设成非空时，下一次 schedule 抛这个异常（模拟系统拒绝排期）。
  Object? failNextSchedule;

  @override
  Future<ReminderPrecision> initialize() async {
    initializeCalls++;
    return precision;
  }

  @override
  Future<bool> requestPermission() async {
    permissionCalls++;
    return permissionGranted;
  }

  @override
  Future<bool> requestExactAlarms() async {
    precision = ReminderPrecision.exact;
    return true;
  }

  @override
  Future<ReminderPrecision> currentPrecision() async => precision;

  @override
  Future<void> schedule(PlannedReminder reminder, ReminderPrecision p) async {
    scheduleCalls++;
    if (failNextSchedule != null) {
      final error = failNextSchedule!;
      failNextSchedule = null;
      throw error;
    }
    table[reminder.notificationId] = reminder;
  }

  @override
  Future<void> cancel(int notificationId) async {
    cancelCalls++;
    table.remove(notificationId);
  }

  @override
  Future<void> cancelAll() async {
    table.clear();
  }

  @override
  Future<List<ExistingReminder>> pending() async => [
        for (final item in table.values)
          ExistingReminder(notificationId: item.notificationId, payload: item.payload),
      ];
}

void main() {
  final now = DateTime(2026, 12, 11, 20, 0);

  group('初始化', () {
    test('支持提醒时初始化一次并申请权限', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);

      await service.init();

      expect(backend.initializeCalls, 1);
      expect(backend.permissionCalls, 1);
      expect(service.precision, ReminderPrecision.exact);
      expect(service.isSupported, isTrue);
    });

    test('重复 init 不会重复初始化', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);

      await service.init();
      await service.init();

      expect(backend.initializeCalls, 1);
    });

    test('平台不支持时不申请权限，也不报错', () async {
      final backend = FakeBackend(precision: ReminderPrecision.unsupported);
      final service = ReminderService(backend: backend, clock: () => now);

      await service.init(tasks: [
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
      ]);

      expect(backend.permissionCalls, 0);
      expect(backend.scheduleCalls, 0);
      expect(service.isSupported, isFalse);
      expect(service.lastError, isNull, reason: '不支持不是错误，不该显示成故障');
    });

    test('初始化抛异常时不向上抛，记进 lastError 并降级为不支持', () async {
      final backend = _ThrowingBackend();
      final service = ReminderService(backend: backend, clock: () => now);

      await service.init();

      expect(service.isSupported, isFalse);
      expect(service.lastError, contains('初始化失败'));
    });
  });

  group('同步', () {
    test('首次同步把未来任务全排上', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      final plan = await service.syncTasks([
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ]);

      expect(plan.toSchedule.length, 2);
      expect(backend.table.length, 2);
    });

    test('同样一批任务再同步一次不再排期（幂等）', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      final tasks = [
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ];
      await service.syncTasks(tasks);
      final afterFirst = backend.scheduleCalls;

      final plan = await service.syncTasks(tasks);

      expect(plan.isEmpty, isTrue);
      expect(backend.scheduleCalls, afterFirst, reason: '重复排期会让系统排期表被反复重建');
    });

    test('只改一条的提醒时间，只重排这一条', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      await service.syncTasks([
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ]);
      final before = backend.scheduleCalls;

      final plan = await service.syncTasks([
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 6))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ]);

      expect(plan.toSchedule.map((p) => p.taskId).toList(), ['a']);
      expect(backend.scheduleCalls, before + 1);
      expect(backend.table.length, 2);
    });

    test('完成任务后提醒从系统里消失', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      await service.syncTasks([makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))]);
      expect(backend.table.length, 1);

      await service.syncTasks([
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)), done: true),
      ]);

      expect(backend.table, isEmpty);
      expect(backend.cancelCalls, 1);
    });

    test('任务被删后提醒从系统里消失', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      await service.syncTasks([makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))]);
      await service.syncTasks(const []);

      expect(backend.table, isEmpty);
    });

    test('排期失败不抛给调用方，但写进 lastError', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();
      backend.failNextSchedule = StateError('系统拒绝排期');

      final plan = await service.syncTasks([
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
      ]);

      expect(plan.toSchedule, isEmpty);
      expect(service.lastError, contains('提醒排期失败'));
      expect(service.lastError, contains('系统拒绝排期'));
    });

    test('同步成功后清掉上一次的错误', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();
      backend.failNextSchedule = StateError('一次失败');
      await service.syncTasks([makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))]);
      expect(service.lastError, isNotNull);

      await service.syncTasks(const []);

      expect(service.lastError, isNull);
    });

    test('精度降级时仍然排期（晚几分钟好过彻底不响）', () async {
      final backend = FakeBackend(precision: ReminderPrecision.inexact);
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      await service.syncTasks([makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))]);

      expect(backend.table.length, 1);
      expect(service.precision, ReminderPrecision.inexact);
    });
  });

  group('查询与清空', () {
    test('getPendingReminders 返回可读字段', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();

      final at = now.add(const Duration(hours: 3));
      await service.syncTasks([makeTask(id: 'task-x', reminder: at)]);

      final pending = await service.getPendingReminders();
      expect(pending.length, 1);
      expect(pending.single['taskId'], 'task-x');
      expect(pending.single['at'], at);
    });

    test('清空后系统里没有排期', () async {
      final backend = FakeBackend();
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();
      await service.syncTasks([makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))]);

      await service.cancelAllReminders();

      expect(backend.table, isEmpty);
      expect(await service.getPendingReminders(), isEmpty);
    });

    test('申请精确闹钟后重新读精度', () async {
      final backend = FakeBackend(precision: ReminderPrecision.inexact);
      final service = ReminderService(backend: backend, clock: () => now);
      await service.init();
      expect(service.precision, ReminderPrecision.inexact);

      final precision = await service.requestExactAlarms();

      expect(precision, ReminderPrecision.exact);
    });
  });
}

class _ThrowingBackend extends FakeBackend {
  @override
  Future<ReminderPrecision> initialize() async {
    throw StateError('平台通道没起来');
  }
}
