# Windows 文件系统专项验证

直接包含生产 `secure_fs.rs`，不复制实现。用于隔离Tauri/MSVC原生依赖，仅编译及测试真实文件系统模块。

在Windows上执行（不打包、不发布）：

```powershell
cargo test --manifest-path scripts/windows-fs-check/Cargo.toml --locked -- --test-threads=1 --nocapture
```

在已安装Windows Rust目标的macOS上检查Windows代码及测试的类型：

```sh
cargo check --manifest-path scripts/windows-fs-check/Cargo.toml --tests --target x86_64-pc-windows-msvc --locked
```

后一条不能执行Windows程序，不代替原生测试。junction测试不依赖符号链接权限；符号链接创建若返回Windows 1314权限错误，会打印SKIP，junction检查仍必须执行。

完整HTTP/浏览器管理协议测试由主应用的 `windows_sharing_listing_file_range_and_browser_create_receive` 覆盖，独立工作流 `windows-sharing-check.yml` 同时运行两者。
