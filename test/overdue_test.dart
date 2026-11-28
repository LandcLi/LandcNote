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

  group('日期粒度：今天不算逾期（2026-11-28 定）', () {
    // 背景：showDatePicker 返回的是当天 00:00，而 isOverdue 早先按时间点比较
    // （`dueDate.isBefore(DateTime.now())`），于是「今天到期」在当天任何非零点
    // 都判为逾期、文字标红，但 _formatDueDate 同时把它显示成「今天」，
    // getTodayTasks() 也按日期把它归进「今天」—— 同一条任务自相矛盾。
    //
    // 现定为：逾期 = 截止的**那一天**已经过去。今天还没过完，不算逾期。
    //
    // 下面两条覆盖「只有日期比较才判对」的那一侧和「日期比较不能过头」的那一侧。
    // 注意：真正能区分两种实现的只有第一个例子 —— 截止在今天 00:00 且现在已过零点。
    // 我一开始还写了「今天 23:59 → 不逾期」，实测它在旧实现下也通过（23:59 本就还没到），
    // 也就是说那条测试一条规则都没验，已删除。
    test('今天 00:00 到期 → 不逾期，但仍属于「今天」', () {
      final now = DateTime.now();
      final todayMidnight = DateTime(now.year, now.month, now.day);
      final t = _taskWith(dueDate: todayMidnight);
      expect(t.isOverdue, isFalse, reason: '今天还没过完，不该标红');
      expect(t.isDueToday, isTrue, reason: '两个判断要用同一把尺子');
    });

    test('昨天 00:00 到期 → 逾期', () {
      // 防「一刀切成永不逾期」：把比较写成 `!due.isBefore(today)` 或
      // 拿两个日期相减忘了判方向，这条会红。
      final now = DateTime.now();
      final yesterday = DateTime(now.year, now.month, now.day)
          .subtract(const Duration(days: 1));
      expect(_taskWith(dueDate: yesterday).isOverdue, isTrue);
    });
  });
}
