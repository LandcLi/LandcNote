// L2 可行性探针 —— 不是回归测试，是「widget test 能不能加载 native lib」的一次性验证。
//
// 背景：strategy/08-device-pipeline.md 第六节。整套分层验证的 L2 层（UI 层）
// 成立与否，取决于 flutter test 能否加载 note_ffi.dll。这件事此前从未验证过，
// 而它决定了 UI 回归能不能摆脱真机。
//
// 跑法：
//   cd <repo> && flutter test test/probe_rust_init.dart
//
// 判读：
//   通过 → L2 可用，UI 层可以铺开，widget test 也能进 CI
//   报「找不到 dll / 无法 dlopen」→ 用 absolute path（本文件已这么做），仍失败则是 ABI 或依赖问题
//   报 codegen 版本不一致 → dll 与 frb 生成的代码不同源，需要 cargo build 后重新 gen-bindings

import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/src/rust/api/note.dart' as rust;
import 'package:landc_note/src/rust/frb_generated.dart';

void main() {
  final dllPath = File('rust/target/debug/note_ffi.dll').absolute.path;
  final hasDll = File(dllPath).existsSync();

  test(
    'flutter test 环境能加载 note_ffi.dll 并完成一次真实 FFI 调用',
    () async {
      // ignore: avoid_print
      print('dll: $dllPath');
      expect(File(dllPath).existsSync(), isTrue);

      await RustLib.init(externalLibrary: ExternalLibrary.open(dllPath));

      // 真实调用：open 一个全新的空路径。
      // 顺带验证 N7（首开即建库）在 Dart 侧也成立 —— CLI 验过，Flutter 侧没验过。
      final dir = Directory.systemTemp.createTempSync('landc_probe');
      final dbPath = '${dir.path}/landc_note.json';
      expect(File(dbPath).existsSync(), isFalse, reason: '探针起点必须是空目录');

      final app = await rust.NoteApp.open(path: dbPath);

      final created = File(dbPath).existsSync();
      // ignore: avoid_print
      print('首开是否建库: $created');
      if (created) {
        // ignore: avoid_print
        print('库大小: ${File(dbPath).lengthSync()} B');
        // ignore: avoid_print
        print('前 80 字节: ${File(dbPath).readAsStringSync().substring(0, 80)}');
      }
      expect(created, isTrue, reason: 'N7 未生效：open 之后文件应存在');

      // 再调一次读接口，证明 ABI 双向都是通的（不只是加载成功）
      final lists = await app.taskLists();
      // ignore: avoid_print
      print('task_lists 数量: ${lists.length}');

      app.dispose();
      dir.deleteSync(recursive: true);
    },
    skip: hasDll ? false : '缺少 note_ffi.dll，先跑 `cd rust && cargo build -p note_ffi`',
  );
}
