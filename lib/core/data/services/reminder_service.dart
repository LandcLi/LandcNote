import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:flutter_timezone/flutter_timezone.dart';
import 'package:timezone/data/latest_all.dart' as tzdata;
import 'package:timezone/timezone.dart' as tz;

import 'package:landc_note/core/data/services/reminder_plan.dart';
// `hide Priority`：本仓的 `Priority`（任务优先级：无/低/中/高）与通知库的
// `Priority`（送达优先级）同名。这个文件里只用到后者，所以挡掉前者。
// 不挡的话这里的 `Priority.high` 会解析到任务优先级，编译直接失败。
import 'package:landc_note/core/domain/entities/task.dart' hide Priority;

/// 提醒能排到什么精度。
enum ReminderPrecision {
  /// 系统在指定时刻投递（Android 需要精确闹钟权限）。
  exact,

  /// 系统尽量在附近时刻投递，可能延后（省电模式、打盹会推迟）。
  /// 比不排好，但用户看到的「18:00 提醒」可能是 18:07。
  inexact,

  /// 当前平台或权限下排不了。
  unsupported,
}

/// 平台通知能力的抽象。
///
/// 把这一层抽出来的目的很实际：提醒的**行为**（排哪些、撤哪些、重启后是否重复）
/// 必须能在没有手机的机器上被断言。真实实现只做「把参数交给系统」这件事，
/// 逻辑一律留在 [ReminderService] 与 `reminder_plan.dart` 里。
abstract interface class NotificationBackend {
  /// 初始化通道并返回本机可达的精度。返回 `unsupported` 表示这台机器上不排期
  /// （不是错误）。
  Future<ReminderPrecision> initialize();

  /// 申请通知权限。返回是否拿到（拒绝不抛 —— 用户可以事后在系统设置里打开）。
  Future<bool> requestPermission();

  /// 申请「精确闹钟」权限（Android 14+ 默认不给）。会打开系统设置页。
  Future<bool> requestExactAlarms();

  /// 重新读一次当前精度。用户可能在系统设置里刚改过权限，
  /// 只靠 [initialize] 时那一次的结果会让界面长期显示过期状态。
  Future<ReminderPrecision> currentPrecision();

  Future<void> schedule(PlannedReminder reminder, ReminderPrecision precision);

  Future<void> cancel(int notificationId);

  Future<void> cancelAll();

  Future<List<ExistingReminder>> pending();
}

/// `flutter_local_notifications` 的真实实现。
///
/// **只做 Android。** 其它平台返回 `unsupported`：Windows 桌面端要 MSIX 打包才有
/// toast、Linux 没有排期 API，把「排不了」当成静默成功会让人以为设了提醒。
/// 桌面端的提醒是另一件事（Tauri 侧通知），不在这一版。
class FlutterNotificationsBackend implements NotificationBackend {
  FlutterNotificationsBackend({FlutterLocalNotificationsPlugin? plugin})
      : _plugin = plugin ?? FlutterLocalNotificationsPlugin();

  final FlutterLocalNotificationsPlugin _plugin;

  static const String channelId = 'landc_note_task_reminders';
  static const String channelName = '任务提醒';
  static const String channelDescription = '任务到了设定时间时提醒';

  bool _ready = false;

  @override
  Future<ReminderPrecision> initialize() async {
    if (!_isAndroid) {
      debugPrint('[reminder] 非 Android 平台，提醒不排期');
      return ReminderPrecision.unsupported;
    }

    tzdata.initializeTimeZones();
    // 时区必须取设备真实时区。用 tz.local 的默认值（UTC）会让「18:00 提醒」
    // 在东八区变成凌晨 2 点 —— 而且是静默错，界面上看不出任何异常。
    final zone = await FlutterTimezone.getLocalTimezone();
    tz.setLocalLocation(tz.getLocation(zone.identifier));

    const android = AndroidInitializationSettings('@mipmap/ic_launcher');
    await _plugin.initialize(
      settings: const InitializationSettings(android: android),
    );
    _ready = true;
    return await _currentPrecision();
  }

  bool get _isAndroid => !kIsWeb && defaultTargetPlatform == TargetPlatform.android;

