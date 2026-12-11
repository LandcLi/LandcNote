import 'dart:async';

import 'package:flutter/material.dart';
import 'package:landc_note/app/app.dart';
import 'package:landc_note/core/di/injection.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  // 打开 Rust 资料库（core-note）。失败时不静默吞掉，直接报出来。
  await locator.initAsync();
  // 提醒：初始化通道 + 按当前任务对齐系统排期。**不 await** —— 平台调用要几十毫秒，
  // 不该挡住首帧。失败记在 `reminderService.lastError` 里、由界面显示，
  // 不在这里吞掉，也不在这里拦住应用启动（提醒是增强功能，不是开应用的先决条件）。
  unawaited(locator.reminderService.init(tasks: locator.todoService.tasks));
  runApp(const LandcNoteApp());
}
