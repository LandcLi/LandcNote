# LandcNote

个人专属的、数据自主的效率管理应用。集笔记和待办于一体，使用个人云存储进行数据同步。

## 功能特性

- **笔记管理** - 创建笔记本、文档，支持收藏功能
- **待办管理** - 任务列表、任务、子任务，支持优先级和截止日期
- **全局搜索** - 搜索笔记和任务内容
- **云同步** - 支持个人云存储数据同步（预留接口）

## 项目结构

```
lib/
├── app/
│   └── app.dart                    # 主应用入口
├── core/
│   ├── data/services/              # 业务服务层
│   ├── di/                         # 依赖注入
│   └── domain/entities/            # 领域实体
└── features/                       # 功能模块
    ├── notes/                      # 笔记功能
    ├── todos/                      # 待办功能
    ├── search/                     # 搜索功能
    └── settings/                   # 设置功能
```

## 开发环境

- Flutter SDK >= 3.0.0
- Dart SDK >= 3.0.0

## 运行项目

```bash
# 获取依赖
flutter pub get

# 运行应用
flutter run

# 构建 APK
flutter build apk
```

## 许可证

MIT License
