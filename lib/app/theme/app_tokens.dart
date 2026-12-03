import 'package:flutter/material.dart';

/// 水墨丹青设计 token —— 唯一色源。
///
/// 桌面端 desktop/ui/index.html 的 :root 必须与本文件同名同值。
/// 改动色值前先同步两端，否则「同一套 token 两端同值」的约定即失效。
abstract final class AppTokens {
  // 浅色 · 宣纸
  static const lightBg = Color(0xFFFAFAF7);
  static const lightPanel = Color(0xFFFFFFFF);
  static const lightLine = Color(0xFFE4E4DE);
  static const lightText = Color(0xFF24262A);
  static const lightMuted = Color(0xFF73756F);
  static const lightAccent = Color(0xFF3F4548);
  static const lightAccentSoft = Color(0xFFE8E8E3);
  static const lightDanger = Color(0xFFB04A4A);
  static const lightFavorite = Color(0xFFB8933A);
  static const lightSuccess = Color(0xFF4A7C66);
  static const lightWarn = Color(0xFFB07D3A);

  // 深色 · 夜墨
  static const darkBg = Color(0xFF17191B);
  static const darkPanel = Color(0xFF202326);
  static const darkLine = Color(0xFF34383C);
  static const darkText = Color(0xFFE8E8E3);
  static const darkMuted = Color(0xFF94968F);
  static const darkAccent = Color(0xFFAEB6B8);
  static const darkAccentSoft = Color(0xFF2A2F31);
  static const darkDanger = Color(0xFFD97A7A);
  static const darkFavorite = Color(0xFFD4B25A);
  static const darkSuccess = Color(0xFF7FB39A);
  static const darkWarn = Color(0xFFD4A25A);

  static ColorScheme scheme(Brightness brightness) => brightness == Brightness.light
      ? const ColorScheme(
          brightness: Brightness.light,
          primary: lightAccent,
          onPrimary: Color(0xFFFFFFFF),
          primaryContainer: lightAccentSoft,
          onPrimaryContainer: lightAccent,
          secondary: lightAccent,
          onSecondary: Color(0xFFFFFFFF),
          secondaryContainer: lightAccentSoft,
          onSecondaryContainer: lightAccent,
          tertiary: lightFavorite,
          onTertiary: Color(0xFFFFFFFF),
          error: lightDanger,
          onError: Color(0xFFFFFFFF),
          surface: lightPanel,
          onSurface: lightText,
          onSurfaceVariant: lightMuted,
          surfaceTint: lightAccent,
          outline: lightLine,
          outlineVariant: lightLine,
        )
      : const ColorScheme(
          brightness: Brightness.dark,
          primary: darkAccent,
          onPrimary: darkBg,
          primaryContainer: darkAccentSoft,
          onPrimaryContainer: darkText,
          secondary: darkAccent,
          onSecondary: darkBg,
          secondaryContainer: darkAccentSoft,
          onSecondaryContainer: darkText,
          tertiary: darkFavorite,
          onTertiary: darkBg,
          error: darkDanger,
          onError: Color(0xFFFFFFFF),
          surface: darkPanel,
          onSurface: darkText,
          onSurfaceVariant: darkMuted,
          surfaceTint: darkAccent,
          outline: darkLine,
          outlineVariant: darkLine,
        );

  /// 中文正文行高 1.65；标题靠字重区分层级，不只靠字号。
  static TextTheme textTheme(Brightness brightness) {
    final isLight = brightness == Brightness.light;
    final text = isLight ? lightText : darkText;
    final muted = isLight ? lightMuted : darkMuted;
    return TextTheme(
      headlineSmall: TextStyle(fontSize: 22, fontWeight: FontWeight.w600, color: text, height: 1.3),
      titleLarge: TextStyle(fontSize: 18, fontWeight: FontWeight.w600, color: text, height: 1.4),
      titleMedium: TextStyle(fontSize: 16, fontWeight: FontWeight.w600, color: text, height: 1.4),
      titleSmall: TextStyle(fontSize: 14, fontWeight: FontWeight.w600, color: text, height: 1.4),
      bodyLarge: TextStyle(fontSize: 15, height: 1.65, color: text),
      bodyMedium: TextStyle(fontSize: 14, height: 1.65, color: text),
      bodySmall: TextStyle(fontSize: 12, height: 1.6, color: muted),
      labelLarge: TextStyle(fontSize: 14, fontWeight: FontWeight.w500, color: text),
      labelMedium: TextStyle(fontSize: 12, fontWeight: FontWeight.w500, color: muted),
      labelSmall: TextStyle(fontSize: 11, color: muted),
    );
  }

  static ThemeData theme(Brightness brightness) {
    final isLight = brightness == Brightness.light;
    final scheme = AppTokens.scheme(brightness);
    final line = isLight ? lightLine : darkLine;
    final accentSoft = isLight ? lightAccentSoft : darkAccentSoft;
    return ThemeData(
      useMaterial3: true,
      colorScheme: scheme,
      textTheme: AppTokens.textTheme(brightness),
      scaffoldBackgroundColor: isLight ? lightBg : darkBg,
      cardTheme: CardThemeData(
        color: scheme.surface,
        elevation: 0,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(12),
          side: BorderSide(color: line),
        ),
      ),
      appBarTheme: AppBarTheme(
        backgroundColor: scheme.surface,
        foregroundColor: scheme.onSurface,
        surfaceTintColor: Colors.transparent,
        elevation: 0,
        scrolledUnderElevation: 0,
        titleTextStyle: AppTokens.textTheme(brightness).titleLarge,
      ),
      navigationBarTheme: NavigationBarThemeData(
        backgroundColor: scheme.surface,
        surfaceTintColor: Colors.transparent,
        indicatorColor: accentSoft,
      ),
      dividerTheme: DividerThemeData(color: line, space: 1, thickness: 1),
      listTileTheme: ListTileThemeData(
        iconColor: scheme.onSurfaceVariant,
        titleTextStyle: AppTokens.textTheme(brightness).bodyMedium,
        subtitleTextStyle: AppTokens.textTheme(brightness).bodySmall,
      ),
      inputDecorationTheme: InputDecorationTheme(
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: BorderSide(color: line),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: BorderSide(color: scheme.primary, width: 2),
        ),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          backgroundColor: scheme.primary,
          foregroundColor: scheme.onPrimary,
          shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
        ),
      ),
      snackBarTheme: SnackBarThemeData(
        backgroundColor: scheme.error,
        contentTextStyle: const TextStyle(color: Colors.white, fontSize: 14),
        behavior: SnackBarBehavior.floating,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
      ),
    );
  }
}
