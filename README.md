# costCraft · 个人 AI 订阅到期监测与记录（Rust）
> **下载（最新版 v0.9.0）**：[Releases · costCraft.exe](https://github.com/yliu117056954101-sketch/costCraft/releases/latest)（x64 单文件免安装；也可源码 `cargo build --release` 自建）

- **project_id**: `15c057a5`（与专属专家 [`15c057a5-costcraft-expert`](file:///D:/_workspace/_liuyang/.experts/plugins/15c057a5-costcraft-expert) 唯一绑定，与目录位置无关；登记于 `D:\_workspace\_liuyang\.experts\序列号台账.md`）
- **项目性质**：个人付费订阅（ChatGPT / Gemini / Claude 等）的**到期监测 + 记录**桌面工具，Rust 编写（原生 egui/eframe 桌面端 + CLI 双入口），本地 JSON 存储
- **遵循规范**：[PES 协同模式](PES协同模式/README_PES协同模式.md)（`PES协同模式/` 为 junction → `D:\_workspace\_liuyang\.experts\PES`）
- **当前状态**：2026-12-29 **M12 最小化进系统托盘已完成**（v0.12.0，窗口最小化后先确认托盘图标添加成功才隐藏进托盘、失败/超时回退普通最小化、左键恢复/右键菜单、关闭按钮仍直接退出、诊断日志默认写 `<数据目录>/tray-debug.log`；**M13 单实例**：已运行时再双击 exe 只唤起已有窗口、不开新实例；托盘此前不可用的根因是项目目录被标为低完整性（Low Mandatory Level），已提到 Medium 后恢复；**正式入口已改为 `F:\_apps\costCraft`**（桌面快捷方式已重建指向它，`build.ps1 -Release` 会同步发布到该目录）；**M14：窗口 × 按钮也改为收进托盘**（退出走托盘右键「退出」；托盘不可用时 × 放行成正常退出）；**M15：`--tray` 启动模式 + 开机自启**（已注册当前用户开机启动项，启动即收进托盘、不闪窗口）；M11 计价基准 v0.11.0 为上一里程碑）

## 一、目标与当前范围

老大 2026-12-29 定：先把付费订阅（ChatGPT、Gemini、Claude 等）登记下来，看每条什么时候到期/下次扣费、还剩几天、是否临期或已过期（**M1–M8 已完成**）；花费计算与月度支出趋势均统一折算成人民币（CNY）（口径见「四·补」与「四·补2」章节）。

| 功能 | 状态 | 说明 |
|---|---|---|
| 订阅记录 CRUD | ✅ M1 | `add` / `list` / `show` / `remove`，字段：名称、服务商、套餐、价格（仅记录）、币种、计费周期、起始日、到期日、自动续费、备注 |
| 到期检测 | ✅ M1 | `check [--days N]` 列出已过期 / 今天到期 / N 天内临期（默认 7 天）；`list` 按剩余天数升序；状态四档：已过期 / 今天到期 / 临期 / 正常 |
| 续费记录 | ✅ M1 | `renew <id>` 按周期推进到期日并追加历史记录（`--to` 可显式改期）；月末锚定不漂移（1/31 +1 月 → 2/28，再 +1 月回 3/31） |
| 备份导出 | ✅ M1 | `export <文件>` 导出 JSON；数据文件原子写（临时文件替换） |
| 月度支出趋势（M8） | ✅ M8 | `costCraft cost --trend N --forecast M`：**近 N 个月实际支出**（按周期推进的已扣费月份）+ **未来 M 个月预计支出**（自动续费假设），月桶 `YYYY-MM`、折合 CNY（分，定点汇率）；缺汇率币种整条排除并提示；桌面端花费视图新增「支出趋势」柱状图（实际=主色实心条 / 预计=浅色描边条，hover 显示精确值，最多 12 根，820 最小宽不挤压） |
| 花费计算（M7） | ✅ M7 | **多币种统一折算成人民币（CNY）**：`costCraft cost` 打印总月均 / 总年化 / 累计已花费（保守口径）+ 按币种 + 按服务占比 + 逐条明细；`costCraft rate list/set/rm` 维护手动汇率表 `<数据目录>\rates.json`（定点字符串 4 位小数）；桌面端顶栏「订阅 \| 花费」两段切换，花费视图有 4 张 KPI 卡 + 服务占比条 + 逐条明细 + 汇率表编辑弹窗；**一次性与余额型不计入月均**，**缺汇率的记录排除出汇总并显式提示** |
| 桌面端（GUI） | ✅ M2 | 原生 egui/eframe 窗口（不依赖 WebView）：汇总卡片、状态筛选、订阅卡片列表、新增/编辑弹窗、续费、删除确认；窗口图标/标题栏/任务栏同源
| 账号同步（CLI `sync`） | ✅ M3 / M5a / M5b | 弹出 WebView2 窗口依次读取 ChatGPT 账单页 → Google 订阅页 → WorkBuddy「套餐与积分」页 → DeepSeek「用量信息」页（v0.6.0 新增，余额型），解析套餐/到期(续订)日/价格/周期/自动续费/余额/累计消费，按来源键（`chatgpt` / `google` / `workbuddy` / `deepseek`）合并写入本地 `subscriptions.json`；失败/超时保留旧数据不动 |
| 余额型记录（DeepSeek） | ✅ M5b | `kind = "balance"`：只记余额与累计消费（无到期日/周期/价格），不参与到期四态统计与续费；桌面端专属「余额」卡片与第 6 张「余额」KPI，CLI `list`/`show` 特殊展示、`check` 不含、`renew` 拒绝（退出码 2） |
| 桌面端「同步账号」按钮 | ✅ M3 | 顶栏按钮，后台子进程运行 `costCraft sync`（不阻塞界面）；同步中按钮显示「同步中…」禁用，完成后自动刷新列表并提示 |
| 最小化进系统托盘（M12） | ✅ M12 | 点窗口最小化按钮 → **先让托盘线程 `NIM_ADD`（最多重试 3 次、间隔 200ms）确认图标添加成功（`IconResult{ok:true}`）才隐藏窗口**、任务栏不占位，系统托盘出现 costCraft 图标（内嵌图标 + 悬停提示 `costCraft · 订阅到期监测`），进程继续运行、**隐藏期间 M6 自动同步照常**；添加失败或 2s 超时（`ICON_CONFIRM_TIMEOUT`）→ **回退普通最小化**（窗口留在任务栏可点回，不弹 UI）；托盘图标**左键单击 / 双击**（或右键菜单「打开主窗口」）→ 恢复窗口并聚焦、图标移除；**右键** → 菜单两项「打开主窗口」「退出」；「退出」= 先删托盘图标再正常退出；**窗口关闭按钮（×）= 收进托盘**（M14，与最小化同一条「先确认图标、成功才隐藏」的路径；托盘图标加不上或 2s 超时则放行成正常退出，绝不把用户困住）；**真正退出走托盘右键「退出」**；恢复带 1.5s 防抖（不闪回）；诊断日志默认写 `<数据目录>/tray-debug.log`（超过 512 KB 自动截断）；**恢复由托盘线程用 Win32 `ShowWindow(SW_RESTORE)` 直接恢复主窗口**（egui 视口命令在「已隐藏+已最小化」组合下实测不生效）；**注意：若程序所在目录被标为低完整性（Low Mandatory Level），系统会拒绝注册托盘图标（`NIM_ADD err=5`），需把目录完整性提到 Medium**；仅 Windows；`COSTCRAFT_GUI_PREVIEW` 时禁用 |
| 自动同步（M6） | ✅ M6 | 桌面端启动先查一次、之后约每 60 秒检查：距上次成功同步满 24h（或从未同步）且不在同步中 → 自动跑一次与手动相同的同步子进程（toast「已自动同步：共 N 条（…）」/「自动同步失败：…」）；失败后 30 分钟冷却；`COSTCRAFT_GUI_PREVIEW` 存在时禁用；CLI `sync --if-due`/`--auto` 未到期直接跳过（rc=0，不建 WebView）；顶栏副标题行显示「上次同步 YYYY-MM-DD HH:MM」 |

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

**桌面端（正式入口 `F:\_apps\costCraft\costCraft.exe`）**：双击 `F:\_apps\costCraft\costCraft.exe`（或桌面快捷方式 `costCraft.lnk`，已重建并指向正式入口）打开窗口（默认 960×688，最小 820×560）；项目内 `deliverables\costCraft.exe` 只是构建产物副本。
- **开机自启（默认托盘启动，M15）**：已注册当前用户开机启动项 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` → 名称 `costCraft`、值 `"F:\_apps\costCraft\costCraft.exe" --tray`。`--tray` = 窗口创建时即不可见并直接收进托盘（开机不闪窗口）；左键/双击托盘图标唤出窗口，**真正退出用托盘右键「退出」**。手动启动不带参数则正常显示窗口。取消自启：删除该注册表值，或在「任务管理器 → 启动」里禁用 costCraft。

- **顶栏**：应用图标 + 粗体 `costCraft`；副标题行 = 「本地存储 · 数据不上传」小徽标 + 弱化小字「上次同步 YYYY-MM-DD HH:MM」（从未同步则 `上次同步 —`，M6）；右侧 `刷新`（幽灵按钮）、`同步账号`（次要按钮，同步中显示「同步中…」并禁用）、`＋ 新增订阅`（主色主按钮）。
- **KPI 统计卡（可点击筛选）**：6 张——全部记录 / 已过期 / 今天到期 / 临期 ≤7 天 / 正常 / 余额（v0.6.0 新增，青绿色，数值 = 余额型记录条数），色点 + 小标签 + 大号粗体数字；点卡片直接切换下方筛选（选中项主色描边 + 浅底），与分段控件联动。前 5 张的订阅四态计数不含余额型。
- **工具行**：左侧分段筛选（全部 / 已过期 / 今天到期 / 临期 / 正常 / 余额，选中白底 + 主色粗体字）；中间搜索框按名称 / 服务商 / 套餐 / 备注即时过滤（带 × 清除）；右侧「N 条」+「今天 YYYY-MM-DD」。
- **记录卡片（订阅型）**：左侧状态色头像块（服务商首字母/首字）+ 名称（粗体）+ 状态徽章；第二行 meta 改灰底 chips（服务商 / 套餐 / 周期 / 价格+币种 / 自动续费·不自动续费）；备注单独一行；右侧「到期日」标签 + 彩色日期 + 倒计时胶囊（还有 N 天 / 已过 N 天 / 今天到期）+「续费（浅主色底）/ 编辑（描边）/ 删除（描边，悬停变红）」按钮组；卡片悬停时主色描边微亮。
- **记录卡片（余额型，DeepSeek 等）**：左侧青绿色「¥」头像块 + 名称（如 `DeepSeek 余额`）+ 青绿色「余额」徽章；chips 为 `DeepSeek` / `充值余额` / `最后同步 YYYY-MM-DD`；备注单独一行；右侧不显示到期日/倒计时——小标签「充值余额」+ 大号粗体青绿色 `¥<余额> CNY` + 小字 `累计消费 ¥<累计> CNY`（无则不显示），操作按钮只有 `编辑` / `删除`（无「续费」；DeepSeek 卡额外有 `Key` / `Key ✓` 按钮——打开 API Key 设置弹窗（v0.10.0），已配置时显示对勾）。「全部」里余额型排在列表底部（订阅型按剩余天数升序在前）；点「余额」KPI 或分段「余额」只看余额型。编辑余额型为简化弹窗（只可改名称 / 服务商 / 备注，余额与累计消费由同步更新）。
- **花费视图（M7 / M8 / M11）**：4 张 KPI 卡（总月均 / 总年化 / 累计已花费 / 缺汇率记录）+ 按服务占比条 + **「支出趋势」柱状图（M8：近 6 个月实际 = 主色实心条，未来 6 个月预计 = 浅色描边条，柱顶千分位金额，hover 精确值，x 轴 `YY-MM` 短标签，图下口径说明）** + 逐条明细表（M11：含「计价」列——`官方 $20.00` 主色 / `实际`，与「实际扣款」列；行尾「官方价 / 官方价 ✓」小按钮打开官方美元标价弹窗，预填内置建议值，可清除回退）+ 余额型单列 + 汇率表编辑弹窗。编辑订阅弹窗（订阅型）新增「计价基准」选项：按同步价格 / 官方美元标价（+ USD 金额输入）。
- **弹窗**：遮罩（墨色半透明）+ 圆角 16 白卡 + 阴影；新增/编辑订阅为「标签在上、输入在下」两列网格（名称* 服务商 / 套餐 价格+币种 / 计费周期 起始日 / 到期日* 自动续费开关 / 备注整行），余额型编辑为「编辑余额记录」简化表单（名称* 服务商 / 备注）；右上 × 关闭，校验错误为浅红底小条，底部右对齐 `取消` / `保存`；删除确认为同风格卡片 + 红色实底「确认删除」。`Esc` 或点遮罩可关闭弹窗。
- **Toast**：右下角浮动胶囊（绿点成功 / 红点失败 + 文案），不占布局不顶动内容，约 4 秒自动消失；同步进度/结果同样走 Toast。
- **空状态**：无记录时居中圆形「＋」插画 + 引导 + 主按钮「＋ 新增第一条订阅」；筛选/搜索无结果时显示「没有匹配的记录」+「清除筛选」。
- **自动同步（M6，v0.7.0）**：桌面端启动后先查一次（`last_sync_ts == 0` 或距今 ≥ 24h 视为到期）；保持打开时约每 60 秒检查一次（`request_repaint_after` 定时唤醒，不忙等、不阻塞事件循环），开着过 24h 也会自动刷一次。触发时走与手动「同步账号」完全相同的子进程 `costCraft sync` 流程（WebView 窗口照常出现；登录失效就停在登录页等用户登录）；toast 用自动语义「已自动同步：共 N 条（…）」/「自动同步失败：…」。已有同步在跑时不重复触发；**自动同步失败后本次运行内至少 30 分钟不再自动重试**（手动点「同步账号」不受冷却限制，成功后清除冷却）。`COSTCRAFT_GUI_PREVIEW` 环境变量存在（截图/演示模式）时不自动触发。同步成功后顶栏「上次同步」与列表自动刷新。
- **最小化到系统托盘（M12，v0.12.0）**：点窗口标题栏的最小化按钮（—）→ 先进入 `Hiding`（本帧**不隐藏窗口**），托盘线程尝试 `Shell_NotifyIconW(NIM_ADD)` 把 costCraft 图标（与窗口同一内嵌图标；悬停提示「costCraft · 订阅到期监测」）加到系统托盘——**最多重试 3 次、每次间隔 200ms**，结果经 `IconResult{ok}` 回报 GUI：只有确认添加成功（`ok = true`）才隐藏主窗口（`Visible(false)`，任务栏不再占位）并进入 `Hidden`；**添加失败，或 2 秒（`ICON_CONFIRM_TIMEOUT`）内没等到回报 → 回退普通最小化**（状态回 `Visible`、不隐藏、不弹任何 UI，窗口留在任务栏可点回；失败后需等窗口被恢复后再次最小化才会重新尝试，不会停在最小化期间反复重试）。隐藏后进程继续在后台运行，**隐藏期间 M6 自动同步照常工作**（仍约每 60 秒检查是否到期，到点照常拉起同步子进程）。**左键单击 / 双击托盘图标**（或右键菜单「打开主窗口」）→ 窗口恢复并聚焦（`Visible(true)` + `Minimized(false)` + `Focus`），同时移除托盘图标；**右键托盘图标** → 弹出菜单两项：「打开主窗口」「退出」；「退出」= 先删托盘图标再正常退出进程。**窗口右上角关闭按钮（×）也是收进托盘**（M14）：与最小化同一条路径——先请求托盘图标，确认添加成功才隐藏窗口；如果图标加不上或 2 秒超时没结果，则**放行成正常退出**（避免窗口既关不掉也进不了托盘）。**真正退出请用托盘图标右键「退出」**。恢复请求带 1.5 秒防抖（状态机 `Restoring` + `RESTORE_GRACE`：在视口确认不再最小化之前忽略残留的最小化信号，避免刚恢复又被缩回托盘）。诊断日志**默认开启**（无需任何环境变量）：追加写 `<数据目录>/tray-debug.log`（数据目录优先 `COSTCRAFT_DATA_DIR`，否则 `%APPDATA%\costCraft`；文件超过 512 KB 时先截断为 0），内容只有托盘事件、`NIM_ADD[第几次/3]` 的 `ok/err/hicon/cx/cy/cb_size/hwnd/id`、状态机迁移与窗口动作，不含订阅数据；写失败静默、不影响功能。托盘仅 Windows 可用；`COSTCRAFT_GUI_PREVIEW` 环境变量存在（截图/演示模式）时禁用。**根因与修复**：曾出现 `NIM_ADD` 三次重试均 `ok=0 err=5`（`ERROR_ACCESS_DENIED`）——原因是**程序所在目录被标为低完整性（`Mandatory Label\Low Mandatory Level`）**，低完整性进程无权向通知区注册图标；把项目目录完整性提到 Medium（`icacls <目录> /setintegritylevel "(OI)(CI)M"`，需管理员权限）后 `NIM_ADD ok=1`，托盘正常。恢复窗口时由托盘线程用 Win32 `ShowWindow(SW_RESTORE)` 直接恢复主窗口（egui 视口命令在「已隐藏+已最小化」下不生效，会导致防抖超时后被误判成再次最小化而重新藏回托盘）。 排查辅助：隐藏诊断子命令 `costCraft tray-probe`（不开 GUI，在主线程逐组试验 `Shell_NotifyIconW(NIM_ADD)` 的参数组合并写 `<数据目录>/tray-probe.log`）用于排查 `NIM_ADD err=5`。
- 窗口从别的应用切回时自动重读本地数据；桌面端与 CLI 共用同一份 `subscriptions.json`。界面预览见 `assets/preview_main.png`（合成测试数据截图）。

**同步账号**：点桌面端顶栏「同步账号」（等价于命令行 `costCraft sync`）：程序弹出一个 WebView2 窗口，**依次打开四家页面**——ChatGPT 账单页（`https://chatgpt.com/settings/billing`）→ Google 订阅页（`https://myaccount.google.com/subscriptions`）→ WorkBuddy 个人中心「套餐与积分」页（`https://www.workbuddy.cn/profile/plans-usage`，v0.5.0 新增）→ DeepSeek（v0.10.0 起优先走官方 API 直连，见「四·补3」；未配置 API Key 或 Key 无效时仍打开 `https://platform.deepseek.com/usage` 余额型网页），每页文本稳定且解析成功才进入下一页，读取页面文字自动解析并写回 `subscriptions.json`，完成后窗口自动关闭。
- **静默同步（v0.10.0）**：同步窗口默认开在**屏幕外**（`-3400,-2400`，不抢前台不占屏幕），登录态有效时全程无感读数并自动关窗；只有遇到未登录/登录失效需要用户操作时，窗口才移回屏幕内（`set_outer_position`，不抢前台焦点）等待登录。`sync --show` 可强制窗口显示在屏幕内（调试用）。
- 首次使用需在弹出窗口里自己登录一次（ChatGPT / Google / WorkBuddy / DeepSeek 各自一次；密码/验证码不经过程序；DeepSeek 未登录会跳 `/sign_in`，窗口里登录后自动回 `/usage`）；登录态存于 WebView2 用户数据目录（独立于日常浏览器，跨进程复用，无需重复登录）。默认位置 `%LOCALAPPDATA%\costCraft\web`（本地缓存，不放 Roaming——实测 `%APPDATA%\Roaming\costCraft\web` 会报 `0x800700AA 请求的资源在使用中`），第一候选创建失败时自动回退到 `<exe目录>\costCraft-data\web`；设了 `COSTCRAFT_DATA_DIR` 时只有 `<数据目录>\web`。
- 解析内容：
  - **ChatGPT**：套餐名（Plus / Pro / Go / Team / Business / Enterprise / Free）、到期或续订日期、是否自动续费、最近一笔已支付金额与币种、计费周期（由已支付日期与到期日推算）。
  - **Google**：方案行（如 `Google AI Pro (5 TB)`）与续订日期；该页不显示金额与周期（已有值不覆盖）。
  - **WorkBuddy**：套餐名取「Buddy One」行（如 `Buddy One VIP` / `Buddy One 标准版`）→ 记录名 `WorkBuddy <套餐>`、服务商 `腾讯`、套餐 = 该行；周期由「连续包月 / 连续包季 / 连续包年 / 月付 / 季付 / 年付」推 monthly / quarterly / yearly；自动续费按页面按钮文案判断（出现「关闭自动续费」= 当前开启 → true；出现「开启自动续费」或「已关闭自动续费」→ false；无关键字时「连续包月 / 包年」默认 true）；到期日取套餐块后第一条「到期时间 YYYY/MM/DD HH:MM:SS」→ `YYYY-MM-DD`。**该页不显示金额与币种：`price` 留空、`currency` 为空，不猜**（已有值不覆盖）。页面未登录会停在登录页（标题/命令行提示「请登录 WorkBuddy」），登录后自动回跳继续读；若登录后落在其它 WorkBuddy 页面，会回到「套餐与积分」再读一次。
  - **DeepSeek（余额型，v0.6.0）**：记录 `kind = "balance"`、`name = DeepSeek 余额`、`service = DeepSeek`、`plan = ""`、`price = None`、`cycle = None`、`expire = ""`、`auto_renew = false`；**余额**取「充值余额」之后第一条金额（如 `¥1,234.56` / `$56.78`）→ `balance = "1234.56"`，紧随的 `CNY` / `USD` 等大写币种 → `currency`；**累计消费**取「累计消费金额」之后第一条金额 → `total_spent`（可选，解析不到为 None 不报错）；「近 30 天 消费金额」统计块不当作余额、「赠送余额」等额外项忽略；页面必须出现「充值余额」否则按未登录/改版处理（→ 停在登录页等待或超时）。金额只存字符串（去符号与千分位逗号、保留原小数位），不参与计算。
- 写入规则：按来源键（`chatgpt` / `google` / `workbuddy` / `deepseek`）匹配已有记录——没有则新建；已有则更新套餐/到期日/自动续费等，**保留备注、起始日与历史记录**，到期日变化时追加一条 `sync` 历史；重复同步不产生重复记录（幂等）。**余额型（DeepSeek）**：新建时 `history` 记一条 `{action:"add", to:"", note:"账号同步"}`；已有则就地更新 `balance / currency / total_spent / name / service / updated_at`，**不追加 history**（余额每次都在变，不刷历史）、不碰 `expire`；余额与累计消费都没变算「未变」（不动 `updated_at`）。
- 单页等待上限 240 秒；未登录/登录失效时窗口标题与命令行会提示「请在窗口中登录」；超时、关窗或解析失败一律**保留旧数据不动**，返回码 1。
- **同步时间戳（M6）**：四家全部解析成功且写库成功时，`Db` 的 `last_sync_ts`（UNIX 秒）与 `last_sync_at`（本地 `YYYY-MM-DD HH:MM`）更新为真实系统时间（不读 `COSTCRAFT_TODAY`）；任何失败/超时/解析失败都不改这两个字段。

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
costCraft sync [--if-due] [--auto] [--show]
                              同步账号：窗口默认屏幕外静默读取（需要登录时移回屏幕内），
                              依次读取 ChatGPT 账单页、Google 订阅页、WorkBuddy 套餐与积分页；
                              DeepSeek 余额优先走官方 API 直连（配置了 API Key 时不开网页），
                              未配置/Key 无效自动回退网页读取（已登录会自动读取并关闭）
                              --if-due / --auto：距上次成功同步不足 24 小时则直接打印
                              「未到同步时间（上次 …），跳过」并返回 0（不弹窗、不建 WebView）
costCraft key <set|clear|list>
                              API Key 凭据管理（本机 keys.json，脱敏展示，不回显明文）
                              key set deepseek sk-...    设置 DeepSeek API Key（需 sk- 开头）
                              key clear deepseek         清除 DeepSeek API Key
                              key list                   列出已配置 / 未配置（脱敏）
costCraft price <set|clear|list>
                              计价基准管理（M11，官方美元标价 = 标准成本；实际扣款仅参考）
                              price set 1 20.00    设 #1 官方美元标价 $20.00（校验数字）
                              price clear 1        #1 回退按同步价格计价
                              price list           列出所有记录的计价基准（官方价 / 实际价）
costCraft cost [--by-month] [--trend N] [--forecast M]
                              花费报表：多币种统一折算成人民币（CNY）
                              总月均 / 总年化 / 累计已花费（保守口径）/ 按币种 / 按服务占比 / 逐条明细
                              --by-month：额外输出近 6 个月每月折合支出（按周期推算）
                              --trend N / --forecast M（默认 6+6）：月度支出趋势——近 N 个月实际支出
                              与未来 M 个月预计支出（自动续费假设；余额型与一次性不计入）
costCraft rate list             列出汇率表（币种 / 定点汇率 / 生效日期 / 来源）
costCraft rate set <CUR> <定点值> [--as-of YYYY-MM-DD] [--source manual]
                              设置某币种兑人民币汇率（定点字符串，4 位小数，如 7.1000）
costCraft rate rm <CUR>         删除某币种汇率
```

> 花费计算的完整口径（基准币种 / 汇率表 / 月均与年化 / 累计保守口径 / 精度 / 缺汇率处理 / 已知限制）见「四·补、M7 花费计算」章节。

**自动同步 / 计划任务（M6，v0.7.0）**：
- 桌面端自带自动同步（见上文「桌面端」）：启动查一次 + 开着时约每 60 秒检查，到期（从未同步或距上次成功 ≥ 24h）自动跑；失败冷却 30 分钟；无需额外配置。
- 不想常开桌面端时，可用 Windows 任务计划程序 / 开机脚本定时调用 CLI：`costCraft.exe sync --auto`（别名 `--if-due`）——距上次成功同步不足 24 小时直接打印「未到同步时间（上次 …），跳过」返回 0，到期才真正弹窗同步。示例（每天 09:00，登录用户会话内运行）：
  ```bat
  schtasks /Create /TN "costCraft 自动同步" /SC DAILY /ST 09:00 /TR "\"F:\_apps\costCraft\costCraft.exe\" sync --auto"
  ```
  （本工具不自动创建计划任务，仅提供用法；计划任务需在用户已登录的桌面会话里跑，WebView2 才能显示窗口。）

**余额型记录（DeepSeek）在 CLI 里的表现（v0.6.0）**：
- `list`：到期日列显示 `—`、剩余列显示 `¥<余额> CNY`、状态列显示 `余额`（终端里为亮青色）、周期 `-`、价格列显示 `累计 ¥<累计> CNY`（无则 `-`）、自动续费 `-`；排序稳定排在订阅型之后。`print_summary` 末尾追加「· 余额型 N」，到期四态（已过期 / 今天到期 / 临期 / 正常）计数**不含**余额型。
- `check`：默认**不包含**余额型（它不会到期）。
- `renew <id>`：余额型报错「#id 余额型记录无需续费，可重新同步或编辑」，退出码 2。
- `show <id>`：打印 `类型: 余额型`、`余额`、`累计消费`（有则）、`最后同步`（= updated_at）、`同步来源` 与历史。
- `add` 仍只建订阅型；`export` 原样带出 `kind / balance / total_spent` 新字段。
- `show <id>` 末尾另打印数据库级「上次同步: YYYY-MM-DD HH:MM」（从未同步为 `—`，M6 v0.7.0）。

示例：

```text
costCraft add "ChatGPT Plus" --service openai --plan Plus --price 20 --currency USD --cycle monthly --start 2026-12-05 --expire 2027-02-01 --auto-renew
costCraft add "Gemini Advanced" --service google --price 19.99 --currency USD --cycle monthly --expire 2027-01-01 --note "已取消自动续费"
costCraft check --days 14
costCraft renew 1
costCraft cost --trend 6 --forecast 6
costCraft sync
```

- **数据文件**：`subscriptions.json` 默认在 `%APPDATA%\costCraft\`；设了环境变量 `COSTCRAFT_DATA_DIR` 时只用该目录（测试/覆盖用）。未设时数据目录三级回退：`%APPDATA%\costCraft` → `%LOCALAPPDATA%\costCraft` → `<exe目录>\costCraft-data`：
  - 读（`load_db`）：在候选目录里找存在的 `subscriptions.json`，取 mtime 最新的一份（同 mtime 取靠前候选）；都不存在 → 空库；
  - 写（`save_db`）：按候选顺序尝试（建目录 → 写临时文件 → rename 原子替换），第一个成功的落盘并在 `sync` 输出里打印**实际写入路径**；全失败才报错。
  - 内含个人价格/订阅信息，**不入 git**（`deliverables/costCraft-data/` 与 `backup/*.exe` 均已 gitignore）。
- **调试**：`COSTCRAFT_TODAY=YYYY-MM-DD` 覆盖「今天」（复现/测试用）；`NO_COLOR=1` 关闭终端颜色；`COSTCRAFT_SYNC_TIMEOUT=<秒>` 调整同步单页等待上限（默认 240，最小 5，测试用）；`--web-probe [url]` 为 M3 探针（打开指定页面并把页面文字落到 `<数据目录>\web\web-probe.json`，调试解析用）；GUI 截图核对开关：`COSTCRAFT_GUI_PREVIEW=add|edit|editbal|confirm|toast|toast_err|formerr|cost|cost_rate|apikey|price` 启动即打开对应弹窗/Toast/表单错误态/花费视图/汇率编辑弹窗/API Key 设置弹窗/官方美元标价弹窗（**存在该环境变量即禁用自动同步**，截图/演示用），`COSTCRAFT_GUI_QUERY=<文本>` 预填搜索框（仅开发核对用，不写数据）。
- **样例**：`data/subscriptions.example.json`（虚构数据，入库作 fixture）：3 条（ChatGPT Plus 月付自动续、Gemini Advanced 月付已取消续费、Claude Pro 年付）；`data/rates.example.json`（虚构汇率表，入库作 fixture）：USD `7.1000` / PHP `0.1280`。**真实汇率表不入库**（`.gitignore` 已排除 `/data/rates*.json`，保留 `!data/rates.example.json`）。

## 四、数据模型（`subscriptions.json` v1）

```json
{
  "version": 1,
  "last_sync_ts": 1798527600,
  "last_sync_at": "2026-12-29 15:00",
  "subscriptions": [
    {
      "id": "1", "name": "ChatGPT Plus", "service": "OpenAI", "source": "chatgpt",
      "kind": "subscription", "balance": null, "total_spent": null, "plan": "Plus",
      "price": "20.00", "currency": "USD", "cycle": "monthly",
      "start": "2026-12-05", "expire": "2027-02-01", "anchor_day": 5,
      "auto_renew": true, "note": "",
      "created_at": "2026-12-05", "updated_at": "2026-12-05",
      "history": [{"date": "2026-12-05", "action": "add", "from": "", "to": "2027-02-01", "note": ""}]
    },
    {
      "id": "5", "name": "DeepSeek 余额", "service": "DeepSeek", "source": "deepseek",
      "kind": "balance", "balance": "88.66", "total_spent": "321.45", "plan": "",
      "price": null, "currency": "CNY", "cycle": null,
      "start": "", "expire": "", "anchor_day": null,
      "auto_renew": false, "note": "",
      "created_at": "2026-12-29", "updated_at": "2026-12-29",
      "history": [{"date": "2026-12-29", "action": "add", "from": "", "to": "", "note": "账号同步"}]
    }
  ]
}
```

- `expire` 为「到期日 / 下次扣费日」（本地日历日 `YYYY-MM-DD`）；`days_left = expire - today` 按日历日整数差计算，不受时区/时分秒影响。
- `anchor_day`：首次由 `expire` 日号确定；按月/季/年推进时保持锚定（1/31 → 2/28 → 3/31）。
- `price` 存字符串（原样记录，不参与计算）；`cycle` 可为空（仅 `renew` 时需要按月推进）。
- `last_sync_ts` / `last_sync_at`（M6 新增，均可缺省，老数据默认 `0` / `""`）：上次**成功**同步的 UNIX 秒与本地时间展示串 `YYYY-MM-DD HH:MM`（`0` = 从未同步）；只有 `sync` 四家全部解析成功并写库成功才更新（失败/超时/解析失败不动），用真实系统时间（`COSTCRAFT_TODAY` 不影响）；自动同步到期判定 `last_sync_ts == 0 || now - last_sync_ts >= 86400`。
- `kind` / `balance` / `total_spent`（M5b 新增，均可缺省，老数据反序列化为 `""` / `null` / `null`）：`kind` 为 `""` 或 `"subscription"` 视作订阅型（有到期日）；`"balance"` 为余额型（DeepSeek 等，无到期日/周期/价格，`balance` 为当前余额字符串、`total_spent` 为累计消费字符串，均为不参与计算的数值串）。
- `source`（M3 新增，可缺省）：账号同步来源键——`chatgpt` / `google` / `workbuddy`（v0.5.0）/ `deepseek`（v0.6.0）/ 空（手工记录）；老数据无此字段按空处理，可正常反序列化。同步只按 `source` 匹配记录：无则新建（`history` 记 `add`，备注「账号同步」）；有则更新 name/service/plan/price/currency/cycle/expire/anchor_day/auto_renew，**保留 note、start、history**，`expire` 有变化时追加 `{action:"sync", from:旧, to:新, note:"账号同步"}`；数据无变化则不改 `updated_at`、不追加历史。

## 四·补、M7 花费计算（多币种统一折算成人民币 CNY）

### 口径四条（老大 2026-12-29 定）

1. **基准币种 CNY**：所有金额先折算成人民币再汇总。CNY 为基准币种，汇率恒为 `1:1`（**不需要**在汇率表里维护）。
2. **汇率来源：手动维护的汇率表** `<数据目录>\rates.json`（**本版不联网取汇率**，只留接口与说明）：

   ```json
   {"version":1,"rates":{"USD":{"rate":"7.1000","as_of":"2026-12-29","source":"manual"}}}
   ```

   `rate` 是**定点字符串**（4 位小数，内部转成放大 10000 倍的整数，**禁止 f64**）；`as_of` 是生效日期；`source` 是来源标记（当前只有 `manual`）。文件损坏 / 币种代码非法 / 汇率值不合法 → **明确报错**，不静默按 1:1 处理。
3. **月均成本（折合 CNY）**：`monthly` = 原价；`quarterly` = 原价 / 3；`yearly` = 原价 / 12；**`once`（一次性）与余额型（`kind="balance"`，如 DeepSeek 按需充值）不计入月均**，在明细里单列。**年化 = 月均 × 12**。
4. **累计已花费（折合 CNY）· 保守口径**：从 `start`（无 `start` 则用 `created_at`，两者都无则该条累计不计）到今天之间**已完成的整周期数 × 原价 × 汇率**；**当前未走完的周期不计**；**已取消自动续费（`auto_renew=false`）的记录到 `expire` 为止**（`expire` 已过则按 `expire` 截断计算）。周期边界按 `date::add_months` 锚定起始日的日号推进（1/31 → 2/28 → 3/31），年费先折月均再乘周期数（12 个月一周期）。

**金额精度**：全程**整数最小单位（分）**运算，中间值用 `i128`；展示层才四舍五入到分；**明细之和 = 总额**（单测断言）。

**缺汇率处理**：某条记录的原币种没有汇率时，该条折算显示「缺汇率 XXX」并**排除出汇总**，同时在汇总行明确提示缺哪几种币种（`⚠ 缺汇率：PHP、USD`）；**不允许按 1:1 蒙混**。缺价格的记录同样排除并单独提示条数。

### 命令行用法

```text
costCraft cost [--by-month] [--trend N] [--forecast M]
                                花费报表：多币种统一折算成人民币（CNY）
                                总月均 / 总年化 / 累计已花费（保守口径）/ 按币种 / 按服务占比 / 逐条明细
                                --by-month：额外输出近 6 个月每月折合支出（按周期推算）
                                --trend N / --forecast M（默认 6+6）：月度支出趋势（见「四·补2」）
costCraft rate list             列出汇率表（币种 / 定点汇率 / 生效日期 / 来源）
costCraft rate set <CUR> <定点值> [--as-of YYYY-MM-DD] [--source manual]
                                设置某币种兑人民币汇率（定点字符串，4 位小数，如 7.1000）
costCraft rate rm <CUR>         删除某币种汇率
```

示例（合成数据，`COSTCRAFT_DATA_DIR` 指向测试目录）：

```text
花费报表 · 基准币种 CNY ｜ 今天 2026-12-29
汇率来源：手动维护 …\rates.json（2 个币种；CNY 为基准币种，汇率恒为 1:1）

总月均成本（折合 CNY）      ¥306.00
总年化成本（折合 CNY）      ¥3,672.00
累计已花费（保守口径）      ¥1,342.00
（累计口径：已完成整周期数 × 原价 × 汇率；当前未走完的周期不计；不含一次性与余额型）

按币种明细：
  币种 条数 原价合计     折合月均     折合年化     累计已花费
  CNY  1    1,200.00 CNY ¥100.00      ¥1,200.00    ¥1,200.00
  PHP  1    500.00 PHP   ¥64.00       ¥768.00      ¥0.00
  USD  1    20.00 USD    ¥142.00      ¥1,704.00    ¥142.00

按服务占比（按折合月均）：
  OpenAI  ¥142.00         46.4%  ███████████
  腾讯    ¥100.00         32.7%  ███████
  Google  ¥64.00          20.9%  █████
```

### 桌面端「花费」视图

- 顶栏新增**两段切换**「订阅 | 花费」（订阅视图行为完全不变；**切视图不丢筛选与搜索状态**）。
- **花费视图**自上而下：4 张 KPI 卡（总月均 ¥ / 总年化 ¥ / 累计已花费 ¥ / 缺汇率记录条数）→「按服务占比」条形列表（纯色块 + 百分比）→「逐条明细」表（名称 / 原价 / 币种 / 汇率 / 折合月均 / 折合年化 / 累计已花费，金额右对齐）→「按需充值 · 不计入月均」块（余额型记录显示余额与累计消费）→「汇率表」小节（列出各币种汇率 + 「编辑汇率」按钮）。
- **汇率编辑弹窗**：填币种 / 汇率 / 生效日期 / 来源，保存写入 `<数据目录>\rates.json`（同目录的 `subscriptions.json` 同级；`COSTCRAFT_DATA_DIR` 覆盖时写到该目录）。
- 截图核对开关：`COSTCRAFT_GUI_PREVIEW=cost`（直接进花费视图）、`COSTCRAFT_GUI_PREVIEW=cost_rate`（花费视图 + 汇率编辑弹窗）。

### 已知限制

- **汇率手动维护**：本版不联网取汇率，汇率要自己维护；汇率过期由人判断（`as_of` 只是记录，不自动失效）。
- **累计为保守口径**：只算「已完成的整周期数」，当前未走完的周期不计；**未实现「日均摊销」**（不做按天摊销的时间加权）。
- **余额型不计**：DeepSeek 等按需充值记录只显示余额与累计消费，**不计入月均 / 年化 / 累计**。
- **币种缺失即排除**：缺汇率（或缺价格、缺币种）的记录被排除出汇总并显式提示，不会按 1:1 蒙混。
- 一次性（`once`）记录不计入月均与累计，仅在明细里标注原因。
- 累计周期边界按**起始日的日号**锚定推进（与记录里的 `anchor_day` 无关）；若记录的 `expire` 与 `start + 周期` 不一致（例如同步来的记录 `expire` 是真实扣费日、`start` 是建档日），周期数会偏保守（可能少算）。

## 五、目录结构（PES 标准英文六件套）

- `PES协同模式/`：目录 junction → `D:\_workspace\_liuyang\.experts\PES`
- `src/`：`main.rs`（入口：无参数 → GUI；带子命令 → CLI 命令与表格输出）、`gui.rs`（egui/eframe 桌面端，含「同步账号」按钮 + M7「订阅 | 花费」两段切换与花费视图）、`cost.rs`（M7 / M8 花费计算：汇率表读写（定点 4 位小数）、月均/年化/累计折算纯函数、汇总与缺汇率排除 + 月度趋势 `monthly_series`（近 N 月实际 + 未来 M 月预计）+ 单测）、`sync.rs`（M3 / M5a / M5b 账号同步：`parse_chatgpt` / `parse_google` / `parse_workbuddy` / `parse_deepseek` 纯函数解析 + WebView2 四页顺序拉取 + 按 `source` 合并入库（含余额型）+ 单测）、`webprobe.rs`（`--web-probe` 调试探针，与 `sync.rs` 共用 WebView2 用户数据目录与 `--no-sandbox`）、`model.rs`（数据模型/存取/本地日期）、`date.rs`（日历日算法：解析/天数差/按月锚定）+ 单元测试
- `assets/` + `scripts/gen_icon.py`：应用图标（深蓝圆角方底 + 白色日历 + 琥珀勾选徽章；16–256 多尺寸 `icon.ico`、`icon_64.rgba`、`icon_256.png`）；`assets/preview_main.png`（v0.9.0 花费视图预览，含「支出趋势」柱状图与余额型卡片，合成数据截图）；`build.rs` 嵌入 PE 图标与版本资源（v0.9.0 / LIUYANG / costCraft）
- `memory/`：项目台账 `MEMORY.md`；`backup/`：`版本备份台账.md`；`scripts/`：`build.ps1` + `README_scripts.md`
- `data/`：`subscriptions.example.json`（样例）；真实数据不入库；`data/private/`（gitignored）放实测用数据目录与 WebView2 登录态（`web-probe/web`）
- `deliverables/`：`costCraft.exe`（release，v0.9.0，GUI 子系统）；`deliverables/costCraft-data/`（exe 旁回退数据/登录态目录，gitignored）；`backup/costCraft-v0.3.0.exe`（旧版快照，不入库）
- `reference/`：只读参考资料

## 五·补、M4 界面设计规范（设计 token 与截图验收）

> 代码位置：`src/gui.rs`（`Palette` / `setup_fonts` / `apply_style` / 自绘控件 `button_sized`、`pill`、`chip`、`segmented`、`search_box`、`toggle`、`close_button`、`record_card`）。

| 类别 | 取值 |
|---|---|
| 画布底 | `#F3F5F9`（冷调浅灰蓝）；卡片 `#FFFFFF`；发丝边 `#E5E8F0`（hover `#C9D2E6`） |
| 文字 | 正文墨色 `#141A2E`；次要 `#6B7385`；占位/最弱 `#9AA1B2` |
| 主色 | 靛蓝 `#3B63E8`（hover/按下 `#2F4FC4`）；浅底 `#E7ECFC`（hover `#DBE3FC`） |
| 状态色 | 正常绿 `#1E9E6A`；临期琥珀 `#D9820C`；今天到期蓝 `#3B63E8`；已过期红 `#DC4C4C`；浅底徽章 = 该色 12% 与白混合（不透明浅色） |
| 中性底 | 分段轨道 `#E8EBF2`；chips `#F1F3F8` |
| 字体 | 常规 `C:/Windows/Fonts/msyh.ttc`（Proportional 首位）；粗体 `C:/Windows/Fonts/msyhbd.ttc` 注册为 `FontFamily::Name("cjk_bold")`；缺粗体回退常规，缺全部系统字体时回退 egui 默认字体（保证 Family 可解析） |
| 字号 | 品牌 24 粗 · 副标题/徽标 11–12.5 常规 · KPI 数字 28 粗 · KPI 标签 12.5 · 卡片名 16 粗 · 到期日期 16 粗 · 正文 13 · 辅助 11–12.5 |
| 圆角 | 卡片 14 · KPI 卡 14 · 弹窗 16 · 头像块 12 · 按钮 10（小按钮 8）· 输入框 8 · chips 6 · 胶囊 10/全圆 |
| 阴影 | 卡片 `offset[0,2] blur12` 墨色 6%；弹窗 `offset[0,14] blur48` 墨色 27%；Toast `offset[0,6] blur24` 墨色 16% |
| 间距 | 面板内边距 上下 18/16 左右 24；顶栏高 54；区块间距 12–14；卡片间距 10；卡片内边距 16×12 |
| 按钮 | 主按钮（主色填充白字）/ 次要（白底发丝边）/ 幽灵（无底，hover 浅灰底）/ 软按钮（浅主色底主色字）/ 描边 / 描边危险（hover 红底红字）/ 危险实底；标准高 36、小按钮 28 |
| 交互 | 按钮/可点卡片/分段/关闭/开关 hover 时手型光标；KPI 卡 hover 浅底 + 边框加深；记录卡 hover 主色描边微亮；所有 hover/按下态均自绘，不依赖 egui 默认 Button |
| Toast | `Area` 浮层（`Order::Foreground`、`interactable(false)`）右下角锚点，约 4 秒自动消失（`Instant` + `ctx.request_repaint_after`） |
| 弹窗 | `egui::Modal`（自带半透明墨色遮罩 + 拦截背景点击 + 点遮罩/Esc 关闭），自定义圆角 16 白卡 Frame + 阴影 |

## 四·补2、M8 月度支出趋势（近 N 月实际 + 未来 M 月预计）

> 代码位置：`src/cost.rs` 的 `monthly_series(subs, rates, today, past_months, future_months) -> TrendSeries`（纯函数）与 `src/gui.rs` 的 `cost_trend_chart`。

- **实际（actual）**：对每条订阅型记录（kind ≠ "balance"、cycle 有值、price 有值、start / created_at 至少一个合法），从起始日起第 k 期（k = 0,1,2,…）：第 0 期扣费日 = 起始日当天（**起始当月即扣 → 算**），k ≥ 1 = `date::add_months(起始日, k×周期月数, anchor_day)`；月桶 = 扣费日的 `YYYY-MM`；只统计扣费日 ≤ today（**含 today 当天**）的扣费；`auto_renew=false` 的记录到 `expire` 截断（同 M7 `effective_end`）。月桶金额 = 各记录当月扣费折合 CNY 之和。
- **预计（forecast）**：扣费日 > today 的后续各期，假设**自动续费按当前周期与汇率持续**；`auto_renew=false` 的记录扣费日 ≤ expire 才计（expire 缺失/非法 → 不产生预计）。月桶 = 今天之后 M 个月。
- **排除项**：余额型（kind="balance"）、一次性（once）不计入（与月均口径一致）；缺汇率币种整条排除并记入 `missing_currencies`（去重排序）。
- **与 M7 累计口径的差异**：M7「累计已花费」为保守口径（从第 1 期起、当前未走完周期不计）；趋势把**起始当月视为一次扣费**（k=0），两者数字可能略有差异，属口径设计。
- **GUI**：花费视图「按服务占比」与「逐条明细」之间为「支出趋势」柱状图——近 6 个月实际（主色实心条）+ 未来 6 个月预计（浅色 + 描边条），柱顶千分位金额、x 轴 `YY-MM` 短标签、hover 显示精确值、图例与口径说明；柱宽按条数均分（最多 12 根），960 默认宽与 820 最小宽均不挤压。
- **已知限制**：预计基于「自动续费按当前周期持续」的假设（实际可能涨价/降档/取消）；汇率手动维护，不联网更新；预计不含「今天之后、本月内」的剩余扣费（从下个月起算）；趋势与 M7 累计口径的起始期差异见上。

**截图验收办法（不占鼠标、不抢前台）**：用 `COSTCRAFT_DATA_DIR=<合成数据目录>` + `COSTCRAFT_TODAY` 启动 GUI（可叠加上述 `COSTCRAFT_GUI_PREVIEW`/`COSTCRAFT_GUI_QUERY`），用 Win32 `PrintWindow(hwnd, hdc, 2 /*PW_RENDERFULLCONTENT*/)` 截取窗口位图（glow/OpenGL 窗口对 `WM_PRINT` 无效，必须 `PrintWindow`），按窗口 PID 找窗口并 `PostMessage(WM_CLOSE)` 关闭；截图与测试数据放 `data/private/gui-m4/`、`data/private/gui-m5b/`、`data/private/gui-m6/`、`data/private/cost-m8/`（gitignored），仅主界面预览压缩后放 `assets/preview_main.png` 入库。

## 四·补3、M10 让同步更省事（DeepSeek API 直连 + 静默同步，v0.10.0）

> 回应老大诉求「最好只登录一次、能持续很长时间、不用再登录、或开页面」。代码位置：`src/keys.rs`（凭据存储）、`src/sync.rs` 的 `try_deepseek_api` / `deepseek_api_outcome`、`src/gui.rs` 的 `apikey_modal`。

- **DeepSeek API 直连**：配置 API Key 后，`sync` 在建 WebView 窗口**之前**先调官方接口 `GET https://api.deepseek.com/user/balance`（`Authorization: Bearer <key>`，15 秒超时）：成功 → 直接解析 `balance_infos[].total_balance / granted_balance / topped_up_balance / currency / is_available` 写库，**DeepSeek 阶段完全不开网页**（其余三家照常走网页；全部解析成功才更新 `last_sync_*`）；Key 无效（401/403）或接口异常 → 自动回退原有网页流程，行为与 v0.6.0 一致。`is_available=false` 时余额按 `0.00` 记录。
- **合并规则（v0.10.0 修）**：API 直连路径不带「累计消费」，合并时**保留库里已有的 `total_spent`**（只在网页解析出值时覆盖）；赠金/充值余额明细写入 `balance_granted / balance_topup` 并参与「未变」判定（幂等）。
- **凭据存储**：`<数据目录>\keys.json`（`{"version":1,"keys":{"deepseek_api_key":"sk-…"}}`，JSON 键名固定 `<service>_api_key`），原子写（tmp→rename）；不入 git、不上传；CLI 与 GUI 一律**脱敏展示**（`sk-TE…2345`），任何日志/报错不回显明文。CLI：`costCraft key set deepseek sk-…` / `key clear deepseek` / `key list`；GUI：DeepSeek 余额卡 `Key` 按钮 → 设置弹窗（密码框输入 + 已存 key 脱敏提示 + 保存/清除已存/取消，保存后按钮变 `Key ✓`）。
- **静默同步**：`sync` 窗口默认开在屏幕外（`LogicalPosition(-3400,-2400)`），登录态有效时全程无感（不抢前台、不占屏幕），读完自动关窗；`need_onscreen` 置位（任一家未登录/需要操作）时把窗口移回屏幕内 `(100,100)` 等待登录——即「登录一次、之后长时间无感同步」。`--show` 强制屏幕内（调试）。
- **已知限制**：API Key 在本机明文存于 `keys.json`（个人电脑、数据目录与订阅数据同级别敏感，均已 gitignore）；DeepSeek 官方接口同样有约 5 分钟延迟；其余三家仍需网页登录态（WebView2 profile 持久化），暂无官方账单 API。

## 四·补4、M11 计价基准——官方美元标价（v0.11.0）

> 老大定的口径（2026-12-29）：ChatGPT Plus（$20/月）、Google AI Pro（$19.99/月）这类订阅**按官方公开美元标价折算人民币**作为「标准成本」，**实际扣款（如 PHP 渠道价）只作参考展示**，稍有误差没关系。代码位置：`src/model.rs` 的 `pricing` / `official_price` 字段、`src/cost.rs` 的 `pricing_basis` / `set_official_price` / `suggested_official_price`、`src/main.rs` 的 `cmd_price`、`src/gui.rs` 的 `price_modal`。

- **每条记录的计价基准**：`pricing`（`""`/`"sync"` = 按同步价格字段计价，默认，老数据兼容；`"official_usd"` = 按官方美元标价）与 `official_price`（USD 数字字符串，如 `"20.00"`）。`pricing == "official_usd"` 时月均/年化/累计/按币种汇总/趋势**全部按官方价 × USD 汇率**计算；同步拉到的 `price`/`currency` 照常更新，作为「实际扣款」参考展示，不参与折算。`official_price` 缺失/非法时回退按原价格字段计价，明细标注「官方价未设置」。余额型与一次性不受影响（照旧不计月均）。
- **同步不改计价基准**：`apply_parsed` 只更新实际扣款字段（price/currency/expire 等），**从不改写 `pricing` / `official_price`**（官方价只由用户设置）；同步新建的记录 `pricing = ""`。
- **缺汇率规则（M11 简化）**：官方计价条目只需要 **USD** 汇率；PHP 等原币种汇率不再需要（缺汇率提示按计价币种报）。老大可以 `rate rm PHP`。
- **CLI**：`costCraft price set <id> <usd>`（校验数字，余额型拒绝）、`price clear <id>`、`price list`（逐条列 计价基准 / 实际扣款 / 周期）；`cost` 报表逐条明细加「计价」列（`官方 $20.00` / `官方价未设置` / `实际`）与「实际扣款」列，有官方价条目时汇总行追加「（计价基准：官方美元标价（N 条）；实际扣款仅供参考，略有误差属渠道/地区差价）」。
- **GUI**：花费视图逐条明细行含「计价」列（官方价主色粗体）与「实际扣款」列；行尾「官方价 / 官方价 ✓」按钮 → 弹窗输入 USD 金额（预填内置建议值，可「清除（回退实际价）」）；编辑订阅弹窗（订阅型）加「计价基准」选项（按同步价格 / 官方美元标价 + USD 输入）。内置建议表（代码常量，仅预填，不自动写入）：ChatGPT Plus → $20.00、Google AI Pro → $19.99。
- **老大实际操作指南（两步）**：① 桌面端进「花费」视图 → ChatGPT Plus 行点「官方价」→ 填 `20.00` 保存；Google AI Pro 行点「官方价」→ 填 `19.99` 保存（CLI 等价：`costCraft price set 1 20.00`、`price set 2 19.99`）；② `costCraft rate rm PHP`（PHP 渠道价不再参与折算）。此后 `cost` / 花费视图的月均/年化/累计即按官方美元标价（标准成本）口径；同步照常刷新实际扣款，不影响数字。
- **已知限制**：官方标价是「当前公开价」，平台调价后需手动 `price set` 更新（官方价可随时改）；官方价与实际扣款的差值不计入任何统计（纯展示）；周期仍沿用记录 `cycle`（官方价按该周期折算月均）。

## 六、边界、已知限制与风险

1. **数据敏感**：订阅记录、价格、到期日只存本机；`data/subscriptions*.json`、`data/private/` 被 `.gitignore` 排除；日志与终端输出不打印邮箱/姓名/地址/卡号等页面内容；账号同步只读取**当前登录账号可见的订阅页文字**，不代管账号密码、不保存页面文本（`--web-probe` 调试探针除外，落盘仅在本地 `data/private`）。
2. **计算口径（M7 / M8）**：金额全程整数最小单位（分）运算，不用浮点累加；汇率手动维护（定点字符串 4 位小数），本版不联网取汇率；累计为保守口径（只算已完成的整周期数，**无日均摊销**）；余额型与一次性不计入月均与趋势；缺汇率/缺价格的记录排除出汇总并显式提示（不按 1:1 蒙混）。趋势的预计基于「自动续费按当前周期持续」假设，且不含「今天之后、本月内」的剩余扣费（从下个月起算）；趋势含起始当月扣费（k=0），与 M7 保守累计（从第 1 期起）口径不同。详见「四·补」「四·补2」章节。
3. **不越界**：只做本项目；不代管各平台账号密码、不抓取各平台账单凭证。
4. **账号同步的已知限制**：
   - **登录态**：首次需在弹出窗口里登录一次（ChatGPT / Google / WorkBuddy / DeepSeek 各自完成）；登录态存 WebView2 用户数据目录（默认 `%LOCALAPPDATA%\costCraft\web`，失败回退 `<exe目录>\costCraft-data\web`；`COSTCRAFT_DATA_DIR` 设了则为 `<数据目录>\web`），删除该目录即退出登录；登录失效/未登录时需在窗口里重新登录，超时或关窗则本次同步失败、旧数据不动。**不要**把该目录放 `%APPDATA%\Roaming`（WebView2 会报 `0x800700AA 请求的资源在使用中`，v0.3.2 起已不再尝试 Roaming）。
   - **WebView2 目录回退**：`sync` / `--web-probe` 按候选顺序尝试创建 WebView，某候选失败打印 `[sync] 候选 <dir> 创建 WebView 失败: <err>，换下一个` 再试下一个，全失败才报错（本地数据不动）；日志「登录态数据目录」为实际选中目录。首次在新位置使用需在窗口里登录一次（或把已有 `web` profile 复制过去播种登录态）。
   - **页面改版需维护解析**：解析规则写在 `src/sync.rs` 的 `parse_chatgpt` / `parse_google` / `parse_workbuddy` / `parse_deepseek`，平台改版导致解析不到时会超时报错；单测用合成 fixture 覆盖实测文本结构。
   - **Google 订阅页无金额与周期**：`myaccount.google.com/subscriptions` 只显示方案与续订日期，故 Google 记录的 `price`/`currency`/`cycle` 新记录留空、已有记录不覆盖（`one.google.com/subscriptions` 是 404，不能替代）。该页「非活跃」属于「与您的 Google 账号相关联的订阅」小节，不代表当前方案失效（解析时已忽略该小节）。
   - **DeepSeek 为余额型（v0.6.0）**：`platform.deepseek.com/usage` 只显示「充值余额」与「累计消费金额」（不显示到期日/周期/价格）：记录 `kind="balance"`、`expire=""`、`cycle=None`、`price=None`，不参与到期四态统计与 `renew`；余额每次同步都变，故**只在新建时记一条 history，更新不追加 `sync` 历史**；金额只存字符串不参与计算；真实余额不写进任何仓库文件/文档（测试 fixture 与截图均为编造金额）；页面数值有约 5 分钟延迟、按 GMT+8 显示。「近 30 天消费金额」块不会被当成余额。
   - **WorkBuddy 页无金额**：`www.workbuddy.cn/profile/plans-usage`（个人中心「套餐与积分」）不显示价格/币种，故 WorkBuddy 记录的 `price` 留空、`currency` 为空（已有值不覆盖）；平台积分/明细等其它数字不采集。WorkBuddy 为 SPA，文字取自 `body.innerText`（含「套餐与积分」「Buddy One …」「连续包月 · 到期自动续费」「关闭自动续费」「到期时间 YYYY/MM/DD HH:MM:SS」等行），解析按关键词查找、不依赖固定行号。
   - **ChatGPT 自动续费分支未实测**：已实测的是「已取消自动续订」（「将不再续订…直至 YYYY年M月D日」→ 不自动续费）；页面若为自动续费状态，按「下次续订日期 / 续订日期 / 将于 …」等关键词尽力解析并在 `parse_chatgpt` 单测用合成 fixture 覆盖，真实文案可能不同。
   - **ChatGPT 周期为推断值**：用最近一笔「已支付」日期与到期日比对（+1 月=月付、+3 月=季付、+12 月=年付），不匹配时记为未设周期。
   - **本机 WebView2 需 `--no-sandbox`**：本机 WebView2 渲染进程沙箱起不来会白屏，`webprobe.rs` / `sync.rs` 在 Windows 下已固定追加该参数。
5. **桌面端窗口形态（v0.3.1）**：release 为 GUI 子系统，双击只出桌面端主窗口（无黑色控制台）；副作用是从 cmd/PowerShell 直接跑 CLI 时命令可能立即返回提示符（GUI 子系统不阻塞 shell），需要等待或接管道时请用 `start /wait costCraft.exe ...`、`costCraft.exe ... | more` 或重定向到文件。debug 版不受影响。
6. **自动同步（M6）已知限制**：只在桌面端**运行期间**自动检查（启动时 + 开着时约每 60 秒）；关掉桌面端不会后台常驻（需要定时可用任务计划程序调 `sync --auto`，且须在已登录桌面会话里跑才能显示 WebView 窗口）；自动同步失败后本次运行内 30 分钟冷却（手动「同步账号」不受限）；`COSTCRAFT_GUI_PREVIEW` 存在时禁用自动同步；`last_sync_*` 只在四家全部成功并写库后更新，失败不会“提前记成已同步”；手动编辑/续费/删除记录不会改 `last_sync_*`。
7. **界面（M4 / M5b）已知限制**：仅用 egui/eframe 自绘，不引第三方 UI 组件库；遮罩为纯半透明（无背景模糊）；粗体依赖系统 `msyhbd.ttc`（缺失时退回常规字重，层级仍靠字号/颜色区分）；卡片列表超出一屏时滚动查看；窗口最小尺寸 820×560 下已验证 6 张 KPI 卡 / 6 段筛选 + 搜索 + 计数与今日同行 / 卡片不换行不重叠；界面字体全部为系统微软雅黑，不含 emoji/生僻符号（图标均为 painter 自绘，避免豆腐块）；不支持键盘快捷键（除弹窗 Esc 关闭）。
8. **后续**：提醒通知、汇率自动获取（联网）、日均摊销口径、订阅历史曲线等（按需）。

## 七、里程碑

- [x] M0 建项（2026-12-29）：序列号 `15c057a5`、专家包、英文六件套骨架、junction、git 首次提交
- [x] M1 记录 + 到期检测（2026-12-29，v0.1.0）：Rust CLI（`add/list/check/renew/show/remove/export`）；本地 JSON 原子写；日期算法单元测试 4 项全过；release exe 339,968 B（sha256 `4dbc2072…`）；冒烟测试覆盖添加中文名/过期/临期/续费/改期/删除/导出
- [x] M2 桌面端（2026-12-29，v0.2.0）：`src/gui.rs` egui/eframe 原生窗口（汇总卡片/筛选/卡片列表/新增编辑弹窗/续费/删除确认/聚焦重载）；同一 exe 无参数进 GUI、带参数走 CLI；应用图标（`scripts/gen_icon.py` + `build.rs` 嵌入）+ 版本资源；桌面快捷方式 `costCraft.lnk`；release exe 6,732,288 B（sha256 `aa11ff9b…`）；截图核对主界面与新增弹窗
- [x] M3 账号同步（2026-12-29，v0.3.0）：`src/sync.rs`（`parse_chatgpt` / `parse_google` 纯函数解析 + WebView2 单窗口顺序拉取 ChatGPT 账单页 → Google 订阅页 + 按 `source` 合并入库）；CLI `sync` 子命令与桌面端顶栏「同步账号」按钮（子进程，不阻塞界面）；`Subscription` 增加 `source` 字段（老数据兼容）；`cargo test` 13 项全过（新增 9 项解析/合并/兼容单测，全部合成 fixture）；端到端实测（已登录 WebView2 配置）：同步出 ChatGPT Plus（已取消自动续订，可用至 2027-03-01，最近已支付 PHP 500.00，月付）与 Google AI Pro (5 TB)（续订日期 2027-02-01 自动续费）两条，重复同步幂等（2 条不变）、改旧到期日后同步正确更新并追加 `sync` 历史且保留备注/起始日；release exe 7,315,968 B（sha256 `4c5e43a9…`，FileVersion 0.3.0.0，`ExtractIconExW` 1 组图标）；GUI 截图核对顶栏含「同步账号」
- [x] M3.1 消除双击黑框（2026-12-29，v0.3.1）：`src/main.rs` 加 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` + release 入口 `attach_parent_console()`（`AttachConsole(ATTACH_PARENT_PROCESS)` / `CONOUT$`，已有有效管道/重定向句柄时不干预）；`src/gui.rs` 同步子进程加 `CREATE_NO_WINDOW`；PE `Subsystem` 由 3（console）改为 2（GUI）；`cargo test` 13 项全过；release 管道/重定向输出、`sync` 端到端（未变 2）、双击式启动仅 1 个主窗口无控制台窗口均实测通过；release exe 7,316,992 B（sha256 `7e6ca885…`，FileVersion 0.3.1.0，`ExtractIconExW` 1 组图标）；旧 0.3.0 被占用时移至 `backup/costCraft-v0.3.0.exe`
- [x] M3.2 WebView2 配置改 LocalAppData + 多级回退（2026-12-29，v0.3.2）：修桌面端「同步账号」报 `创建 WebView 失败 … 0x800700AA 请求的资源在使用中`（根因：WebView2 用户数据目录放 `%APPDATA%\Roaming\costCraft\web` 不可靠）。`model.rs` 新增纯函数候选：WebView profile＝`COSTCRAFT_DATA_DIR` 设了则单候选 `<data_dir>/web`，否则 `[%LOCALAPPDATA%\costCraft\web, <exe目录>\costCraft-data\web]`；数据目录＝`COSTCRAFT_DATA_DIR` 或 `[%APPDATA%\costCraft, %LOCALAPPDATA%\costCraft, <exe目录>\costCraft-data]`，`load_db` 取 mtime 最新的 `subscriptions.json`、`save_db` 按序回退并返回实际写入路径（`sync` 打印实际路径）；`sync.rs`/`webprobe.rs` 按候选顺序建 WebView 并打印失败换下一个；`.gitignore` 增 `/deliverables/costCraft-data/`；已把已登录 profile 播种到 `%LOCALAPPDATA%\costCraft\web`（986 文件 / 76,804,745 B）与 `deliverables/costCraft-data/web`（986 文件 / 75M）。`cargo test` 16 项全过（新增 3 项：候选顺序、save 回退、load 取最新 mtime）；e2e：`COSTCRAFT_DATA_DIR` 单候选 `sync`「未变 2」、默认候选 LocalAppData 路径「未变 2」、第一 web 候选失败自动回退 exe 旁成功、数据目录第一候选不可写时写到第二候选；release exe 7,334,912 B（sha256 `66101e92…`，FileVersion 0.3.2.0，PE Subsystem 2，`ExtractIconExW` 1 组图标）
- [x] M4 桌面端界面改版（2026-12-29，v0.4.0）：参考 Dribbble / Awwwards / Behance 视觉与交互水准重做 `src/gui.rs`（功能全保留）——墨蓝 #3B63E8 + 琥珀设计 token、冷调浅灰蓝画布 #F3F5F9 + 纯白卡片 + 发丝边 #E5E8F0 + 轻阴影；微软雅黑常规 `msyh.ttc` + 粗体 `msyhbd.ttc` 注册为独立 Family `cjk_bold`（粗体标题 24 / KPI 数字 28 / 卡片名 16 / 正文 13 / 辅助 12）；顶栏图标 + 品牌 + 小徽标 + 三按钮；5 张可点 KPI 卡（选中主色描边浅底）；分段筛选 + 即时搜索 + 计数 + 今日；chips 记录卡片 + 状态色头像块 + 倒计时胶囊 + 续费/编辑/删除按钮组；`egui::Modal` 表单（标签在上两列网格、开关、错误浅红条）与删除确认；右下角 4 秒自动消失 Toast；空状态/无匹配引导；默认 960×688 最小 820×560。`cargo test` 16 项全过、debug/release 零告警；合成数据（5 条覆盖 4 状态）截图核对主界面/新增/编辑/表单错误/删除确认/空状态/无匹配/Toast（成功+失败）/最小宽度，全部无缺字、无重叠；release exe 7,350,272 B（sha256 `9e4ba2a5…`，FileVersion 0.4.0.0，PE Subsystem 2，`ExtractIconExW` 1 组图标），`help | head -3` 与 `sync`（未变 2）回归通过
- [x] M5a 账号同步接入 WorkBuddy（2026-12-29，v0.5.0）：`src/sync.rs` 新增 `WORKBUDDY_URL = https://www.workbuddy.cn/profile/plans-usage` 与纯函数 `parse_workbuddy`（页标「套餐与积分」校验、套餐名取 `Buddy One …` 行、`连续包月/包季/包年/月付/季付/年付` → 周期、`关闭自动续费`→开启 / `开启自动续费`·`已关闭自动续费`→关闭、`到期时间 YYYY/MM/DD` → `YYYY-MM-DD`、价格留空不猜）；主流程扩为三页顺序 ChatGPT → Google → WorkBuddy（每页文本稳定且解析成功才推进，WorkBuddy 未登录停登录页等待/登录后回跳，失败超时保留旧数据）；`src/webprobe.rs` 探针增强（采集页面 links、拦截 `window.open`/`target=_blank` 改本窗口跳转，便于探 WorkBuddy 个人中心新开链接）一并提交；`main.rs` help 同步文案更新；`Cargo.toml` 0.5.0。`cargo test` 22 项全过（新增 6 项：WorkBuddy 月付正常页、年付+自动续费关闭变体、非法/登录页报错、斜杠日期解析、workbuddy 新建+更新保留备注/起始日+幂等、三平台各一条）；端到端（`COSTCRAFT_DATA_DIR=…\data\private\web-probe`，同一已登录 ChatGPT/Google/WorkBuddy profile）：首次 `sync` 解析三家——ChatGPT Plus（到期 2027-03-01、不自动续费、PHP 500.00、月付）、Google AI Pro (5 TB)（续订 2027-02-01、自动续费）、WorkBuddy Buddy One VIP（到期 2027-02-15、自动续费、月付、价格未知）→「共 3 条（新增 1，更新 0，未变 2）」；再跑「未变 3」（幂等）；release `sync` 同样「未变 3」；已重新播种 `%LOCALAPPDATA%\costCraft\web` 与 `deliverables\costCraft-data\web`（各 1293 文件 / 103,609,245 B，含 WorkBuddy 登录态）；release exe 7,360,000 B（sha256 `8e544d13…`，FileVersion 0.5.0.0，PE Subsystem 2，`ExtractIconExW` 1 组图标），`help | head -3` 输出 v0.5.0
- [x] M5b 账号同步接入 DeepSeek（余额型）+ 余额展示（2026-12-29，v0.6.0）：`src/model.rs` 的 `Subscription` 增 `kind` / `balance` / `total_spent`（均 `#[serde(default)]`，老数据兼容）与 `is_balance()`；`src/sync.rs` 新增 `DEEPSEEK_URL = https://platform.deepseek.com/usage`、`parse_deepseek`（「充值余额」+ 金额/币种、「累计消费金额」可选；忽略赠送余额与近 30 天消费统计块；`kind="balance"`、`name="DeepSeek 余额"`、`service="DeepSeek"`、`expire=""`、`price=None`、`cycle=None`）与 `find_currency_amount`；主流程扩为四页顺序 ChatGPT → Google → WorkBuddy → DeepSeek（未登录跳 `/sign_in` 时窗口内登录后自动回 `/usage`，失败/超时保留旧数据不动）；`apply_parsed` 余额型新建/就地更新（不追加 history，幂等未变）；`src/main.rs`：`list` 余额型特殊行（到期日 `—`、剩余 `¥余额 CNY`、状态 `余额`、价格列 `累计 ¥…`）、`print_summary` 加「余额型 N」且四态不含余额型、`check` 不含余额型、`renew` 余额型报错退出码 2、`show` 打印 `类型: 余额型 / 余额 / 累计消费 / 最后同步 / 同步来源`、`help` 四家文案；`src/gui.rs`：第 6 张青绿色「余额」KPI + 分段「余额」+ `Filter::Balance`、余额型专属卡片（¥头像块 / 余额徽章 / `充值余额 · 最后同步` chips / 大号青绿 `¥余额 CNY` + `累计消费`、无到期日无倒计时无续费、只留编辑/删除）、余额型简化编辑弹窗（只改名称/服务商/备注）、`全部` 列表余额型置底；`assets/preview_main.png` 更新为 v0.6.0 预览。`cargo test` 29 项全过（新增 7 项：model 老数据无新字段反序列化；DeepSeek 余额页含千分位、USD 变体无累计消费、非法/登录页报错、余额型新建+二次幂等+余额变化就地更新不增 history、四源混合、老 kind 空串订阅仍判未变）；debug/release 零告警；e2e（`COSTCRAFT_DATA_DIR=…\data\private\web-probe`，已登录四家 profile）：首次 `sync` 解析四家「共 4 条（新增 1，更新 0，未变 3）」（DeepSeek 余额型新建 #4），再跑「未变 4」（幂等）；`list` 显示余额行且统计「余额型 1」、`check` 不含余额型、`renew 4` 退出码 2、`show 4` 字段正确；GUI 合成数据（`data/private/gui-m5b`：4 订阅 + 1 条余额型，金额为编造值）截图核对主界面 960×688、820×560 最小宽、高窗口全列表与余额型编辑弹窗；已重新播种 `%LOCALAPPDATA%\costCraft\web` 与 `deliverables\costCraft-data\web`（各 1446 文件 / 120,342,779 B，含四家登录态）；release exe 7,397,376 B（sha256 `798fe371…`，FileVersion 0.6.0.0，PE Subsystem 2，`ExtractIconExW` 1 组图标），release `sync`「未变 4」、`help | head -3` 输出 v0.6.0
- [x] M6 自动同步（2026-12-29，v0.7.0）：`src/model.rs`：`Db` 增 `last_sync_ts: i64` / `last_sync_at: String`（`#[serde(default)]`，老数据默认 0 / 空）；`now_unix()`、`now_local_stamp()`（真实系统时间：Windows `GetLocalTime` 取本地 `YYYY-MM-DD HH:MM`，非 Windows 回退 UTC；**不读 `COSTCRAFT_TODAY`**）、`sync_due(last_ts, now_ts)`（`last_ts==0 || now-last_ts>=86400`）、`mark_synced(db, ts, at)` 纯函数；`src/sync.rs`：`finalize` 在四家全部解析成功并写库前 `mark_synced`（失败/超时/解析失败不更新）；`run_cli_sync(if_due)` 支持 `--if-due/--auto`（未到期打印「未到同步时间（上次 …），跳过」返回 0，不建窗口/WebView）与 `due_skip_line` 纯函数；`src/main.rs`：`cmd_sync` 解析 `--if-due|--auto` 别名、`help` 更新（`sync [--if-due] [--auto]`）、`show` 末尾打印数据库级「上次同步」；`src/gui.rs`：`maybe_auto_sync`（启动先查一次 + `request_repaint_after` 约每 60 秒检查，`sync_rx.is_some()` 跳过；失败冷却 30 分钟；`COSTCRAFT_GUI_PREVIEW` 存在即禁用）、`start_sync(ctx, auto)` 自动语义 toast「已自动同步：共 N 条（…）」/「自动同步失败：…」、`poll_sync` 成功后 `load_db` 刷新并清冷却；顶栏副标题行新增弱化小字「上次同步 YYYY-MM-DD HH:MM」（空则 `—`）；`assets/preview_main.png` 更新（含上次同步）。`cargo test` 33 项全过（新增 4 项：`sync_due` 边界 0/23:59:59/24h/未来时间、`mark_synced` + 老数据默认与序列化往返、真实时钟格式合理性、`--auto` 跳过文案与边界）；debug/release 零告警；e2e：`web-probe` 测试库 last_sync 置 0 → debug `sync --auto` 执行四家「未变 4」并写 `last_sync_ts=1798528796 / last_sync_at=2026-12-29 15:19`，紧接 `sync --auto` 与 `sync --if-due` 均约 0.12s 打印「未到同步时间（上次 2026-12-29 15:19），跳过」rc=0，手动 `sync` 仍执行「未变 4」；release 同样验证（到期执行「未变 4」/未到期跳过/手动「未变 4」）；GUI 自动同步实测（`data/private/gui-m6`：web-probe 副本 last_sync 置 0，release GUI 无预览变量）：0.7s 检测到子进程 `costCraft sync`（PID 子进程），17.9s 后库 `last_sync_ts=1798528952 / 2026-12-29 15:22` 更新，toast「已自动同步：共 4 条（新增 0，更新 0，未变 4）」+ 顶栏「上次同步 2026-12-29 15:22」（`shot_auto_sync.png`）；last_sync 新鲜时重启 GUI 观察 10s 无子进程、库 mtime 与 last_sync 不变（`shot_sync_state.png` 960 宽、`shot_sync_state_min.png` 820×560 最小宽，均无挤压）；`COSTCRAFT_GUI_PREVIEW=none` + last_sync=0 启动观察 8s 不自动同步、库不变；release exe 7,407,616 B（sha256 `4a51ae34…`，FileVersion 0.7.0.0，PE Subsystem 2，`ExtractIconExW` 1 组图标），`help | head -3` 输出 v0.7.0
- [x] M7 花费计算 · 多币种统一折算 CNY（2026-12-29，v0.8.0）：新增 `src/cost.rs`（M7 花费计算：汇率表 `rates.json` 读写（定点字符串 4 位小数，`"7.1000"` → 整数 71000，**禁止 f64**）、`parse_price_cents`/`parse_rate_fixed`/`round_div_half_up`/`convert_cents` 整数分运算、`monthly_cny`/`annual_cny`/`spent_cny`/`totals`/`analyze` 纯函数、`completed_cycles` 按 `date::add_months` 锚定起始日日号推进数出已完成整周期数、`effective_end` 对 `auto_renew=false` 的记录按 `expire` 截断、`monthly_breakdown` 近 6 个月折合支出）；CLI `cost`（总月均/总年化/累计已花费 + 按币种 + 按服务占比 + 逐条明细 + 缺汇率/缺价格提示）与 `rate list|set|rm`（校验 3 位大写字母、值 > 0、as_of 合法日期）；桌面端顶栏「订阅 \| 花费」两段切换 + 花费视图（4 张 KPI 卡 + 按服务占比条形 + 逐条明细表 + 余额型「按需充值 · 不计入月均」块 + 汇率表小节与「编辑汇率」弹窗，写 `rates.json`）；`.gitignore` 排除 `/data/rates*.json` 并保留 `!data/rates.example.json`（样例入库：USD 7.1000 / PHP 0.1280）。`cargo test` 50 项全过（新增 17 项：定点解析与非法值、价格千分位与进位、月均/年化按周期、一次性与余额型排除、缺汇率排除并报出、基准币种免维护、明细之和 = 总额、累计口径边界（起始日 = 今天 → 0 / 整 1 周期 / 跨年 / 闰年 2-28→3-1 / 1-31 锚定 / expire 截断 / 无起始日不计 / 年费按月均×周期）、汇率表读写往返与坏文件报错、老 `subscriptions.json` 不受影响、服务占比与月度分布）；debug/release 零告警；e2e（合成数据 `data/private/cost-m7`：USD 月付 20.00 + CNY 年付 1200.00 + PHP 月付 500.00 + 一次性 99.00 USD + DeepSeek 余额型，`rates.json` USD 7.1000 / PHP 0.1280，`COSTCRAFT_TODAY=2026-12-29`）：`cost` 实测总月均 ¥306.00、总年化 ¥3,672.00、累计已花费 ¥1,342.00（与手算一致：142 + 100 + 64 / ×12 / 142 + 1200 + 0），按币种、按服务占比、逐条明细与余额型单列均正确；移走 `rates.json` 后仅 CNY 计入且提示「⚠ 缺汇率：PHP、USD」，删掉 PHP 汇率后总月均降为 ¥242.00 并提示「⚠ 缺汇率：PHP」；`rate set/list/rm` 往返正常；`cost --by-month` 近 6 个月 2026-12 = ¥1,342.00；GUI 合成数据截图 `shot_cost.png`（4 卡 + 占比条 + 明细 + 汇率区）、`shot_cost_min.png`（820 宽不挤）、`shot_rate_edit.png`（汇率编辑弹窗）逐张 ViewImage 自检通过（无缺字方框、金额右对齐小数点对齐、弹窗不截断）；未动真实 `%APPDATA%\costCraft\subscriptions.json` / `deliverables\costCraft-data\` / `%APPDATA%\costCraft\rates.json`；release exe 7,598,592 B（sha256 `5e4e9321…`，FileVersion 0.8.0.0，PE Subsystem 2，`ExtractIconExW` 1 组图标），`help | head -3` 输出 v0.8.0，release `sync --if-due`「未到同步时间（上次 2026-12-29 15:50），跳过」rc=0
- [x] M8 月度支出趋势报表（2026-12-29，v0.9.0）：`src/cost.rs` 新增 `TrendSeries` 与 `monthly_series(subs, rates, today, past_months, future_months)` 纯函数（近 N 月实际 + 未来 M 月预计；扣费月 = `add_months(起始日, k×周期月数, anchor_day)`，k=0 起始当月即扣；实际 ≤ today 且取消续费到 expire 截断；预计按当前周期持续、取消续费 ≤ expire；once/余额型不计入；缺汇率币种排除并汇总）；`src/main.rs`：`cost` 增 `--trend N`（默认 6）与 `--forecast M`（默认 6）参数（支持 `--flag value` 与 `--flag=value`），报表追加「近 N 个月实际支出」与「未来 M 个月预计支出」两段 + 缺汇率提示，help 更新；`src/gui.rs`：花费视图在「按服务占比」与「逐条明细」之间新增「支出趋势」柱状图（实际主色实心条 / 预计浅色描边条、柱顶千分位金额、x 轴 `YY-MM` 短标签、hover 精确值、图例与口径说明、最多 12 根、960/820 宽均不挤压）。`cargo test` 57 项全过（新增 7 项：monthly 跨月跨年、quarterly/yearly/once/余额型排除、取消续费 expire 截断（已过/未来两种）、start=今天与扣费日=今天、闰年 2/29 与月末夹取、缺汇率排除、跨记录可加性）；`cost --trend 6 --forecast 6`（合成数据 `data/private/cost-m8`：USD 月付 2026-06-05 / CNY 年付 2026-01-10 / PHP 月付 2026-11-20 / 一次性 / 余额型 / EUR 缺汇率）实测「近 6 月 = ¥142.00×4 + ¥267.71×2；未来 6 月 = ¥755.71 + ¥267.71×5」，与手算一致（USD 20×7.1=142.00；PHP 500.00×0.128=125.71；142+125.71=267.71；2027-01=142+488+125.71=755.71）；`rate set/list` 回归通过；GUI 截图 `shot_trend.png`（960）/`shot_trend_min.png`（820×920 高窗口）核对 12 根柱、标签/金额可读、实际与预计颜色区分明显、820 宽不挤压；release exe 7,618,048 B（sha256 `5e13806b…`，FileVersion 0.9.0.0，PE Subsystem 2，`ExtractIconExW` 1 组图标），`help | head -3` 输出 v0.9.0，release `cost --trend` 与 debug 一致，`sync --if-due`（last_sync 新鲜）跳过 rc=0
- [x] M7.1 修复分段控件 interact id 撞车（2026-12-29，v0.9.1）：egui 0.38 匿名子 Ui 的 scope_id 全是父 scope_id + `"child"`，顶栏「订阅/花费」切换与下方筛选行的 `segmented` interact id 撞车致「花费」不可点；修复 = `segmented` 增 `id_salt` 参数、`segment_id(scope_id, salt, i)` 纯函数、两调用点分别传 `"view_toggle"`/`"filter_seg"`；`cargo test` 60 项全过（新增 3 项 id 唯一性/不 panic/同 Ui 不同 id）；release exe 7,618,048 B（sha256 `79d94478…`，FileVersion 0.9.1.0）；旧 0.9.0 被运行中窗口占用 Move 到 `backup/costCraft-v0.9.0.exe`
- [x] M9 发布 GitHub（2026-12-29，v0.9.0）：隐私脱敏（真实订阅金额/日期/用户名路径 → 虚构值）后推送 GitHub 并发 Release（详见 `memory/MEMORY.md` 留痕）
- [x] M10 让同步更省事（2026-12-29，v0.10.0）：见「四·补3」——DeepSeek 官方 API 余额直连（`src/keys.rs` 凭据存储 + `key set/clear/list` CLI + GUI `Key` 按钮/`apikey` 弹窗，Key 无效自动回退网页）、静默同步（窗口默认屏幕外 `-3400,-2400`，需要登录才移回屏幕内）、合并规则修复（API 路径保留 `total_spent`、写 `balance_granted/balance_topup` 且幂等）；`cargo test` 64 项全过；e2e mock（本地 mock 200 → API 直连不开 DeepSeek 网页、余额/赠金/充值入库且累计消费保留；mock 401 → 自动回退网页流程）
- [x] M11 计价基准——官方美元标价（2026-12-29，v0.11.0）：见「四·补4」——`Subscription` 增 `pricing` / `official_price`（serde default，老数据兼容）；花费全口径（月均/年化/累计/按币种/趋势）按计价基准解析（官方 USD 标价优先，缺失回退并标注）；同步不改写计价基准；CLI `price set/clear/list` + `cost` 报表「计价/实际扣款」列；GUI 花费明细「官方价」按钮/弹窗（预填建议表 ChatGPT Plus $20.00 / Google AI Pro $19.99）+ 编辑弹窗计价基准选项；`cargo test` 74 项全过（+10）；e2e `cost-m11`（官方价条目按 USD 计、PHP 实际价只展示、`rate rm PHP` 后无缺汇率提示）实测与手算一致
- [x] M12 最小化进系统托盘（2026-12-29，v0.12.0）：新增 `src/tray.rs`（纯函数状态机 `tray_step(state, input, now)` 四态 `Visible / Hiding{since} / Hidden / Restoring{since}` + 输入枚举 `TrayInput::{Minimized, IconResult}`，**唯一隐藏边 = `Hiding + IconResult{ok:true}`**（托盘图标确认添加成功才隐藏窗口），失败或 `ICON_CONFIRM_TIMEOUT` 2000ms 超时回退普通最小化；`menu_action` 菜单映射；`#[cfg(windows)]` 独立线程隐藏窗口 `CreateWindowExW` + `Shell_NotifyIconW`（`NIM_ADD` 最多重试 3 次 × 间隔 200ms，结果回报 `TrayEvent::IconResult{ok}`）+ `GetMessageW` 循环，手写 `extern "system"` FFI 零新依赖，非 Windows 空实现；诊断日志 `log_line` 默认始终开启写 `<数据目录>/tray-debug.log`，>512 KB 自动截断）；`src/gui.rs` 在 `App::logic` 每帧收取 `TrayEvent::{IconResult, Show, Quit}` 并驱动状态机（`tray_fallback` 防失败后窗口停在最小化期间无限重试；非 `Hiding` 态晚到 `IconResult{ok:true}` 调 `hide_icon` 清孤儿图标；eframe 0.38 窗口隐藏时只跑 `logic`，故 `poll_sync` / `maybe_auto_sync` 一并移入 `logic`，隐藏期间自动同步照常）；左键单击/双击或菜单「打开主窗口」→ `Visible(true)`+`Minimized(false)`+`Focus`；菜单「退出」→ 先 `NIM_DELETE` 再 `Close`；× 仍直接退出；`COSTCRAFT_GUI_PREVIEW` 禁用；恢复路径防抖（`Restoring` + `RESTORE_GRACE` 1500ms，消除刚恢复又被缩回托盘）；`cargo test` 90 项全过（+16：状态机 / 图标确认与失败超时回退 / 恢复防抖 / 菜单映射 / 平台 / `tray-probe` 变体表与行格式）；debug/release 零告警；release exe 7,944,192 B（sha256 `8f0b0643…`，FileVersion 0.12.0.0）；托盘线程冒烟（隐藏窗口 + 图标 + 退出清理）通过（本机实测 `NIM_ADD` 返回 `err=5 ERROR_ACCESS_DENIED`，走失败回退分支，根因待排查；已加隐藏诊断子命令 `costCraft tray-probe` 逐组试验 `NIM_ADD` 参数用于排查）；GUI 点击目验待老大
- [x] M13 单实例（2026-12-29，v0.12.0）：新增 `src/single_instance.rs`——命名互斥量 `Local\costCraftSingleInstance`（首个实例持有句柄到进程结束），已存在则按窗口标题精确找到主窗口、`SW_RESTORE`/`SW_SHOW` + `SetForegroundWindow` 后以退出码 0 退出，绝不开第二个实例；仅作用于「无参数 GUI 启动」，所有 CLI 子命令不受影响；`gui.rs` 新增 `pub const WINDOW_TITLE` 与 `with_title` 同源；`cargo test` 94 项全过（+4 决策单测）；实测：实例 1 最小化后启动实例 2 → 实例 2 打印「costCraft 已在运行，已唤起现有窗口」并退出、进程数保持 1、实例 1 窗口恢复为未最小化；GUI 运行时 `costCraft list` 正常
- [x] M12 收尾（2026-12-29，v0.12.0）：定位托盘 `NIM_ADD err=5` 根因 = 项目目录被标为低完整性（Low Mandatory Level），提到 Medium 后 `NIM_ADD ok=1`；恢复路径改为托盘线程 Win32 `ShowWindow(SW_RESTORE)`（egui 视口命令在「已隐藏+已最小化」下不生效）；端到端实测：最小化 → 图标注册成功并隐藏窗口 → 模拟左键点击托盘 → 窗口恢复
- [x] M14 关闭按钮 × 收进托盘（2026-12-29，v0.12.0）：`TrayInput` 新增 `CloseRequested`，`Visible + CloseRequested → Hiding`（与最小化同一条「图标确认成功才隐藏」的路）；`tray_tick` 用 `viewport().close_requested()` + `ViewportCommand::CancelClose` 拦截关闭请求，`tray_from_close` / `tray_closing` / `tray_close_pending` 三个标志区分「× 触发」「主动关闭」「待喂状态机」；× 触发后图标失败或超时 → 放行关闭（正常退出），托盘「退出」→ `tray_closing = true` 不再拦截；`cargo test` 97 项全过（+3）；release 7,948,800 B（sha256 `4545dffd…`）；实测：× → 窗口隐藏 + 图标注册成功 + 进程仍在；左键托盘 → 恢复；再 × → 再次收进托盘；托盘「退出」→ 删图标后进程退出
- [x] M15 `--tray` 启动 + 开机自启（2026-12-29，v0.12.0）：`TrayInput` 新增 `StartHidden`（`Visible + StartHidden → Hiding`，与最小化/× 同一条「图标确认成功才隐藏」的路）；`run_gui(start_hidden)` 用 `ViewportBuilder::with_visible(false)` 让窗口创建时即不可见（开机不闪窗口），`tray_tick` 首帧把 `StartHidden` 喂进状态机；`--tray` 触发时图标失败/超时/托盘线程未就绪 → **改为显示窗口**（与 × 的「放行关闭」、最小化的「回退任务栏」不同，避免出现看不见也点不到的实例）；`main.rs` 支持 `costCraft --tray`（仍走单实例检查），help 补一行；`cargo test` 99 项全过（+2）；release 7,949,824 B（sha256 `521793ad…`）；实测 `--tray` 启动后无可见窗口 + 托盘图标注册成功，左键托盘 → 窗口显示，托盘「退出」→ 进程退出；已注册 `HKCU\…\Run` 开机启动项（值含 `--tray`）
- [ ] M16（待定）提醒通知等（按需）
