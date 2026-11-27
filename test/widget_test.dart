import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/app/app.dart';

void main() {
  testWidgets('App loads correctly', (WidgetTester tester) async {
    await tester.pumpWidget(const LandcNoteApp());

    // 不能直接 find.text：各页 AppBar 标题与导航标签同名
    // （「笔记」「待办」「设置」在语义树里各出现两次），findsOneWidget 必然失败。
    // 这条测试此前一直因此是红的，等于没有测试，所以把断言限定到导航栏内部。
    final nav = find.byType(NavigationBar);
    expect(nav, findsOneWidget, reason: '底部导航未渲染');

    for (final label in ['笔记', '待办', '设置']) {
      expect(
        find.descendant(of: nav, matching: find.text(label)),
        findsOneWidget,
        reason: '底部导航缺少「$label」',
      );
    }
  });
}
