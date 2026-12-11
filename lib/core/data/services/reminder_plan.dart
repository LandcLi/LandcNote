import 'dart:convert';

import 'package:landc_note/core/domain/entities/task.dart';

/// 提醒排期的纯逻辑层。
///
/// 这一层**不碰平台通道、不读时钟**（`now` 一律由调用方传入），所以它能被单元
/// 测试钉死。分开的理由不是「分层好看」，而是：排期这件事真正会错的地方都在这里
/// —— 谁该排、谁该取消、同一个任务每次拿到的通知 id 是不是同一个 ——
/// 而它们一旦错，症状都是「通知没弹」或「弹了但内容不对」，在真机上排查代价很高。
///
/// 平台通道那一半（`flutter_local_notifications`）只负责把这里算出的结果交给系统。

/// 一个「应当存在于系统排期表里」的提醒。
class PlannedReminder {
  const PlannedReminder({
    required this.taskId,
    required this.notificationId,
    required this.title,
    required this.at,
  });

  final String taskId;
  final int notificationId;
  final String title;
  final DateTime at;

  /// 写进通知 payload 的正是这两个字段 —— 它是「读回系统排期表时能不能还原出
  /// 这条提醒属于谁、定在几点」的唯一依据。少写一个，同步就会退化成「每次全排一遍」。
  String get payload =>
      jsonEncode({'taskId': taskId, 'at': at.millisecondsSinceEpoch});

  @override
  String toString() =>
      'PlannedReminder($taskId #$notificationId @${at.toIso8601String()})';
}

/// 系统里已经有的一条排期（由 `pendingNotificationRequests` 还原）。
class ExistingReminder {
  const ExistingReminder({required this.notificationId, required this.payload});

  final int notificationId;
  final String? payload;

  String? get taskId => _parse(payload)?.$1;

  int? get atMillis => _parse(payload)?.$2;

  static (String, int)? _parse(String? raw) {
    if (raw == null || raw.isEmpty) return null;
    try {
      final decoded = jsonDecode(raw);
      if (decoded is! Map) return null;
      final taskId = decoded['taskId'];
      final at = decoded['at'];
      if (taskId is! String || at is! int) return null;
      return (taskId, at);
    } catch (_) {
      // 不是我们写的 payload（别的功能/旧版本排的）→ 当作「不认识」。
      // 调用方据此**不动它**，而不是把它取消掉。
      return null;
    }
  }
}

/// 一次同步要做的两件事：排哪些、取消哪些。
class ReminderSyncPlan {
  const ReminderSyncPlan({required this.toSchedule, required this.toCancel});

  final List<PlannedReminder> toSchedule;

  /// 要取消的通知 id。可能包含「id 将被另一个任务复用」的情况，所以
  /// **取消必须先于排期执行**（同一个 id 在系统里只能有一条）。
  final List<int> toCancel;

  bool get isEmpty => toSchedule.isEmpty && toCancel.isEmpty;

  @override
  String toString() =>
      'ReminderSyncPlan(schedule: ${toSchedule.length}, cancel: ${toCancel.length})';
}

/// 通知 id 的取值空间：30 位正数。
///
/// 为什么不是 `String.hashCode`：它不保证跨 SDK/平台稳定，而 id 会被写进**系统**
/// 排期表并长期留着。换一次算法，旧排期就再也取消不掉，变成用户手里关不掉的孤儿
/// 通知。用自己实现的 FNV-1a 就不会有这个风险。
const int reminderIdSpace = 0x40000000;

const int _fnvOffsetBasis = 0x811c9dc5;
const int _fnvPrime = 0x01000193;

/// 由任务 id 得到通知 id（稳定、可复现）。
///
/// 两步：FNV-1a 累加，再走一遍 MurmurHash3 的 finalizer 做位混合。
/// **finalizer 不是装饰**：只用 FNV-1a 时，`task-1`、`task-2`、`task-3` 这类
/// 「同一前缀 + 递增数字」的 id 算出来的哈希是**等差数列**（实测相邻差正好是
/// prime 16777619），取模 2^30 后仍保持等差 —— 于是它在 10 亿个样本之前根本不
/// 碰撞，但相邻任务的通知 id 全部挨在一起。分布不匀本身不致命，真正的代价是
/// 它让「碰撞该怎么办」这条逻辑永远得不到验证（见 `reminder_plan_test.dart`）。
int reminderNotificationId(String taskId) {
  var hash = _fnvOffsetBasis;
  for (final unit in taskId.codeUnits) {
    hash ^= unit;
    hash = (hash * _fnvPrime) & 0xFFFFFFFF;
  }
  // splitmix32 / MurmurHash3 finalizer：让输入的任何一位变化都扩散到全字。
  hash ^= hash >> 16;
  hash = (hash * 0x85ebca6b) & 0xFFFFFFFF;
  hash ^= hash >> 13;
  hash = (hash * 0xc2b2ae35) & 0xFFFFFFFF;
  hash ^= hash >> 16;
  return hash % reminderIdSpace;
}

