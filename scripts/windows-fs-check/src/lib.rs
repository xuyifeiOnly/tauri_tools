// Compile and exercise the production filesystem without Tauri / MSVC C deps.
// Allows a Windows-target `cargo check --tests` from macOS as well as native tests.
#![allow(dead_code)]
#[path = "../../../src-tauri/src/secure_fs.rs"]
mod secure_fs;