  Future<ReminderPrecision> _currentPrecision() async {
    final android = _plugin.resolvePlatformSpecificImplementation<
        AndroidFlutterLocalNotificationsPlugin>();
    if (android == null) return ReminderPrecision.unsupported;
    final canExact = await android.canScheduleExactNotifications();
    return canExact == true ? ReminderPrecision.exact : ReminderPrecision.inexact;
  }

  @override
  Future<bool> requestPermission() async {
    if (!_ready) return false;
    final android = _plugin.resolvePlatformSpecificImplementation<
        AndroidFlutterLocalNotificationsPlugin>();
    if (android == null) return false;
    // Android 13+ 必须运行时申请；返回 null 表示系统版本低于 33（默认就有权限）。
    final granted = await android.requestNotificationsPermission();
    return granted ?? true;
  }

  @override
  Future<bool> requestExactAlarms() async {
    if (!_ready) return false;
    final android = _plugin.resolvePlatformSpecificImplementation<
        AndroidFlutterLocalNotificationsPlugin>();
    if (android == null) return false;
    final granted = await android.requestExactAlarmsPermission();
    return granted ?? false;
  }

  @override
  Future<ReminderPrecision> currentPrecision() async {
    if (!_ready) return ReminderPrecision.unsupported;
    return _currentPrecision();
  }

  @override
  Future<void> schedule(PlannedReminder reminder, ReminderPrecision precision) async {
    if (!_ready) return;
    if (precision == ReminderPrecision.unsupported) return;

    // 降级时用 inexact —— 晚几分钟，好过因为没权限而彻底不响。
    final mode = precision == ReminderPrecision.exact
        ? AndroidScheduleMode.exactAllowWhileIdle
        : AndroidScheduleMode.inexactAllowWhileIdle;

    await _plugin.zonedSchedule(
      id: reminder.notificationId,
      title: reminder.title,
      body: '任务提醒',
      scheduledDate: tz.TZDateTime.from(reminder.at, tz.local),
      payload: reminder.payload,
      notificationDetails: const NotificationDetails(
        android: AndroidNotificationDetails(
          channelId,
          channelName,
          channelDescription: channelDescription,
          importance: Importance.high,
          priority: Priority.high,
        ),
      ),
      androidScheduleMode: mode,
    );
  }

  @override
  Future<void> cancel(int notificationId) async {
    if (!_ready) return;
    await _plugin.cancel(id: notificationId);
  }

  @override
  Future<void> cancelAll() async {
    if (!_ready) return;
    await _plugin.cancelAll();
  }

  @override
  Future<List<ExistingReminder>> pending() async {
    if (!_ready) return const [];
    final list = await _plugin.pendingNotificationRequests();
    return [
      for (final item in list)
        ExistingReminder(notificationId: item.id, payload: item.payload),
    ];
  }
}

/// 任务提醒的调度服务。
///
/// 只有一条主干路径 [syncTasks]：拿当前任务全量快照与系统里的排期做差异比对，
/// 只做必要的最小动作。之所以不提供「按单个任务排期/取消」的入口，是因为那样
/// 每个写路径都要记得配对调用，漏一处就是「改了提醒时间但系统里还是旧的」，
/// 而这种漏洞在界面上完全看不出来。
class ReminderService {
  ReminderService({NotificationBackend? backend, DateTime Function()? clock})
      : _backend = backend ?? FlutterNotificationsBackend(),
        _now = clock ?? DateTime.now;

  final NotificationBackend _backend;
  final DateTime Function() _now;

  ReminderPrecision _precision = ReminderPrecision.unsupported;
  String? _lastError;
  DateTime? _lastSyncAt;

  ReminderPrecision get precision => _precision;

  /// 最近一次同步的失败原因（成功时清空）。界面可以据此显示「提醒未生效」，
  /// 而不是让用户以为设好了。
  String? get lastError => _lastError;

  DateTime? get lastSyncAt => _lastSyncAt;

  bool get isSupported => _precision != ReminderPrecision.unsupported;

  /// 启动时调用一次：初始化通道、申请权限，然后按任务快照对齐排期。
  ///
  /// 重复调用是安全的（初始化只做一次，同步本身是幂等的），因为任务每写一次都会
  /// 再同步一遍。并发调用也安全：初始化挂在同一个 Future 上，后来者等同一个结果
  /// —— 否则设置页可能在主流程还没初始化完时读到「不支持」这个初始值。
  Future<void> init({List<Task> tasks = const []}) async {
    _initFuture ??= _initialize();
    await _initFuture;
    if (tasks.isNotEmpty) await syncTasks(tasks);
  }

