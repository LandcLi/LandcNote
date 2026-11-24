import 'package:flutter/material.dart';
import 'package:landc_note/app/app.dart';
import 'package:landc_note/core/di/injection.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  // 打开 Rust 资料库（core-note）。失败时不静默吞掉，直接报出来。
  await locator.initAsync();
  runApp(const LandcNoteApp());
}
