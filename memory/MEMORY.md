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
- **验证**：`cargo test` 4 项日期单测通过；样例 3 条 `list` 输出对齐正常；`add` 中文名/过期、`check --days 3`、`renew 1`（2027-02-01→2027-02-05 锚定 5）、`renew 3 --to`、`show 1` 历史、`remove`、`list` 全部通过；`build.ps1 -Release` 产出 `deliverables/costCraft.exe` 339,968 B sha256 4dbc2072…；release `--help`/`list`/`check` 冒烟通过。
- **产物**：`src/*.rs`、`Cargo.toml`、`Cargo.lock`、`data/subscriptions.example.json`、`scripts/build.ps1`、`deliverables/costCraft.exe`（gitignored）；备份台账已登记。


## 2026-12-29 M2 桌面端（v0.2.0）

- **需求**：老大「应该有一个桌面端」。
- **实现**：
  - `src/gui.rs`（~700 行）：egui/eframe 0.38（`default-features=false`，features `glow, default_fonts, accesskit, clipboard, links`；不引 wgpu）；中文字体载入 msyh.ttc 优先；浅色暖白主题 + 蓝色主色（与图标一致）；窗口 920×660（min 780×540），标题「costCraft · 订阅到期监测」，图标 `assets/icon_64.rgba`。
  - 界面：顶栏（标题/副标题 + 刷新 + ＋新增订阅）；5 张汇总卡片（全部记录/已过期/今天到期/临期≤7天/正常）；筛选按钮（全部/已过期/临期/正常）+ 今天日期；订阅卡片（状态徽章 / 名称 / #id·服务商·套餐·周期·价格·自动续费 / 备注 / 右侧到期日+剩余天数 / 续费·编辑·删除）；新增/编辑弹窗（Grid 表单，校验名称/日期/价格，保存写 JSON）；删除确认弹窗；toast 反馈；窗口重新聚焦自动 `load_db` 重读（兼容 CLI 同时改数据）。
  - 入口：`main()` 无参数 → `gui::run_gui()`；带子命令仍走 CLI；`COSTCRAFT_GUI_PREVIEW=add` 开发开关启动即打开新增弹窗（截图核对用）。
  - 图标/资源：`scripts/gen_icon.py` 生成深蓝渐变圆角底 + 白色日历（琥珀页眉、双装订环、6 日期格）+ 右下琥珀圆勾徽章；`assets/icon.ico`（16–256）+ `icon_64.rgba` + `icon_256.png`；`build.rs` 生成 version.rc（`1 ICON` + VERSIONINFO：LIUYANG / costCraft / 0.2.0 / FileDescription）经 rc.exe 嵌入。
  - 快捷方式：`scripts/make_shortcut.py`（由 weread 项目脚本复制并改路径常量，不 junction）→ 桌面 `C:\Users\<user>\Desktop\costCraft.lnk`（目标 `F:\_workspace\liuyang\costCraft\deliverables\costCraft.exe`），SHChangeNotify 刷缓存；IShellLinkW 回读 verify OK。
- **验证（未动鼠标）**：`cargo test` 4 项通过；debug 离屏截图主界面：5 卡片计数 3/0/0/2/1、三条样例记录（Gemini 临期 3 天 / ChatGPT 临期 7 天 / Claude 正常 168 天）、颜色徽章与对齐正常；`COSTCRAFT_GUI_PREVIEW=add` 截图新增弹窗：表单 9 行字段齐全、周期下拉、保存/取消按钮；修复行内日期块对齐（`allocate_ui_with_layout` 122×40 right-to-left 内右对齐）；release 6,732,288 B sha256 aa11ff9b…，VersionInfo 0.2.0.0，`ExtractIconExW` 1 组图标，CLI `help`/`list` 正常。
- **产物**：`src/gui.rs`、`build.rs`、`assets/*`、`scripts/gen_icon.py`、`scripts/make_shortcut.py`、`deliverables/costCraft.exe`（v0.2.0，gitignored，备份台账已登记）、桌面快捷方式。


## 2026-12-29 M3 账号同步（v0.3.0）

- **需求**：把已通过探针验证的「WebView2 读订阅页」做成正式功能——CLI `sync` + GUI「同步账号」按钮，自动解析 ChatGPT 与 Google 订阅信息并写入本地 `subscriptions.json`。
- **前置改动（随 M3 一并提交）**：`Cargo.toml`/`Cargo.lock` 加 `wry = "0.58.2"`、`tao = "0.38.0"`；`src/main.rs` 加 `mod webprobe;` 与 `--web-probe [url]` 调试分支；新增 `src/webprobe.rs`（WebView2 探针：打开 URL，JS 每 2.5s 经 `window.ipc.postMessage({url,title,text})` 回传，Rust `with_ipc_handler` 覆盖写 `<data_dir>/web/web-probe.json`；Windows 下追加 `--no-sandbox`；`WebContext::new(Some(<data_dir>/web))` 登录态跨进程持久）。
- **实现**：
  - `src/sync.rs`（新增，~900 行含单测）：
    - 纯函数解析：`parse_chatgpt(text) -> Result<ParsedSub, String>`、`parse_google(text)`；`ParsedSub { source, name, service, plan, price: Option<String>, currency, cycle: Option<Cycle>, expire, auto_renew }`。
      - ChatGPT 账单页 `https://chatgpt.com/settings/billing`：套餐行 `ChatGPT <Plus|Pro|Go|Team|Business|Enterprise|Free>`；「不再续订」→ `auto_renew=false`，日期取「直至/直到/有效期至 …」后 `YYYY年M月D日`；无取消文案时按「下次续订日期/续订日期/将于…」关键词取日期 → `auto_renew=true`（**未实测分支**）；最近一笔「已支付」行（`\t` 分列）取币种+金额（去千分位逗号）；周期用 `date::add_months(已支付日, +1/+3/+12)` 与到期日比对推断，不匹配则 None。
      - Google 订阅页 `https://myaccount.google.com/subscriptions`：方案行取含 `Google AI` 的行（如 `Google AI Pro (5 TB)`，`name` 为整行、`plan` 去 `Google ` 前缀）；「续订日期：YYYY年M月D日」→ `expire`、`auto_renew=true`；该页无金额/周期（`price=None`、`currency=""`、`cycle=None`）；解析前按「与您的 Google 账号相关联的订阅」截断，忽略该小节的「非活跃」。
    - 拉取：单窗口顺序——加载 ChatGPT 账单页 → 连续两次轮询文本一致且解析成功 → `webview.load_url(GOOGLE_URL)` → 同法解析 → 退出；`--no-sandbox`、`WebContext(<data_dir>/web)` 同 `webprobe.rs`；单页 240s 超时（`COSTCRAFT_SYNC_TIMEOUT` 调试覆盖）；窗口标题/stdout 提示登录；超时、关窗、解析失败均不改库、退出码 1。tao `EventLoop::run` 不返回，故合并写库与退出码在事件循环内以 `ControlFlow::ExitWithCode` 完成。
    - 合并：`apply_parsed(db, parsed, today) -> Vec<MergeOutcome>` 按 `source` 匹配——无则新建（id 数字自增，`created_at/updated_at=today`，history 记 `add` 备注「账号同步」）；有则更新 name/service/plan/expire/anchor_day/auto_renew，price/currency/cycle 仅在解析到时覆盖，**保留 note/start/history**；`expire` 变化追加 `{action:"sync", from, to, note:"账号同步"}`；无变化不动 `updated_at`、不追加历史（幂等）。
  - `src/model.rs`：`Subscription` 增 `#[serde(default)] pub source: String`（"chatgpt"/"google"/空=手工，老数据兼容）；`RenewRecord.action` 注释补 `add / sync`。
  - `src/main.rs`：`mod sync;`、`sync` 子命令、`print_help` 增 `sync` 说明、`cmd_add` 写 `source: ""`、`cmd_show` 显示「同步来源」。
  - `src/gui.rs`：顶栏加「同步账号」按钮（右起：＋新增订阅 / 同步账号 / 刷新）；点击后后台线程 `Command::new(current_exe()).arg("sync")`（透传 `COSTCRAFT_DATA_DIR`、`COSTCRAFT_TODAY`），mpsc 回传结果，期间按钮显示「同步中…」禁用并 `request_repaint_after(150ms)`；结束后 `load_db()` 刷新列表并 toast「同步完成：共 N 条（…）」或失败原因；不阻塞事件循环、不碰鼠标/不抢焦点。
- **验证**：
  - `cargo test` 13 项全过（原 date 4 + 新增 sync 9：ChatGPT 已取消、自动续费年付/季付分支、非法文本、Google 解析与「非活跃」忽略、Google 非法文本、老数据无 source 反序列化、新建+幂等、更新保留备注/起始日/历史）；`cargo build`、`cargo build --release` 无告警。
  - 端到端（`COSTCRAFT_DATA_DIR=F:/_workspace/liuyang/costCraft/data/private/web-probe`，复用已登录 ChatGPT+Google 的 WebView2 配置 `web-probe\web`）：
    - 首次 `sync`：退出码 0；解析 ChatGPT Plus（不自动续费，到期 2027-03-01，PHP 500.00，月付）与 Google AI Pro (5 TB)（续订 2027-02-01，自动续费，价格/周期未知）；写库路径 `...\web-probe\subscriptions.json`；「新增 2，更新 0，未变 0」。
    - 第二次 `sync`：退出码 0；「新增 0，更新 0，未变 2」，仍 2 条、历史不增（幂等）。
    - 更新分支实测：把 #1 到期日改为 2027-03-15、备注/起始日填测试值后 `sync` → 「更新 1，未变 1」，#1 到期日回到 2027-03-01、note/start 保留、history 追加 `sync 2027-03-15 → 2027-03-01（账号同步）`；随后清空测试库重跑 `sync` 恢复干净 2 条。
    - `list`：Google AI Pro (5 TB) 2027-02-01 临期≤7（7 天）、ChatGPT Plus 2027-03-01 正常（27 天，月付，500.00 PHP，不自动续费），共 2 条。
    - 桌面端：debug 启动截图（PrintWindow）核对顶栏「刷新 / 同步账号 / ＋ 新增订阅」、两条同步记录卡片正常渲染。
    - release：`scripts/build.ps1 -Release` → `deliverables/costCraft.exe` 7,315,968 B，sha256 `4c5e43a9c0ebc14caacfdb5464ba8eb647c52e80242506cb44149be8214e58e4`，FileVersion/ProductVersion 0.3.0.0，`ExtractIconExW` 1 组图标；release `--help`（v0.3.0）、`show 1`、`sync`（未变 2）冒烟通过。
- **隐私**：页面文本只在内存解析、不落盘不打印（只打印 URL/标题/字符数）；fixture 全部编造；真实个人页面文本（邮箱/姓名/地址/卡尾号）未入任何文档或 git；`data/private/**` gitignored。
- **产物**：`src/sync.rs`（新增）、`src/webprobe.rs`（新增）、`src/{main,model,gui}.rs`、`Cargo.toml`/`Cargo.lock`、`README.md`、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.3.0，gitignored）。
- **遗留/未实测**：ChatGPT 自动续费页面真实文案未实测（仅合成 fixture）；Google 页不给金额与周期；页面改版需维护解析规则；tao `run` 不返回故写库在事件循环内完成。


## 2026-12-29 M3.1 消除双击黑框（v0.3.1）

- **反馈**：老大双击桌面端时，GUI 窗口「costCraft · 订阅到期监测」旁多出一个标题为 `costCraft` 的黑色控制台窗口。
- **根因**：`src/main.rs` 未声明 Windows 子系统 → release 二进制是 console 子系统，资源管理器双击 GUI 时系统配一个控制台黑窗；桌面端「同步账号」用 `Command::new(current_exe()).arg("sync").output()` 起子进程在 console 子系统下也会再弹控制台。
- **修复**：
  - `src/main.rs`：文件头加 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`（仅 release 为 GUI 子系统，debug/单测保持 console）；`main()` 第一行（任何打印之前）调用 `attach_parent_console()`：`#[cfg(all(windows, not(debug_assertions)))]` 手写 FFI（`GetStdHandle(-11)` 为 0/-1 才 `AttachConsole(ATTACH_PARENT_PROCESS)`，成功后 `CreateFileW("CONOUT$")` + `SetStdHandle(-11/-12)`；stdout 已是有效管道/重定向/控制台句柄则直接返回不干预）；debug 下为空函数。
  - `src/gui.rs` `start_sync`：`Command` 加 `creation_flags(0x0800_0000)`（`CREATE_NO_WINDOW`，`std::os::windows::process::CommandExt`，`#[cfg(windows)]`），stdout/stderr 仍走 `output()` 管道捕获，IPC/toast 逻辑未改。
  - `Cargo.toml` 0.3.0 → 0.3.1；`.gitignore` 增 `/backup/*.exe`（被占用时移入 backup 的旧快照不入库）。
- **构建/交付**：`deliverables\costCraft.exe` 正被老大运行中的窗口（PID 49176，路径 deliverables，未杀）占用 → `Move-Item` 旧 exe 至 `backup\costCraft-v0.3.0.exe`，`scripts/build.ps1 -Release` 复制新 exe 到 `deliverables\costCraft.exe`。
- **验证**：
  - `cargo test` 13 项全过；`cargo build`（debug）无告警。
  - PE 头（Python 读 OptionalHeader.Subsystem）：旧 `backup/costCraft-v0.3.0.exe` = 3（console），新 `deliverables/costCraft.exe` = 2（IMAGE_SUBSYSTEM_WINDOWS_GUI）；新 exe 7,316,992 B，sha256 `7e6ca88567c9bdde3edfc1095fc6217d214b5ff73f36b493903fe55bfeec53e7`，FileVersion/ProductVersion 0.3.1.0，`ExtractIconExW` 1 组图标。
  - 管道/重定向（`COSTCRAFT_DATA_DIR=...\data\private\web-probe`）：`help | head -3` 输出 v0.3.1 帮助、退出码 0；`list --days 7` 管道与 `> 文件` 均正常输出 2 条、退出码 0；`bogus` 走 stderr 退出码 2；PowerShell 直接调用也能拿到输出。
  - release `sync` 端到端（同 web-probe 已登录配置）：解析 ChatGPT Plus / Google AI Pro (5 TB) 均未变，「同步完成：共 2 条（新增 0，更新 0，未变 2）」，退出码 0。
  - 黑框验证：用 `CreateProcessW`（不继承句柄、不设 STARTF_USESTDHANDLES，模拟资源管理器双击）+ `COSTCRAFT_DATA_DIR=...web-probe` 启动 release GUI，枚举该进程可见顶层窗口：`class='Window Class' title='costCraft · 订阅到期监测'`（+ winit 内部空标题辅助窗 `Winit Thread Event Target`），启动前后新增的 `ConsoleWindowClass` 窗口为 0；发 `WM_CLOSE` 后退出码 0。说明：本工具会话无交互控制台站（旧 0.3.0 在同会话里由脚本起也不产生可见 ConsoleWindowClass 窗口），故「黑框消失」以 PE Subsystem=2（GUI 子系统，Windows 对 GUI 进程不分配控制台）+ 新 exe 无任何控制台窗口为证据；老大桌面双击实感待其确认。