  Future<void>? _initFuture;

  Future<void> _initialize() async {
    try {
      _precision = await _backend.initialize();
      if (isSupported) await _backend.requestPermission();
    } catch (e) {
      // 初始化失败不应该拖垮应用启动：提醒是增强功能，不是开应用的先决条件。
      _precision = ReminderPrecision.unsupported;
      _lastError = '提醒初始化失败：$e';
      debugPrint('[reminder] $_lastError');
    }
  }

  /// 申请一次通知权限（用户可以在设置页里主动触发）。
  Future<bool> requestPermission() async {
    if (!isSupported) return false;
    try {
      return await _backend.requestPermission();
    } catch (e) {
      _lastError = '申请通知权限失败：$e';
      return false;
    }
  }

  /// 申请「精确闹钟」权限并重新读一次精度。
  ///
  /// 只在用户主动点的时候调用 —— 它会跳到系统设置页，启动时弹这个是骚扰。
  /// 拿到精确权限后**已有排期不会自动变精确**（它们是按 inexact 排的），
  /// 所以调用方要接着调一次 [syncTasks]；这里只改状态并返回新精度。
  Future<ReminderPrecision> requestExactAlarms() async {
    if (!isSupported) return ReminderPrecision.unsupported;
    try {
      await _backend.requestExactAlarms();
      _precision = await _backend.currentPrecision();
      _lastError = null;
      return _precision;
    } catch (e) {
      _lastError = '申请精确提醒失败：$e';
      return _precision;
    }
  }

  /// 重新读一次当前精度（用户刚从系统设置里改过权限时用）。
  Future<ReminderPrecision> refreshPrecision() async {
    if (!isSupported) return ReminderPrecision.unsupported;
    try {
      _precision = await _backend.currentPrecision();
      return _precision;
    } catch (e) {
      _lastError = '读取提醒精度失败：$e';
      return _precision;
    }
  }

  /// 把系统排期对齐到当前任务快照。返回这次实际做了什么。
  ///
  /// 不抛异常：它挂在每一次任务写入之后，抛出去会让「保存任务」莫名其妙失败。
  /// 失败写进 [lastError]，界面自己决定怎么提示。
  Future<ReminderSyncPlan> syncTasks(List<Task> tasks) async {
    final now = _now();
    if (!isSupported) {
      _lastSyncAt = now;
      return const ReminderSyncPlan(toSchedule: [], toCancel: []);
    }

    try {
      final existing = await _backend.pending();
      final plan = planReminderSync(tasks: tasks, now: now, existing: existing);

      for (final id in plan.toCancel) {
        await _backend.cancel(id);
      }
      for (final reminder in plan.toSchedule) {
        await _backend.schedule(reminder, _precision);
      }

      _lastError = null;
      _lastSyncAt = now;
      if (!plan.isEmpty) {
        debugPrint('[reminder] 同步 ${plan.toSchedule.length} 条、撤销 ${plan.toCancel.length} 条');
      }
      return plan;
    } catch (e) {
      _lastError = '提醒排期失败：$e';
      debugPrint('[reminder] $_lastError');
      _lastSyncAt = now;
      return const ReminderSyncPlan(toSchedule: [], toCancel: []);
    }
  }

  /// 清空所有提醒（退出登录、清空数据时用）。只清本服务渠道的排期。
  Future<void> cancelAllReminders() async {
    if (!isSupported) return;
    try {
      await _backend.cancelAll();
      _lastError = null;
    } catch (e) {
      _lastError = '清空提醒失败：$e';
    }
  }

  /// 读出系统里当前挂着的提醒，供界面显示与排查。
  ///
  /// 返回形状保持旧接口（`List<Map>`），字段是可读的而不是内部编码。
  Future<List<Map<String, dynamic>>> getPendingReminders() async {
    if (!isSupported) return const [];
    try {
      final list = await _backend.pending();
      return [
        for (final item in list)
          {
            'id': item.notificationId,
            'taskId': item.taskId,
            'at': item.atMillis == null
                ? null
                : DateTime.fromMillisecondsSinceEpoch(item.atMillis!),
          },
      ];
    } catch (e) {
      _lastError = '读取提醒失败：$e';
      return const [];
    }
  }
}
