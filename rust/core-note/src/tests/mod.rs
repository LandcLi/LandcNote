//! 原 `tests/*.rs`，搬进 crate 内部编译。
//!
//! 原因：批 1 把业务方法降为 `pub(crate)` 后，`tests/` 下的集成测试是**独立 crate**，
//! 看不见它们 —— 实测 151 处 `E0624 method is private`。
//! 断言内容一行未改，只把 `core_note::` 换成 `crate::`。
//!
//! 代价（要记住）：搬进来就失去了「集成测试证明公共 API 够用」这层价值，
//! 所以另留 `tests/public_api.rs` 只走带票入口，专门盯这件事。

mod concurrency;
mod edge;
mod links;
mod merge;
mod store;
mod v1_upgrade;