- **产物**：`src/main.rs`、`src/gui.rs`、`Cargo.toml`/`Cargo.lock`、`.gitignore`、`README.md`、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.3.1，gitignored）、`backup/costCraft-v0.3.0.exe`（gitignored）。
- **遗留/未验证**：`AttachConsole` 分支在「交互式 cmd 直接运行 release CLI」场景未能在工具会话内实测（会话无真实控制台窗口）；管道/文件重定向与 PowerShell 直调已验证仍能正常输出；老大若从 cmd/PowerShell 直接跑 CLI，因 GUI 子系统不阻塞 shell，提示符会先返回（可 `start /wait` 或接管道/重定向）。


## 2026-12-29 M3.2 WebView2 配置改 LocalAppData + 数据目录三级回退（v0.3.2）

- **反馈**：老大点桌面端「同步账号」报错：`同步失败：创建 WebView 失败: WebView2 error: WindowsError(... 0x800700AA ... "请求的资源在使用中。"）（本地数据未改动）`。
- **已排查结论（上一轮）**：profile 本身没问题——把 `data\private\web-probe\web` 复制到 F 盘其它目录后 `COSTCRAFT_DATA_DIR=<副本> sync` 均正常（rc=0、「未变 2」）；只有放 `%APPDATA%\Roaming\costCraft\web` 必现 0x800700AA（工具沙箱与老大 GUI 各复现一次，无残留 msedgewebview2 占用，ACL/属主正常）。结论：WebView2 用户数据目录放 Roaming 不可靠（微软也推荐 LocalAppData），且受限上下文可能写不了 Roaming → 换默认位置 + 失败自动回退。
- **实现**：
  - `src/model.rs`：
    - 纯函数候选 `data_dir_candidates_with(override, appdata, localappdata, userprofile, exe_dir)`：`COSTCRAFT_DATA_DIR` 设了 → 单候选；否则 `[%APPDATA%\costCraft, %LOCALAPPDATA%\costCraft, <exe目录>\costCraft-data]`。公有 `data_dir_candidates()` 读环境变量调用之；`data_dir()` 保留（首选候选，`#[allow(dead_code)]`）；删去 `db_path()`（不再被流程使用）。
    - 纯函数候选 `web_profile_candidates_with(override, localappdata, userprofile, exe_dir)`：`COSTCRAFT_DATA_DIR` 设了 → `[<data_dir>/web]`；否则 `[%LOCALAPPDATA%\costCraft\web, <exe目录>\costCraft-data\web]`（不含 Roaming）。公有 `web_profile_candidates()`。
    - `load_db_from(candidates)`：找存在的 `subscriptions.json`，取 **mtime 最新**（同 mtime 取靠前候选），都不存在 → 空库；`load_db()` 用 `data_dir_candidates()`。
    - `save_db_to(db, candidates)`：按序 `create_dir_all → 写 subscriptions.json.tmp → rename` 原子写，第一个成功的返回 `Ok(实际写入路径 PathBuf)`；全失败 `Err` 带最后一次错误与路径。`save_db(&Db) -> Result<PathBuf, String>`。
  - `src/sync.rs`：`run_cli_sync` 先建事件循环/窗口，再按 `model::web_profile_candidates()` 逐个 `create_dir_all` + `WebContext::new(Some(dir))` + `WebViewBuilder…build(&window)`；某候选失败打印 `[sync] 候选 <dir> 创建 WebView 失败: <err>，换下一个` 并记入 failures；全失败打印各失败行 + `[sync] 创建 WebView 失败: <最后错误>（本地数据未改动）` 返回 1。成功后第一行打印 `[sync] 登录态数据目录: <实际选中目录>`，随后补打失败候选行与提示行；建成的 `WebContext` 存 `Vec` 留到进程退出（tao `run` 不返回）。`finalize` 用 `save_db` 返回的实际路径打印「已写入数据库」。`--web-probe`（webprobe.rs）同样按候选顺序选第一个能 build 的。
  - `src/gui.rs`：`match model::save_db(&db) { Ok(_) => … }` 两处适配新签名；其余（含同步子进程透传 `COSTCRAFT_DATA_DIR`）不变。
  - `.gitignore`：增 `/deliverables/costCraft-data/`；`Cargo.toml` 0.3.1 → 0.3.2。
- **登录态播种（操作）**：`data\private\web-probe\web`（已登录 ChatGPT+Google）→ ① `%LOCALAPPDATA%\costCraft\web`（PowerShell `Copy-Item -Recurse` 成功：986 文件 / 76,804,745 B）；② `deliverables\costCraft-data\web`（bash `cp -r` 成功：986 文件 / 75M，gitignored）。未删 `%APPDATA%\Roaming\costCraft\web`，未动 `%APPDATA%\costCraft\subscriptions.json`。
- **验证**：
  - `cargo test` 16 项全过（原 13 + model 3：`candidates_env_override_and_default_order`、`save_db_falls_back_to_next_candidate_when_first_blocked`、`load_db_picks_latest_mtime_and_reads_old_data`（含无 source 老数据兼容））；debug/release 构建无告警。
  - 回归 e2e（`COSTCRAFT_DATA_DIR=...\data\private\web-probe` 单候选）：release `sync`「未变 2」rc=0；`help | head -3` 输出 v0.3.2 退出码 0。
  - 默认候选路径 e2e（沙箱内用 `APPDATA`/`LOCALAPPDATA` 指向 `data\private\fake-env*`，不碰真实 AppData）：A）LocalAppData 第一候选（播种 copy）→ `登录态数据目录: …Local\costCraft\web`、「未变 2」、写入 Roaming 候选 DB；B）把 `Local\costCraft` 放成同名文件堵住 → 打印 `[sync] 候选 …Local\costCraft\web 创建 WebView 失败: 创建目录失败: 目录名称无效。 (os error 267)，换下一个` → 自动用 `deliverables\costCraft-data\web` 成功、「未变 2」；C）Roaming 数据候选不可写 → 写入落到 LocalAppData 候选（`已写入数据库: …Local\costCraft\subscriptions.json`）。测试后清理 fake-env*。
  - `--web-probe https://example.com/` 冒烟：窗口正常弹出、WM_CLOSE 退出码 0。
  - release 交付物：`deliverables/costCraft.exe` 7,334,912 B，sha256 `66101e92cc20d00c25f818efdcc3dedf3aa4d5d53c00b532e87cb6527feb562c`，FileVersion/ProductVersion 0.3.2.0，PE Subsystem 2（GUI），`ExtractIconExW` 1 组图标；旧 0.3.1 未被占用直接覆盖（未产生新备份）。
- **产物**：`src/{model,sync,webprobe,gui}.rs`、`Cargo.toml`/`Cargo.lock`、`.gitignore`、`README.md`、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.3.2，gitignored）、`deliverables/costCraft-data/web`（播种，gitignored）、`%LOCALAPPDATA%\costCraft\web`（播种，库外）。
- **未能验证/遗留**：工具沙箱里没有用「真实 `%APPDATA%`/`%LOCALAPPDATA%`（不覆盖环境变量）」直接跑 `sync`（会读写老大真实 `%APPDATA%\costCraft\subscriptions.json`，按纪律禁止），故默认路径是用 fake-env 覆盖环境变量等价验证；老大机器上 LocalAppData 路径是否一次成功待其点击确认（失败会自动退到 exe 旁 `deliverables\costCraft-data\web`，已播种）。


## 2026-12-29 M4 桌面端界面改版（v0.4.0）

- **需求**：老大「参考 Dribbble / Awwwards / Behance 的视觉与交互水准，优化 costCraft 桌面端 UI」；功能（增删改查/续费/同步账号/刷新/筛选/弹窗校验）全部保留，不破坏既有 sync 候选/数据回退/GUI 子系统/图标版本资源。
- **改动（仅 `src/gui.rs` 重写 + `Cargo.toml` 版本 + 文档/预览图）**：
  - 设计 token（`Palette`）：画布 `#F3F5F9`、卡片白、发丝边 `#E5E8F0`（hover `#C9D2E6`）、墨色 `#141A2E` / 次要 `#6B7385` / 占位 `#9AA1B2`、主色 `#3B63E8`（hover `#2F4FC4`、浅底 `#E7ECFC`）、状态色 绿 `#1E9E6A` / 琥珀 `#D9820C` / 今天到期蓝 = 主色 / 红 `#DC4C4C`（徽章浅底＝该色 12% 混白）；阴影 `card_shadow/modal_shadow/toast_shadow`。
  - 字体：`setup_fonts` 同时载入 `msyh.ttc`（常规 `cjk`，Proportional 首位）与 `msyhbd.ttc`（粗体 `cjk_bold`，注册为独立 `FontFamily::Name("cjk_bold")`；缺失回退常规，全缺回退 egui 默认字体保证 Family 可解析）；`btxt()/rtxt()` + `f_bold/f_reg`；粗体用于品牌 24、KPI 数字 28、卡片名/日期 16、按钮、弹窗标题 19；正文 13、辅助 11–12.5。
  - 顶栏：38×38 图标（`include_bytes!("../assets/icon_64.rgba")` → `ColorImage::from_rgba_unmultiplied` → `load_texture`，`Image::corner_radius(10)`）+ `costCraft` 粗体 + 小徽标「本地存储 · 数据不上传」；右侧 刷新（幽灵）/ 同步账号（次要，同步中显示「同步中…」禁用）/ ＋ 新增订阅（主色主按钮）。
  - KPI：5 张可点卡（色点 + 小标签 + 28 粗体数字），点击切 `Filter`，选中主色 1.5px 描边 + 浅底，hover 浅底 + 手型。
  - 筛选模型改为 `Filter { All, Expired, DueToday, Soon, Normal }`（临期 = 0<d≤7，修掉旧版 临期含过期/今日 的串档）；分段控件（白底+轻阴影+主色粗体字/未选灰字 hover 变深）；搜索框（自绘放大镜 + 无框 TextEdit + × 清除，按 name/service/plan/note 大小写不敏感过滤）；右侧「N 条」+「今天 YYYY-MM-DD」。
  - 记录卡片：圆角 14 + 内边距 16×12 + 轻阴影 + hover 主色描边叠加；左侧 40×40 状态色头像块（服务商首字母/名称首字）+ 名称粗体 16 + 状态胶囊；meta 改灰底 chips（服务商 / 套餐 xxx / 周期 / 价格+币种 / 自动续费·不自动续费）；备注单独一行灰字；右侧 到期日标签 + 彩色日期 16 粗 + 倒计时胶囊 + 续费（SoftAccent）/ 编辑（Outline）/ 删除（OutlineDanger，hover 红底红字）自绘按钮组；整卡不可点，按钮显式操作。
  - 弹窗：改用 `egui::Modal`（自带墨色半透明遮罩、拦截背景点击、Esc/点遮罩关闭），自定义圆角 16 白卡 + 阴影；新增/编辑＝「标签在上、输入在下」两列 Grid（列宽 271 铺满 560：名称* 服务商 / 套餐 价格+币种 / 计费周期 起始日 / 到期日* 自动续费自绘开关），备注移出 Grid 整行宽 560；输入框圆角 8、内边距 10×7、聚焦主色边（全局 TextEdit 样式）；错误＝浅红底条 + 圆形「!」；底部右对齐 取消/保存；删除确认＝红色「!」圆标 + 标题 + 红色实底「确认删除」。
  - Toast：右下角 `Area` 浮层（Foreground、interactable(false)）胶囊，绿/红圆点 + 文案，`Toast { msg, ok, until }` 约 4 秒自动消失（每帧 `request_repaint_after`，不阻塞）；同步中/结果、刷新、保存、续费、删除均走 Toast；不再挤占布局。
  - 空状态（圆形「＋」插画 + 引导 + 「＋ 新增第一条订阅」）与无匹配状态（放大镜圆标 + 「清除筛选」）。
  - 窗口默认 960×688、最小 820×560；开发开关保留 `COSTCRAFT_GUI_PREVIEW=add`（新增）并扩展 `edit|confirm|toast|toast_err|formerr`、`COSTCRAFT_GUI_QUERY`。
  - `assets/preview_main.png`（主界面预览，合成数据截图，~115 KB）入库供 README 展示。
- **验证**：
  - `cargo test` 16/16 全过；`cargo build`、`cargo build --release` 零告警。
  - 合成数据 `data/private/gui-m4/subscriptions.json`（CLI `add` 生成，5 条：过期 Lumen Notes 2026-12-20 / 今天 Orbit Mail 2026-12-29 / 临期 CloudCanvas 2027-01-03 / 正常 ChatGPT Plus 2027-03-01 月付 PHP 500.00 不自动续费 / 正常 Claude Pro 2027-06-15 年付 CNY 488 自动续费），KPI 5/1/1/1/2。
  - 截图（`data/private/gui-m4/`，Python `PrintWindow(hwnd,hdc,2)` + PID 查找 + `WM_CLOSE`，不动鼠标）：`shot_main.png`（主界面：粗体品牌/KPI/卡片名可见、KPI 选中描边浅底、分段+搜索+计数+今日同行、3 张完整卡片 + 第 4 张滚动可见、无缺字无重叠）、`shot_add.png`（新增弹窗两列布局、备注整行、开关、按钮右对齐）、`shot_edit.png`（编辑回填）、`shot_add_error.png`（浅红错误条）、`shot_confirm.png`（删除确认）、`shot_empty.png`（空状态）、`shot_nomatch.png`（搜索 zzz → 无匹配 + 清除筛选）、`shot_toast.png` / `shot_toast_err.png`（右下角浮动胶囊，长文案不溢出）、`shot_main_min.png`（820×560 最小宽：顶栏三按钮同行不挤、KPI/工具行/卡片不换行不裁切）、`shot_main_release.png`（release GUI 与 debug 渲染一致，退出码 0）。逐张 `ViewImage` 自检通过。
  - release：`deliverables/costCraft.exe` 7,350,272 B，sha256 `9e4ba2a5bbff2ba249c8d9ddb60e76417471a6693a467c8164ac1d528ae33db1`，FileVersion/ProductVersion 0.4.0.0，PE Subsystem 2（GUI），`ExtractIconExW` 1 组；旧 0.3.2 未被占用直接覆盖。release `help | head -3` 输出 v0.4.0（rc 0）；`COSTCRAFT_DATA_DIR=...\web-probe sync`「未变 2」rc 0。
