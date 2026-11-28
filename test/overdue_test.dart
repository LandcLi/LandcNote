// 判据 V13「逾期标红」的判定逻辑（Dart 层，不需要 native lib）。
//
// 这条判据此前只能靠真机盯屏幕：给任务设一个过去的截止时间，看文字是不是红的。
// 标红的开关就是 `Task.isOverdue`（todos_page.dart 里 `color: task.isOverdue ? Colors.red : null`），
// 所以把 isOverdue 的规则钉住，就不必每次都靠肉眼验颜色。
//
// 目标项目没有测试覆盖 isOverdue —— 它有三条分支，任何一条写错都只会表现为
// 「有的任务该红没红 / 不该红却红了」，不会报错。
import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/core/domain/entities/task.dart';

Task _taskWith({DateTime? dueDate, bool isCompleted = false}) {
  final base = DateTime(2026, 1, 1);
  return Task(
    id: 'tk_test',
    listId: 'tl_default',
    title: '测试任务',
    dueDate: dueDate,
    isCompleted: isCompleted,
    createdAt: base,
    updatedAt: base,
  );
}

void main() {
  group('V13 逾期判定', () {
    test('截止时间在过去且未完成 → 逾期', () {
      final t = _taskWith(
        dueDate: DateTime.now().subtract(const Duration(days: 1)),
      );
      expect(t.isOverdue, isTrue);
    });

    test('截止时间在未来 → 不逾期', () {
      final t = _taskWith(dueDate: DateTime.now().add(const Duration(days: 1)));
      expect(t.isOverdue, isFalse);
    });

    test('已完成的任务即使早已过期 → 不逾期', () {
      // 否则勾掉的任务永远红着，用户会以为还有什么没做完。
      final t = _taskWith(
        dueDate: DateTime.now().subtract(const Duration(days: 30)),
        isCompleted: true,
      );
      expect(t.isOverdue, isFalse);
    });

    test('没设截止时间 → 不逾期', () {
      expect(_taskWith().isOverdue, isFalse);
    });
  });

  group('日期粒度的一致性（含一处待决策冲突）', () {
    // 现状快照，不是期望行为。
    //
    // showDatePicker 返回的是当天 00:00，而 isOverdue 用 `isBefore(DateTime.now())`，
    // 于是「今天到期」在当天任何非零点都判为逾期 —— 文字标红，
    // 但 _formatDueDate 同时把它显示成「今天」，getTodayTasks() 也按日期粒度把它归进「今天」。
    //
    // 结果是同一条任务既属于「今天」又标着「逾期」。这是产品语义冲突，
    // 判据 V13 只规定了「过去的截止时间标红」，没规定今天该怎么办，所以不擅自改。
    // 若将来决定「今天不算逾期」，把 isOverdue 改成按日期粒度比较即可，本测试会随之变红。
    test('当天 00:00 的截止时间，当前会被判为逾期（现状）', () {
      final now = DateTime.now();
      final todayMidnight = DateTime(now.year, now.month, now.day);
      final t = _taskWith(dueDate: todayMidnight);
      // 极小概率：测试正好在 00:00:00.000 运行，此时相等、不判逾期。
      if (now.isAfter(todayMidnight)) {
        expect(t.isOverdue, isTrue, reason: '当前实现按时间点比较，今天 00:00 已过去');
      }
      // 同一时刻，它仍被归入「今天」
      expect(t.isDueToday, isTrue);
    });
  });
}
