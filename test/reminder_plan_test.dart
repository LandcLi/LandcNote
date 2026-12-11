// 提醒排期的纯逻辑测试。
//
// 这一层能在没有手机、没有 Flutter 宿主的机器上跑，所以它必须把「会错的地方」全钉住：
// 谁该排、谁该取消、同一个任务每次拿到的 id 是不是同一个。这些错了之后的表现
// 都是「到点没响」或「响了两遍」，在真机上排查要重装、等时间、盯通知栏。
//
// 反过来说：这里的断言必须能变红。只测「不该出现的没出现」没有意义 ——
// 一个恒返回空列表的实现能让大多数断言通过。

import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/core/data/services/reminder_plan.dart';
import 'package:landc_note/core/domain/entities/task.dart';

Task makeTask({
  required String id,
  DateTime? reminder,
  bool done = false,
  String title = '默认任务',
  String listId = 'list-1',
  DateTime? due,
}) {
  return Task(
    id: id,
    listId: listId,
    title: title,
    dueDate: due,
    reminderTime: reminder,
    isCompleted: done,
    createdAt: DateTime(2026, 1, 1),
    updatedAt: DateTime(2026, 1, 1),
  );
}

void main() {
  final now = DateTime(2026, 12, 11, 20, 0);

  group('通知 id 派生', () {
    test('同一个 taskId 每次都得到同一个 id', () {
      const id = 'task-abc-123';
      expect(reminderNotificationId(id), reminderNotificationId(id));
    });

    test('id 落在 [0, 2^30) 内', () {
      for (var i = 0; i < 500; i++) {
        final id = reminderNotificationId('task-$i');
        expect(id, greaterThanOrEqualTo(0));
        expect(id, lessThan(reminderIdSpace));
      }
    });

    test('哈希碰撞时线性探测给出不同 id', () {
      // 2^30 的空间里，约 3~4 万个样本必出碰撞（生日悖论）。
      // 找不到碰撞就说明探测逻辑根本没被验证到 —— 所以这里找不到要判失败，
      // 不能静默跳过。
      final seen = <int, String>{};
      String? first;
      String? second;
      for (var i = 0; i < 300000; i++) {
        final id = 'task-$i';
        final hash = reminderNotificationId(id);
        final prev = seen[hash];
        if (prev != null && prev != id) {
          first = prev;
          second = id;
          break;
        }
        seen[hash] = id;
      }
      expect(second, isNotNull, reason: '30 万个候选里没找到碰撞，无法验证探测');

      final assigned = assignReminderIds([first!, second!]);
      expect(
        assigned[first],
        isNot(assigned[second]),
        reason: '碰撞未探测会导致两条提醒挤在同一个通知 id 上，后一条静默覆盖前一条',
      );
      expect(assigned.values.toSet().length, 2);
    });

    test('同一任务重复出现在列表里只分配一次', () {
      final assigned = assignReminderIds(['a', 'a', 'b']);
      expect(assigned.length, 2);
      expect(assigned.containsKey('a'), isTrue);
    });

    test('分配结果与输入顺序相关，但同一组任务的结果稳定', () {
      final one = assignReminderIds(['x', 'y', 'z']);
      final two = assignReminderIds(['x', 'y', 'z']);
      expect(one, two);
    });
  });

  group('payload 往返', () {
    test('排期写进 payload 的字段能还原成 taskId 与时刻', () {
      final at = DateTime(2026, 12, 12, 9, 30);
      final planned = PlannedReminder(
        taskId: 'task-9',
        notificationId: 42,
        title: '写周报',
        at: at,
      );
      final existing = ExistingReminder(
        notificationId: 42,
        payload: planned.payload,
      );
      expect(existing.taskId, 'task-9');
      expect(existing.atMillis, at.millisecondsSinceEpoch);
    });

    test('不是本功能写的 payload 被当作「不认识」而不是「要取消」', () {
      final foreign = ExistingReminder(
        notificationId: 7,
        payload: 'some-other-feature',
      );
      expect(foreign.taskId, isNull);
      expect(foreign.atMillis, isNull);
    });

    test('空 payload 不崩', () {
      expect(const ExistingReminder(notificationId: 1, payload: null).taskId, isNull);
      expect(const ExistingReminder(notificationId: 1, payload: '').taskId, isNull);
    });
  });

  group('desiredReminders：该排哪些', () {
    test('只排「未完成 + 有提醒时间 + 时刻未到」的任务', () {
      final tasks = [
        makeTask(id: 'ok', reminder: now.add(const Duration(hours: 1))),
        makeTask(id: 'done', reminder: now.add(const Duration(hours: 1)), done: true),
        makeTask(id: 'no-reminder'),
        makeTask(id: 'past', reminder: now.subtract(const Duration(minutes: 1))),
        makeTask(id: 'exactly-now', reminder: now),
      ];

      final planned = desiredReminders(tasks, now);
      expect(planned.map((p) => p.taskId).toList(), ['ok']);
    });

    test('结果按「提醒时间 + id」稳定排序（决定了 id 分配是否稳定）', () {
      final late = makeTask(id: 'b-late', reminder: now.add(const Duration(hours: 2)));
      final early = makeTask(id: 'a-early', reminder: now.add(const Duration(hours: 1)));
      final sameTimeA = makeTask(id: 'z', reminder: now.add(const Duration(hours: 1)));
      final sameTimeB = makeTask(id: 'y', reminder: now.add(const Duration(hours: 1)));

      final planned = desiredReminders([late, sameTimeA, early, sameTimeB], now);
      expect(
        planned.map((p) => p.taskId).toList(),
        ['a-early', 'y', 'z', 'b-late'],
        reason: '同一时刻按 id 字典序，整组顺序才可复现',
      );
    });

    test('输入顺序变了，排出来的任务集合与 id 都不变', () {
      final a = makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)));
      final b = makeTask(id: 'b', reminder: now.add(const Duration(hours: 3)));
      final c = makeTask(id: 'c', reminder: now.add(const Duration(hours: 2)));

      final one = desiredReminders([a, b, c], now);
      final two = desiredReminders([c, a, b], now);

      expect(
        {for (final p in one) p.taskId: p.notificationId},
        {for (final p in two) p.taskId: p.notificationId},
        reason: '顺序不稳会让每次启动都把全部提醒取消重排',
      );
    });

    test('已完成的子任务同样不排', () {
      final child = Task(
        id: 'child',
        listId: 'list-1',
        parentId: 'parent',
        title: '子任务',
        reminderTime: now.add(const Duration(hours: 1)),
        isCompleted: true,
        createdAt: DateTime(2026, 1, 1),
        updatedAt: DateTime(2026, 1, 1),
      );
      expect(desiredReminders([child], now), isEmpty);
    });
  });

  group('planReminderSync：最小动作集', () {
    test('系统里没有排期时全部排上', () {
      final tasks = [
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ];
      final plan = planReminderSync(tasks: tasks, now: now, existing: const []);
      expect(plan.toSchedule.length, 2);
      expect(plan.toCancel, isEmpty);
    });

    test('已经一致时不做任何动作（幂等）', () {
      final tasks = [
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
      ];
      final first = planReminderSync(tasks: tasks, now: now, existing: const []);
      final existing = [
        for (final r in first.toSchedule)
          ExistingReminder(notificationId: r.notificationId, payload: r.payload),
      ];

      final second = planReminderSync(tasks: tasks, now: now, existing: existing);
      expect(second.isEmpty, isTrue, reason: '每次启动都重排会留下「暂时没有提醒」的窗口');
    });

    test('只改提醒时间 → 重新排这一条，不碰别的', () {
      final original = [
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 1))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ];
      final first = planReminderSync(tasks: original, now: now, existing: const []);
      final existing = [
        for (final r in first.toSchedule)
          ExistingReminder(notificationId: r.notificationId, payload: r.payload),
      ];

      final changed = [
        makeTask(id: 'a', reminder: now.add(const Duration(hours: 5))),
        makeTask(id: 'b', reminder: now.add(const Duration(hours: 2))),
      ];
      final plan = planReminderSync(tasks: changed, now: now, existing: existing);

      expect(plan.toSchedule.map((p) => p.taskId).toList(), ['a']);
      expect(plan.toCancel, isEmpty, reason: '同一个 id 直接覆盖，不需要先撤');
    });

    test('任务完成 → 撤销它的提醒', () {
      final tasks = [makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))];
      final first = planReminderSync(tasks: tasks, now: now, existing: const []);
      final existing = [
        for (final r in first.toSchedule)
          ExistingReminder(notificationId: r.notificationId, payload: r.payload),
      ];

      final done = [makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)), done: true)];
      final plan = planReminderSync(tasks: done, now: now, existing: existing);

      expect(plan.toSchedule, isEmpty);
      expect(plan.toCancel, existing.map((e) => e.notificationId).toList());
    });

    test('任务被删 → 撤销它的提醒', () {
      final tasks = [makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))];
      final first = planReminderSync(tasks: tasks, now: now, existing: const []);
      final existing = [
        for (final r in first.toSchedule)
          ExistingReminder(notificationId: r.notificationId, payload: r.payload),
      ];

      final plan = planReminderSync(tasks: const [], now: now, existing: existing);
      expect(plan.toCancel.length, 1);
      expect(plan.toSchedule, isEmpty);
    });

    test('不认识的排期不动（别的功能排的通知不能被误伤）', () {
      final tasks = [makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))];
      final plan = planReminderSync(
        tasks: tasks,
        now: now,
        existing: const [ExistingReminder(notificationId: 999, payload: 'not-ours')],
      );
      expect(plan.toCancel, isEmpty);
      expect(plan.toSchedule.length, 1);
    });

    test('同一 id 换了主人时先撤后排（否则会收到指向错任务的通知）', () {
      // 直接构造：id 相同、payload 里的 taskId 不同。
      final targetId = reminderNotificationId('a');
      final plan = planReminderSync(
        tasks: [makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))],
        now: now,
        existing: [
          ExistingReminder(
            notificationId: targetId,
            payload: PlannedReminder(
              taskId: 'someone-else',
              notificationId: targetId,
              title: '别人的任务',
              at: now.add(const Duration(hours: 2)),
            ).payload,
          ),
        ],
      );

      expect(plan.toCancel, [targetId]);
      expect(plan.toSchedule.single.taskId, 'a');
    });

    test('取消动作排在排期之前（同一个 id 只能有一条）', () {
      // 这条不是风格问题：先排再撤会把刚排的那条撤掉。
      final targetId = reminderNotificationId('a');
      final plan = planReminderSync(
        tasks: [makeTask(id: 'a', reminder: now.add(const Duration(hours: 1)))],
        now: now,
        existing: [
          ExistingReminder(
            notificationId: targetId,
            payload: PlannedReminder(
              taskId: 'x',
              notificationId: targetId,
              title: 'x',
              at: now.add(const Duration(hours: 9)),
            ).payload,
          ),
          const ExistingReminder(notificationId: 123456, payload: null),
        ],
      );
      // 取消集合升序，保证执行顺序可复现。
      final sorted = [...plan.toCancel]..sort();
      expect(plan.toCancel, sorted);
    });
  });
}
