// L2 层测试：真实的 Rust core + Dart 服务层，不碰 UI、不需要设备。
//
// 这是 strategy/08-device-pipeline.md 里 L2 的第一块落地。
// 它覆盖的是「Dart 侧映射规则」—— 这类规则既不是 core 的（CLI 测不到）、
// 也不是平台的（真机测起来费劲），此前**零自动化覆盖**。
//
// 前置：cd rust && cargo build -p note_ffi    （产出 rust/target/debug/note_ffi.dll）
// 跑法：flutter test --no-pub test/l2_service_test.dart
//
// 设计约定：读不到 dll 时显式 skip，**不许静默通过**。
// 「跳过」和「通过」在报告里必须是两回事 —— 与 verify.sh 的三态退出码同一原则。

import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/core/domain/entities/task.dart';
import 'package:landc_note/src/rust/api/note.dart' as rust;

void main() {
  final dllPath = File('rust/target/debug/note_ffi.dll').absolute.path;
  final hasDll = File(dllPath).existsSync();
  const skipReason = '缺少 note_ffi.dll，先跑 `cd rust && cargo build -p note_ffi`';

  late Directory tmp;

  setUpAll(() async {
    if (!hasDll) return;
    tmp = Directory.systemTemp.createTempSync('landc_l2');
    // 显式指定 dll 路径。不能靠 PATH：实测 Windows 下 Dart VM 会加载到
    // rust/target/release 里的旧 dll（content hash 对不上，报 out-of-sync）。
    // locator 是全局单例，initAsync 只能走一次；后续测试共用这一个临时库。
    await locator.initAsync(
      storagePath: '${tmp.path}/landc_note.json',
      library: ExternalLibrary.open(dllPath),
    );
  });

  tearDownAll(() {
    if (hasDll && tmp.existsSync()) tmp.deleteSync(recursive: true);
  });

  test('V12 · core 的 Urgent 读出时并入 high（5 档 → 4 档）', () async {
    final app = locator.noteService.app!;

    // 直接经 rust 写 Urgent —— Dart 的 Priority 枚举里没有这一档，
    // 所以只能从 core 侧造，这正好是「映射规则」而不是「创建流程」的测试。
    final dto = await app.createTask(
      listId: null,
      title: 'urgent 探针',
      note: '',
      priority: rust.PriorityDto.urgent,
      dueAt: null,
      reminderAt: null,
      parentId: null,
    );
    expect(dto.priority, rust.PriorityDto.urgent, reason: 'core 里存的必须是 urgent，否则这条测试没有意义');

    // 走 Dart 服务层读回来，看映射结果
    await locator.todoService.refresh();
    final task = locator.todoService.getTask(dto.id);
    expect(task, isNotNull, reason: 'refresh 后应能在快照里找到刚建的任务');
    expect(
      task!.priority,
      Priority.high,
      reason: 'Urgent 必须并入 high：Dart 只有四档，多出的档位不能丢成 none',
    );
  }, skip: hasDll ? false : skipReason);

  test('V12 补充 · 四档往返不串档（medium ↔ Normal）', () async {
    final app = locator.noteService.app!;

    for (final p in [Priority.none, Priority.low, Priority.medium, Priority.high]) {
      final dto = await app.createTask(
        listId: null,
        title: '档位 ${p.name}',
        note: '',
        priority: switch (p) {
          Priority.none => rust.PriorityDto.none,
          Priority.low => rust.PriorityDto.low,
          Priority.medium => rust.PriorityDto.normal,
          Priority.high => rust.PriorityDto.high,
        },
        dueAt: null,
        reminderAt: null,
        parentId: null,
      );
      await locator.todoService.refresh();
      final task = locator.todoService.getTask(dto.id);
      expect(task!.priority, p, reason: '${p.name} 往返后应仍是 ${p.name}，medium 与 Normal 不能串档');
    }
  }, skip: hasDll ? false : skipReason);
}
