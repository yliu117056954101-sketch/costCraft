# costCraft 项目台账（project_id: 15c057a5）

> 项目：`F://_workspace//liuyang//costCraft` · 专属专家：`15c057a5-costcraft-expert`（`D://_workspace//_liuyang//.experts//plugins//15c057a5-costcraft-expert`）
> 定位：个人 AI 付费订阅（ChatGPT / Gemini 等）到期监测与花费计算的 Rust 工具。

## 2026-12-29 建项 M0

- **需求（老大原话）**：「基于 PES 模式，F://_workspace//liuyang 新建一个 costCraft 项目，基于 rust，主要是想监测一下自己的 gpt、gemini 等付费订阅什么时候到期，以及花费计算」。
- **序列号**：`secrets.token_hex(4)` 实际生成候选 `15c057a5` / `763dc82a` / `74eb49ba` / `f10d03d4` / `7fb9fcd5` / `5692b97e`；`序列号台账.md` 全文查重 + 专家包目录名 + 项目目录三重查重均无重复，取首个 `15c057a5` 占用并登记台账。
- **专家包**：`D://_workspace//_liuyang//.experts//plugins//15c057a5-costcraft-expert//`（`.codebuddy-plugin/plugin.json`、`agents/15c057a5-costcraft-expert.md`、`skills/costcraft-dev/SKILL.md`、`memory/conventions.md`、`memory/pitfalls.md`、`复制清单.md`、`README.md`）；项目侧 README/本台账与专家侧 plugin.json/README/agents/SKILL 双向写 `project_id: 15c057a5`。
- **目录**：按英文六件套建 `memory/` `backup/` `scripts/` `data/` `deliverables/` `reference/` + `PES协同模式/` junction（→ `D://_workspace//_liuyang//.experts//PES`）；`.gitignore` 排除 `target/`、个人订阅数据 `/data/subscriptions*.json`（保留 `subscriptions.example.json`）。
- **状态**：M0 骨架就位，代码未开工；M1 开工前待老大确认 6 项（见 README 第二节：名称拼写 costCraft/costCraft、CLI 还是 egui、花费口径、币种汇率、提醒方式、数据落点）。


## 2026-12-29 改名 + M1 记录与到期检测（v0.1.0）

- **定名**：老大 2026-12-29 明确写「costCraft」→ 项目目录 `costCrat` 改名 `costCraft`；专家包 `15c057a5-costcrat-expert` → `15c057a5-costcraft-expert`（技能 `costcraft-dev`，agent 文件同步改名）；台账行、双向 project_id 引用同步更新；序列号 `15c057a5` 不变。
- **范围确认**：老大定「暂时只做当前检测和记录」——花费计算暂缓（价格/币种/周期字段只记录，不折算不汇总）。
- **调研（仅借鉴思路，未复制代码）**：GitHub 同类：Lynthar/Kalends（Rust，月末扣费日锚定不漂移、续费流水）、musichen/subsy（本地优先 CLI、字段模型）、unofn/ebb（提醒/状态）、Austinliu1014/ai-cost-housekeeper（AI 订阅字段）、wangwangit/SubsTracker（手动续费/状态）、zrui0402/subscription-notebook（本地 JSON 导出）。README 第二节列链接与借鉴点。
- **实现**：`Cargo.toml`（包 `costcraft`，bin `costCraft`，仅依赖 `serde`+`serde_json`）；`src/date.rs`（解析校验/闰年/`days_from_civil` 互转/天数差/`add_months` 锚定夹取）；`src/model.rs`（`Subscription`/`Cycle`/`RenewRecord`/`Db`；数据目录 `COSTCRAFT_DATA_DIR`→`%APPDATA%\costCraft`；`today()` 本地日期或 `COSTCRAFT_TODAY` 覆盖；原子写 tmp→rename）；`src/main.rs`（CLI：`add/list/check/renew/show/remove/export/help`；CJK 宽度对齐表格；状态四档 已过期/今天到期/临期≤N/正常；ANSI 颜色仅在 tty 且无 NO_COLOR）。
- **验证**：`cargo test` 4 项日期单测通过；样例 3 条 `list` 输出对齐正常；`add` 中文名/过期、`check --days 3`、`renew 1`（2027-01-05→2027-02-05 锚定 5）、`renew 3 --to`、`show 1` 历史、`remove`、`list` 全部通过；`build.ps1 -Release` 产出 `deliverables/costCraft.exe` 339,968 B sha256 4dbc2072…；release `--help`/`list`/`check` 冒烟通过。
- **产物**：`src/*.rs`、`Cargo.toml`、`Cargo.lock`、`data/subscriptions.example.json`、`scripts/build.ps1`、`deliverables/costCraft.exe`（gitignored）；备份台账已登记。