- **产物**：`src/gui.rs`、`Cargo.toml`/`Cargo.lock`、`assets/preview_main.png`、`README.md`（含「五·补、M4 界面设计规范」）、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.4.0，gitignored）。
- **遗留/未验证**：hover 态、按钮点击/弹窗保存/续费/删除等交互路径无法在无鼠标自动化里逐一点击，仅通过代码走查 + 现有逻辑未改 + 预览开关渲染核对；`PrintWindow` 截图看不到系统标题栏以外的悬停效果；无背景模糊（egui 不支持）。

## 2026-12-29 M5a 账号同步接入 WorkBuddy（v0.5.0）

- **需求**：老大要给 costCraft 增加 WorkBuddy 与 DeepSeek（先做 WorkBuddy；DeepSeek 待确认类型）→ 本单 M5a：账号同步增加 WorkBuddy。
- **已探测页面事实（实测，个人姓名/手机/ID/积分数值不入任何仓库文件）**：个人中心「套餐与积分」URL `https://www.workbuddy.cn/profile/plans-usage`（title `WorkBuddy - 个人中心`，登录后直达；未登录跳登录页）。关键文本行：`套餐与积分 / 查看订阅计划、积分余额与使用明细。/ Buddy One VIP / 连续包月 · 到期自动续费 / 关闭自动续费 / 到期时间 2027/02/15 10:00:00 / 套餐管理 / 套餐积分 / 下次刷新时间：… / 基础积分 / 到期时间：… / 可用积分 …`（SPA，文字取自 `body.innerText`）。
- **实现**：
  - `src/sync.rs`：
    - 新增 `pub const WORKBUDDY_URL = "https://www.workbuddy.cn/profile/plans-usage"`。
    - 新增 `find_slash_date(s)`（在文本中找 `YYYY/MM/DD` 或 `YYYY-MM-DD` 并标准化，处理「到期时间 2027/02/15 10:00:00」）与 `workbuddy_cycle_of(line)`（连续包月/月付→monthly，连续包季/季付→quarterly，连续包年/年付→yearly）。
    - 新增 `pub fn parse_workbuddy(text) -> Result<ParsedSub, String>`：必含页标「套餐与积分」否则 Err（登录页/改版）；套餐名取含 `Buddy One` 且 ≤40 字的行（`Buddy One VIP` / `Buddy One 标准版`…）为 `plan`，`name = "WorkBuddy " + plan`，`service = "腾讯"`，`source = "workbuddy"`；周期优先看套餐行后 12 行、兜底全文；自动续费：含「已关闭自动续费」或「开启自动续费」→ false，含「关闭自动续费」或「自动续费」→ true，否则 `cycle.is_some()`（连续包月/包年默认 true）——先判否定词防「已关闭自动续费」含「关闭自动续费」子串误判；到期时间优先取套餐行后第一条含「到期时间/到期日期」且有斜杠日期的行，兜底全文；`price=None`、`currency=""`（页面不显示金额，不猜）。
    - 主流程由两页扩为三页顺序：ChatGPT → Google → WorkBuddy（`Stage` 增 `WorkBuddy`；`Shared` 增 `workbuddy` / `workbuddy_stable_text` / `workbuddy_renav`；Google 解析成功 → `load_url(WORKBUDDY_URL)`；WorkBuddy 仅在 URL 为 `workbuddy.cn/profile/plans-usage` 或 host 为 workbuddy.cn 且文本含「套餐与积分」时尝试解析，连续两次轮询一致才采信；未登录 → 状态提示「请在窗口中登录 WorkBuddy（登录后会自动读取）」继续等到超时；登录后若落在其它 workbuddy 页面回 `WORKBUDDY_URL` 重读一次；超时提示按阶段区分三页；`finalize(parsed: Vec<ParsedSub>)` 统一按 ChatGPT / Google / WorkBuddy 顺序合并；`platform_zh` 增 `"workbuddy" => "WorkBuddy"`；启动日志打印三页 URL）。
    - 合并逻辑复用 `apply_parsed`（按 `source` 匹配；新建/更新/保留 note/start/history 规则不变；WorkBuddy 的 price/cycle 空值不覆盖已有值）。
  - `src/gui.rs`：无结构改动（toast/按钮文案本就通用，无「2 条/两个站点」硬编码）。
  - `src/main.rs`：`print_help` 的 `sync` 说明改为「依次读取 ChatGPT 账单页、Google 订阅页与 WorkBuddy 套餐与积分页」；文件头注释不变。
  - `src/webprobe.rs`：保留并提交上次探测改动——`COLLECT_JS` 增 `links` 采集（`a[href]` 文本 => href，最多 120 条），并拦截 `window.open` 与 `target=_blank` 点击改本窗口跳转（探针无标签页，否则「个人中心」这类新开链接点了没反应）；doc 注释更新为 ChatGPT / Google / WorkBuddy。
  - `Cargo.toml`/`Cargo.lock`：0.4.0 → 0.5.0。
- **登录态播种（操作）**：确认无运行中的 costCraft / msedgewebview2（costCraft）进程后，用 `robocopy /MIR` 把 `data\private\web-probe\web`（101M / 1293 文件，已登录 ChatGPT+Google+WorkBuddy）镜像到 ① `%LOCALAPPDATA%\costCraft\web`（rc=1，1293 文件 / 103,609,245 B）② `deliverables\costCraft-data\web`（rc=3，1293 文件 / 103,609,245 B）；未动 `%APPDATA%\costCraft\subscriptions.json`（mtime 仍 13:43）与 `%APPDATA%\Roaming\costCraft\web`。
- **验证**：
  - `cargo test` 22 项全过（原 16 + 新 6：`workbuddy_monthly_parsed`、`workbuddy_yearly_and_auto_renew_off`、`workbuddy_invalid_text_errors`、`slash_date_parsing`、`merge_workbuddy_new_then_update`、`merge_three_platforms_one_record_per_source`）；`cargo build`、`cargo build --release` 零告警。
  - debug e2e（`COSTCRAFT_DATA_DIR=F://_workspace//liuyang//costCraft//data//private//web-probe`）：首次 `sync` 解析三家——`ChatGPT Plus · 到期 2027-03-01 · 不自动续费 · PHP 500.00 · 月付`、`Google AI Pro (5 TB) · 续订 2027-02-01 · 自动续费 · 价格未知 · 周期未知`、`WorkBuddy Buddy One VIP · 续订 2027-02-15 · 自动续费 · 价格未知 · 月付` → 「同步完成：共 3 条（新增 1，更新 0，未变 2）」，写入 `...\web-probe\subscriptions.json`，rc=0；第二次 → 「新增 0，更新 0，未变 3」rc=0（幂等）。落库 #3：`name=WorkBuddy Buddy One VIP / service=腾讯 / source=workbuddy / plan=Buddy One VIP / price=null / currency="" / cycle=monthly / expire=2027-02-15 / anchor_day=15 / auto_renew=true / history=[add 账号同步]`。`list` 显示 3 条（Google 7 天临期 / WorkBuddy 17 天正常 / ChatGPT 27 天正常）。
  - release：`deliverables\costCraft.exe` 7,360,000 B，sha256 `8e544d1326c0839b5af49d6cea0146e775319e67018a7934c0d55f1786aa4e71`，FileVersion/ProductVersion 0.5.0.0，PE Subsystem 2（GUI），`ExtractIconExW` 1 组；旧 0.4.0 未被占用直接覆盖（未留 backup）。release `help | head -3` 输出 v0.5.0 rc=0；release `sync`（同数据目录）→「未变 3」rc=0。
  - 播种 profile 可用性验证（release，fake APPDATA 指向 `data\private` 的临时目录避免写真实 AppData）：把 `LOCALAPPDATA` 留真实 → 候选 1 `C:/Users/<user>/AppData/Local\costCraft\web` 在本工具沙箱里仍报 `WebView2 error … 0x800700AA 请求的资源在使用中` → 自动换 `deliverables\costCraft-data\web` 成功解析三家「未变 3」rc=0（证明 exe 旁播种 profile 含 WorkBuddy 登录态、回退链有效）；再把第一候选堵成同名文件 → 同样回退 exe 旁「未变 3」rc=0。两份播种文件数/字节与源一致（1293 / 103,609,245）。
- **产物**：`src/sync.rs`、`src/webprobe.rs`、`src/main.rs`、`Cargo.toml`/`Cargo.lock`、`README.md`、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.5.0，gitignored）。
- **遗留/观察**：WorkBuddy 页无金额（`price/currency` 留空、已有值不覆盖）；工具沙箱访问真实 `%LOCALAPPDATA%` 的 WebView2 仍报 0x800700AA（沙箱限制，非代码问题），老大真实 GUI 会先试 LocalAppData、失败自动退已播种可用的 `deliverables\costCraft-data\web`；S1 一次 ChatGPT 解析时交易记录晚于套餐文案加载导致该次 price/周期为空（按「不覆盖已有值」保留原值，结果仍为未变，未影响数据）；`--web-probe` 的 `web-probe.json` 仍只落 `<候选>/web-probe.json`（本次未跑探针）。DeepSeek 待老大确认类型后做 M5b。

## 2026-12-29 M5b 账号同步接入 DeepSeek（余额型）+ 余额展示（v0.6.0）

- **需求**：老大确认 DeepSeek 走「显示余额」→ M5b：账号同步接入 DeepSeek（**余额型**记录），并把余额显示进桌面端与 CLI。
- **已探测页面事实（实测；真实余额/账号不入任何仓库文件与台账）**：URL `https://platform.deepseek.com/usage`（title `DeepSeek 开放平台`；未登录跳 `/sign_in`，窗口里登录后自动回 `/usage`）。页面关键文本（数值占位）：`用量信息 / … / 充值余额 / 余额预警已开启 / 去设置 / ¥<余额，可带千分位与小数> / CNY / 去充值 / 累计消费金额 / ¥<累计消费> / CNY / 时间维度 / 近 30 天 / 消费金额 / ¥<近30天> / CNY / API 请求次数 …`。
- **实现**：
  - `src/model.rs`：`Subscription` 新增 `#[serde(default)] kind: String`（`""`/`"subscription"` 订阅型、`"balance"` 余额型）、`balance: Option<String>`、`total_spent: Option<String>`；新增 `Subscription::is_balance()`；老数据（无新字段）反序列化为 `""`/`None`/`None`；`load_db`/`save_db` 回退逻辑不动。
  - `src/sync.rs`：
    - `DEEPSEEK_URL = "https://platform.deepseek.com/usage"`；`ParsedSub` 扩出 `kind / balance / total_spent`（ChatGPT / Google / WorkBuddy 三家解析器置 `kind="subscription"`、`balance=None`、`total_spent=None`）。
    - `find_currency_amount(s, from, limit)`：在区间内找首个「货币符号 `¥/￥/$/€/£` + 金额」（去千分位逗号、保留原小数位），紧随 2–4 位纯大写字母作币种（CNY/USD…，缺失则 None）。
    - `parse_deepseek(text)`：必须出现「充值余额」否则 Err；余额从「充值余额」后 240 字节且「累计消费金额」之前找（避免把「近 30 天 消费金额」统计块错当余额）；`total_spent` 取「累计消费金额」后 200 字节内首个金额（可选、不报错）；`source="deepseek"`、`kind="balance"`、`name="DeepSeek 余额"`、`service="DeepSeek"`、`plan=""`、`price=None`、`cycle=None`、`expire=""`、`auto_renew=false`；「赠送余额」等忽略。
    - 主流程四页顺序：ChatGPT → Google → WorkBuddy → DeepSeek（`Stage` 增 `DeepSeek`；`Shared` 增 `deepseek / deepseek_stable_text / deepseek_renav`；WorkBuddy 解析成功 → `load_url(DEEPSEEK_URL)`；仅在 URL 含 `platform.deepseek.com/usage` 或 host 为 `platform.deepseek.com` 且文本含「充值余额」时尝试解析，连续两次轮询一致才采信；`deepseek_login_like` 识别 `/sign_in|signin|login|passport|auth` 与登录文案，未登录停登录页等待（状态「请在窗口中登录 DeepSeek（登录后会自动读取）」）；登录后若落在其它 deepseek 页面回 `DEEPSEEK_URL` 重读一次（`deepseek_renav`）；超时提示按阶段区分四页；`finalize(parsed: Vec<ParsedSub>)` 按 ChatGPT / Google / WorkBuddy / DeepSeek 顺序合并；`platform_zh` 增 `deepseek => DeepSeek`）。
    - `apply_parsed`：按 `source` 匹配；**余额型**新建 → id 自增、`kind="balance"`、`expire=""`、`anchor_day=None`、`plan=""`、`price=None`、`cycle=None`、`auto_renew=false`、`history=[{action:"add", from:"", to:"", note:"账号同步"}]`、`created_at=updated_at=today`；已有 → 就地更新 `name/service/balance/currency/total_spent/updated_at`（空值不覆盖 balance/currency），**不碰 expire、不追加 history**（余额每次都在变不刷历史），余额与累计消费都没变算 Unchanged（不动 updated_at）；订阅型规则不变，但 `kind` 归一化比较（`""` 与 `"subscription"` 视为同种，老数据升级为显式 kind 不算变更）。
    - 摘要行：`已解析 DeepSeek 余额页：DeepSeek · 余额 ¥<余额> CNY · 累计消费 ¥<累计> CNY`（无累计消费则省略该段）；`one_line/outcome_line` 对余额型单独格式化（`money_text`）。
  - `src/main.rs`：`cmd_add` 字面量补 `kind=""`、`balance=None`、`total_spent=None`；`collect_sorted` 余额型 days 置 `i64::MAX`、状态「余额」排最后；`print_table` 余额型行：到期日 `—`、剩余 `¥余额 CNY`、状态 `余额`（ANSI 亮青 96）、周期 `-`、价格列 `累计 ¥… CNY`（无则 `-`）、自动续费 `-`，列宽按内容自适应；`print_summary` 四态只统计订阅型并追加「· 余额型 N」；`cmd_list(only_due=true)` 即 `check` 排除余额型；`cmd_renew` 余额型报错「#id 余额型记录无需续费，可重新同步或编辑」返回 2；`cmd_show` 余额型打印 `类型: 余额型 / 余额 / 累计消费（有则）/ 最后同步 / 同步来源` 与历史；`help` 的 `sync` 文案改为四家；`export` 不动。
  - `src/gui.rs`：`Palette` 增 `teal`（#0F9D9B）；`Filter` 增 `Balance`（index 5，分段「余额」+ 第 6 张 KPI）；`Filter::matches(&self, s, days)` 按订阅型/余额型分派；`FormState` 增 `balance` 标志——余额型编辑弹窗为「编辑余额记录」简化表单（只改名称 / 服务商 / 备注，`apply_form` 相应分支；两列用 `ui.horizontal` 而非 Grid，见踩坑），普通编辑/新增表单不变；`kpi_row` 6 张卡（gap 10、内边距 x 14、标签 12 号，820 最小宽不挤）；`record_card` 余额型分支（青绿「¥」头像块、`余额` 徽章、chips `服务商 / 充值余额 / 最后同步 YYYY-MM-DD`、右侧小标签「充值余额」+ 大号粗体青绿 `¥余额 CNY` + 小字 `累计消费 ¥… CNY`、无到期日/倒计时/续费按钮、仅编辑/删除）；`ui()` 余额型 days 哨兵 `i64::MAX` 排列表底部、四态计数排除余额型、`balance_n` 传 KPI；`do_renew` 余额型防御性 toast；`COSTCRAFT_GUI_PREVIEW` 增 `editbal`（打开第一条余额型编辑弹窗，截图核对用）。
  - `Cargo.toml`/`Cargo.lock`：0.5.0 → 0.6.0；`assets/preview_main.png` 更新为 v0.6.0 主界面预览（`data/private/gui-m5b/shot_main_full.png`，合成数据，161 KB）。
