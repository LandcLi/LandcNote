// D2 复验：内联搜索结果的笔记图标必须是 primary，不能回落 muted。
//
// 为什么不用像素取色：D2 上一轮的误判根源是「验了机制、没验运行路径」——
// 在零引用的死代码页面（`features/search/`，2026-12-04 已删除）里看到显式 primary
// 就当成已修好，真正在跑的 notes_page 内联实现里 leading 是无 color 的 const Icon。
// 这里 pump 的是真实路由页 NotesPage，走真实点击 → 输入 → 结果渲染，
// 断言直接读 Icon.color，把运行路径和取值一起钉住。
//
// 反证能力：修复前 leading 是 `const Icon(...)`，Icon.color 为 null；
// 本断言要求严格等于 primary，null 或 muted 都会红。把 color 改回去即见红。
//
// 前置：cd rust && cargo build -p note_ffi（产出 rust/target/debug/note_ffi.dll）
// 跑法：flutter test --no-pub test/ui_refresh_search_icon_test.dart

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/app/theme/app_tokens.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/features/notes/presentation/pages/notebook_detail_page.dart';
import 'package:landc_note/features/notes/presentation/pages/notes_page.dart';

void main() {
  final dllPath = File('rust/target/debug/note_ffi.dll').absolute.path;
  final hasDll = File(dllPath).existsSync();
  // 缺 dll 时整组 skip —— skip 与 pass 在报告里必须是两回事，不许静默通过。

  late String notebookId;

  setUpAll(() async {
    if (!hasDll) return;
    final tmp = Directory.systemTemp.createTempSync('landc_d2');
    // locator 是全局单例，initAsync 只能走一次，所有用例共用这一份临时库。
    await locator.initAsync(
      storagePath: '${tmp.path}/landc_note.json',
      library: ExternalLibrary.open(dllPath),
    );
    // 造一条能被 "UI" 命中的数据，走服务层而非手写 JSON。
    final nb = await locator.noteService.createNotebook('测试本');
    notebookId = nb.id;
    await locator.noteService.createDocument(
      notebookId: nb.id,
      title: 'UI 笔记一条',
    );
  });

  /// 走真实交互进入搜索态并输入关键词。
  Future<void> enterSearch(WidgetTester tester, Brightness brightness) async {
    await tester.pumpWidget(MaterialApp(
      theme: AppTokens.theme(brightness),
      home: const NotesPage(),
    ));
    await tester.pumpAndSettle();

    await tester.tap(find.byIcon(Icons.search).first);
    await tester.pumpAndSettle();

    await tester.enterText(find.byType(TextField).first, 'UI');
    await tester.pumpAndSettle();
  }

  /// 搜索结果行里的笔记图标（排除 AppBar / 空状态里的同名图标）。
  Finder resultIcons() => find.descendant(
        of: find.byType(ListTile),
        matching: find.byIcon(Icons.description_outlined),
      );

  testWidgets('浅色：搜索结果笔记图标 = primary(#3F4548)，不是 muted(#73756F)', (tester) async {
    await enterSearch(tester, Brightness.light);

    final icons = tester.widgetList<Icon>(resultIcons()).toList();
    expect(icons, isNotEmpty, reason: '搜索 "UI" 没有渲染出带笔记图标的行');

    for (final icon in icons) {
      expect(
        icon.color,
        AppTokens.lightAccent,
        reason: '搜索结果笔记图标应为 primary；'
            'null 表示仍是无 color 的 const Icon（回落 muted），'
            '相等 muted 表示被显式染成了次要色',
      );
      expect(icon.color, isNot(AppTokens.lightMuted), reason: '回落成了 muted，即 D2 复发');
    }
  }, skip: !hasDll);

  testWidgets('深色：搜索结果笔记图标 = primary(#AEB6B8)', (tester) async {
    await enterSearch(tester, Brightness.dark);

    final icons = tester.widgetList<Icon>(resultIcons()).toList();
    expect(icons, isNotEmpty, reason: '深色下搜索 "UI" 没有渲染出带笔记图标的行');

    for (final icon in icons) {
      expect(icon.color, AppTokens.darkAccent, reason: '深色下应为 primary');
      expect(icon.color, isNot(AppTokens.darkMuted), reason: '回落成了 muted，即 D2 复发');
    }
  }, skip: !hasDll);

  // D2 的另一处内联实现：进入笔记本后的搜索。两处是独立的代码副本，
  // 只验 notes_page 会漏掉这一处，所以单独断言。
  testWidgets('笔记本详情页·内联搜索结果图标 = primary', (tester) async {
    await tester.pumpWidget(MaterialApp(
      theme: AppTokens.theme(Brightness.light),
      home: NotebookDetailPage(notebookId: notebookId),
    ));
    await tester.pumpAndSettle();

    await tester.tap(find.byIcon(Icons.search).first);
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).first, 'UI');
    await tester.pumpAndSettle();

    final icons = tester.widgetList<Icon>(resultIcons()).toList();
    expect(icons, isNotEmpty, reason: '笔记本内搜索 "UI" 没有渲染出带笔记图标的行');

    for (final icon in icons) {
      expect(icon.color, AppTokens.lightAccent, reason: '笔记本内搜索结果图标应为 primary');
      expect(icon.color, isNot(AppTokens.lightMuted), reason: '回落成了 muted，即 D2 复发');
    }
  }, skip: !hasDll);
}
