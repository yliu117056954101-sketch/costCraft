# costCraft · 个人 AI 订阅到期监测与记录（Rust）

- **project_id**: `15c057a5`（与专属专家 [`15c057a5-costcraft-expert`](file:///D:/_workspace/_liuyang/.experts/plugins/15c057a5-costcraft-expert) 唯一绑定，与目录位置无关；登记于 `D:\_workspace\_liuyang\.experts\序列号台账.md`）
- **项目性质**：个人付费订阅（ChatGPT / Gemini / Claude 等）的**到期监测 + 记录**桌面工具，Rust 编写（原生 egui/eframe 桌面端 + CLI 双入口），本地 JSON 存储
- **遵循规范**：[PES 协同模式](PES协同模式/README_PES协同模式.md)（`PES协同模式/` 为 junction → `D:\_workspace\_liuyang\.experts\PES`）
- **当前状态**：2026-12-29 **M2 已完成**（v0.2.0，桌面端 + CLI）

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

## 二、借鉴的 GitHub 同类型项目（只读借鉴思路，未复制代码）

| 项目 | 语言 / 许可 | 借鉴点（思路） | 本项目做法 |
|---|---|---|---|
| [Lynthar/Kalends](https://github.com/Lynthar/Kalends) | Rust / AGPL-3.0 | 单二进制 + 本地存储；**扣费日锚定**：月末扣费不漂移（短月夹到月末、下月回到原日号）；续费写流水；自动续费 vs 手动续费区分 | 独立实现 `add_months` 锚定日算法；`anchor_day` 存记录；`renew` 追加 `history` |
| [musichen/subsy](https://github.com/musichen/subsy) | Rust / 规格文档 | 本地优先 CLI/TUI 订阅管理器；字段模型（price/currency/billing cycle/start/end/status）；列表 + 即将到期视图 | 采用同类字段（价格为可选项仅记录）；先做 CLI 表格 + `check` 视图 |
| [unofn/ebb](https://github.com/unofn/ebb) | Dart / 开源 | 到期/试用提醒、自动续费状态、多币种、隐私本地存储 | 状态四档与阈値提醒；本地 JSON，不上传 |
| [Austinliu1014/ai-cost-housekeeper](https://github.com/Austinliu1014/ai-cost-housekeeper) | Next.js / AGPL-3.0 | AI 订阅台账字段：平台/套餐/周期（月/季/年/试用）/支付金额/购买日期/到期日期/自动续费/备注 | 字段命名与记录口径参考（不抄代码） |
| [wangwangit/SubsTracker](https://github.com/wangwangit/SubsTracker) | Go+TS / 开源 | 手动续订、到期状态自动识别、提前提醒天数 | `renew` 手动续费 + 按剩余天数状态分档 |
| [zrui0402/subscription-notebook](https://github.com/zrui0402/subscription-notebook) | TS / MIT | 本地数据、导出导入、订阅记录字段 | JSON 本地存储 + `export` |

> 说明：以上仅阅读 README/功能说明提炼数据模型与交互口径；AGPL 项目未复制任何源码，本项目代码为独立实现（仅依赖 `serde` / `serde_json`）。

## 三、用法

**桌面端**：双击 `deliverables\costCraft.exe`（或桌面快捷方式 `costCraft.lnk`）打开窗口：顶部 5 张汇总卡片（全部记录 / 已过期 / 今天到期 / 临期 ≤7 天 / 正常）、状态筛选（全部 / 已过期 / 临期 / 正常）、订阅卡片列表（状态徽章、名称、服务商·套餐·周期·价格·自动续费、到期日与剩余天数、备注）、右上「＋ 新增订阅」弹窗表单（名称*、服务商、套餐、价格/币种、周期、起始日、到期日*、自动续费、备注）、每条「续费 / 编辑 / 删除」按钮；窗口从别的应用切回时自动重读本地数据。桌面端与 CLI 共用同一份 `subscriptions.json`。

**命令行**：带子命令运行同一个 exe（如 `costCraft.exe list`、`costCraft.exe add ...`）。

构建：`scripts\build.ps1`（debug）或 `scripts\build.ps1 -Release`（release → `deliverables/costCraft.exe`）；等价命令 `RUSTC_STAGE=1 cargo build --release`。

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
```

示例：

```text
costCraft add "ChatGPT Plus" --service openai --plan Plus --price 20 --currency USD --cycle monthly --start 2026-12-05 --expire 2027-01-05 --auto-renew
costCraft add "Gemini Advanced" --service google --price 19.99 --currency USD --cycle monthly --expire 2027-01-01 --note "已取消自动续费"
costCraft check --days 14
costCraft renew 1
```

- **数据文件**：`%APPDATA%\costCraft\subscriptions.json`（可用环境变量 `COSTCRAFT_DATA_DIR` 覆盖目录，测试用）；内含个人价格/订阅信息，**不入 git**。
- **调试**：`COSTCRAFT_TODAY=YYYY-MM-DD` 覆盖「今天」（复现/测试用）；`NO_COLOR=1` 关闭终端颜色。
- **样例**：`data/subscriptions.example.json`（虚构数据，入库作 fixture）：3 条（ChatGPT Plus 月付自动续、Gemini Advanced 月付已取消续费、Claude Pro 年付）。

## 四、数据模型（`subscriptions.json` v1）

```json
{
  "version": 1,
  "subscriptions": [
    {
      "id": "1", "name": "ChatGPT Plus", "service": "OpenAI", "plan": "Plus",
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

## 五、目录结构（PES 标准英文六件套）

- `PES协同模式/`：目录 junction → `D:\_workspace\_liuyang\.experts\PES`
- `src/`：`main.rs`（入口：无参数 → GUI；带子命令 → CLI 命令与表格输出）、`gui.rs`（egui/eframe 桌面端）、`model.rs`（数据模型/存取/本地日期）、`date.rs`（日历日算法：解析/天数差/按月锚定）+ 单元测试
- `assets/` + `scripts/gen_icon.py`：应用图标（深蓝圆角方底 + 白色日历 + 琥珀勾选徽章；16–256 多尺寸 `icon.ico`、`icon_64.rgba`、`icon_256.png`）；`build.rs` 嵌入 PE 图标与版本资源（v0.2.0 / LIUYANG / costCraft）
- `memory/`：项目台账 `MEMORY.md`；`backup/`：`版本备份台账.md`；`scripts/`：`build.ps1` + `README_scripts.md`
- `data/`：`subscriptions.example.json`（样例）；真实数据不入库
- `deliverables/`：`costCraft.exe`（release，v0.1.0）
- `reference/`：只读参考资料

## 六、边界与风险

1. **数据敏感**：订阅记录、价格、到期日只存本机；`data/subscriptions*.json`、`data/private/` 被 `.gitignore` 排除；日志与终端输出不打印敏感路径以外内容。
2. **计算口径**：M1 不计算花费；金额以字符串原样记录，避免浮点误差；日期一律本地日历日。
3. **不越界**：只做本项目；不代管各平台账号密码、不抓取各平台账单。
4. **后续（M2，待定）**：花费计算（月均/年化/已花费累计/多币种折算）、提醒通知、GUI 界面。

## 七、里程碑

- [x] M0 建项（2026-12-29）：序列号 `15c057a5`、专家包、英文六件套骨架、junction、git 首次提交
- [x] M1 记录 + 到期检测（2026-12-29，v0.1.0）：Rust CLI（`add/list/check/renew/show/remove/export`）；本地 JSON 原子写；日期算法单元测试 4 项全过；release exe 339,968 B（sha256 `4dbc2072…`）；冒烟测试覆盖添加中文名/过期/临期/续费/改期/删除/导出
- [x] M2 桌面端（2026-12-29，v0.2.0）：`src/gui.rs` egui/eframe 原生窗口（汇总卡片/筛选/卡片列表/新增编辑弹窗/续费/删除确认/聚焦重载）；同一 exe 无参数进 GUI、带参数走 CLI；应用图标（`scripts/gen_icon.py` + `build.rs` 嵌入）+ 版本资源；桌面快捷方式 `costCraft.lnk`；release exe 6,732,288 B（sha256 `aa11ff9b…`）；截图核对主界面与新增弹窗
- [ ] M3（待定）花费计算：月均/年化、已花费累计、多币种折算（价格字段已预留）
- [ ] M4（待定）提醒通知 / 托盘等（按需）
