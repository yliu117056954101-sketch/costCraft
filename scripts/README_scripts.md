# costCraft 脚本台账

> 记录 `scripts/` 下每个脚本：用途、输入、输出、建档时间。项目专用脚本不共享。

| 脚本 | 用途 | 输入 | 输出 | 建档时间 |
|---|---|---|---|---|
| `build.ps1` | 一键构建（debug / `-Release`）；设 `RUSTC_STAGE=1` 绕开沙箱 build script 探针清理失败；release 复制到 `deliverables/` | 无 | `target/debug/costCraft.exe` 或 `deliverables/costCraft.exe` | 2026-12-29 |