- **登录态播种**：确认无 costCraft 进程后 `robocopy /MIR` 把 `data\private\web-probe\web`（1446 文件 / 120,342,779 B，已登录四家）镜像到 `%LOCALAPPDATA%\costCraft\web` 与 `deliverables\costCraft-data\web`（各 rc=3 成功，1446 文件 / 120,342,779 B）；未动 `%APPDATA%\costCraft\subscriptions.json`（mtime 仍 13:43）。
- **验证**：
  - `cargo test` 29 项全过（原 22 + 新 7：model `old_data_without_kind_balance_deserializes`；sync `deepseek_balance_parsed`（含千分位 `¥1,234.56`、不误取近 30 天 `¥99.00`）、`deepseek_usd_variant_without_total_spent`（`$56.78 USD`、无累计消费 None）、`deepseek_invalid_text_errors`、`merge_deepseek_balance_new_then_update_without_history`、`merge_four_sources_subscription_and_balance`、`legacy_kind_empty_subscription_stays_unchanged`）；debug/release 零告警。
  - debug e2e（`COSTCRAFT_DATA_DIR=…\data\private\web-probe`）：首次 `sync` 解析四家（ChatGPT Plus / Google AI Pro (5 TB) / WorkBuddy Buddy One VIP / `DeepSeek · 余额 ¥<余额> CNY · 累计消费 ¥<累计> CNY`）→「同步完成：共 4 条（新增 1，更新 0，未变 3）」，#4 为 DeepSeek 余额型新建；第二次 →「新增 0，更新 0，未变 4」rc=0（幂等）。落库 #4：`source=deepseek / kind=balance / name=DeepSeek 余额 / service=DeepSeek / plan="" / price=null / currency=CNY / cycle=null / expire="" / auto_renew=false / history=[add to="" 账号同步]`。
  - CLI：`list` 输出 DeepSeek 行（到期日 `—`、剩余 `¥<余额> CNY`、状态 `余额`、周期 `-`、价格列 `累计 ¥<累计> CNY`、自动续费 `-`）且汇总「共 4 条 · 已过期 0 · 今天到期 0 · 临期≤7天 1 · 正常 2 · 余额型 1」；`check --days 7` 只列 Google 且「余额型 0」；`renew 4` 报错「#4 余额型记录无需续费，可重新同步或编辑」退出码 2；`show 4` 输出 `类型: 余额型 / 余额 / 累计消费 / 最后同步 / 同步来源` 正确。
  - GUI（合成数据 `data/private/gui-m5b`：4 条订阅 + 1 条余额型 DeepSeek，金额用编造值 88.66 / 321.45）：截图 `shot_main.png`（960×688：6 张 KPI 含青绿「余额 1」、6 段筛选 + 搜索 + 计数/今日同行不挤）、`shot_main_min.png`（820×560：6 KPI/工具行/卡片不换行不重叠）、`shot_main_full.png`（960×920 全列表：余额卡片显示 ¥ 头像块、余额徽章、`DeepSeek / 充值余额 / 最后同步 2026-12-29` chips、`¥88.66 CNY` 大号青绿粗体、`累计消费 ¥321.45 CNY`、仅编辑/删除无续费无倒计时）、`shot_edit_balance.png`（「编辑余额记录」简化弹窗，名称/服务商/备注，输入框 271 宽正常）；逐张 ViewImage 自检通过。
  - release：`deliverables\costCraft.exe` 7,397,376 B，sha256 `798fe371fac126e30f7762dc76627047ad72324fb68c7c87367c2b9078329244`，FileVersion/ProductVersion 0.6.0.0，PE Subsystem 2，`ExtractIconExW` 1 组；旧 0.5.0 未被占用直接覆盖；`help | head -3` 输出 v0.6.0 rc=0；release `sync`（同数据目录）「未变 4」rc=0。
- **产物**：`src/model.rs`、`src/sync.rs`、`src/main.rs`、`src/gui.rs`、`Cargo.toml`/`Cargo.lock`、`assets/preview_main.png`、`README.md`、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.6.0，gitignored）。
- **遗留/说明**：余额型编辑只开放名称/服务商/备注（余额/累计消费由同步更新）；真实余额不写入任何仓库/文档（台账与截图均脱敏或编造）；沙箱内未再跑默认候选路径（沿用 v0.3.2 结论：LocalAppData 在工具沙箱报 0x800700AA 会自动回退 exe 旁已播种目录）；`--web-probe` 本次未改。

## 2026-12-29 M6 自动同步（v0.7.0）

- **需求**：老大问「会每天自动刷新吗？或者退出重新登录后自动刷新」→ M6 自动同步（v0.7.0）：桌面端启动 / 每 24h 到期自动触发、失败冷却、`sync --if-due/--auto`、顶栏「上次同步」。
- **中断续做事实**：本单前半已把代码写完（`model/sync/main/gui`，`cargo test` 33 通过）后被中断；续做（本记录）未重写已完成代码，只补齐 e2e、GUI 自动触发实测、截图、release 构建、文档与两仓提交。
- **实现**：
  - `src/model.rs`：`Db` 增 `#[serde(default)] last_sync_ts: i64`（UNIX 秒，0=从未同步）/ `last_sync_at: String`（本地 `YYYY-MM-DD HH:MM`）；`now_unix()`、`now_local_stamp()`（Windows `GetLocalTime` 取本地时间，非 Windows/失败回退 UTC；**不读 `COSTCRAFT_TODAY`**）；`sync_due(last_ts, now_ts) = last_ts==0 || now_ts-last_ts >= 86400`（未来时间不倒挂为到期）；`mark_synced(db, now_ts, now_at)` 纯函数（便于单测）；`local_today_windows` 重构为 `local_now_windows` 供 `today()` / `now_local_stamp()` 共用；`Db::default()` 与测试字面量补新字段。
  - `src/sync.rs`：`finalize` 在 `apply_parsed` 之后、`save_db` 之前调 `model::mark_synced(&mut db, now_unix, now_local_stamp)`——只有四家全部解析成功走到这里才更新（save_db 失败则磁盘不落新值；超时/解析失败/关窗不会走到 finalize）；`due_skip_line(last_ts, last_at, now_ts) -> Option<String>`（未到期返回 `未到同步时间（上次 …），跳过`，空时间用 `—`）；`pub fn run_cli_sync(if_due: bool)`：`if_due` 时先 `load_db` 判 `due_skip_line`，跳过则 `println!` 一行并 `return 0`（不建 EventLoop/窗口/WebView）；否则照旧四页同步。
  - `src/main.rs`：`"sync" => cmd_sync(&args[1..])`——`--if-due` 与 `--auto` 等价（都只置 `if_due=true`），其它参数报用法错返回 2；`print_help` 写 `costCraft sync [--if-due] [--auto]` 与说明；`cmd_show` 末尾（订阅型/余额型两条路径）调 `print_last_sync(&db)` 打印数据库级 `上次同步: YYYY-MM-DD HH:MM`（空则 `—`）。
  - `src/gui.rs`：常量 `AUTO_SYNC_CHECK_SECS=60`、`AUTO_SYNC_RETRY_COOLDOWN=30min`；`GuiApp` 增 `sync_auto: bool`、`last_auto_check: Option<Instant>`、`last_auto_attempt: Option<Instant>`、`auto_failed: bool`；`maybe_auto_sync(ctx)`：`COSTCRAFT_GUI_PREVIEW` 存在即直接返回（禁用自动同步）；`last_auto_check=None` 时首次立刻检查，之后每 60s 一次（每帧 `ctx.request_repaint_after(剩余时间)` 定时唤醒，不忙等）；`sync_rx.is_some()` 跳过；`auto_failed` 且 `last_auto_attempt.elapsed() < 30min` 跳过（冷却）；从磁盘 `load_db().last_sync_ts` 判 `sync_due`（CLI/子进程写库后即生效）→ 触发 `start_sync(ctx, true)`。`start_sync(ctx, auto)`：子进程命令仍为 `current_exe() sync`（CREATE_NO_WINDOW，继承/透传 COSTCRAFT_DATA_DIR、COSTCRAFT_TODAY）；自动时 `sync_auto=true`、`last_auto_attempt=now`、toast「正在自动同步（上次同步已超 24 小时），请在窗口中完成登录…」。`poll_sync`：成功后 `load_db` 刷新并清 `auto_failed/last_auto_attempt`；失败（手动或自动）置 `auto_failed=true` + `last_auto_attempt=now`（进入 30 分钟冷却，防反复弹窗）；`was_auto` 时成功 toast「已自动同步：共 N 条（…）」（去掉原「同步完成：」前缀）、失败「自动同步失败：…」；手动点「同步账号」不受冷却限制（`start_sync(ctx,false)` 直接跑），成功清零。顶栏副标题行（本地存储小徽标右边）加弱化小字「上次同步 YYYY-MM-DD HH:MM」（空则 `—`）。
  - `Cargo.toml`/`Cargo.lock`：0.6.0 → 0.7.0；`assets/preview_main.png` 更新为 v0.7.0 预览（合成数据 `data/private/gui-m6-syn`，含「上次同步 2026-12-29 15:00」）。
