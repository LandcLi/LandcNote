# Flutter 国内镜像配置
# 在运行 flutter pub get 之前设置以下环境变量：

# Windows PowerShell:
$env:PUB_HOSTED_URL="https://pub.flutter-io.cn"
$env:FLUTTER_STORAGE_BASE_URL="https://storage.flutter-io.cn"
flutter pub get

# 或者使用阿里云镜像:
$env:PUB_HOSTED_URL="https://mirrors.aliyun.com/dart-pub"
$env:FLUTTER_STORAGE_BASE_URL="https://mirrors.aliyun.com/flutter"
flutter pub get

# Windows CMD:
set PUB_HOSTED_URL=https://pub.flutter-io.cn
set FLUTTER_STORAGE_BASE_URL=https://storage.flutter-io.cn
flutter pub get
