//! 错误类型 —— **实现在 `LandcClientFrame/rust/kit-err`，这里只转发**（D064）。
//!
//! 留这个模块而不是删掉它改 `pub use`，是为了让 `crate::error::CoreError` 这类
//! 调用点与 `core_note::CoreError` 这类对外路径都不变：迁移不该让一堆文件
//! 因为换了个 `use` 而进 diff。
//!
//! 为什么错误类型要共享：`kit-store` 的原子写与 `kit-ticket` 的验签都返回同一种
//! 错误，三个应用的调用方得能**统一处理** `NotFound` / `Io` / `Decode`。各写一份的
//! 结果是同一件事有两个 `match` 分支，而且数值码会分叉。

pub use kit_err::{CoreError, CoreResult};