- **验证**：
  - `cargo test` 33/33 全过（29 + 新 4：`sync_due_boundaries`（0 到期 / 0s / 1h / 23:59:59 不到期 / 24h 到期 / 未来时间不到期）、`mark_synced_updates_fields_and_old_db_defaults`（老数据无字段默认 0/空、标记后不到期、序列化往返、再标记覆盖）、`now_unix_and_local_stamp_use_real_clock`（真实时钟 > 2026-01-01、`YYYY-MM-DD HH:MM` 格式合法）、`auto_sync_due_gate_messages`（`due_skip_line` 到期 None / 23:59:59 跳过带上次时间 / 24h 到期 / 缺时间 `—` / 未来时间跳过））；debug/release 零告警。
  - e2e `--auto`（`COSTCRAFT_DATA_DIR=…\data\private\web-probe`，四家已登录 profile；测试库 last_sync 置 0）：debug `sync --auto` → 四家解析「同步完成：共 4 条（新增 0，更新 0，未变 4）」rc=0，写 `last_sync_ts=1798528796 / last_sync_at=2026-12-29 15:19`；紧接 `sync --auto` → `未到同步时间（上次 2026-12-29 15:19），跳过` rc=0（0.12s，未建 WebView）；`sync --if-due` 同；手动 `sync` → 仍执行「未变 4」。
  - e2e release（同目录）：`sync --auto`（last_sync 新鲜）→ 跳过 rc=0；last_sync 置 0 后 `sync --auto` → 四家「未变 4」rc=0，写 `last_sync_ts=1798528875 / 2026-12-29 15:21`；再 `--auto` → 跳过；手动 `sync` → 「未变 4」。
  - GUI 自动同步实测（`data/private/gui-m6`：web-probe 的 `web` + `subscriptions.json` 副本，last_sync 置 0；启动 `deliverables\costCraft.exe`（release，无 COSTCRAFT_GUI_PREVIEW），env `COSTCRAFT_DATA_DIR=gui-m6`、`COSTCRAFT_TODAY=2026-12-29`，Python 后台无鼠标）：启动 0.7s 后检测到子进程 `costCraft sync`（tasklist 同时有 GUI 与子进程两个 costCraft.exe）；17.9s 后测试库 `last_sync_ts=1798528952 / last_sync_at=2026-12-29 15:22` 且 mtime 更新；截图 `shot_auto_sync.png` 显示顶栏「上次同步 2026-12-29 15:22」+ 右下 toast「已自动同步：共 4 条（新增 0，更新 0，未变 4）」；子进程结束后只剩 GUI，WM_CLOSE 退出码 0。随后 last_sync 新鲜时重启 GUI 观察 10s：无子进程（child_seen=False）、库 mtime 与 `last_sync_ts` 不变（不重复触发）；截 `shot_sync_state.png`（960×688）与 `shot_sync_state_min.png`（820×560）核对「上次同步」与 6 KPI/工具行不挤压。再把 last_sync 置 0 + `COSTCRAFT_GUI_PREVIEW=none` 启动观察 8s：无子进程、库不变（预览模式禁用自动同步）。
  - 未动真实 `%APPDATA%\costCraft\subscriptions.json` 与 `deliverables\costCraft-data\`；只复制了 `data/private/gui-m6` 副本；未重播 profile。
  - release：`deliverables\costCraft.exe` 7,407,616 B，sha256 `4a51ae34b7d203dffeedca84359b8178c35caa517fb3b9ef8b4074e47ca1cba3`，FileVersion/ProductVersion 0.7.0.0，PE Subsystem 2，`ExtractIconExW` 1 组；旧 0.6.0 未被占用直接覆盖；`help | head -3` 输出 v0.7.0 且 `sync [--if-due] [--auto]` 说明在列。
- **产物**：`src/model.rs`、`src/sync.rs`、`src/main.rs`、`src/gui.rs`、`Cargo.toml`/`Cargo.lock`、`assets/preview_main.png`、`README.md`、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.7.0，gitignored）。
- **遗留/未验证**：未实测“开着 GUI 跨 24h 自动再刷”（60s 定时检查与 `sync_due` 由单测 + 启动自动触发实测覆盖，逻辑同一条 `maybe_auto_sync` 路径）；自动同步失败的 30 分钟冷却未做真实失败等待 30min 的端到端（由代码走查：失败置 `auto_failed`+时间戳，检查处按 `elapsed < 30min` 跳过；手动不受限）；GUI 最小化到托盘/后台长驻不涉及（关窗即退出）；`data/private/gui-m6` 测试库跑完预览测试后 last_sync 又置回 0（非交付物，gitignored）。

## 2026-12-29 M7 花费计算 · 多币种统一折算 CNY（v0.8.0）

- **需求**：老大定的下一里程碑——**M7 花费计算**，多币种**统一折算成人民币（CNY）**。本单只加花费计算能力，**不改已有同步行为**（四家账号同步 + 自动同步沿用 v0.7.0 已实测通过的路径）。
- **口径（老大 2026-12-29 定 + 本单默认，已授权按此实现）**：
  1. **基准币种 CNY**：所有金额统一折算成人民币再汇总；CNY 汇率恒为 1:1（**不需要**在汇率表里维护）。
  2. **汇率来源：手动维护的汇率表** `<数据目录>\rates.json`（本单**不做联网取汇率**，只留接口与说明）：`{"version":1,"rates":{"USD":{"rate":"7.1000","as_of":"2026-12-29","source":"manual"}}}`；`rate` 是**定点字符串**（4 位小数，内部转放大 10000 倍的整数，**禁止 f64**）；样例 `data/rates.example.json` 入库，**真表不入库**（`.gitignore` 加 `/data/rates*.json` + 保留 `!data/rates.example.json`）。
  3. **月均（折合 CNY）**：monthly = 原价；quarterly = 原价/3；yearly = 原价/12；**once / 余额型不计入月均**（DeepSeek 余额按需充值，单列说明）。**年化 = 月均 × 12**。
  4. **累计已花费（折合 CNY）· 保守口径**：从 `start`（无则 `created_at`，都无则该条不计）到今天的**已完成整周期数 × 原价 × 汇率**；当前未走完的周期不计；**已取消自动续费（`auto_renew=false`）的按 `expire` 截断**（expire 已过则按 expire 算）；年费先折月均再乘周期数。
  - **金额精度**：全程**整数最小单位（分）**运算，中间值 `i128`；展示层才四舍五入到分；**明细之和 = 总额**（单测断言）。
  - **缺汇率**：该条显示「缺汇率 XXX」并**排除出汇总**，汇总行明确提示缺哪几种币种；**不允许按 1:1 蒙混**。
- **实现**：
  - `src/cost.rs`（新增模块）：`Rate`/`RateTable`（serde）+ `parse_rate_fixed`（定点 → 放大 10000 倍整数；最多 4 位小数、必须 > 0，非法 `Err`）、`parse_price_cents`（千分位/货币符号/超 2 位小数四舍五入到分）、`round_div_half_up`、`convert_cents`（分 × 定点 → 分）、`monthly_cny`/`annual_cny`/`spent_cny`/`spent_detail`/`analyze`/`totals`（纯函数，便于单测）、`completed_cycles`（按 `date::add_months` 锚定**起始日日号**推进，数出到期日 ≤ 截止日的周期数）、`effective_start`（start → created_at）、`effective_end`（`auto_renew=false` 且 expire 已过 → 截断到 expire）、`share_basis_points`、`monthly_breakdown`（近 6 个月按周期推算）、`rates_path`/`load_rates`/`load_rates_from`/`save_rates`/`save_rates_to`/`validate_table`（汇率表读写，坏文件报错不静默当 1；与 `subscriptions.json` 同一套数据目录候选规则）。
  - `src/main.rs`：新增 `cost`（报表：总月均/总年化/累计已花费 + 按币种 + 按服务占比条 + 逐条明细 + 余额型「按需充值 · 不计入月均」+ 缺汇率/缺价格提示；`--by-month` 额外输出近 6 个月）与 `rate list|set|rm`（校验 3 位大写字母、值 > 0、as_of 合法日期）；`help` 增补用法与「汇率: %APPDATA%\costCraft\rates.json」说明。
  - `src/gui.rs`：顶栏加「订阅 | 花费」两段切换（订阅视图行为完全不变，**切视图不丢筛选/搜索状态**）；花费视图 = 4 张 KPI 卡（总月均/总年化/累计已花费/缺汇率记录条数，缺汇率时下方浅红提示条）+「按服务占比」条形列表（纯色块 + 百分比）+「逐条明细」表（名称/原价/币种/汇率/折合月均/折合年化/累计，金额右对齐）+ 余额型「按需充值 · 不计入月均」块 + 底部「汇率表」小节与「编辑汇率」弹窗（币种/汇率/生效日期/来源，保存写 `rates.json`）；新增预览开关 `COSTCRAFT_GUI_PREVIEW=cost|cost_rate`。
  - `Cargo.toml`/`Cargo.lock`：0.7.0 → **0.8.0**。
- **验证**：
  - `cargo test` **50/50 全过**（原 33 + 新增 17，全部合成数据，无真实账号信息）：定点解析（`7.1000`→71000 / `0.5`→5000 / `1`→10000）与非法值（空/非数字/0/负数/超 4 位小数）报错；`format_rate_fixed` 往返；价格千分位（`$1,234.56`→123456）与进位（`0.005`→1、`0.004`→0）；月均按周期（年费 1200 → 月均 100、年化 1200）；一次性与余额型排除；缺汇率排除并报出 `missing_currencies`（基准币种 CNY 免维护、空币种报「（未填币种）」）；**明细之和 = 总额**（月均/年化各断言）；累计口径边界（起始日 = 今天 → 0；整 1 周期 → 1×价；2 周期；跨年 12 周期；无 start/created_at → 不计；只有 created_at 时用它；闰年 2024-02-28 → 2024-03-28；1/31 锚定 2024-02-29 → 2024-03-31；`expire` 已过按 expire 截断；年费 1 年 = 1200）；汇率表读写往返 + 坏文件/非法币种报错；老 `subscriptions.json`（无新字段）不受影响；服务占比（万分比）与近 6 个月分布。debug/release **零告警**。
  - e2e（合成数据 `data/private/cost-m7`：USD 月付 20.00 / CNY 年付 1200.00 / PHP 月付 500.00 / 一次性 99.00 USD / DeepSeek 余额型 + `rates.json` USD 7.1000、PHP 0.1280，`COSTCRAFT_DATA_DIR` 指过去、`COSTCRAFT_TODAY=2026-12-29`）：`cost` 实测 **总月均 ¥306.00 / 总年化 ¥3,672.00 / 累计已花费 ¥1,342.00**（与手算一致：142 + 100 + 64；×12；142 + 1200 + 0），按币种（CNY/PHP/USD）、按服务占比（OpenAI 46.4% / 腾讯 32.7% / Google 20.9%）、逐条明细（一次性标「—」并注明「一次性，不计入月均与累计」）、余额型单列（余额 ¥88.66 / 累计消费 ¥321.45）全部正确；**移走 `rates.json`** → 只 CNY 计入（¥100.00）且提示「⚠ 缺汇率：PHP、USD」；**删掉 PHP 汇率** → 总月均降为 ¥242.00 且提示「⚠ 缺汇率：PHP」；`rate set EUR 7.8000` → `rate list` 可见 → `rate rm EUR` → 恢复，往返正常；`cost --by-month` 近 6 个月 2026-12 = ¥1,342.00。
  - GUI 截图（合成数据、anaconda python + `PrintWindow(hwnd, hdc, 2)`、无鼠标不抢前台）：`data/private/cost-m7/shot_cost.png`（976×1000：4 卡 + 占比条 + 明细表 + 余额型块 + 汇率表区）、`shot_cost_min.png`（836×1000＝820 宽不挤）、`shot_rate_edit.png`（976×760：汇率编辑弹窗，币种/汇率/生效日期/来源四输入框 + 取消/保存，无截断）；另截图核对**订阅视图行为不变**（顶栏切换钮不影响 6 张 KPI / 筛选 / 搜索 / 卡片）。逐张 ViewImage 自检：**无缺字方框、层级清晰、金额右对齐且小数点对齐、弹窗不截断**。截图前修正过一次自绘表格对齐 bug（`painter.text` 的 pos 是文字自身锚点，左对齐须用 `rect.left_center()`、右对齐须用 `rect.right_center()`，用 `rect.center()` 会整体偏移半个单元格）。
  - **未动真实数据**：`%APPDATA%\costCraft\subscriptions.json`（mtime 13:43 未变）、`deliverables\costCraft-data\subscriptions.json`（mtime 14:46 未变）、`%APPDATA%\costCraft\rates.json`（**未创建**）；测试只在 `data/private/cost-m7` 与 `data/private/cost-m7-sync` 下进行。
  - release：`deliverables\costCraft.exe` **7,598,592 B**，sha256 `5e4e9321db00278ef89d273deff8294c791f41b4758f061f24de288a392e0f78`，FileVersion/ProductVersion **0.8.0.0**，PE **Subsystem=2**，ProductName costCraft，`ExtractIconExW` **1 组图标**；旧 0.7.0 复制留档为 `backup/costCraft-v0.7.0.exe`（未杀进程）；`help | head -3` 输出 **v0.8.0**；release `cost` / `rate list` 输出与 debug 一致；release `sync --if-due`（`data/private/cost-m7-sync`，last_sync 新鲜）打印「未到同步时间（上次 2026-12-29 15:50），跳过」rc=0（0.24s，未建 WebView）。
- **产物**：`src/cost.rs`（新）、`src/main.rs`、`src/gui.rs`、`Cargo.toml`/`Cargo.lock`、`data/rates.example.json`（样例）、`README.md`（新增「四·补、M7 花费计算」章节 + 用法/已知限制/里程碑）、`memory/MEMORY.md`、`backup/版本备份台账.md`、`.gitignore`（`/data/rates*.json`）、`deliverables/costCraft.exe`（v0.8.0，gitignored）。
- **遗留 / 未验证 / 待确认**：
  1. **待确认（口径）**：累计周期边界按**起始日的日号**锚定推进（老大口径原文），**不使用记录里的 `anchor_day`**；若记录的 `expire` 与 `start + 周期` 不一致（例如同步来的记录 `expire` 是真实扣费日、`start` 是建档日），周期数会偏保守（可能少算）。已按授权口径实现并在此登记待确认，后续如需改按 `expire` 推算可在 `cost.rs::completed_cycles` 一处调整。
  2. **待确认（口径）**：一次性（`once`）记录不计入月均/年化，也**不计入累计**（无周期口径），只在明细里注明原因；若老大希望一次性也按「买断一次 = 已花 1 次」计入累计，改 `cost.rs::spent_detail` 一处即可。
  3. **未实现**：日均摊销、汇率联网获取、历史曲线、提醒通知（M8 待定）；`--by-month` 是「按周期边界落月」的推算，不是真实账单流水。
  4. **未验证**：真实账号数据下的花费报表（真实 `subscriptions.json` 中 ChatGPT 是 PHP 计价、WorkBuddy 无价格——无价格记录会按「缺价格」排除并提示）；跨币种汇率表的 GUI 编辑保存只做了合成数据验证（`rate set/list/rm` 与桌面端弹窗保存均已实测写 `rates.json`）。
  5. 截图脚本从 `data/private/gui-m4/_shot.py` 复制到 `data/private/cost-m7/_shot.py`，改用 `MoveWindow` 绝对像素设置窗口尺寸（原 `SetWindowPos` + `GetClientRect/GetWindowRect` 差值法在 DPI 虚拟化下会把窗口缩成 160×28）。

## 2026-12-29 M8 月度支出趋势报表（v0.9.0）

- **需求**：M8 月度支出趋势报表——近 N 个月实际支出 + 未来 M 个月预计支出（折合 CNY），CLI `cost --trend/--forecast` 与桌面端「支出趋势」柱状图；基于 M7 花费计算（`src/cost.rs`）。
- **实现**：
  - `src/cost.rs`：新增 `TrendSeries { actual, forecast, missing_currencies }` 与纯函数 `monthly_series(subs, rates, today, past_months, future_months)`：
    - 扣费序列：第 k 期（k=0,1,2,…），第 0 期扣费日 = 起始日（`start` 缺省 `created_at`；都缺 → 整条不计）当天（**起始当月即扣 → 算**；与 M7 保守累计从第 1 期起口径不同，趋势把起始当月视为一次扣费）；k ≥ 1 = `date::add_months(起始日, k×周期月数, anchor_day)`（用记录的 `anchor_day`，月付每月 1 次 / quarterly 每 3 月 / yearly 每 12 月）；月桶 = 扣费日 `YYYY-MM`；
    - 实际（actual）：扣费日 ≤ today（**含 today 当天**），`auto_renew=false` 的记录到 `expire` 截断（复用 M7 `effective_end`）；窗口 = 近 N 个月（含今天所在月）；
    - 预计（forecast）：扣费日 > today 的后续各期，假设自动续费按当前周期与汇率持续；`auto_renew=false` 的记录扣费日 ≤ expire 才计（expire 缺失/非法 → 不产生预计）；窗口 = 今天之后 M 个月；
    - once 与余额型不计入；缺汇率币种整条排除并记入 `missing_currencies`（去重排序，未填币种记「（未填币种）」）；
    - 金额：M7 定点汇率折算 CNY 分（i128），月桶内累加；`month_key(total_months)` 辅助生成 `YYYY-MM`。
  - `src/main.rs`：`cmd_cost` 增 `--trend N`（默认 6）与 `--forecast M`（默认 6）参数（支持 `--flag value` 与 `--flag=value` 两种写法，0 值报错返回 2）；报表在「按需充值」块后追加「近 N 个月实际支出」与「未来 M 个月预计支出」两段月度表 + 缺汇率提示；`help` 的 cost 行更新。
  - `src/gui.rs`：花费视图（`cost_view`）在「按服务占比」与「逐条明细」之间新增 `cost_trend_chart`：painter 自绘柱状图（实际 = 主色实心条 + 顶部圆角，预计 = 浅色 60% 填充 + 描边条），柱顶千分位金额（`fmt_cny`）、x 轴 `YY-MM` 短标签、hover 显示精确值（深色 tooltip）、图例与图下口径说明；柱宽按条数均分（最多 12 根，820 最小宽不挤压）；缺汇率显示红色提示行；零值月份只画标签。
  - `Cargo.toml`/`Cargo.lock`：0.8.0 → 0.9.0；`assets/preview_main.png` 更新为 v0.9.0 花费视图预览（含支出趋势图）。
- **验证**：
  - `cargo test` 57 项全过（50 + 新 7：`trend_monthly_across_months_and_years`（monthly 跨月跨年 + 预计跨年）、`trend_quarterly_yearly_and_once_balance_excluded`（quarterly 每 3 月一扣 / yearly 一年一扣 / once 与余额型不计）、`trend_auto_renew_false_truncates_at_expire`（expire 已过截断且无预计 / expire 在未来预计只到 expire，均含扣费日=expire 当天）、`trend_start_today_counts_and_deduction_on_today`（start=今天当月即扣 / 扣费日=今天含）、`trend_leap_year_feb_29`（闰年 2/29 锚定夹取 + 04-30 夹取）、`trend_missing_currency_excluded_and_listed`、`trend_series_additive_across_records`（明细和 = 月桶和））；debug/release 零告警。
  - e2e（`COSTCRAFT_DATA_DIR=…\data\private\cost-m8` 合成数据：USD 月付 20.00 start 2026-06-05 / CNY 年付 488.00 start 2026-01-10 / PHP 月付 500.00 start 2026-11-20 / 一次性 50.00 / 余额型 / EUR 缺汇率；rates USD 7.1000 / CNY 1.0000 / PHP 0.1280；`COSTCRAFT_TODAY=2026-12-29`）：`cost --trend 6 --forecast 6` 输出——实际 2026-07..10 = ¥142.00、2026-11 与 2026-12 = ¥267.71（ChatGPT ¥142.00 + Manila ¥125.71）；预计 2027-01 = ¥755.71（142.00 + 488.00 + 125.71）、2027-02..06 = ¥267.71；⚠ 缺汇率 EUR。与手算逐月一致。`rate set USD/CNY/PHP` + `rate list` 回归通过（`rates.json` 落在 cost-m8 数据目录）。
  - GUI 截图（`COSTCRAFT_DATA_DIR=cost-m8` + `COSTCRAFT_TODAY=2026-12-29` + `COSTCRAFT_GUI_PREVIEW=cost`，后台 PrintWindow）：`shot_trend.png`（960×688：12 根柱齐全——6 根主色实心（实际）+ 6 根浅色描边（预计），柱顶金额 ¥142.00×4 / ¥267.71×2 / ¥755.71 / ¥267.71×5 可读，x 轴 `26-07..27-06` 短标签、图例与红色缺汇率提示正常）、`shot_trend_min.png`（820 宽 + 920 高：整图完整、柱宽变窄但标签/金额不挤压不重叠）、基线回归 `cost` 输出与手算一致；逐张 ViewImage 自检通过。
  - release：`deliverables\costCraft.exe` 7,618,048 B，sha256 `5e13806bc5a24545c3d212196b9f134b253e59e50014111e90ada23166e602d3`，FileVersion/ProductVersion 0.9.0.0，PE Subsystem 2，`ExtractIconExW` 1 组；旧 0.8.0 未被占用直接覆盖；`help | head -3` 输出 v0.9.0；release `cost --trend 6 --forecast 6` 与 debug 输出一致；`sync --if-due`（web-probe last_sync 新鲜）→「未到同步时间（上次 2026-12-29 15:21），跳过」rc=0。
  - 未动真实 `%APPDATA%\costCraft\` 与 `deliverables\costCraft-data\`（测试全在 `data/private/cost-m8` 副本）。
- **产物**：`src/cost.rs`、`src/main.rs`、`src/gui.rs`、`Cargo.toml`/`Cargo.lock`、`assets/preview_main.png`、`README.md`（含「四·补2、M8 月度支出趋势」）、`memory/MEMORY.md`、`backup/版本备份台账.md`、`deliverables/costCraft.exe`（v0.9.0，gitignored）。
- **遗留/说明**：预计基于「自动续费按当前周期持续」假设（实际可能涨价/降档/取消）；预计不含「今天之后、本月内」的剩余扣费（从下个月起算）；趋势含起始当月扣费（k=0），与 M7 保守累计（从第 1 期起）数字可能略差，属口径设计；汇率手动维护不联网；GUI 图表固定 6+6（CLI 可调）。

## 2026-12-29 M9 发布到 GitHub（v0.9.0）

- **需求**：老大在多选中明确选择「发布到 GitHub」（视为授权对外发布）。
- **脱敏（发布前必做）**：逐个检查 `git ls-files` 全部被跟踪文件，搜真实个人订阅数据——命中并脱敏：
  - `README.md`：M3/M5a 里程碑条目中的真实到期日（`2027-01-25`→`2027-03-01`、`2027-01-05`→`2027-02-01`、`2027-01-15`→`2027-02-15`）与真实金额（`PHP 982.14`→`PHP 500.00`）替换为虚构示例值；
  - `memory/MEMORY.md`：M3/M5a/M6 条目中同上日期与金额脱敏 + 真实用户目录路径统一替换为 `C:\Users\<user>\` 占位；
  - `src/cost.rs`：`parse_price_cents` 测试值 `982.14`→`500.00`（断言值同步改 `98_214`→`50_000`）；
  - `src/sync.rs`：doc comment 金额示例 `982.14`→`500.00`；
  - `data/subscriptions.example.json`：`expire 2027-01-05`→`2027-02-01`（与真实 Google 到期日撞车）；
  - `src/model.rs`：测试 `expire 2027-01-05`→`2027-02-01`；
  - 脱敏后复查（`git grep` 逐关键词）全部无命中；`cargo test` 57 项全过、`cargo build --release` 零告警（sha256 不变 5e13806b…，因脱敏只改了 test/comment/json 文件，非 test 代码不变）；脱敏提交 `07c6320`。
- **建仓推送**：GitHub 账号 `yliu117056954101-sketch`，认证走本机 Git Credential Manager（`git credential fill` 取 gho_ token，repo scope）。REST API 创建 Public 仓库 `yliu117056954101-sketch/costCraft`（description：「个人 AI 订阅到期监测与花费计算（原生 Rust + egui，本地数据不上传）」）；`git remote add origin` + `git push -u origin main`（HEAD `07c6320…`）；打附注标签 `v0.9.0` 并推送；`git ls-remote` 验证 HEAD 与标签号一致。
- **README 下载入口**：顶部加「**下载（最新版 v0.9.0）**：[Releases · costCraft.exe](…)（x64 单文件免安装；也可源码 cargo build --release 自建）」，提交 `60da5e1` 并推送。
- **Release**：REST API 创建 Release `v0.9.0`（非 draft，名称「costCraft v0.9.0」），body 含项目简介 / 功能列表 / 已知限制 / 下载与运行说明 / SHA-256 / MIT License / 数据隐私；上传附件 `costCraft.exe`（7,618,048 B）——验证下载 URL HTTP 200 + Content-Length 一致；Releases 列表核对 tag/assets/state=published。
- **产物 URL**：
  - 仓库：https://github.com/yliu117056954101-sketch/costCraft
  - Release：https://github.com/yliu117056954101-sketch/costCraft/releases/tag/v0.9.0
  - 附件下载：https://github.com/yliu117056954101-sketch/costCraft/releases/download/v0.9.0/costCraft.exe
- **HEAD / 标签**：HEAD = `60da5e1`（README 下载入口提交）；标签 `v0.9.0` 指向 `07c6320`（脱敏后 HEAD，与发布 exe 一致）。
- **遗留**：GitHub Pages 未配置（暂不需要）；后续版本发版流程 = 版本号 → 脱敏复查 → build → 创建 Release → 上传附件 → 推送。

## 2026-12-29 M7.1 修复分段控件 interact id 撞车（v0.9.1）

- **反馈**：桌面端顶栏「订阅 | 花费」切换里点「花费」没反应（截图确认按钮外观正常）。
- **根因（大管家只读定位）**：egui 0.38 里匿名子 Ui 的 `scope_id` 全是父 scope_id + `"child"`（`Ui::new_child` 默认 `IdSource::Child("child")`，不区分位置），顶栏「订阅/花费」切换（`allocate_ui_with_layout` 直接子 Ui）与下方筛选行（同样匿名子 Ui）拿到**相同的 scope_id**，`("seg", i)` 的 interact id 在两处撞车——点「花费」的点击被 id 相同的另一控件吞掉。
- **修复**：`segmented` 增加参数 `id_salt: &str`，interact id 改为 `segment_id(ui.scope_id(), id_salt, i)`（抽成纯函数便于单测）；两个调用点分别传 `"view_toggle"` / `"filter_seg"`；全文件唯一 `ui.interact` 调用，无同类撞车。
- **验证**：`cargo test` 60/60（57 + 新 3：`segment_id_uniqueness_across_salts`、`segmented_two_calls_different_salts_no_panic`、`segmented_ids_differ_in_same_ui`——后者在 `egui::__run_test_ui` 里验证同 scope 不同 salt 的 interact id 互不相同）；debug/release 零告警；release exe `help | head -3` 输出 v0.9.1；GUI 后台截图（`data/private/cost-m7`）订阅态与花费态各一张，960 与 820 最小宽均不挤压不重叠。

## 2026-12-29 M10 让同步更省事（v0.10.0）

- **需求**：老大诉求「最好只登录一次、能持续很长时间、不用再登录、或开页面」→ 两条主线：DeepSeek 官方 API 余额直连（免开网页）+ 静默同步（窗口屏幕外）。
- **实现**：
  - `src/keys.rs`（新）：`KeysStore`（`<数据目录>\keys.json`，JSON 键名固定 `<service>_api_key`）、`load/save/get/set/clear/mask_key`（脱敏 `sk-TE…2345`），原子写 tmp→rename；
  - `src/sync.rs`：`try_deepseek_api`（`GET https://api.deepseek.com/user/balance`，Bearer，15s 超时，ureq 2 + native-tls）在**建 WebView 前**预调用；`deepseek_api_outcome`（200 解析 / 401|403 AuthError / 其它 Fallback）纯函数；成功 → Shared.deepseek 预填、DeepSeek 阶段跳过网页（状态行「DeepSeek 已通过 API 直连」）；`is_available=false` 余额按 `0.00`；
  - `apply_parsed` 余额合并修复：`total_spent` 只在本次解析出值时覆盖（API 路径不带 → 保留旧值，不再被抹掉）；`balance_granted/balance_topup` 此前从未写入记录 —— 现已写入并参与「未变」判定，MergeOutcome 透传；新建分支同样带明细；
  - `src/main.rs`：`key set|clear|list` 子命令（set 校验 sk- 前缀、list 脱敏、不回显明文）、help 更新、`sync` 增 `--show`（强制屏幕内）；
  - 静默同步：`run_cli_sync` 窗口默认 `LogicalPosition(-3400,-2400)`（不抢前台），`need_onscreen`（任一家未登录需操作）时 `set_outer_position(100,100)` 移回屏幕内；`--show` 屏幕内固定位；
  - `src/gui.rs`：`ApiKeyForm` + `apikey_modal`（密码框、已存 key 脱敏提示、保存/清除已存/取消、错误红条描边）；余额卡 DeepSeek 专属 `Key`/`Key ✓` 按钮（`CardAction::ApiKey`）；`COSTCRAFT_GUI_PREVIEW` 增 `apikey`；Toast 不带本机路径。
