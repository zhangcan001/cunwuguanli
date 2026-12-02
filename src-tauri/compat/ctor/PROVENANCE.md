# ctor 0.8.0 来源

源代码、许可证和清单取自 Cargo 发布的 [ctor 0.8.0](https://crates.io/crates/ctor/0.8.0)。保留 MIT 和 Apache-2.0 许可证。

本地补丁仅在 `src/macros/mod.rs` 的平台条件中加入 Windows 7 MSVC。Rust 三元组将 `target_vendor` 设为 `win7`，链接格式仍为 MSVC PE。与标准 Windows MSVC 一样，在 `.CRT$XCU` 注册构造函数。
