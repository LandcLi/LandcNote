import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:landc_note/app/app.dart';

void main() {
  testWidgets('App loads correctly', (WidgetTester tester) async {
    await tester.pumpWidget(const LandcNoteApp());

    expect(find.text('笔记'), findsOneWidget);
    expect(find.text('待办'), findsOneWidget);
    expect(find.text('搜索'), findsOneWidget);
    expect(find.text('设置'), findsOneWidget);
  });
}