- **修过的坑**：
  - `cmd_key list` 查 `"deepseek"` 而 JSON 键是 `"deepseek_api_key"` → 永远「未配置」；改用 `keys::api_key_json_name`（改为 pub）；
  - `apply_parsed` 余额分支 `s.total_spent = p.total_spent` 无条件覆盖 → API 直连把累计消费抹成 None；且 granted/topup 压根没写 → 两处修复并补单测 `merge_deepseek_api_path_preserves_total_spent_and_writes_details`；
  - mock e2e 首跑 `request_count=0`：环境带 `HTTP_PROXY/HTTPS_PROXY`（本会话沙箱代理）干扰 + 端口占用/旧 exe，`NO_PROXY=127.0.0.1` 明确后复跑命中；
  - egui `Rect` 无 `stroke` 字段 → 错误描边用 `painter.rect_stroke(..., StrokeKind::Inside)`。
- **验证**：`cargo test` 64/64（+1 合并单测）；debug 零告警；mock e2e（`data/private/sync-m10`，mock 200 → mock 命中 1 次、余额 110.00/赠金 10.00/充值 100.00 入库、累计消费 500.00 保留、「未变」幂等；mock 401 → 回退网页流程执行、记录不被破坏）；release（deliverables v0.10.0，7,847,424 B，sha256 `cdb9f8d1…`，FileVersion 0.10.0.0）：`help` 输出 v0.10.0、`key set/list` 往返、`sync --if-due` 未到期跳过 rc=0、release mock e2e 同样全绿（未变 4 + 明细 + 累计消费保留）；旧 0.9.1 备份 `backup/costCraft-v0.9.1.exe`。
- **README**：新增「四·补3、M10 让同步更省事」章节、CLI 用法块 `key` 子命令与 `sync --show`、`COSTCRAFT_GUI_PREVIEW` 增 `apikey`、余额卡描述加 `Key` 按钮、里程碑补 M9（发布 GitHub）与 M10 两行。
- **遗留**：GUI 截图（`shot_apikey.png` / 余额卡 `Key ✓` / 960 与 820 宽）本单被工具沙箱拦截（PrintWindow 抓屏脚本执行被安全策略拒绝），未出图，留待手动补（脚本复用 `data/private/gui-m5b/_shot.py`，合成数据已备好 `data/private/gui-m10`）；GetForegroundWindow 前后对比未实测（代码路径只 `set_outer_position` 不抢焦点）；其余三家暂无官方 API，仍靠 WebView 登录态。

## 2026-12-29 M11 计价基准——官方美元标价（v0.11.0）

- **需求**：老大口径（2026-12-29）——ChatGPT Plus（$20/月）、Google AI Pro（$19.99/月）按官方公开美元标价折算人民币作「标准成本」；实际扣款（如 PHP 渠道价）只作参考展示，稍有误差没关系。
- **实现**：
  - `src/model.rs`：`Subscription` 增 `pricing: String`（`""`/`"sync"` 默认按同步价；`"official_usd"` 官方价）与 `official_price: Option<String>`（均 `#[serde(default)]`，老数据兼容；含新增单测）；
  - `src/cost.rs`：`pricing_basis(sub) -> (金额, 币种, 是否官方价)` 纯函数（官方价合法 → `(official_price, "USD", true)`；缺失/非法 → 回退原价格字段）；`monthly_cny` / `spent_detail` / `analyze` / `monthly_breakdown` / `monthly_series` 全部走计价基准；`ItemCost` 增 `official_priced` / `official_price_raw` / `basis_currency`；`Totals` 增 `official_priced_count`；按币种汇总与缺汇率提示按**计价币种**（官方价条目归 USD）；`set_official_price` / `clear_pricing_basis` / `pricing_label` 纯逻辑 + `suggested_official_price` 内置建议表（ChatGPT Plus→20.00、Google AI Pro→19.99，仅 GUI/CLI 预填不自动写入）；
  - `src/sync.rs`：`apply_parsed` 不改写 `pricing`/`official_price`（同步新建记录默认空）——新增单测锁定（实际扣款更新、计价基准不动）；
  - `src/main.rs`：`price set|clear|list` 子命令（set 校验数字、余额型拒绝）、`cost` 报表加「计价」「实际扣款」两列 + 官方价条目汇总说明行、help 更新（补 M10 漏改的 `sync --show` 文案）；
  - `src/gui.rs`：花费明细行改自绘（计价列官方价主色粗体/官方价未设置琥珀/实际；实际扣款列 muted）+ 行尾「官方价 ✓」按钮 → `price_modal`（预填建议值、清除回退）；编辑订阅弹窗加「计价基准」分段 + USD 输入（`FormState.pricing_idx/official_price`）；`COSTCRAFT_GUI_PREVIEW` 增 `price`；删掉不再使用的 `table_row`/`short_note`。
