//! 三向合并 —— **实现在 `LandcClientFrame/rust/kit-store`，这里只转发**（D064）。
//!
//! 原来这里有 378 行、和一个把 Store 类型写死的 `merge_stores`。kit 把它泛型化成
//! `merge_stores<T: DeserializeOwned>`，于是第二个、第三个应用不用再复制整份文件
//! （D057 记的就是那次复制）。
//!
//! 唯一调用点在 `lib.rs` 的 `save()` 里，迁移时补了一处类型标注。这不是缺陷：
//! 泛型化把「合并的是哪个库」变成调用方必须说清的事 —— 而这正是它该说的。

pub use kit_store::merge::*;
