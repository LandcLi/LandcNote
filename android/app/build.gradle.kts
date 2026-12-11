plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "forever.landc.landcnote"
    // 跟 Flutter 默认值（本机是 36）走，**不要抬到 37**。
    // 理由有两条，都是实测出来的：
    //   1. `cargokit`（rust_builder 里那份）用 `compileSdkVersion.substring(8) as int`
    //      取主版本号，而 API 37 在 SDK 里的目录名是 `android-37.0`，截出来是 "37.0"，
    //      解析直接抛 `For input string: "37.0"`，构建立刻失败；
    //   2. NDK 28.2 的 sysroot 只到 API 35，跟着抬到 37 会让 Rust 侧链接到不存在的平台。
    // 通知库也因此钉在 22.x（它按 compileSdk 36 编译）；23.x 强制 37，用不了。
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        // 通知排期用到 java.time，低版本 Android 上靠 desugaring 补齐。
        // 不开的话构建期就过不去（库 v10 起强制）。
        isCoreLibraryDesugaringEnabled = true
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        // TODO: Specify your own unique Application ID (https://developer.android.com/studio/build/application-id.html).
        applicationId = "forever.landc.landcnote"
        // You can update the following values to match your application needs.
        // For more information, see: https://flutter.dev/to/review-gradle-config.
        minSdk = flutter.minSdkVersion
        targetSdk = flutter.targetSdkVersion
        multiDexEnabled = true
        // Uses the version code from pubspec.yaml. When using split APKs, 1000 * ABI_VERSION
        // is added automatically by Flutter. (https://developer.android.com/studio/build/configure-apk-splits#configure-APK-versions)
        // You can force using the value of versionCode by specifying the `-P force-version-code-ignoring-abi=true`
        // flag during build.
        versionCode = flutter.versionCode
        versionName = flutter.versionName

        // 只打包 64 位 ABI。
        // 原因：Rust 的 libnote_ffi.so 由 cargokit 直接写进 jniLibs，`flutter build
        // --target-platform` 只影响引擎 jar 的选择，管不到它 —— 结果 armeabi-v7a 目录里
        // 只有 libdartjni.so、没有 Rust 库，32 位设备装上必崩。
        // 默认值必须与 flutter 的 --target-platform 保持一致，否则会出现「引擎有、Rust 库没有」
        // 的半残目录；本地构建脚本会按 --abi 注入 -PlandcnoteAbis 覆盖。
        val abiAllowlist = providers.gradleProperty("landcnoteAbis").orNull
            ?.split(",")?.map { it.trim() }?.filter { it.isNotEmpty() }
            ?.takeIf { it.isNotEmpty() }
            ?: listOf("arm64-v8a", "x86_64")
        ndk {
            abiFilters.clear()
            abiFilters.addAll(abiAllowlist)
        }
    }

    buildTypes {
        release {
            // TODO: Add your own signing config for the release build.
            // Signing with the debug keys for now, so `flutter run --release` works.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

dependencies {
    // desugaring 的实际实现库，与上面的 isCoreLibraryDesugaringEnabled 成对使用。
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.4")
}