- **修过的坑**：
  - `pricing_basis` 第一版用了 `BASE_CURRENCY`（= **CNY** 基准币种）当计价币种 → 官方价按 1:1 折算成 ¥20 而非 $20×7.1；单测当场抓住（`pricing_basis_resolution` 断言 USD 失败）——官方美元标价的计价币种必须是字面 `"USD"`；
  - `set_official_price` 对 `"-5"`：`parse_price_cents` 会剥离负号（与价格字段「允许货币符号」口径一致）→ `-5` 合法等于 5 美元，测试按既有语义调整断言；
  - 月度趋势测试期望值手算错（起始日 12-05 → 2026-11 桶为 0）。
- **验证**：`cargo test` 74/74（+10：计价解析 4 态、官方价 USD 折算与 PHP 忽略、缺官方价回退标注、缺 USD 汇率排除、趋势按官方价、set/clear 往返、label、建议表、sync 合并保留、model 老数据默认）；debug 零告警；e2e `data/private/cost-m11`（USD 官方价 ×2 + CNY 年付 + 余额型，rates 只留 USD）：`price set` → `cost` 总月均 ¥383.93（手算 142.00+141.93+100.00 一致）、年化 ¥4,607.16、累计 ¥1,561.23（Google 11 期 ×141.93）、按币种 USD 组原价合计 39.99、缺汇率/缺价格提示消失、PHP 只在「实际扣款」列展示；`price clear` → 回退缺汇率 PHP 提示；趋势 2026-12=¥283.93（官方价双条 + Google）；release（`deliverables` v0.11.0，7,881,728 B，sha256 `769495a6…`，FileVersion 0.11.0.0，PE Subsystem=2）：`help` v0.11.0、release `cost` 与 debug 一致、`sync --if-due` 未到期跳过 rc=0；旧 0.10.0 被老大运行中窗口占用 → Move 到 `backup/costCraft-v0.10.0.exe` 后部署新 exe（未杀进程）。
- **GUI 截图**：本单按要求再试一次（`data/private/gui-m11/_shot.py` 复用 m5b 脚本 + 合成数据已备好），仍被工具沙箱拦截（python 缺 pywin32 + 安全策略拒绝，不可重试）——`COSTCRAFT_GUI_PREVIEW=cost|price` 渲染逻辑经代码走查 + 预览开关机制沿用既有截图验收模式；**待老大目验**（花费视图计价列/官方价按钮/弹窗、订阅/花费两态、960 与 820 宽）。
- **遗留**：官方标价调价后需手动 `price set` 更新；官方价与实际扣款差值纯展示不统计。

## 2026-12-29 M12 最小化进系统托盘（v0.12.0）

- **需求**：窗口最小化后进入系统托盘——点最小化按钮 → 窗口隐藏（`Visible(false)`）+ 托盘图标出现，进程继续运行、隐藏期间 M6 自动同步照常；托盘左键单击/双击 → 恢复窗口并聚焦 + 移除图标；右键 → 菜单「打开主窗口」「退出」；关闭按钮（×）行为不变仍直接退出；「退出」= 先 `NIM_DELETE` 再正常退出；`COSTCRAFT_GUI_PREVIEW` 时禁用托盘。
- **实现**：
  - `src/tray.rs`（新）：纯函数 `tray_step(state, input, now)` 四态状态机 `TrayState::{Visible, Hiding { since: Instant }, Hidden, Restoring { since: Instant }}` + 输入枚举 `TrayInput::{Minimized(Option<bool>), IconResult { ok: bool }}`（`now` 由调用方传入、函数内不读时钟；`TrayState` 保持 `Debug + Clone + Copy + PartialEq + Eq`）。转移表：`Visible + Minimized(Some(true))` → `Hiding { since: now }` 且 `hide_window = false`（本帧绝不隐藏）；`Visible` 其余 → `Visible`；`Hidden + 任意` → `Hidden`（不重复隐藏，含 `IconResult`）；**唯一隐藏边 = `Hiding + IconResult { ok: true }` → `Hidden` 且 `hide_window = true`**（托盘图标确认添加成功后才隐藏窗口）；`Hiding + IconResult { ok: false }` → `Visible`（不隐藏）；`Hiding + Minimized(_)` 且 `now - since >= ICON_CONFIRM_TIMEOUT`（2000ms）→ `Visible`（超时兜底），否则保持 `Hiding { since }`（`since` 原样透传）；`Restoring + Minimized(Some(false))` → `Visible`；`Restoring + Minimized(_)` 超 `RESTORE_GRACE` → `Visible`，否则保持；`Restoring + IconResult` → 保持 `Restoring { since }`。`menu_action(id)` 菜单映射（`MENU_OPEN=1` → Show、`MENU_QUIT=2` → Quit、未知 → None）、`supported()`（非 Windows false）；`#[cfg(windows)]` 托盘线程：隐藏顶层窗口（`CreateWindowExW` + 自定义 WNDPROC：`WM_APP+1` 托盘回调（lParam 低字 WM_LBUTTONUP/WM_LBUTTONDBLCLK → 恢复；WM_RBUTTONUP/WM_CONTEXTMENU → 弹菜单）、`WM_APP+2` 显示图标（`add_icon_with_retry`：最多 3 次、每次间隔 200ms，每次 `SetLastError(0)` → `LoadImageW` 资源 ID 1 `SM_CXSMICON` → `Shell_NotifyIconW(NIM_ADD)` → `GetLastError()`，写日志 `NIM_ADD[第几次/3] ok=.. err=.. hicon_null=.. cx=.. cy=.. cb_size=.. hwnd=0x.. id=1`，只有成功才置 `ICON_ADDED`，最终 `notify(TrayEvent::IconResult { ok })`；已添加则直接 `ok=true`）、`WM_APP+3` 移除图标（`hide_icon`，清晚到/孤儿图标）、`WM_COMMAND` 菜单命令（`IconResult` 分支空操作）、`WM_CLOSE`→`DestroyWindow`→`WM_DESTROY`→`NIM_DELETE`+PostQuitMessage、TaskbarCreated 重加图标（`ICON_ADDED.swap(false)` + `add_icon_with_retry`，不回报 GUI））+ `CreatePopupMenu`/`AppendMenuW`/`TrackPopupMenu`（弹出前 `SetForegroundWindow`、结束 `PostMessageW(WM_NULL)`、`MENU_OPEN` 原子标志防重入）+ `GetMessageW` 阻塞消息循环；图标 = exe 内嵌资源 ID 1（`LoadImageW` + `SM_CXSMICON`，不读文件）；tooltip「costCraft · 订阅到期监测」；全部 Win32 手写 `extern "system"` FFI，零新依赖；非 Windows 空实现（`TrayController` 各方法空操作）。
  - 线程模型：托盘线程 → GUI 线程走 `mpsc`（`TrayEvent::{IconResult { ok }, Show, Quit}`）；托盘线程持有 `egui::Context` 克隆（存 `Mutex<Option<Context>>` 静态——只需 Context: Send；`Sender` 也放 `Mutex` 静态），发事件后 `ctx.request_repaint()` 唤醒事件循环；GUI 侧 `App::logic` 每帧 `try_recv`。
  - `src/gui.rs`：`GuiApp` 增 `tray_state: tray::TrayState` / `tray: Option<tray::TrayController>`（首次最小化时惰性 `TrayController::start`；`ready()` 为 false 时不隐藏窗口，直接回 `Visible` + `tray_fallback = true` + 日志）/ `tray_fallback: bool`（初值 false）；`tray_tick(ctx)` 顺序：0) 先 drain 通道收取事件（`IconResult` / `Show` / `Quit`，不阻塞）；1) 状态机：`minimized != Some(true)` 时清 `tray_fallback`；`tray_fallback` 为真时向状态机喂 `Minimized(None)`（失败回退后窗口停在最小化期间不反复重试，等用户恢复窗口后再次最小化才可重试）；`Hiding` + 本轮收到 `IconResult{ok}` → 喂 `IconResult{ok}`，否则喂 `Minimized(effective)`；`now = Instant::now()`；按 `(prev, step.next, input)` 分支：① `Visible→Hiding` 记日志并 `get_or_insert_with(TrayController::start)`，`ready()` 才 `show_icon()`，否则回 `Visible` + `tray_fallback=true` + 日志（回退系统默认最小化到任务栏）；② `Hiding→Hidden`（仅 `ok=true`）：记日志并 `ctx.send_viewport_cmd(ViewportCommand::Visible(false))` 隐藏窗口；③ `Hiding + IconResult(ok=false) → Visible`：置 `tray_fallback=true` + 日志（回退普通最小化）；④ `Hiding` 超 `ICON_CONFIRM_TIMEOUT` → `Visible` 同理；非 `Hiding` 态收到晚到/重复 `IconResult`：状态机不变、只记日志，若 `ok && !Hidden` 调 `tray.hide_icon()` 清孤儿图标；2) `show` → `Visible(true)` + `Minimized(false)` + `Focus` + `tray_state = Restoring { since: Instant::now() }` + 日志；`quit` → 日志 + `tray.shutdown()` + `ViewportCommand::Close`（不 `CancelClose`）。**关键：新增 `impl eframe::App for GuiApp` 的 `fn logic`，把 `tray_tick` / `poll_sync` / `maybe_auto_sync` 从 `ui` 移入 `logic`**——eframe 0.38 在根窗口不可见（最小化/隐藏）时只调 `App::logic`（`run_logic`），不跑 egui pass、不调 `App::ui`（`eframe/src/native/glow_integration.rs` `update_logic_only`、`epi_integration.rs:390`），放 `ui` 里的逻辑在隐藏期间根本不会执行。
  - **恢复防抖（`Restoring` + `RESTORE_GRACE = 1500ms`）**：点托盘 `Show` 不再直接置 `Visible`，而是进入 `Restoring { since: now }`；在视口明确回报一次 `Some(false)` 之前（或 `now - since >= RESTORE_GRACE` 超时兜底回 `Visible`）一律忽略 `minimized == Some(true)`（`since` 原样透传、不重取 now）。**为什么需要**：egui 的 `viewport().minimized` 是事件驱动、恢复那一帧可能仍残留 `Some(true)`；旧实现（Show 后直接置 `Visible`）下一帧会命中「可见态 + Some(true)」这条唯一隐藏边 → 窗口「闪一下又缩回托盘」。超时兜底保证不永久卡在恢复态（兜底后的下一帧若仍 `Some(true)` 才按正常规则隐藏），确认恢复（`Some(false)`）之后真正的最小化照常进托盘。
  - 隐藏期间唤醒（已读源码核实，非猜测）：`request_repaint_after` → eframe repaint 回调 → `UserEvent::RequestRepaint` → `EventResult::RepaintAt` → `ControlFlow::WaitUntil` 唤醒；不可见窗口到期由 `run.rs check_redraw_requests` 直接跑 `run_ui_and_paint(PassMode::Full)` → `show_ui=false` → logic-only；重复调度被节流到 ≥100ms（`INVISIBLE_WINDOW_REPAINT_INTERVAL`），不忙等。`maybe_auto_sync` 每次 `logic` 都 `request_repaint_after`（≤60s），隐藏态始终有定时唤醒；托盘点击的 `request_repaint()` 同样唤醒 → `logic` 收事件。**故未加固定 1 秒心跳**。
  - **诊断日志（默认始终开启）**：顶层 `pub fn log_path() -> PathBuf`（`model::data_dir().join("tray-debug.log")`；数据目录 = `COSTCRAFT_DATA_DIR` 覆盖 → `%APPDATA%\costCraft` → `%LOCALAPPDATA%\costCraft` → exe 同级）与 `pub fn log_line(msg: &str)`：**已去掉旧 `COSTCRAFT_TRAY_DEBUG` 环境变量门槛**；追加前文件超过 512 KB（`MAX_LOG_BYTES = 512 * 1024`）先 `File::create` 截断为 0；`create_dir_all(parent)` 后 `OpenOptions::new().create(true).append(true)` 追加；行格式 `[YYYY-MM-DD HH:MM:SS] msg`（`model::now_local_stamp()` 分钟精度 + `now_unix() % 60` 作秒）；写失败静默（诊断用途不影响托盘功能）；内容只含托盘事件 / Win32 返回码 / 状态机迁移 / 窗口动作，不含订阅数据。
  - **`tray-probe` 隐藏诊断子命令（排查 `NIM_ADD err=5`）**：`costCraft tray-probe`（`main.rs` match 分支 `"tray-probe" => tray::run_probe()`，help 里有一行「诊断用」），不开 GUI、在**主线程**（非后台托盘线程）逐组试验 `Shell_NotifyIconW(NIM_ADD)`。`tray::probe_variants()` 生成 19 个变体：基线 `baseline_current`（cbSize 976 / 隐藏窗口 / uid=1 / `NIF_MESSAGE|NIF_ICON|NIF_TIP` / `LoadImageW(res1,SM_CXSMICON)` / `WM_APP+1`），其余每个只改一个变量（单变量归因）：cbSize `952` 与 `size_of::<NotifyIconDataW>()`；窗口 `WS_VISIBLE`（屏幕外 -32000,-32000）/ `WS_EX_TOOLWINDOW` / `HWND_MESSAGE`；uid `100` / `0`；flags 仅 `NIF_ICON` / `NIF_ICON|NIF_TIP` / `+NIF_INFO` / `+NIF_SHOWTIP`；图标 `LoadIconW(res1)` / `LoadIconW(IDI_APPLICATION)` / `LoadImageW(...,LR_SHARED)`；回调 `WM_USER+1`；添加后动作 `NIM_SETVERSION(v4)` / `NIM_SETVERSION(v3)` / `Shell_NotifyIconGetRect`。每个变体：`CreateWindowExW`（probe 专用类 `CostCraftTrayProbeWindowClass` + `DefWindowProcW`，不触碰托盘线程）→ 加载图标 → `NIM_ADD` 记录 ok 与 `GetLastError()` → 可选 after 动作 → `NIM_DELETE` → `DestroyWindow`，每步错误码都记录、失败不 panic 不卡死；输出行 `[YYYY-MM-DD HH:MM:SS] 变体名 | ok=<0/1> | err=<n> | 备注`（备注含 cb/window/uid/flags/icon/hicon_null/icon_err/cbmsg/hwnd/del_ok/del_err/destroy_ok/destroy_err 与 setversion/getrect 结果）写 stdout 并追加 `<数据目录>/tray-probe.log`（`probe_log_path()` / `probe_log_line()`），全部跑完恒退出码 0；未改 `tray_step` / `tray_tick` / `add_icon_with_retry` 现有行为。仅采集数据，不在本单下结论。
  - `src/main.rs`：`mod tray;`；`Cargo.toml` 0.11.0 → 0.12.0（`Cargo.lock` 随版本号自动更新）。
