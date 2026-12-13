import 'package:flutter/material.dart';
import 'package:landc_kit_ui/landc_kit_ui.dart';

/// 水墨丹青 token —— **实现不在这里**。
///
/// 真正的唯一色源是 `LandcClientFrame/contracts/tokens.json`，由
/// `tooling/gen-tokens.mjs` 生成 `InkTokens`（Dart）与 `tokens.css`（Web）。
/// 本文件只保留本应用的历史名字 `AppTokens`，让 `app.dart` 与既有测试的
/// 调用点一行都不用改 —— 换的是实现的来源，不是调用点。
///
/// 为什么不各写一份：`LandcNote` 与 `LandcBookmark` 曾各有一份同名同职责的
/// `app_tokens.dart`，深色 8 项逐值相同、浅色 7 项全部不同（D067 实测）。
/// 两份都注释着自己是「唯一色源」，而浅色一项都对不上。
abstract final class AppTokens {
  // 浅色 · 宣纸
  static const lightBg = InkTokens.lightBg;
  static const lightPanel = InkTokens.lightPanel;
  static const lightLine = InkTokens.lightLine;
  static const lightText = InkTokens.lightText;
  static const lightMuted = InkTokens.lightMuted;
  static const lightAccent = InkTokens.lightAccent;
  static const lightAccentSoft = InkTokens.lightAccentSoft;
  static const lightDanger = InkTokens.lightDanger;
  static const lightFavorite = InkTokens.lightFavorite;
  static const lightSuccess = InkTokens.lightSuccess;
  static const lightWarn = InkTokens.lightWarn;

  // 深色 · 夜墨
  static const darkBg = InkTokens.darkBg;
  static const darkPanel = InkTokens.darkPanel;
  static const darkLine = InkTokens.darkLine;
  static const darkText = InkTokens.darkText;
  static const darkMuted = InkTokens.darkMuted;
  static const darkAccent = InkTokens.darkAccent;
  static const darkAccentSoft = InkTokens.darkAccentSoft;
  static const darkDanger = InkTokens.darkDanger;
  static const darkFavorite = InkTokens.darkFavorite;
  static const darkSuccess = InkTokens.darkSuccess;
  static const darkWarn = InkTokens.darkWarn;

  static ColorScheme scheme(Brightness brightness) => InkTheme.scheme(brightness);

  static TextTheme textTheme(Brightness brightness) => InkTheme.textTheme(brightness);

  static ThemeData theme(Brightness brightness) => InkTheme.build(brightness);
}