## 2026-12-29 M2 桌面端（v0.2.0）

- **需求**：老大「应该有一个桌面端」。
- **实现**：
  - `src/gui.rs`（~700 行）：egui/eframe 0.38（`default-features=false`，features `glow, default_fonts, accesskit, clipboard, links`；不引 wgpu）；中文字体载入 msyh.ttc 优先；浅色暖白主题 + 蓝色主色（与图标一致）；窗口 920×660（min 780×540），标题「costCraft · 订阅到期监测」，图标 `assets/icon_64.rgba`。
  - 界面：顶栏（标题/副标题 + 刷新 + ＋新增订阅）；5 张汇总卡片（全部记录/已过期/今天到期/临期≤7天/正常）；筛选按钮（全部/已过期/临期/正常）+ 今天日期；订阅卡片（状态徽章 / 名称 / #id·服务商·套餐·周期·价格·自动续费 / 备注 / 右侧到期日+剩余天数 / 续费·编辑·删除）；新增/编辑弹窗（Grid 表单，校验名称/日期/价格，保存写 JSON）；删除确认弹窗；toast 反馈；窗口重新聚焦自动 `load_db` 重读（兼容 CLI 同时改数据）。
  - 入口：`main()` 无参数 → `gui::run_gui()`；带子命令仍走 CLI；`COSTCRAFT_GUI_PREVIEW=add` 开发开关启动即打开新增弹窗（截图核对用）。
  - 图标/资源：`scripts/gen_icon.py` 生成深蓝渐变圆角底 + 白色日历（琥珀页眉、双装订环、6 日期格）+ 右下琥珀圆勾徽章；`assets/icon.ico`（16–256）+ `icon_64.rgba` + `icon_256.png`；`build.rs` 生成 version.rc（`1 ICON` + VERSIONINFO：LIUYANG / costCraft / 0.2.0 / FileDescription）经 rc.exe 嵌入。
  - 快捷方式：`scripts/make_shortcut.py`（由 weread 项目脚本复制并改路径常量，不 junction）→ 桌面 `C:\Users\yliu1\Desktop\costCraft.lnk`（目标 `F:\_workspace\liuyang\costCraft\deliverables\costCraft.exe`），SHChangeNotify 刷缓存；IShellLinkW 回读 verify OK。
- **验证（未动鼠标）**：`cargo test` 4 项通过；debug 离屏截图主界面：5 卡片计数 3/0/0/2/1、三条样例记录（Gemini 临期 3 天 / ChatGPT 临期 7 天 / Claude 正常 168 天）、颜色徽章与对齐正常；`COSTCRAFT_GUI_PREVIEW=add` 截图新增弹窗：表单 9 行字段齐全、周期下拉、保存/取消按钮；修复行内日期块对齐（`allocate_ui_with_layout` 122×40 right-to-left 内右对齐）；release 6,732,288 B sha256 aa11ff9b…，VersionInfo 0.2.0.0，`ExtractIconExW` 1 组图标，CLI `help`/`list` 正常。
- **产物**：`src/gui.rs`、`build.rs`、`assets/*`、`scripts/gen_icon.py`、`scripts/make_shortcut.py`、`deliverables/costCraft.exe`（v0.2.0，gitignored，备份台账已登记）、桌面快捷方式。
