// settings.gradle（Groovy DSL）或 settings.gradle.kts（Kotlin DSL）
pluginManagement {
    repositories {
        // 国内镜像加速插件下载
        maven { url =uri( "https://maven.aliyun.com/repository/google") }
        maven { url =uri( "https://maven.aliyun.com/repository/public") }
        maven {  url =uri( "https://jitpack.io") }  // 第三方库仓库
        gradlePluginPortal()  // Gradle官方插件库
        google()              // Android官方插件
        mavenCentral()        // Maven中央仓库
    }
}

dependencyResolutionManagement {
    // 改为优先使用当前配置，允许模块级仓库覆盖
    repositoriesMode.set(RepositoriesMode.PREFER_SETTINGS)
    repositories {
        // 国内镜像加速插件下载
        maven { url =uri( "https://maven.aliyun.com/repository/google") }
        maven { url =uri( "https://maven.aliyun.com/repository/public") }
        maven {  url =uri( "https://jitpack.io") }  // 第三方库仓库
        google()
        mavenCentral()
    }
}

rootProject.name = "LandcNote"
include(":app")