/// 给一组任务分配互不相同的通知 id。
///
/// 哈希会有碰撞，而碰撞的后果不是「报错」，是**两条提醒挤在同一个 id 上、
/// 后一条静默覆盖前一条** —— 用户只会看到「少了一条提醒」。所以这里做线性探测，
/// 并且要求输入顺序稳定（调用方按「提醒时间 + id」排序），保证同一组任务
/// 每次算出同一组结果。
Map<String, int> assignReminderIds(List<String> taskIds) {
  final used = <int>{};
  final assigned = <String, int>{};
  for (final taskId in taskIds) {
    if (assigned.containsKey(taskId)) continue; // 同一任务出现两次：幂等
    var slot = reminderNotificationId(taskId);
    var probes = 0;
    while (used.contains(slot)) {
      slot = (slot + 1) % reminderIdSpace;
      probes++;
      if (probes >= reminderIdSpace) {
        throw StateError('通知 id 空间耗尽（2^30 条），这不该发生');
      }
    }
    used.add(slot);
    assigned[taskId] = slot;
  }
  return assigned;
}

/// 按当前任务快照算出「应当存在的提醒」。
///
/// 三条规则，每条都对应一个用户能看到的行为：
/// 1. **已完成的任务不排** —— 任务做完了还弹提醒，是打扰；
/// 2. **没有 `reminderTime` 的不排** —— 没设提醒就没有提醒；
/// 3. **提醒时刻已过的当场不排** —— 系统排一条过去的闹钟只会立刻触发（或直接丢弃），
///    而「已经错过的提醒该不该补」是另一个决定：它的正确形态是应用内提示，
///    不是一条迟到的系统通知。这一版**不做**过期补提醒，也不在启动时弹一堆过去时刻的
///    通知 —— 那种设计看起来「没漏掉任何一条」，实际结果是用户被淹没后关掉通知权限。
///
/// 已知边界：iOS 单应用最多保留 64 条待处理通知，将来若做 iOS 必须在这里按时间
/// 截断。现在只有 Android，不提前加这个逻辑 —— 加了反而会在 Android 上白丢提醒。
List<PlannedReminder> desiredReminders(Iterable<Task> tasks, DateTime now) {
  final candidates = tasks
      .where((t) =>
          !t.isCompleted &&
          t.reminderTime != null &&
          t.reminderTime!.isAfter(now))
      .toList(growable: false)
    // 排序不是为了好看：id 分配是「按顺序线性探测」，顺序一变 id 就变，
    // 于是每次启动都会把全部提醒取消再重排一遍。按「时间 + id」排是稳定的。
    ..sort((a, b) {
      final byTime = a.reminderTime!.compareTo(b.reminderTime!);
      return byTime != 0 ? byTime : a.id.compareTo(b.id);
    });

  final ids = assignReminderIds(candidates.map((t) => t.id).toList(growable: false));
  return [
    for (final task in candidates)
      PlannedReminder(
        taskId: task.id,
        notificationId: ids[task.id]!,
        title: task.title,
        at: task.reminderTime!,
      ),
  ];
}

/// 比对「应当存在的」与「系统里已有的」，算出最小动作集。
///
/// 最小化是有意义的：无脑「全部取消再全部重排」在每次启动都会清掉系统里的闹钟
/// 再重建，中间有一个窗口是「暂时没有提醒」；更要紧的是它掩盖了一类真错误
/// —— 排期参数算错时，全量重排看起来永远「正常」，只有差异比对才会发现
/// 「这条本该没变，却被重排了」。
ReminderSyncPlan planReminderSync({
  required Iterable<Task> tasks,
  required DateTime now,
  required Iterable<ExistingReminder> existing,
}) {
  final desired = desiredReminders(tasks, now);
  final desiredById = {for (final r in desired) r.notificationId: r};

  final existingById = <int, ExistingReminder>{};
  for (final item in existing) {
    existingById[item.notificationId] = item;
  }

  final toSchedule = <PlannedReminder>[];
  for (final want in desired) {
    final have = existingById[want.notificationId];
    final sameTask = have != null && have.taskId == want.taskId;
    final sameTime = have != null && have.atMillis == want.at.millisecondsSinceEpoch;
    if (sameTask && sameTime) continue; // 已经一致，不动
    toSchedule.add(want);
  }

  final toCancel = <int>[];
  for (final have in existingById.values) {
    final want = desiredById[have.notificationId];
    if (want == null) {
      // 这个 id 已经不该存在了。payload 读不懂的（不属于提醒功能）不动 ——
      // 那可能是别的模块排的通知，凭 id 猜着取消会误伤。
      if (have.taskId != null) toCancel.add(have.notificationId);
      continue;
    }
    if (want.taskId != have.taskId) {
      // id 被另一个任务占用了（哈希碰撞 + 探测后换位）。必须先撤掉旧的那条，
      // 否则用户会收到「A 的提醒写着 A、其实指向 B」这种错位通知。
      toCancel.add(have.notificationId);
    }
  }

  // 取消在前：同一个 id 在系统里只能有一条，先撤再排才不会被旧的那条盖住。
  toCancel.sort();
  return ReminderSyncPlan(toSchedule: toSchedule, toCancel: toCancel);
}