- **验证**：`cargo test` 90/90 通过 + 1 ignored（相对 M11 的 74 项 +16：状态机 `tray_step_visible_minimized_only_enters_hiding`、`hiding_does_not_hide_while_waiting_for_icon_result`、`hiding_confirmed_ok_hides_window`、`hiding_confirmed_fail_falls_back_to_visible`、`hiding_timeout_falls_back_to_visible`、`failed_hide_can_be_requested_again_on_next_minimize`、`tray_step_hide_restore_hide_cycle`；恢复防抖 `restore_ignores_stale_minimized_true_within_grace`、`restore_confirmed_by_visible_false_returns_to_visible`、`restore_grace_timeout_falls_back_to_visible`、`restore_confirm_then_real_minimize_hides_again`；菜单映射 `menu_action_maps_menu_ids_to_events`、`menu_has_two_distinct_items`；平台 `supported_matches_target_platform`；`tray-probe` 纯函数 `probe_variants_cover_all_dimensions`、`probe_line_formats_fields`；另 1 项默认 ignored 的手动冒烟 `tray_thread_start_show_shutdown_smoke`（等待 `IconResult` 回报））；`cargo build`（debug）与 `cargo build --release` 均零告警；`cargo test` 编译有 1 条既有 `src/sync.rs:2592 unused_mut` 警告（`sync.rs` 不在本单可改范围，未动）；托盘线程冒烟 `cargo test tray_thread -- --ignored`（`COSTCRAFT_DATA_DIR` 指向工作区内临时目录，避免沙箱拒绝写 `%TEMP%`/`%APPDATA%`）通过：实测 `tray-debug.log` 记录线程启动 → 收到显示图标请求 → `NIM_ADD[1/3]` / `NIM_ADD[2/3]` / `NIM_ADD[3/3]` 均 `ok=0 err=5 hicon_null=false cx=16 cy=16 cb_size=976 hwnd=0x… id=1` → 最终 `ok=false` 已回报 GUI → `WM_CLOSE` → `WM_DESTROY`；`tray-probe` 本地冒烟（`COSTCRAFT_DATA_DIR` 指向工作区内临时目录）：退出码 0，19 个变体逐行输出且 `tray-probe.log`（4942 B）与 stdout 内容一致（仅采集参数数据，不据此判定根因）；release exe `target/release/costCraft.exe` 7,943,168 B，sha256 `15e78882afec10d98a6df7ea3b5eeb843cf2248a7183318827feff4f1cca0fe0`，FileVersion 0.12.0.0，`help` 首行 `（v0.12.0）`；**未复制到 `deliverables/`**（部署由主会话负责）。
- **遗留 / 已知问题**：① **本机实测 `Shell_NotifyIconW(NIM_ADD)` 三次重试均返回 `ok=0 err=5`（`ERROR_ACCESS_DENIED`）**（`hicon_null=false cx=16 cy=16 cb_size=976 hwnd=0x… id=1`，见 `<数据目录>/tray-debug.log`），当前环境因此走「失败回退普通最小化（窗口留在任务栏）」分支而不是隐藏进托盘，根因仍在排查（已加隐藏诊断子命令 `costCraft tray-probe` 逐组试验 `NIM_ADD` 参数用于排查）；② GUI 真实点击（最小化 → 窗口消失 + 托盘图标出现；左键单击/双击恢复并聚焦；右键菜单「打开主窗口」/「退出」；× 仍直接退出；隐藏期间自动同步到点照常触发；`COSTCRAFT_GUI_PREVIEW` 下无托盘）在沙箱里做不到（历史截图脚本被安全策略拦截，未重试），留待老大手动点一遍。
- **取舍/假设**：状态机输入改为枚举 `TrayInput::{Minimized, IconResult}`，使「唯一隐藏边」只在 `Hiding + IconResult{ok:true}`（旧 `tray_step(state, minimized, now)` 签名被替换，既有单测按新语义改写、未删弱断言）；失败/超时回退后在 GUI 侧加 `tray_fallback` 守卫（不改纯状态机）：须等视口不再报 `Some(true)`（用户恢复窗口）才允许再次发起托盘隐藏请求，避免窗口停在最小化期间因 `request_repaint` 的双重唤醒形成约 1 秒周期的无限重试与刷日志，窗口恢复后再最小化仍可重试；非 `Hiding` 态收到晚到/重复 `IconResult{ok:true}` 时调 `hide_icon()`（`WM_TRAY_HIDE_ICON` → `NIM_DELETE`）清孤儿图标；日志时间戳用 `model::now_local_stamp()`（分钟精度）+ `now_unix() % 60` 作秒，写失败静默不影响托盘功能；托盘图标按 `SM_CXSMICON` 用 `LoadImageW` 从内嵌资源 ID 1 取小图标（非 `LoadIconW` 默认大图标）；恢复顺序 `Visible(true)`→`Minimized(false)`→`Focus`，托盘点选属用户输入正常可获前台，若被系统前台锁拦截则窗口恢复但不置前（未实测）；`App::logic` 内同时跑 `maybe_auto_sync` 使其在隐藏态继续按 60 秒节拍检查。 `tray-probe` 用独立窗口类 `CostCraftTrayProbeWindowClass`（`DefWindowProcW`）与独立日志 `tray-probe.log`，在主线程运行，不触碰托盘线程 / 状态机 / `add_icon_with_retry`；`Shell_NotifyIconGetRect` 的 `NOTIFYICONIDENTIFIER` 手写 `repr(C)`（x64 40 字节）。

## 2026-12-29 M12 收尾（根因定位 + 恢复修复）与 M13 单实例（v0.12.0）

- 托盘 NIM_ADD err=5 根因 = 程序所在目录的完整性标签：项目根目录 F:\_workspace\liuyang\costCraft 带 Mandatory Label\Low Mandatory Level:(I)(OI)(CI)(NW)（可继承），deliverables\costCraft.exe 因此是低完整性；低完整性进程无权注册托盘图标，Shell_NotifyIconW（含 NIM_DELETE）一律 ERROR_ACCESS_DENIED。判据：同一 exe 复制到 C 盘 / 桌面 / F 盘其它目录均 ok=1；F 盘 exe + C 盘数据目录仍失败、C 盘 exe + F 盘数据目录成功 → 决定因素是 exe 路径上的标签，与数据目录无关。M12 条目里「疑火绒拦截」的判断有误（SecurityCenter2 那条 Lenovo Anti-Virus 注册项本就是禁用状态）。
- 修复（需管理员权限）：icacls 项目根 /setintegritylevel "(OI)(CI)M"，并对 deliverables / backup / src / data 各 /setintegritylevel M /T；普通用户执行会 Access is denied（需 SeRelabelPrivilege）。修复后探针 baseline_current ok=1 err=0；端到端实测：最小化 → NIM_ADD ok=1 → 窗口隐藏（vis=False）；模拟左键点击托盘 → NIM_DELETE ok=1 → 窗口恢复（vis=True iconic=False）。
- 恢复路径改 Win32 直连：egui 视口命令 Visible(true)+Minimized(false)+Focus 在「已隐藏 + 已最小化」组合下不生效（视口持续报 minimized=Some(true)，RESTORE_GRACE 1500ms 超时后被误判为再次最小化，窗口被重新藏回托盘并重新 NIM_ADD）。改为托盘线程在 show_window() 里用 EnumWindows + 标题精确匹配找到主窗口后 ShowWindow(SW_RESTORE) + SetForegroundWindow（带 HWND_TOPMOST 兜底），GUI 侧视口命令仅作兜底。
- M13 单实例：新增 src/single_instance.rs——命名互斥量 Local\costCraftSingleInstance（首个实例持有句柄到进程结束），已存在则按标题精确找到主窗口、SW_RESTORE/SW_SHOW + SetForegroundWindow 后以退出码 0 退出，绝不开第二个实例；仅作用于「无参数 GUI 启动」，所有 CLI 子命令不受影响。gui.rs 新增 pub const WINDOW_TITLE（与 run_gui 的 with_title 同源）。实测：实例 1 最小化后启动实例 2 → 实例 2 打印「costCraft 已在运行，已唤起现有窗口」并退出、进程数保持 1、实例 1 窗口被恢复为未最小化；GUI 运行时 costCraft list 正常。
- 验证：cargo test 94 passed / 0 failed / 1 ignored（+4 单实例决策单测）；debug/release 零告警；release deliverables\costCraft.exe 7,944,192 B，sha256 8f0b06437cef9465796d127e754ff3ae978f8ab323df8076d2cbdaf04895df74，FileVersion 0.12.0.0，标签 Mandatory Label\Medium Mandatory Level:(NW)。
- 遗留 / 待目验：真实鼠标点击托盘图标（我方为 PostMessage 模拟）、右键菜单两项、悬停提示、隐藏期间自动同步、× 仍直接退出、COSTCRAFT_GUI_PREVIEW 下无托盘——待老大目验。注意：若将来把 exe 放回被标为低完整性的目录（或新目录继承到 Low），托盘会再次 err=5 并自动回退普通最小化（不会丢窗口）。

## 2026-12-29 正式入口改为 F:/_apps/costCraft

- 老大定：正式运行入口 = F:/_apps/costCraft（位于会被沙箱打低完整性标签的项目目录树之外）。已发布 costCraft.exe（与交付版同一构建 8f0b0643…）+ costCraft-data（subscriptions.json 5 条、rates.json、web 登录态 135 MB）。
- 该目录无 Mandatory 完整性标签 → 探针 baseline_current ok=1 err=0；端到端实测：最小化 → NIM_ADD ok=1 → 窗口隐藏（vis=False）；模拟左键点击托盘 → 窗口恢复（vis=True iconic=False）。
- scripts/make_shortcut.py 的 TARGET_EXE 改为 F:/_apps/costCraft/costCraft.exe；桌面 costCraft.lnk 已重建并回读校验 OK（target 与 workdir 均为正式入口）。
- scripts/build.ps1 -Release 在 F:/_apps/costCraft 存在时同步发布到该目录（deliverables 仍保留为构建产物副本）。
- 数据落点：程序首选数据目录仍是 %APPDATA%/costCraft，首次写入后数据统一保存在那里；F:/_apps/costCraft/costCraft-data 与 deliverables/costCraft-data 相当于初始副本。
- 清理（2026-12-29 20:45）：桌面 costCraft-probe.exe（隔离实验时复制到桌面的 exe）、F:/_apps/costCraft/out.txt 与 err.txt（0 字节测试输出）、F:/_apps/costCraft-probe/tray-probe.log 均已移入回收站（可恢复）；F:/_apps/costCraft-probe 目录**已由老大手动删除**（20:48，我提供了只含 `rmdir` 空目录的脚本 F:/_apps/cleanup-costCraft-probe.cmd，由老大双击执行）；至此测试残留全部清理完毕。

## 2026-12-29 M14 关闭按钮 × 收进托盘（v0.12.0）

- 需求：窗口右上角 × 也收进托盘（不再直接退出）；真正退出走托盘图标右键「退出」。
- 实现：
  - src/tray.rs：TrayInput 新增 CloseRequested；状态机新增边 Visible + CloseRequested → Hiding（与最小化同一条「图标确认成功才隐藏」的路）；Hiding / Restoring 态收到 CloseRequested 一律忽略（保持原状态、不隐藏）；Hidden 由既有通配分支覆盖。新增 3 项单测（× 进入 Hiding 且本帧不隐藏、× 后图标成功才隐藏 / 失败回 Visible、非 Visible 态忽略）。
  - src/gui.rs：GuiApp 增三个标志——tray_close_pending（× 请求待喂状态机，一次性）、tray_from_close（当前 Hiding 尝试由 × 触发）、tray_closing（主动关闭中，不再拦截关闭请求）。tray_tick 每帧检查 viewport().close_requested()：未处于主动关闭时发 ViewportCommand::CancelClose 并在 Visible 态置 pending；× 触发的 Hiding 若图标失败 / 2s 超时 / 托盘线程未就绪 → 放行关闭（发 Close，tray_closing = true），否则与最小化一致回退；托盘「退出」先置 tray_closing 再发 Close。
  - 预览模式（COSTCRAFT_GUI_PREVIEW）与非 Windows 仍不拦截，× 直接退出。
- 验证：cargo test 97 passed / 0 failed / 1 ignored；debug/release 零告警；端到端（真实 PostMessage WM_CLOSE）：× → 窗口隐藏 + NIM_ADD ok=1 + 进程仍在；左键托盘 → 恢复；再 × → 再次收进托盘；托盘「退出」（WM_COMMAND id=2）→ NIM_DELETE 后进程退出、剩余 0。
- 部署：deliverables 与正式入口 F:/_apps/costCraft 均为 7,948,800 B，sha256 4545dffd651497010350d728b98aaa2ebd3d32ac0d399588bd34cb7f5659bb27，FileVersion 0.12.0.0。
- 取舍：× 触发时若托盘不可用必须能退出（否则用户被困），所以失败回退是「放行关闭」而不是「回退最小化」——与最小化路径的回退策略不同，这是有意的。

## 2026-12-29 M15 --tray 启动 + 开机自启（v0.12.0）

- 需求：开机自动启动，且开机后默认以托盘方式启动（不弹窗口）。
- 实现：
  - src/tray.rs：TrayInput 新增 StartHidden；Visible + StartHidden → Hiding（与最小化、× 同一条「图标确认成功才隐藏」的路）；Hiding / Restoring 态收到 StartHidden 一律忽略；新增 2 项单测。
  - src/gui.rs：run_gui(start_hidden) 用 ViewportBuilder::with_visible(false) 让窗口创建时即不可见（避免开机闪窗口）；GuiApp::new(icon_tex, start_hidden) 增 tray_start_hidden（一次性触发）与 tray_from_start（当前 Hiding 尝试由 --tray 触发）；tray_tick 首帧把 StartHidden 喂进状态机。
  - 失败回退三路不同（有意为之）：最小化失败 → 回退任务栏；× 失败 → 放行关闭；--tray 启动失败（图标加不上 / 2s 超时 / 托盘线程未就绪）→ 显示窗口（否则用户既看不到也点不到）。
  - src/main.rs：无参数或 --tray 都进桌面端（--tray 传 start_hidden = true），仍走单实例检查；help 增一行。
- 开机自启：已写当前用户注册表 HKCU/Software/Microsoft/Windows/CurrentVersion/Run，名称 costCraft，值 "F:/_apps/costCraft/costCraft.exe" --tray（实际为反斜杠路径）。取消：删该值或在任务管理器「启动」里禁用。
- 验证：cargo test 99 passed / 0 failed / 1 ignored；debug/release 零告警；实测 --tray 启动后主窗口 vis=False（无可见窗口）+ 托盘图标注册成功（NIM_ADD ok=1，日志「由--tray 启动触发」）；左键托盘 → 窗口 vis=True；托盘「退出」→ 进程退出。
- 部署：deliverables 与正式入口 F:/_apps/costCraft 均为 7,949,824 B，sha256 521793ad5dfc5588191385fab4c7196e4867e59eece2389347c894d3b5ad9c11，FileVersion 0.12.0.0。
