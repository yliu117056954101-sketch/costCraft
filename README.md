# costCraft · 个人 AI 订阅到期监测与记录（Rust）

- **project_id**: `15c057a5`（与专属专家 [`15c057a5-costcraft-expert`](file:///D:/_workspace/_liuyang/.experts/plugins/15c057a5-costcraft-expert) 唯一绑定，与目录位置无关；登记于 `D:\_workspace\_liuyang\.experts\序列号台账.md`）
- **项目性质**：个人付费订阅（ChatGPT / Gemini / Claude 等）的**到期监测 + 记录**桌面工具，Rust 编写（原生 egui/eframe 桌面端 + CLI 双入口），本地 JSON 存储
- **遵循规范**：[PES 协同模式](PES协同模式/README_PES协同模式.md)（`PES协同模式/` 为 junction → `D:\_workspace\_liuyang\.experts\PES`）
- **当前状态**：2026-12-29 **M3.2 已完成**（v0.3.2，账号同步 + 桌面端 + CLI；release 为 Windows GUI 子系统；WebView2 配置改 LocalAppData/ exe 旁回退，数据目录三级回退）

## 一、目标与当前范围

老大 2026-12-29 定：**暂时只做当前检测和记录**——把付费订阅（ChatGPT、Gemini、Claude 等）登记下来，看每条什么时候到期/下次扣费、还剩几天、是否临期或已过期；**花费计算暂缓**（价格/币种/周期字段照常记录，留作后续花费计算的数据基础，当前不做折算与汇总）。

| 功能 | 状态 | 说明 |
|---|---|---|
| 订阅记录 CRUD | ✅ M1 | `add` / `list` / `show` / `remove`，字段：名称、服务商、套餐、价格（仅记录）、币种、计费周期、起始日、到期日、自动续费、备注 |
| 到期检测 | ✅ M1 | `check [--days N]` 列出已过期 / 今天到期 / N 天内临期（默认 7 天）；`list` 按剩余天数升序；状态四档：已过期 / 今天到期 / 临期 / 正常 |
| 续费记录 | ✅ M1 | `renew <id>` 按周期推进到期日并追加历史记录（`--to` 可显式改期）；月末锚定不漂移（1/31 +1 月 → 2/28，再 +1 月回 3/31） |
| 备份导出 | ✅ M1 | `export <文件>` 导出 JSON；数据文件原子写（临时文件替换） |
| 花费计算 | ⏳ 暂缓 | 后续按需做：月均/年化、已花费累计、多币种折算 |
| 桌面端（GUI） | ✅ M2 | 原生 egui/eframe 窗口（不依赖 WebView）：汇总卡片、状态筛选、订阅卡片列表、新增/编辑弹窗、续费、删除确认；窗口图标/标题栏/任务栏同源
| 账号同步（CLI `sync`） | ✅ M3 | 弹出 WebView2 窗口依次读取 ChatGPT 账单页与 Google 订阅页，解析套餐/到期(续订)日/价格/周期/自动续费，按来源键合并写入本地 `subscriptions.json`；失败/超时保留旧数据不动
| 桌面端「同步账号」按钮 | ✅ M3 | 顶栏按钮，后台子进程运行 `costCraft sync`（不阻塞界面）；同步中按钮显示「同步中…」禁用，完成后自动刷新列表并提示 |

## 二、借鉴的 GitHub 同类型项目（只读借鉴思路，未复制代码）

| 项目 | 语言 / 许可 | 借鉴点（思路） | 本项目做法 |
|---|---|---|---|
| [Lynthar/Kalends](https://github.com/Lynthar/Kalends) | Rust / AGPL-3.0 | 单二进制 + 本地存储；**扣费日锚定**：月末扣费不漂移（短月夹到月末、下月回到原日号）；续费写流水；自动续费 vs 手动续费区分 | 独立实现 `add_months` 锚定日算法；`anchor_day` 存记录；`renew` 追加 `history` |
| [musichen/subsy](https://github.com/musichen/subsy) | Rust / 规格文档 | 本地优先 CLI/TUI 订阅管理器；字段模型（price/currency/billing cycle/start/end/status）；列表 + 即将到期视图 | 采用同类字段（价格为可选项仅记录）；先做 CLI 表格 + `check` 视图 |
| [unofn/ebb](https://github.com/unofn/ebb) | Dart / 开源 | 到期/试用提醒、自动续费状态、多币种、隐私本地存储 | 状态四档与阈値提醒；本地 JSON，不上传 |
| [Austinliu1014/ai-cost-housekeeper](https://github.com/Austinliu1014/ai-cost-housekeeper) | Next.js / AGPL-3.0 | AI 订阅台账字段：平台/套餐/周期（月/季/年/试用）/支付金额/购买日期/到期日期/自动续费/备注 | 字段命名与记录口径参考（不抄代码） |
| [wangwangit/SubsTracker](https://github.com/wangwangit/SubsTracker) | Go+TS / 开源 | 手动续订、到期状态自动识别、提前提醒天数 | `renew` 手动续费 + 按剩余天数状态分档 |
| [zrui0402/subscription-notebook](https://github.com/zrui0402/subscription-notebook) | TS / MIT | 本地数据、导出导入、订阅记录字段 | JSON 本地存储 + `export` |

> 说明：以上仅阅读 README/功能说明提炼数据模型与交互口径；AGPL 项目未复制任何源码，本项目代码为独立实现（依赖仅 `serde` / `serde_json` / `eframe` / `wry` / `tao`）。

## 三、用法

**桌面端**：双击 `deliverables\costCraft.exe`（或桌面快捷方式 `costCraft.lnk`）打开窗口：顶部 5 张汇总卡片（全部记录 / 已过期 / 今天到期 / 临期 ≤7 天 / 正常）、状态筛选（全部 / 已过期 / 临期 / 正常）、订阅卡片列表（状态徽章、名称、服务商·套餐·周期·价格·自动续费、到期日与剩余天数、备注）、右上「＋ 新增订阅」弹窗表单（名称*、服务商、套餐、价格/币种、周期、起始日、到期日*、自动续费、备注）、每条「续费 / 编辑 / 删除」按钮；窗口从别的应用切回时自动重读本地数据。桌面端与 CLI 共用同一份 `subscriptions.json`。

**同步账号**：点桌面端顶栏「同步账号」（等价于命令行 `costCraft sync`）：程序弹出一个 WebView2 窗口，依次打开 ChatGPT 账单页（`https://chatgpt.com/settings/billing`）与 Google 订阅页（`https://myaccount.google.com/subscriptions`），读取页面文字自动解析并写回 `subscriptions.json`，完成后窗口自动关闭。
- 首次使用需在弹出窗口里自己登录一次（ChatGPT 与 Google 各一次；密码/验证码不经过程序）；登录态存于 WebView2 用户数据目录（独立于日常浏览器，跨进程复用，无需重复登录）。默认位置 `%LOCALAPPDATA%\costCraft\web`（本地缓存，不放 Roaming——实测 `%APPDATA%\Roaming\costCraft\web` 会报 `0x800700AA 请求的资源在使用中`），第一候选创建失败时自动回退到 `<exe目录>\costCraft-data\web`；设了 `COSTCRAFT_DATA_DIR` 时只有 `<数据目录>\web`。
- 解析内容：ChatGPT 套餐名（Plus / Pro / Go / Team / Business / Enterprise / Free）、到期或续订日期、是否自动续费、最近一笔已支付金额与币种、计费周期（由已支付日期与到期日推算）；Google 方案行（如 `Google AI Pro (5 TB)`）与续订日期。
- 写入规则：按来源键（`chatgpt` / `google`）匹配已有记录——没有则新建；已有则更新套餐/到期日/自动续费等，**保留备注、起始日与历史记录**，到期日变化时追加一条 `sync` 历史；重复同步不产生重复记录。
- 单页等待上限 240 秒；未登录/登录失效时窗口标题与命令行会提示「请在窗口中登录」；超时、关窗或解析失败一律**保留旧数据不动**，返回码 1。

**命令行**：带子命令运行同一个 exe（如 `costCraft.exe list`、`costCraft.exe add ...`）。

构建：`scripts\build.ps1`（debug）或 `scripts\build.ps1 -Release`（release → `deliverables/costCraft.exe`）；等价命令 `RUSTC_STAGE=1 cargo build --release`。

- **Windows 子系统（v0.3.1 修）**：release 构建声明为 GUI 子系统（`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`），资源管理器双击只出现桌面端窗口，**不再同时弹出标题为 `costCraft` 的黑色控制台窗口**；桌面端「同步账号」起子进程时加 `CREATE_NO_WINDOW`，也不会再弹控制台。
- **命令行仍然可用**：release 下带子命令运行时，程序先挂接父进程控制台（`AttachConsole` + `CONOUT$`）或在已有管道/重定向句柄时直接沿用，`costCraft help / list / sync ...` 的输出与退出码与之前一致；debug 构建保持 console 子系统（方便调试与 `cargo test`）。

```text
costCraft add <名称> --expire <YYYY-MM-DD> [选项]
    选项: --service <服务商>  --plan <套餐>  --price <价格>  --currency <币种>
          --cycle <monthly|quarterly|yearly|once>  --start <YYYY-MM-DD>
          --auto-renew  --note <备注>
costCraft list                列出全部订阅（按剩余天数升序）
costCraft check [--days N]    只看到期/临期（已过期 + 今天到期 + N 天内，默认 7 天）
costCraft renew <id> [--to <YYYY-MM-DD>] [--note <备注>]
                              记录一次续费：按周期推进到期日（--to 显式指定新日期）
costCraft show <id>           查看单条记录（含续费历史）
costCraft remove <id>         删除记录
costCraft export <文件路径>    导出当前订阅台账 JSON（备份/迁移）
costCraft sync                同步账号：打开窗口读取 ChatGPT 账单页与 Google 订阅页
                              （已登录会自动读取并关闭；首次需在窗口中登录一次）
```

示例：

```text
costCraft add "ChatGPT Plus" --service openai --plan Plus --price 20 --currency USD --cycle monthly --start 2026-12-05 --expire 2027-01-05 --auto-renew
costCraft add "Gemini Advanced" --service google --price 19.99 --currency USD --cycle monthly --expire 2027-01-01 --note "已取消自动续费"
costCraft check --days 14
costCraft renew 1
costCraft sync
```

- **数据文件**：`subscriptions.json` 默认在 `%APPDATA%\costCraft\`；设了环境变量 `COSTCRAFT_DATA_DIR` 时只用该目录（测试/覆盖用）。未设时数据目录三级回退：`%APPDATA%\costCraft` → `%LOCALAPPDATA%\costCraft` → `<exe目录>\costCraft-data`：
  - 读（`load_db`）：在候选目录里找存在的 `subscriptions.json`，取 mtime 最新的一份（同 mtime 取靠前候选）；都不存在 → 空库；
  - 写（`save_db`）：按候选顺序尝试（建目录 → 写临时文件 → rename 原子替换），第一个成功的落盘并在 `sync` 输出里打印**实际写入路径**；全失败才报错。
  - 内含个人价格/订阅信息，**不入 git**（`deliverables/costCraft-data/` 与 `backup/*.exe` 均已 gitignore）。
- **调试**：`COSTCRAFT_TODAY=YYYY-MM-DD` 覆盖「今天」（复现/测试用）；`NO_COLOR=1` 关闭终端颜色；`COSTCRAFT_SYNC_TIMEOUT=<秒>` 调整同步单页等待上限（默认 240，最小 5，测试用）；`--web-probe [url]` 为 M3 探针（打开指定页面并把页面文字落到 `<数据目录>\web\web-probe.json`，调试解析用）。
- **样例**：`data/subscriptions.example.json`（虚构数据，入库作 fixture）：3 条（ChatGPT Plus 月付自动续、Gemini Advanced 月付已取消续费、Claude Pro 年付）。

## 四、数据模型（`subscriptions.json` v1）

```json
{
  "version": 1,
  "subscriptions": [
    {
      "id": "1", "name": "ChatGPT Plus", "service": "OpenAI", "source": "chatgpt", "plan": "Plus",
      "price": "20.00", "currency": "USD", "cycle": "monthly",
      "start": "2026-12-05", "expire": "2027-01-05", "anchor_day": 5,
      "auto_renew": true, "note": "",
      "created_at": "2026-12-05", "updated_at": "2026-12-05",
      "history": [{"date": "2026-12-05", "action": "add", "from": "", "to": "2027-01-05", "note": ""}]
    }
  ]
}
```

- `expire` 为「到期日 / 下次扣费日」（本地日历日 `YYYY-MM-DD`）；`days_left = expire - today` 按日历日整数差计算，不受时区/时分秒影响。
- `anchor_day`：首次由 `expire` 日号确定；按月/季/年推进时保持锚定（1/31 → 2/28 → 3/31）。
- `price` 存字符串（原样记录，不参与计算）；`cycle` 可为空（仅 `renew` 时需要按月推进）。
- `source`（M3 新增，可缺省）：账号同步来源键——`chatgpt` / `google` / 空（手工记录）；老数据无此字段按空处理，可正常反序列化。同步只按 `source` 匹配记录：无则新建（`history` 记 `add`，备注「账号同步」）；有则更新 name/service/plan/price/currency/cycle/expire/anchor_day/auto_renew，**保留 note、start、history**，`expire` 有变化时追加 `{action:"sync", from:旧, to:新, note:"账号同步"}`；数据无变化则不改 `updated_at`、不追加历史。

## 五、目录结构（PES 标准英文六件套）

- `PES协同模式/`：目录 junction → `D:\_workspace\_liuyang\.experts\PES`
- `src/`：`main.rs`（入口：无参数 → GUI；带子命令 → CLI 命令与表格输出）、`gui.rs`（egui/eframe 桌面端，含「同步账号」按钮）、`sync.rs`（M3 账号同步：`parse_chatgpt` / `parse_google` 纯函数解析 + WebView2 顺序拉取 + 按 `source` 合并入库 + 单测）、`webprobe.rs`（`--web-probe` 调试探针，与 `sync.rs` 共用 WebView2 用户数据目录与 `--no-sandbox`）、`model.rs`（数据模型/存取/本地日期）、`date.rs`（日历日算法：解析/天数差/按月锚定）+ 单元测试
- `assets/` + `scripts/gen_icon.py`：应用图标（深蓝圆角方底 + 白色日历 + 琥珀勾选徽章；16–256 多尺寸 `icon.ico`、`icon_64.rgba`、`icon_256.png`）；`build.rs` 嵌入 PE 图标与版本资源（v0.3.1 / LIUYANG / costCraft）
- `memory/`：项目台账 `MEMORY.md`；`backup/`：`版本备份台账.md`；`scripts/`：`build.ps1` + `README_scripts.md`
- `data/`：`subscriptions.example.json`（样例）；真实数据不入库；`data/private/`（gitignored）放实测用数据目录与 WebView2 登录态（`web-probe/web`）
- `deliverables/`：`costCraft.exe`（release，v0.3.2，GUI 子系统）；`deliverables/costCraft-data/`（exe 旁回退数据/登录态目录，gitignored）；`backup/costCraft-v0.3.0.exe`（旧版快照，不入库）
- `reference/`：只读参考资料

## 六、边界、已知限制与风险

1. **数据敏感**：订阅记录、价格、到期日只存本机；`data/subscriptions*.json`、`data/private/` 被 `.gitignore` 排除；日志与终端输出不打印邮箱/姓名/地址/卡号等页面内容；账号同步只读取**当前登录账号可见的订阅页文字**，不代管账号密码、不保存页面文本（`--web-probe` 调试探针除外，落盘仅在本地 `data/private`）。
2. **计算口径**：花费计算仍暂缓；金额以字符串原样记录，避免浮点误差；日期一律本地日历日。
3. **不越界**：只做本项目；不代管各平台账号密码、不抓取各平台账单凭证。
4. **账号同步的已知限制**：
   - **登录态**：首次需在弹出窗口里登录一次（ChatGPT / Google 各自完成）；登录态存 WebView2 用户数据目录（默认 `%LOCALAPPDATA%\costCraft\web`，失败回退 `<exe目录>\costCraft-data\web`；`COSTCRAFT_DATA_DIR` 设了则为 `<数据目录>\web`），删除该目录即退出登录；登录失效/未登录时需在窗口里重新登录，超时或关窗则本次同步失败、旧数据不动。**不要**把该目录放 `%APPDATA%\Roaming`（WebView2 会报 `0x800700AA 请求的资源在使用中`，v0.3.2 起已不再尝试 Roaming）。
   - **WebView2 目录回退**：`sync` / `--web-probe` 按候选顺序尝试创建 WebView，某候选失败打印 `[sync] 候选 <dir> 创建 WebView 失败: <err>，换下一个` 再试下一个，全失败才报错（本地数据不动）；日志「登录态数据目录」为实际选中目录。首次在新位置使用需在窗口里登录一次（或把已有 `web` profile 复制过去播种登录态）。
   - **页面改版需维护解析**：解析规则写在 `src/sync.rs` 的 `parse_chatgpt` / `parse_google`，平台改版导致解析不到时会超时报错；单测用合成 fixture 覆盖实测文本结构。
   - **Google 订阅页无金额与周期**：`myaccount.google.com/subscriptions` 只显示方案与续订日期，故 Google 记录的 `price`/`currency`/`cycle` 新记录留空、已有记录不覆盖（`one.google.com/subscriptions` 是 404，不能替代）。该页「非活跃」属于「与您的 Google 账号相关联的订阅」小节，不代表当前方案失效（解析时已忽略该小节）。
   - **ChatGPT 自动续费分支未实测**：已实测的是「已取消自动续订」（「将不再续订…直至 YYYY年M月D日」→ 不自动续费）；页面若为自动续费状态，按「下次续订日期 / 续订日期 / 将于 …」等关键词尽力解析并在 `parse_chatgpt` 单测用合成 fixture 覆盖，真实文案可能不同。
   - **ChatGPT 周期为推断值**：用最近一笔「已支付」日期与到期日比对（+1 月=月付、+3 月=季付、+12 月=年付），不匹配时记为未设周期。
   - **本机 WebView2 需 `--no-sandbox`**：本机 WebView2 渲染进程沙箱起不来会白屏，`webprobe.rs` / `sync.rs` 在 Windows 下已固定追加该参数。
5. **桌面端窗口形态（v0.3.1）**：release 为 GUI 子系统，双击只出桌面端主窗口（无黑色控制台）；副作用是从 cmd/PowerShell 直接跑 CLI 时命令可能立即返回提示符（GUI 子系统不阻塞 shell），需要等待或接管道时请用 `start /wait costCraft.exe ...`、`costCraft.exe ... | more` 或重定向到文件。debug 版不受影响。
6. **后续**：花费计算（月均/年化/已花费累计/多币种折算）、提醒通知等（按需）。

## 七、里程碑

- [x] M0 建项（2026-12-29）：序列号 `15c057a5`、专家包、英文六件套骨架、junction、git 首次提交
- [x] M1 记录 + 到期检测（2026-12-29，v0.1.0）：Rust CLI（`add/list/check/renew/show/remove/export`）；本地 JSON 原子写；日期算法单元测试 4 项全过；release exe 339,968 B（sha256 `4dbc2072…`）；冒烟测试覆盖添加中文名/过期/临期/续费/改期/删除/导出
- [x] M2 桌面端（2026-12-29，v0.2.0）：`src/gui.rs` egui/eframe 原生窗口（汇总卡片/筛选/卡片列表/新增编辑弹窗/续费/删除确认/聚焦重载）；同一 exe 无参数进 GUI、带参数走 CLI；应用图标（`scripts/gen_icon.py` + `build.rs` 嵌入）+ 版本资源；桌面快捷方式 `costCraft.lnk`；release exe 6,732,288 B（sha256 `aa11ff9b…`）；截图核对主界面与新增弹窗
- [x] M3 账号同步（2026-12-29，v0.3.0）：`src/sync.rs`（`parse_chatgpt` / `parse_google` 纯函数解析 + WebView2 单窗口顺序拉取 ChatGPT 账单页 → Google 订阅页 + 按 `source` 合并入库）；CLI `sync` 子命令与桌面端顶栏「同步账号」按钮（子进程，不阻塞界面）；`Subscription` 增加 `source` 字段（老数据兼容）；`cargo test` 13 项全过（新增 9 项解析/合并/兼容单测，全部合成 fixture）；端到端实测（已登录 WebView2 配置）：同步出 ChatGPT Plus（已取消自动续订，可用至 2027-01-25，最近已支付 PHP 982.14，月付）与 Google AI Pro (5 TB)（续订日期 2027-01-05 自动续费）两条，重复同步幂等（2 条不变）、改旧到期日后同步正确更新并追加 `sync` 历史且保留备注/起始日；release exe 7,315,968 B（sha256 `4c5e43a9…`，FileVersion 0.3.0.0，`ExtractIconExW` 1 组图标）；GUI 截图核对顶栏含「同步账号」
- [x] M3.1 消除双击黑框（2026-12-29，v0.3.1）：`src/main.rs` 加 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` + release 入口 `attach_parent_console()`（`AttachConsole(ATTACH_PARENT_PROCESS)` / `CONOUT$`，已有有效管道/重定向句柄时不干预）；`src/gui.rs` 同步子进程加 `CREATE_NO_WINDOW`；PE `Subsystem` 由 3（console）改为 2（GUI）；`cargo test` 13 项全过；release 管道/重定向输出、`sync` 端到端（未变 2）、双击式启动仅 1 个主窗口无控制台窗口均实测通过；release exe 7,316,992 B（sha256 `7e6ca885…`，FileVersion 0.3.1.0，`ExtractIconExW` 1 组图标）；旧 0.3.0 被占用时移至 `backup/costCraft-v0.3.0.exe`
- [x] M3.2 WebView2 配置改 LocalAppData + 多级回退（2026-12-29，v0.3.2）：修桌面端「同步账号」报 `创建 WebView 失败 … 0x800700AA 请求的资源在使用中`（根因：WebView2 用户数据目录放 `%APPDATA%\Roaming\costCraft\web` 不可靠）。`model.rs` 新增纯函数候选：WebView profile＝`COSTCRAFT_DATA_DIR` 设了则单候选 `<data_dir>/web`，否则 `[%LOCALAPPDATA%\costCraft\web, <exe目录>\costCraft-data\web]`；数据目录＝`COSTCRAFT_DATA_DIR` 或 `[%APPDATA%\costCraft, %LOCALAPPDATA%\costCraft, <exe目录>\costCraft-data]`，`load_db` 取 mtime 最新的 `subscriptions.json`、`save_db` 按序回退并返回实际写入路径（`sync` 打印实际路径）；`sync.rs`/`webprobe.rs` 按候选顺序建 WebView 并打印失败换下一个；`.gitignore` 增 `/deliverables/costCraft-data/`；已把已登录 profile 播种到 `%LOCALAPPDATA%\costCraft\web`（986 文件 / 76,804,745 B）与 `deliverables/costCraft-data/web`（986 文件 / 75M）。`cargo test` 16 项全过（新增 3 项：候选顺序、save 回退、load 取最新 mtime）；e2e：`COSTCRAFT_DATA_DIR` 单候选 `sync`「未变 2」、默认候选 LocalAppData 路径「未变 2」、第一 web 候选失败自动回退 exe 旁成功、数据目录第一候选不可写时写到第二候选；release exe 7,334,912 B（sha256 `66101e92…`，FileVersion 0.3.2.0，PE Subsystem 2，`ExtractIconExW` 1 组图标）
- [ ] M4（待定）花费计算：月均/年化、已花费累计、多币种折算（价格字段已预留）
- [ ] M5（待定）提醒通知 / 托盘等（按需）
