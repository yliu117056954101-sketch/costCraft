# costCraft 脚本台账

> 记录 `scripts/` 下每个脚本：用途、输入、输出、建档时间。项目专用脚本不共享。

| 脚本 | 用途 | 输入 | 输出 | 建档时间 |
|---|---|---|---|---|
| `build.ps1` | 一键构建（debug / `-Release`）；设 `RUSTC_STAGE=1` 绕开沙箱 build script 探针清理失败；release 复制到 `deliverables/`，并在 `F:\_apps\costCraft` 存在时同步发布到该正式入口 | 无 | `target/debug/costCraft.exe` 或 `deliverables/costCraft.exe`（+ `F:\_apps\costCraft\costCraft.exe`） | 2026-12-29 |
| `gen_icon.py` | 生成应用图标（纯 Python SDF 渲染）：深蓝圆角方底 + 白色日历 + 琥珀勾选徽章 | 无 | `assets/icon.ico`（16–256）、`assets/icon_64.rgba`、`assets/icon_256.png` | 2026-12-29 |
| `make_shortcut.py` | 在桌面生成 `costCraft.lnk`（MS-SHLLINK 直写 + IShellLinkW 回读校验；复制自 weread 项目脚本并改路径常量；2026-12-29 起目标改为正式入口 `F:\_apps\costCraft\costCraft.exe`） | 无 | `%USERPROFILE%\Desktop\costCraft.lnk` | 2026-12-29 |
