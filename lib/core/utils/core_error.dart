import 'package:flutter_rust_bridge/flutter_rust_bridge.dart' show AnyhowException;

/// 取出 core 返回的**原文**错误文案。
///
/// core 的 `CoreError` 在 FFI 边界被转成字符串，flutter_rust_bridge 会把它包进
/// `AnyhowException`，`toString()` 得到的是 `AnyhowException(参数错误：……)`。
/// 直接把 `e.toString()` 丢给 SnackBar，用户看到的就不是 core 的原文了。
///
/// 这不是美化问题：G1 的判据 J2 要求「UI 显示的文案与 core 逐字一致」，
/// 只有逐字一致才能证明规则来自 Rust，而不是 Dart 侧自己又实现了一遍。
String coreErrorMessage(Object error) {
  if (error is AnyhowException) {
    return error.message;
  }
  final raw = error.toString().trim();
  const wrappers = ['AnyhowException(', 'PanicException(', 'Exception: ', 'Exception('];
  for (final wrapper in wrappers) {
    if (raw.startsWith(wrapper)) {
      var inner = raw.substring(wrapper.length).trim();
      if (wrapper.endsWith('(') && inner.endsWith(')')) {
        inner = inner.substring(0, inner.length - 1).trim();
      }
      return inner;
    }
  }
  return raw;
}
