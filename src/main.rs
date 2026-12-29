//! costCraft：个人 AI 付费订阅到期监测与记录（Rust，原生 egui 桌面端 + CLI，本地 JSON）。
//! 无参数启动 → 桌面端（GUI）；带子命令 → 命令行。
//! 当前范围：订阅记录的增/删/查 + 续费记录 + 到期检测（剩余天数 / 状态）+ 账号同步（WebView2 读取订阅页）
//! + 花费计算（M7：多币种统一折算人民币 CNY，手动汇率表）。
//! 用法：costCraft <add|list|check|renew|remove|show|export|sync|cost|rate|help> ...
//!
//! Windows 子系统：release 为 GUI 子系统（双击桌面端不再附带黑色控制台窗口）；
//! debug/测试保持 console 子系统方便看输出；release 下命令行子命令由 `attach_parent_console()`
//! 挂接父进程控制台（或沿用已有的管道/重定向句柄），保证 `help` / `list` / `sync` 等仍能打印。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cost;
mod date;
mod gui;
mod keys;
mod model;
mod single_instance;
mod sync;
mod tray;
mod webprobe;

use model::{Cycle, Db, RenewRecord, Subscription};
use std::io::IsTerminal;

const DEFAULT_WARN_DAYS: i64 = 7;

/// release（Windows GUI 子系统）下给命令行用法挂接父进程控制台：
/// - `GetStdHandle(STD_OUTPUT_HANDLE)` 已是有效句柄（bash 管道、cmd/PowerShell 重定向、已有控制台）→ 什么都不做，
///   绝不破坏管道输出；
/// - 句柄为 0 / -1（GUI 子系统从控制台直接启动时无标准句柄）→ `AttachConsole(ATTACH_PARENT_PROCESS)`，
///   成功后把 stdout/stderr 绑定到 `CONOUT$`。
/// 必须在任何 println/eprintln 之前调用（Rust 标准库首次使用 stdout 时才取句柄）。
/// debug 构建是 console 子系统，本函数为空操作。
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> *mut core::ffi::c_void;
        fn SetStdHandle(n_std_handle: u32, h_handle: *mut core::ffi::c_void) -> i32;
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *mut core::ffi::c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: *mut core::ffi::c_void,
        ) -> *mut core::ffi::c_void;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF; // (DWORD)-1
    const INVALID_HANDLE_VALUE: *mut core::ffi::c_void = -1isize as *mut core::ffi::c_void;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

    let valid = |h: *mut core::ffi::c_void| !h.is_null() && h != INVALID_HANDLE_VALUE;
    unsafe {
        if valid(GetStdHandle(STD_OUTPUT_HANDLE)) {
            // 已有有效 stdout（管道 / 重定向 / 控制台）→ 保持原样
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        let conout: [u16; 8] = [
            'C' as u16, 'O' as u16, 'N' as u16, 'O' as u16, 'U' as u16, 'T' as u16, '$' as u16, 0,
        ];
        let open_conout = || {
            CreateFileW(
                conout.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if !valid(GetStdHandle(STD_OUTPUT_HANDLE)) {
            let h = open_conout();
            if valid(h) {
                SetStdHandle(STD_OUTPUT_HANDLE, h);
            }
        }
        if !valid(GetStdHandle(STD_ERROR_HANDLE)) {
            let h = open_conout();
            if valid(h) {
                SetStdHandle(STD_ERROR_HANDLE, h);
            }
        }
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_parent_console() {}

fn main() {
    // 必须在任何打印之前：release GUI 子系统下命令行用法挂接父控制台
    attach_parent_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // 无参数 → 桌面端（双击 exe 即进入图形界面）；`--tray` → 桌面端但启动即收进托盘（开机自启用）
    if args.is_empty() || args[0] == "--tray" {
        let start_hidden = !args.is_empty();
        // M13 单实例：已有实例在运行时，把它的窗口唤到前台后立即退出，不开第二个
        if !single_instance::acquire_or_activate() {
            println!("costCraft 已在运行，已唤起现有窗口");
            return;
        }
        if let Err(e) = gui::run_gui(start_hidden) {
            eprintln!("启动桌面端失败: {}", e);
            std::process::exit(1);
        }
        return;
    }
    if args[0] == "--web-probe" {
        let url = args
            .get(1)
            .cloned()
            .unwrap_or_else(|| "https://chatgpt.com/".to_string());
        if let Err(e) = webprobe::run_probe(&url) {
            eprintln!("[web-probe] 失败: {}", e);
            std::process::exit(1);
        }
        return;
    }
    let code = match args[0].as_str() {
        "add" => cmd_add(&args[1..]),
        "list" | "ls" => cmd_list(&args[1..], false),
        "check" | "due" => cmd_list(&args[1..], true),
        "renew" => cmd_renew(&args[1..]),
        "remove" | "rm" => cmd_remove(&args[1..]),
        "show" => cmd_show(&args[1..]),
        "export" => cmd_export(&args[1..]),
        "sync" => cmd_sync(&args[1..]),
        "cost" => cmd_cost(&args[1..]),
        "rate" => cmd_rate(&args[1..]),
        "key" => cmd_key(&args[1..]),
        "price" => cmd_price(&args[1..]),
        // 隐藏诊断子命令：不开 GUI，主线程逐组试验 Shell_NotifyIconW(NIM_ADD) 参数（排查 err=5）
        "tray-probe" => tray::run_probe(),
        "help" | "-h" | "--help" => {
            print_help();
            0
        }
        other => {
            eprintln!("未知命令: {}（costCraft help 查看用法）", other);
            2
        }
    };
    std::process::exit(code);
}

fn print_help() {
    println!(
        r#"costCraft — 个人 AI 付费订阅到期监测与记录（v{}）

用法:
  costCraft add <名称> --expire <YYYY-MM-DD> [选项]
      选项: --service <服务商>  --plan <套餐>  --price <价格>  --currency <币种>
            --cycle <monthly|quarterly|yearly|once>  --start <YYYY-MM-DD>
            --auto-renew  --note <备注>
  costCraft list                列出全部订阅（按剩余天数升序）
  costCraft check [--days N]    只看到期/临期（已过期 + 今天到期 + N 天内，默认 {} 天）
  costCraft renew <id> [--to <YYYY-MM-DD>] [--note <备注>]
                                记录一次续费：按周期推进到期日（--to 显式指定新日期）
  costCraft show <id>           查看单条记录（含续费历史）
  costCraft remove <id>         删除记录
  costCraft export <文件路径>    导出当前订阅台账 JSON（备份/迁移）
  costCraft sync [--if-due] [--auto] [--show]
                                同步账号：窗口默认屏幕外静默读取（需要登录时移回屏幕内）；
                                DeepSeek 余额优先走官方 API 直连（配置了 API Key 时不开网页），
                                未配置/Key 无效自动回退网页读取
                                --if-due / --auto：距上次成功同步不足 24 小时则直接打印
                                「未到同步时间（上次 …），跳过」并返回 0（供任务计划程序/开机脚本调用）
                                --show：强制同步窗口显示在屏幕内（调试用）
  costCraft cost [--by-month] [--trend N] [--forecast M]
                                 花费报表：多币种统一折算成人民币（CNY）
                                 总月均 / 总年化 / 累计已花费（保守口径）/ 按币种 / 按服务占比 / 逐条明细
                                --by-month：额外输出近 6 个月每月折合支出（按周期推算）
                                --trend N / --forecast M（默认 6+6）：月度支出趋势——近 N 个月实际支出
                                与未来 M 个月预计支出（按当前周期与汇率推算，自动续费假设；
                                余额型与一次性不计入；缺汇率币种排除并提示）
  costCraft key set <服务> <key>  设置 API Key（如 key set deepseek sk-...）
  costCraft key clear <服务>      清除 API Key
  costCraft key list              列出已配置 / 未配置（不回显明文）
  costCraft rate list             列出汇率表（币种 / 定点汇率 / 生效日期 / 来源）
  costCraft rate set <CUR> <定点值> [--as-of YYYY-MM-DD] [--source manual]
                                设置某币种兑人民币汇率（定点字符串，4 位小数，如 7.1000）
  costCraft rate rm <CUR>         删除某币种汇率
  costCraft price set <id> <usd>  设官方美元标价（如 price set 1 20.00；计价基准=官方 USD，
                                同步拉到的价格继续作「实际扣款」参考展示）
  costCraft price clear <id>      回退按同步价格计价
  costCraft price list            列出所有记录的计价基准（官方价 / 实际价）
  costCraft tray-probe            诊断用：主线程逐组试验 Shell_NotifyIconW(NIM_ADD) 参数，结果写 stdout 与 <数据目录>/tray-probe.log（排查 err=5）
  costCraft --tray                桌面端启动后直接收进托盘（开机自启默认用这个；退出走托盘右键「退出」）

数据: %APPDATA%\costCraft\subscriptions.json（可用环境变量 COSTCRAFT_DATA_DIR 覆盖目录）
汇率: %APPDATA%\costCraft\rates.json（手动维护；CNY 为基准币种，汇率恒为 1:1）
调试: COSTCRAFT_TODAY=YYYY-MM-DD 可覆盖「今天」（测试用）"#,
        env!("CARGO_PKG_VERSION"),
        DEFAULT_WARN_DAYS
    );
}

/// 中英文混合显示宽度（CJK 全角按 2 列）。
fn disp_width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            let u = c as u32;
            let wide = (0x1100..=0x115F).contains(&u)
                || (0x2E80..=0xA4CF).contains(&u)
                || (0xAC00..=0xD7A3).contains(&u)
                || (0xF900..=0xFAFF).contains(&u)
                || (0xFE30..=0xFE4F).contains(&u)
                || (0xFF00..=0xFF60).contains(&u)
                || (0xFFE0..=0xFFE6).contains(&u);
            if wide { 2 } else { 1 }
        })
        .sum()
}

fn pad(s: &str, width: usize) -> String {
    let w = disp_width(s);
    let mut out = s.to_string();
    if w < width {
        out.push_str(&" ".repeat(width - w));
    }
    out
}

fn fmt_days(days: i64) -> String {
    if days < 0 {
        format!("已过 {} 天", -days)
    } else if days == 0 {
        "今天".to_string()
    } else {
        format!("还有 {} 天", days)
    }
}

fn status_of(days: i64, warn: i64) -> &'static str {
    if days < 0 {
        "已过期"
    } else if days == 0 {
        "今天到期"
    } else if days <= warn {
        "临期"
    } else {
        "正常"
    }
}

fn paint(text: &str, status: &str) -> String {
    if !std::io::stdout().is_terminal() || std::env::var_os("NO_COLOR").is_some() {
        return text.to_string();
    }
    let color = match status {
        "已过期" => "31",   // red
        "今天到期" => "36", // cyan
        "临期" => "33",     // yellow
        "余额" => "96",     // bright cyan（余额型专属色）
        _ => "32",          // green
    };
    format!("\x1b[{}m{}\x1b[0m", color, text)
}

/// 余额型展示：`¥88.66 CNY`（无币种时仅 `¥88.66`）。
fn money_text(amount: &str, currency: &str) -> String {
    if currency.is_empty() {
        format!("¥{}", amount)
    } else {
        format!("¥{} {}", amount, currency)
    }
}

fn balance_text(r: &Subscription) -> String {
    match &r.balance {
        Some(b) => money_text(b, &r.currency),
        None => "-".to_string(),
    }
}

/// 表格一行的各列文本：(到期日, 剩余, 状态显示, 周期, 价格, 自动续费)。
/// 余额型（DeepSeek 等）特殊显示：到期日 `—`、剩余列 `¥余额 CNY`、状态 `余额`、周期 `-`、价格列显示累计消费、自动续费 `-`。
fn row_cells(
    r: &Subscription,
    days: i64,
    status: &str,
    warn: i64,
) -> (String, String, String, String, String, String) {
    if r.is_balance() {
        let total = r
            .total_spent
            .as_deref()
            .map(|t| format!("累计 {}", money_text(t, &r.currency)))
            .unwrap_or_else(|| "-".to_string());
        return (
            "—".to_string(),
            balance_text(r),
            "余额".to_string(),
            "-".to_string(),
            total,
            "-".to_string(),
        );
    }
    let cycle = r
        .cycle
        .map(|c| c.zh().to_string())
        .unwrap_or_else(|| "-".into());
    let price = format_price(r);
    let auto = if r.auto_renew { "是" } else { "否" }.to_string();
    let st_disp = if status == "临期" {
        format!("临期≤{}", warn)
    } else {
        status.to_string()
    };
    (r.expire.clone(), fmt_days(days), st_disp, cycle, price, auto)
}

fn print_table(rows: &[(Subscription, i64, String)], warn: i64) {
    let head = ["ID", "名称", "到期日", "剩余", "状态", "周期", "价格", "自动续费", "备注"];
    let mut w = [2usize, 4, 10, 10, 8, 6, 10, 8, 4];
    for (r, days, status) in rows {
        let name = disp_trunc(&r.name, 22);
        let (expire_c, rem_c, st_disp, cycle, price, auto) = row_cells(r, *days, status, warn);
        let note = r.note.replace('\n', " ");
        w[0] = w[0].max(disp_width(&r.id));
        w[1] = w[1].max(disp_width(&name));
        w[2] = w[2].max(10).max(disp_width(&expire_c));
        w[3] = w[3].max(10).max(disp_width(&rem_c));
        w[4] = w[4].max(8).max(disp_width(&st_disp));
        w[5] = w[5].max(disp_width(&cycle));
        w[6] = w[6].max(disp_width(&price));
        w[7] = w[7].max(disp_width(&auto));
        w[8] = w[8].max(disp_width(&note));
    }
    println!(
        "{} {} {} {} {} {} {} {} {}",
        pad(head[0], w[0]),
        pad(head[1], w[1]),
        pad(head[2], w[2]),
        pad(head[3], w[3]),
        pad(head[4], w[4]),
        pad(head[5], w[5]),
        pad(head[6], w[6]),
        pad(head[7], w[7]),
        head[8]
    );
    println!(
        "{} {} {} {} {} {} {} {} {}",
        "-".repeat(w[0]),
        "-".repeat(w[1]),
        "-".repeat(w[2]),
        "-".repeat(w[3]),
        "-".repeat(w[4]),
        "-".repeat(w[5]),
        "-".repeat(w[6]),
        "-".repeat(w[7]),
        "-".repeat(w[8].max(2))
    );
    for (r, days, status) in rows {
        let name = disp_trunc(&r.name, 22);
        let (expire_c, rem_c, st_disp, cycle, price, auto) = row_cells(r, *days, status, warn);
        let note = r.note.replace('\n', " ");
        let st_colored = paint(&pad(&st_disp, w[4]), status);
        println!(
            "{} {} {} {} {} {} {} {} {}",
            pad(&r.id, w[0]),
            pad(&name, w[1]),
            pad(&expire_c, w[2]),
            pad(&rem_c, w[3]),
            st_colored,
            pad(&cycle, w[5]),
            pad(&price, w[6]),
            pad(&auto, w[7]),
            note
        );
    }
}

fn disp_trunc(s: &str, max_w: usize) -> String {
    if disp_width(s) <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0usize;
    for c in s.chars() {
        let cw = disp_width(&c.to_string());
        if w + cw > max_w.saturating_sub(2) {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push('…');
    out
}

fn format_price(r: &Subscription) -> String {
    match (&r.price, r.currency.is_empty()) {
        (Some(p), true) => p.clone(),
        (Some(p), false) => format!("{} {}", p, r.currency),
        (None, false) => r.currency.clone(),
        (None, true) => "-".to_string(),
    }
}

fn parse_common_flag<'a>(args: &'a [String], i: &mut usize) -> Option<Result<(&'a str, &'a str), String>> {
    let a = &args[*i];
    if !a.starts_with("--") {
        return None;
    }
    if let Some(eq) = a.find('=') {
        let k = &a[2..eq];
        let v = &a[eq + 1..];
        *i += 1;
        return Some(Ok((k, v)));
    }
    let k = &a[2..];
    if *i + 1 >= args.len() {
        *i += 1;
        return Some(Err(format!("选项 --{} 缺少取值", k)));
    }
    let v = &args[*i + 1];
    *i += 2;
    Some(Ok((k, v)))
}

fn cmd_add(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft add <名称> --expire <YYYY-MM-DD> [选项]");
        return 2;
    }
    let name = args[0].clone();
    if name.starts_with("--") {
        eprintln!("缺少订阅名称；用法: costCraft add <名称> --expire <YYYY-MM-DD>");
        return 2;
    }
    let mut expire = String::new();
    let mut start = String::new();
    let mut service = String::new();
    let mut plan = String::new();
    let mut price: Option<String> = None;
    let mut currency = String::new();
    let mut cycle: Option<Cycle> = None;
    let mut auto_renew = false;
    let mut note = String::new();

    let mut i = 1usize;
    while i < args.len() {
        if args[i] == "--auto-renew" {
            auto_renew = true;
            i += 1;
            continue;
        }
        let Some(pr) = parse_common_flag(args, &mut i) else {
            eprintln!("未知参数: {}（选项需以 -- 开头）", args[i]);
            return 2;
        };
        let (k, v) = match pr {
            Ok(kv) => kv,
            Err(e) => {
                eprintln!("{}", e);
                return 2;
            }
        };
        match k {
            "expire" => expire = v.to_string(),
            "start" => start = v.to_string(),
            "service" => service = v.to_string(),
            "plan" => plan = v.to_string(),
            "price" => price = Some(v.to_string()),
            "currency" => currency = v.to_string(),
            "cycle" => match Cycle::parse(v) {
                Some(c) => cycle = Some(c),
                None => {
                    eprintln!("--cycle 取值无效: {}（monthly|quarterly|yearly|once）", v);
                    return 2;
                }
            },
            "note" => note = v.to_string(),
            other => {
                eprintln!("未知选项: --{}", other);
                return 2;
            }
        }
    }
    if expire.is_empty() {
        eprintln!("缺少必填选项 --expire <YYYY-MM-DD>");
        return 2;
    }
    if !date::is_valid(&expire) {
        eprintln!("到期日格式无效: {}（应为 YYYY-MM-DD 且为真实日期）", expire);
        return 2;
    }
    if !start.is_empty() && !date::is_valid(&start) {
        eprintln!("起始日格式无效: {}（应为 YYYY-MM-DD）", start);
        return 2;
    }
    if let Some(p) = &price {
        if p.parse::<f64>().is_err() || p.parse::<f64>().map(|x| x < 0.0 || !x.is_finite()).unwrap_or(true) {
            eprintln!("--price 需为非负数字: {}", p);
            return 2;
        }
    }
    let mut db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let next_id = db
        .subscriptions
        .iter()
        .filter_map(|s| s.id.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let id = next_id.to_string();
    let today = model::today();
    let anchor = date::parse(&expire).map(|(_, _, d)| d);
    let sub = Subscription {
        id: id.clone(),
        name: name.clone(),
        service,
        source: String::new(),
        kind: String::new(),
        balance: None,
        total_spent: None,
        balance_granted: None,
        balance_topup: None,
        plan,
        price,
        currency,
        pricing: String::new(),
        official_price: None,
        cycle,
        start,
        expire: expire.clone(),
        anchor_day: anchor,
        auto_renew,
        note,
        created_at: today.clone(),
        updated_at: today.clone(),
        history: vec![RenewRecord {
            date: today.clone(),
            action: "add".into(),
            from: String::new(),
            to: expire.clone(),
            note: String::new(),
        }],
    };
    let days = date::diff(&today, &expire).unwrap_or(0);
    let status = status_of(days, DEFAULT_WARN_DAYS);
    db.subscriptions.push(sub);
    if let Err(e) = model::save_db(&db) {
        eprintln!("{}", e);
        return 1;
    }
    println!(
        "已添加 #{} {}（到期 {}，{}，当前{}）",
        id,
        name,
        expire,
        fmt_days(days),
        status
    );
    0
}

fn collect_sorted(db: &Db, today: &str) -> Vec<(Subscription, i64, String)> {
    let mut rows: Vec<(Subscription, i64, String)> = db
        .subscriptions
        .iter()
        .map(|s| {
            if s.is_balance() {
                // 余额型无到期日：days 置最大排到最后，状态固定「余额」
                (s.clone(), i64::MAX, "余额".to_string())
            } else {
                let days = date::diff(today, &s.expire).unwrap_or(0);
                let status = status_of(days, DEFAULT_WARN_DAYS).to_string();
                (s.clone(), days, status)
            }
        })
        .collect();
    rows.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.id.cmp(&b.0.id)));
    rows
}

fn print_summary(rows: &[(Subscription, i64, String)], warn: i64) {
    // 到期四态只统计订阅型；余额型单独计数（不参与 已过期 / 今天到期 / 临期 / 正常）
    let subs: Vec<&(Subscription, i64, String)> = rows.iter().filter(|r| !r.0.is_balance()).collect();
    let expired = subs.iter().filter(|r| r.1 < 0).count();
    let today_n = subs.iter().filter(|r| r.1 == 0).count();
    let soon = subs.iter().filter(|r| r.1 > 0 && r.1 <= warn).count();
    let ok = subs.len() - expired - today_n - soon;
    let balance_n = rows.len() - subs.len();
    println!(
        "\n共 {} 条 · 已过期 {} · 今天到期 {} · 临期≤{}天 {} · 正常 {} · 余额型 {}",
        rows.len(),
        expired,
        today_n,
        warn,
        soon,
        ok,
        balance_n
    );
}

fn cmd_list(args: &[String], only_due: bool) -> i32 {
    let mut warn = DEFAULT_WARN_DAYS;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--days" => {
                if i + 1 >= args.len() {
                    eprintln!("--days 缺少取值");
                    return 2;
                }
                match args[i + 1].parse::<i64>() {
                    Ok(n) if n >= 0 => warn = n,
                    _ => {
                        eprintln!("--days 需为非负整数");
                        return 2;
                    }
                }
                i += 2;
            }
            other => {
                eprintln!("未知参数: {}", other);
                return 2;
            }
        }
    }
    let db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let today = model::today();
    let all = collect_sorted(&db, &today);
    let rows: Vec<(Subscription, i64, String)> = if only_due {
        // check 默认不含余额型（余额型不会到期）
        all.iter()
            .filter(|(s, d, _)| !s.is_balance() && *d <= warn)
            .map(|(s, d, _)| (s.clone(), *d, status_of(*d, warn).to_string()))
            .collect()
    } else {
        all.iter()
            .map(|(s, d, _)| {
                if s.is_balance() {
                    (s.clone(), *d, "余额".to_string())
                } else {
                    (s.clone(), *d, status_of(*d, warn).to_string())
                }
            })
            .collect()
    };
    if rows.is_empty() {
        if only_due {
            println!(
                "✓ 没有已过期或 {} 天内到期的订阅（今天 {}）",
                warn, today
            );
        } else {
            println!("尚无订阅记录。用 `costCraft add <名称> --expire <YYYY-MM-DD>` 添加。");
        }
        return 0;
    }
    println!("今天 {} ｜ 临期阈值 {} 天\n", today, warn);
    print_table(&rows, warn);
    print_summary(&rows, warn);
    0
}

/// `costCraft sync [--if-due|--auto]`：手动 sync 强制跑；带 `--if-due`/`--auto` 时距上次成功同步不足 24h 直接跳过（返回 0）。
fn cmd_sync(args: &[String]) -> i32 {
    let mut if_due = false;
    let mut show_window = false;
    for a in args {
        match a.as_str() {
            "--if-due" | "--auto" => if_due = true,
            "--show" => show_window = true,
            other => {
                eprintln!("未知参数: {}（用法: costCraft sync [--if-due|--auto]）", other);
                return 2;
            }
        }
    }
    sync::run_cli_sync(if_due, show_window)
}

fn cmd_renew(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft renew <id> [--to <YYYY-MM-DD>] [--note <备注>]");
        return 2;
    }
    let id = args[0].clone();
    let mut to = String::new();
    let mut note = String::new();
    let mut i = 1usize;
    while i < args.len() {
        let Some(pr) = parse_common_flag(args, &mut i) else {
            eprintln!("未知参数: {}", args[i]);
            return 2;
        };
        let (k, v) = match pr {
            Ok(kv) => kv,
            Err(e) => {
                eprintln!("{}", e);
                return 2;
            }
        };
        match k {
            "to" => to = v.to_string(),
            "note" => note = v.to_string(),
            other => {
                eprintln!("未知选项: --{}", other);
                return 2;
            }
        }
    }
    let mut db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let today = model::today();
    let Some(sub) = db.subscriptions.iter_mut().find(|s| s.id == id) else {
        eprintln!("找不到订阅 #{}", id);
        return 1;
    };
    if sub.is_balance() {
        eprintln!("#{} 余额型记录无需续费，可重新同步或编辑", id);
        return 2;
    }
    let old = sub.expire.clone();
    let new_expire = if !to.is_empty() {
        if !date::is_valid(&to) {
            eprintln!("--to 日期无效: {}（应为 YYYY-MM-DD）", to);
            return 2;
        }
        to.clone()
    } else {
        let Some(cycle) = sub.cycle else {
            eprintln!("该记录未设置周期（--cycle），请用 --to <YYYY-MM-DD> 显式指定新的到期日");
            return 2;
        };
        let Some(months) = cycle.months() else {
            eprintln!("一次性订阅（once）不能按周期推进，请用 --to <YYYY-MM-DD> 指定新日期");
            return 2;
        };
        let anchor = sub.anchor_day.or_else(|| date::parse(&old).map(|(_, _, d)| d));
        date::add_months(&old, months, anchor).unwrap_or_else(|| old.clone())
    };
    sub.expire = new_expire.clone();
    sub.updated_at = today.clone();
    sub.history.push(RenewRecord {
        date: today.clone(),
        action: "renew".into(),
        from: old.clone(),
        to: new_expire.clone(),
        note,
    });
    let days = date::diff(&today, &new_expire).unwrap_or(0);
    let sub_name = sub.name.clone();
    if let Err(e) = model::save_db(&db) {
        eprintln!("{}", e);
        return 1;
    }
    println!(
        "已记录 #{} {} 续费：{} → {}（{}）",
        id,
        sub_name,
        old,
        new_expire,
        fmt_days(days)
    );
    0
}

fn cmd_remove(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft remove <id>");
        return 2;
    }
    let id = &args[0];
    let mut db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let before = db.subscriptions.len();
    let removed: Vec<&Subscription> = db.subscriptions.iter().filter(|s| &s.id == id).collect();
    if removed.is_empty() {
        eprintln!("找不到订阅 #{}", id);
        return 1;
    }
    let name = removed[0].name.clone();
    db.subscriptions.retain(|s| &s.id != id);
    if let Err(e) = model::save_db(&db) {
        eprintln!("{}", e);
        return 1;
    }
    println!("已删除 #{} {}（剩余 {} 条）", id, name, before - 1);
    0
}

fn cmd_show(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft show <id>");
        return 2;
    }
    let id = &args[0];
    let db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let Some(s) = db.subscriptions.iter().find(|s| &s.id == id) else {
        eprintln!("找不到订阅 #{}", id);
        return 1;
    };
    println!("ID:       {}", s.id);
    println!("名称:     {}", s.name);
    if !s.service.is_empty() {
        println!("服务商:   {}", s.service);
    }
    if !s.source.is_empty() {
        println!("同步来源: {}", s.source);
    }
    if s.is_balance() {
        // 余额型（DeepSeek 等）：无到期日 / 周期 / 价格，只显示余额、累计消费与最后同步
        println!("类型:     余额型");
        println!("余额:     {}", balance_text(s));
        if let Some(ts) = &s.total_spent {
            println!("累计消费: {}", money_text(ts, &s.currency));
        }
        if let Some(g) = &s.balance_granted {
            println!("赠送余额: {}", money_text(g, &s.currency));
        }
        if let Some(t) = &s.balance_topup {
            println!("充值余额: {}", money_text(t, &s.currency));
        }
        println!("最后同步: {}", s.updated_at);
        if !s.note.is_empty() {
            println!("备注:     {}", s.note);
        }
        println!("创建/更新: {} / {}", s.created_at, s.updated_at);
        print_history(&s.history);
        print_last_sync(&db);
        return 0;
    }
    if !s.plan.is_empty() {
        println!("套餐:     {}", s.plan);
    }
    let price = format_price(s);
    if price != "-" {
        println!("价格:     {}（仅记录）", price);
    }
    if let Some(c) = s.cycle {
        println!("周期:     {}", c.zh());
    }
    if !s.start.is_empty() {
        println!("起始日:   {}", s.start);
    }
    let today = model::today();
    let days = date::diff(&today, &s.expire).unwrap_or(0);
    println!(
        "到期日:   {}（{}，{}）",
        s.expire,
        fmt_days(days),
        status_of(days, DEFAULT_WARN_DAYS)
    );
    println!("自动续费: {}", if s.auto_renew { "是" } else { "否" });
    if !s.note.is_empty() {
        println!("备注:     {}", s.note);
    }
    println!("创建/更新: {} / {}", s.created_at, s.updated_at);
    print_history(&s.history);
    print_last_sync(&db);
    0
}

/// 数据库级「上次成功同步」时间（M6）：空则显示 `—`。
fn print_last_sync(db: &Db) {
    let at = if db.last_sync_at.trim().is_empty() {
        "—"
    } else {
        db.last_sync_at.trim()
    };
    println!("上次同步: {}", at);
}

fn print_history(history: &[RenewRecord]) {
    if history.is_empty() {
        return;
    }
    println!("记录历史:");
    for h in history {
        let mut line = format!("  {}  {}", h.date, h.action);
        if !h.from.is_empty() || !h.to.is_empty() {
            line.push_str(&format!("  {} → {}", h.from, h.to));
        }
        if !h.note.is_empty() {
            line.push_str(&format!("  ({})", h.note));
        }
        println!("{}", line);
    }
}

/// `costCraft key <set|clear|list>`：管理 API Key 凭据（M10）。
fn cmd_key(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft key <set|clear|list> [服务] [key]");
        eprintln!("  key set deepseek sk-...    设置 DeepSeek API Key");
        eprintln!("  key clear deepseek          清除 DeepSeek API Key");
        eprintln!("  key list                    列出已配置 / 未配置（不回显明文）");
        return 2;
    }
    let action = args[0].as_str();
    match action {
        "set" => {
            if args.len() < 3 {
                eprintln!("用法: costCraft key set <服务> <key>（key 需以 sk- 开头）");
                return 2;
            }
            let service = args[1].as_str();
            let key = args[2].as_str();
            if !key.starts_with("sk-") || key.len() <= 10 {
                eprintln!("API Key 需以 sk- 开头且长度 > 10");
                return 2;
            }
            match keys::set_api_key(service, key) {
                Ok(p) => println!("已设置 {} API Key（{}）→ {}", service, keys::mask_key(key), p.display()),
                Err(e) => eprintln!("{}", e),
            }
            0
        }
        "clear" => {
            if args.len() < 2 {
                eprintln!("用法: costCraft key clear <服务>");
                return 2;
            }
            let service = args[1].as_str();
            match keys::clear_api_key(service) {
                Ok(p) => println!("已清除 {} API Key → {}", service, p.display()),
                Err(e) => eprintln!("{}", e),
            }
            0
        }
        "list" => {
            let path = keys::keys_path();
            println!("API Key 存储文件: {}", path.display());
            let store = keys::load_keys().unwrap_or_default();
            for svc in ["deepseek"] {
                match store.as_ref().and_then(|st| st.keys.get(&keys::api_key_json_name(svc))) {
                    Some(k) => println!("  {}: 已配置（{}）", svc, keys::mask_key(k)),
                    None => println!("  {}: 未配置", svc),
                }
            }
            println!("注：key 明文本机存储（{}），不入 git、不回显、不上传。", path.display());
            0
        }
        _ => {
            eprintln!("未知操作: {}（支持 set / clear / list）", action);
            2
        }
    }
}

/// `costCraft price <set|clear|list>`：计价基准管理（M11，官方美元标价 = 标准成本；实际扣款仅参考）。
fn cmd_price(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft price <set|clear|list> [id] [usd金额]");
        eprintln!("  price set 1 20.00    设 #1 官方美元标价 $20.00（计价基准=官方 USD）");
        eprintln!("  price clear 1        #1 回退按同步价格计价");
        eprintln!("  price list           列出所有记录的计价基准（官方价 / 实际价）");
        return 2;
    }
    let action = args[0].as_str();
    match action {
        "set" => {
            if args.len() < 3 {
                eprintln!("用法: costCraft price set <id> <usd金额>（如 20.00）");
                return 2;
            }
            let (id, usd) = (&args[1], &args[2]);
            let mut db = match model::load_db() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            let Some(sub) = db.subscriptions.iter_mut().find(|s| s.id == *id) else {
                eprintln!("找不到订阅 #{}", id);
                return 2;
            };
            if sub.is_balance() {
                eprintln!("#{} 「{}」为余额型记录（不计月均/年化/累计），无需设置官方价", id, sub.name);
                return 2;
            }
            if let Err(e) = cost::set_official_price(sub, usd) {
                eprintln!("{}", e);
                return 2;
            }
            let name = sub.name.clone();
            let actual = match (&sub.price, sub.currency.trim()) {
                (Some(p), c) if !p.trim().is_empty() && !c.is_empty() => {
                    format!("（实际扣款 {} {}，仅参考）", p, c)
                }
                (Some(p), _) if !p.trim().is_empty() => format!("（实际扣款 {}，仅参考）", p),
                _ => String::new(),
            };
            match model::save_db(&db) {
                Ok(_) => println!(
                    "已设 #{} 「{}」计价基准 = 官方美元标价 ${}/计价周期{}",
                    id,
                    name,
                    usd.trim(),
                    actual
                ),
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            }
            0
        }
        "clear" => {
            if args.len() < 2 {
                eprintln!("用法: costCraft price clear <id>");
                return 2;
            }
            let id = &args[1];
            let mut db = match model::load_db() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            let Some(sub) = db.subscriptions.iter_mut().find(|s| s.id == *id) else {
                eprintln!("找不到订阅 #{}", id);
                return 2;
            };
            cost::clear_pricing_basis(sub);
            let name = sub.name.clone();
            match model::save_db(&db) {
                Ok(_) => println!("已清 #{} 「{}」官方价（回退按同步价格计价）", id, name),
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            }
            0
        }
        "list" => {
            let db = match model::load_db() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            println!("计价基准（官方美元标价 = 标准成本；实际扣款仅供参考，略有误差属渠道/地区差价）：");
            let mut n = 0usize;
            for s in &db.subscriptions {
                if s.is_balance() {
                    println!("  #{} {}    [余额型 · 不计月均]", s.id, s.name);
                    continue;
                }
                let actual = match (&s.price, s.currency.trim()) {
                    (Some(p), c) if !p.trim().is_empty() && !c.is_empty() => {
                        format!("{} {}", p, c)
                    }
                    (Some(p), _) if !p.trim().is_empty() => p.clone(),
                    _ => "-".to_string(),
                };
                let cycle = s
                    .cycle
                    .map(|c| match c {
                        model::Cycle::Monthly => "月",
                        model::Cycle::Quarterly => "季",
                        model::Cycle::Yearly => "年",
                        model::Cycle::Once => "一次性",
                    })
                    .unwrap_or("-");
                println!(
                    "  #{} {}    计价基准: {}    实际扣款: {}    周期: {}",
                    s.id,
                    s.name,
                    cost::pricing_label(s),
                    actual,
                    cycle
                );
                n += 1;
            }
            if n == 0 {
                println!("  （没有订阅型记录）");
            }
            0
        }
        _ => {
            eprintln!("未知操作: {}（支持 set / clear / list）", action);
            2
        }
    }
}

fn cmd_export(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft export <文件路径>");
        return 2;
    }
    let out = &args[0];
    let db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let text = match serde_json::to_string_pretty(&db) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("序列化失败: {}", e);
            return 1;
        }
    };
    if let Err(e) = std::fs::write(out, text) {
        eprintln!("写入 {} 失败: {}", out, e);
        return 1;
    }
    println!("已导出 {} 条记录到 {}（含价格等敏感信息，注意妥善保管）", db.subscriptions.len(), out);
    0
}

// ---------------------------------------------------------------------------
// M7 花费计算：CLI（cost / rate）
// ---------------------------------------------------------------------------

/// 汇率展示文本：基准币种 1.0000；缺汇率显示「缺汇率」；不计入汇总的记录（非因缺汇率）显示「—」。
fn rate_text_of(item: &cost::ItemCost) -> String {
    match item.rate_fixed {
        Some(f) => cost::format_rate_fixed(f),
        None => {
            if item.note.starts_with("缺汇率") || item.note.starts_with("缺币种") {
                "缺汇率".to_string()
            } else {
                "—".to_string()
            }
        }
    }
}

/// 花费报表（`costCraft cost [--by-month] [--trend N] [--forecast M]`）：多币种统一折算人民币（CNY）。
fn cmd_cost(args: &[String]) -> i32 {
    let mut by_month = false;
    let mut trend: Option<usize> = None;
    let mut forecast: Option<usize> = None;
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (a, None),
        };
        match flag {
            "--by-month" => by_month = true,
            "--trend" => {
                // `--trend N`（N 可省，默认 6）
                let v = match inline {
                    Some(v) => Some(v),
                    None => match args.get(i + 1) {
                        Some(n) if n.parse::<usize>().is_ok() => {
                            i += 1;
                            Some(n.clone())
                        }
                        _ => None,
                    },
                };
                let n = v.as_deref().and_then(|v| v.parse::<usize>().ok()).unwrap_or(6);
                if n == 0 {
                    eprintln!("--trend 需为 ≥1 的整数");
                    return 2;
                }
                trend = Some(n);
            }
            "--forecast" => {
                // `--forecast M`（M 可省，默认 6）
                let v = match inline {
                    Some(v) => Some(v),
                    None => match args.get(i + 1) {
                        Some(n) if n.parse::<usize>().is_ok() => {
                            i += 1;
                            Some(n.clone())
                        }
                        _ => None,
                    },
                };
                let n = v.as_deref().and_then(|v| v.parse::<usize>().ok()).unwrap_or(6);
                if n == 0 {
                    eprintln!("--forecast 需为 ≥1 的整数");
                    return 2;
                }
                forecast = Some(n);
            }
            other => {
                eprintln!(
                    "未知参数: {}（用法: costCraft cost [--by-month] [--trend N] [--forecast M]）",
                    other
                );
                return 2;
            }
        }
        i += 1;
    }
    let db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let today = model::today();
    let rates_path = cost::rates_path();
    let rates_opt = match cost::load_rates() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let rates = rates_opt.clone().unwrap_or_default();
    let totals = cost::totals(&db.subscriptions, &rates, &today);

    println!(
        "花费报表 · 基准币种 {} ｜ 今天 {}",
        cost::BASE_CURRENCY,
        today
    );
    match &rates_opt {
        Some(t) => println!(
            "汇率来源：手动维护 {}（{} 个币种；{} 为基准币种，汇率恒为 1:1）",
            rates_path.display(),
            t.rates.len(),
            cost::BASE_CURRENCY
        ),
        None => println!(
            "汇率来源：未找到汇率表 {}（仅有 {} 记录可折算；用 `costCraft rate set <CUR> <值>` 维护）",
            rates_path.display(),
            cost::BASE_CURRENCY
        ),
    }
    println!();

    // 三行汇总
    println!(
        "{}  {}",
        pad("总月均成本（折合 CNY）", 26),
        cost::fmt_cny(totals.total_monthly_cny)
    );
    println!(
        "{}  {}",
        pad("总年化成本（折合 CNY）", 26),
        cost::fmt_cny(totals.total_annual_cny)
    );
    println!(
        "{}  {}",
        pad("累计已花费（保守口径）", 26),
        cost::fmt_cny(totals.total_spent_cny)
    );
    println!(
        "（累计口径：已完成整周期数 × 原价 × 汇率；当前未走完的周期不计；不含一次性与余额型）"
    );
    // M11：计价基准说明（有官方美元标价条目时）
    if totals.official_priced_count > 0 {
        println!(
            "（计价基准：官方美元标价（{} 条）；实际扣款仅供参考，略有误差属渠道/地区差价）",
            totals.official_priced_count
        );
    }

    // 按币种明细
    println!("\n按币种明细：");
    if totals.per_currency.is_empty() {
        println!("  （无可折算的订阅型记录）");
    } else {
        let head = ["币种", "条数", "原价合计", "折合月均", "折合年化", "累计已花费"];
        let mut w = [4usize, 4, 12, 12, 12, 12];
        let rows: Vec<[String; 6]> = totals
            .per_currency
            .iter()
            .map(|c| {
                [
                    c.currency.clone(),
                    c.count.to_string(),
                    format!("{} {}", cost::fmt_amount(c.original_cents), c.currency),
                    cost::fmt_cny(c.monthly_cny),
                    cost::fmt_cny(c.annual_cny),
                    cost::fmt_cny(c.spent_cny),
                ]
            })
            .collect();
        for r in &rows {
            for i in 0..6 {
                w[i] = w[i].max(disp_width(&r[i]));
            }
        }
        println!(
            "  {} {} {} {} {} {}",
            pad(head[0], w[0]),
            pad(head[1], w[1]),
            pad(head[2], w[2]),
            pad(head[3], w[3]),
            pad(head[4], w[4]),
            head[5]
        );
        for r in &rows {
            println!(
                "  {} {} {} {} {} {}",
                pad(&r[0], w[0]),
                pad(&r[1], w[1]),
                pad(&r[2], w[2]),
                pad(&r[3], w[3]),
                pad(&r[4], w[4]),
                r[5]
            );
        }
    }

    // 按服务占比
    println!("\n按服务占比（按折合月均）：");
    if totals.per_service.is_empty() {
        println!("  （无可折算的订阅型记录）");
    } else {
        let name_w = totals
            .per_service
            .iter()
            .map(|s| disp_width(&s.service))
            .max()
            .unwrap_or(4)
            .max(4);
        for s in &totals.per_service {
            let bp = cost::share_basis_points(s.monthly_cny, totals.total_monthly_cny);
            let bar_len = ((bp as usize * 24) / 10_000).max(if bp > 0 { 1 } else { 0 });
            let bar = "█".repeat(bar_len);
            println!(
                "  {}  {}  {:>6}%  {}",
                pad(&s.service, name_w),
                pad(&cost::fmt_cny(s.monthly_cny), 12),
                format!("{:.1}", bp as f64 / 100.0),
                bar
            );
        }
    }

    // 逐条明细
    println!("\n逐条明细：");
    if totals.items.is_empty() {
        println!("  （没有订阅型记录）");
    } else {
        let head = ["名称", "计价", "实际扣款", "币种", "汇率", "折合月均", "折合年化", "累计已花费"];
        let mut w = [8usize, 12, 10, 6, 8, 11, 12, 12];
        let rows: Vec<[String; 8]> = totals
            .items
            .iter()
            .map(|it| {
                // M11：计价列——官方 $20.00 / 实际
                let basis = if it.official_priced {
                    format!("官方 ${}", it.official_price_raw.clone().unwrap_or_default())
                } else if it.note.contains("官方价未设置") {
                    "官方价未设置".to_string()
                } else {
                    "实际".to_string()
                };
                // 实际扣款列 = 记录自身价格 + 币种（官方计价时为同步价，仅参考）
                let actual = if it.price_raw.trim().is_empty() {
                    "-".to_string()
                } else if it.currency.is_empty() {
                    it.price_raw.trim().to_string()
                } else {
                    format!("{} {}", it.price_raw.trim(), it.currency)
                };
                let cur = if it.currency.is_empty() {
                    "-".to_string()
                } else {
                    it.currency.clone()
                };
                let m = it
                    .monthly_cny
                    .map(cost::fmt_cny)
                    .unwrap_or_else(|| "—".to_string());
                let a = it
                    .annual_cny
                    .map(cost::fmt_cny)
                    .unwrap_or_else(|| "—".to_string());
                let sp = it
                    .spent_cny
                    .map(cost::fmt_cny)
                    .unwrap_or_else(|| "—".to_string());
                [
                    disp_trunc(&it.name, 24),
                    basis,
                    actual,
                    cur,
                    rate_text_of(it),
                    m,
                    a,
                    sp,
                ]
            })
            .collect();
        for r in &rows {
            for i in 0..8 {
                w[i] = w[i].max(disp_width(&r[i]));
            }
        }
        println!(
            "  {} {} {} {} {} {} {} {}",
            pad(head[0], w[0]),
            pad(head[1], w[1]),
            pad(head[2], w[2]),
            pad(head[3], w[3]),
            pad(head[4], w[4]),
            pad(head[5], w[5]),
            pad(head[6], w[6]),
            head[7]
        );
        for (idx, r) in rows.iter().enumerate() {
            println!(
                "  {} {} {} {} {} {} {} {}",
                pad(&r[0], w[0]),
                pad(&r[1], w[1]),
                pad(&r[2], w[2]),
                pad(&r[3], w[3]),
                pad(&r[4], w[4]),
                pad(&r[5], w[5]),
                pad(&r[6], w[6]),
                r[7]
            );
            let note = &totals.items[idx].note;
            if !note.is_empty() && !totals.items[idx].counted {
                println!("  {}{}", " ".repeat(w[0] + 2), note);
            } else if !note.is_empty() {
                println!("  {}{}", " ".repeat(w[0] + 2), note);
            }
        }
    }

    // 余额型（按需充值，不计入月均）
    if !totals.balance_items.is_empty() {
        println!("\n按需充值 · 不计入月均：");
        for b in &totals.balance_items {
            let bal = b
                .balance
                .as_deref()
                .map(|v| format!("余额 ¥{} {}", v, b.currency))
                .unwrap_or_else(|| "余额 -".to_string());
            let spent = b
                .total_spent
                .as_deref()
                .map(|v| format!("累计消费 ¥{} {}", v, b.currency))
                .unwrap_or_else(|| "累计消费 -".to_string());
            println!("  {}    {}    {}", disp_trunc(&b.name, 24), bal, spent);
        }
    }

    // 近 6 个月折合支出
    if by_month {
        println!("\n近 6 个月折合支出（按周期推算）：");
        for (ym, v) in cost::monthly_breakdown(&db.subscriptions, &rates, &today, 6) {
            println!("  {}  {}", ym, cost::fmt_cny(v));
        }
    }

    // M8 月度支出趋势（近 N 月实际 + 未来 M 月预计）
    if let Some(past_n) = trend {
        let fc_m = forecast.unwrap_or(6);
        let series = cost::monthly_series(&db.subscriptions, &rates, &today, past_n, fc_m);
        println!(
            "\n近 {} 个月实际支出（折合 CNY；含起始当月与今天已扣费）：",
            past_n
        );
        for (ym, v) in &series.actual {
            println!("  {}  {}", ym, cost::fmt_cny(*v));
        }
        println!(
            "\n未来 {} 个月预计支出（折合 CNY；按当前周期与汇率推算，自动续费假设；余额型与一次性不计入）：",
            fc_m
        );
        for (ym, v) in &series.forecast {
            println!("  {}  {}", ym, cost::fmt_cny(*v));
        }
        if !series.missing_currencies.is_empty() {
            println!(
                "⚠ 缺汇率：{}（相关记录未计入趋势，不按 1:1 蒙混；用 `costCraft rate set` 补齐）",
                series.missing_currencies.join("、")
            );
        }
    }

    // 缺汇率 / 缺价格提示
    println!();
    if !totals.missing_currencies.is_empty() {
        println!(
            "⚠ 缺汇率：{}（相关记录已排除出汇总，不按 1:1 蒙混；用 `costCraft rate set` 补齐）",
            totals.missing_currencies.join("、")
        );
    }
    if totals.missing_price_count > 0 {
        println!(
            "⚠ 缺价格：{} 条记录没有价格，未计入汇总（可手工补 price / currency）",
            totals.missing_price_count
        );
    }
    if totals.missing_currencies.is_empty() && totals.missing_price_count == 0 {
        println!("所有订阅型记录均已计入汇总。");
    }
    0
}

/// 汇率表维护（`costCraft rate list|set|rm`）。
fn cmd_rate(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("用法: costCraft rate list | set <CUR> <定点值> [--as-of YYYY-MM-DD] [--source manual] | rm <CUR>");
        return 2;
    }
    let path = cost::rates_path();
    match args[0].as_str() {
        "list" | "ls" => {
            let t = match cost::load_rates() {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            let Some(t) = t else {
                println!("未找到汇率表 {}（用 `costCraft rate set <CUR> <值>` 创建）", path.display());
                println!("注：{} 为基准币种，汇率恒为 1:1，无需维护。", cost::BASE_CURRENCY);
                return 0;
            };
            println!("汇率表 {}（版本 {}）", path.display(), t.version);
            println!(
                "  {}  {}  {}  {}",
                pad("币种", 6),
                pad("汇率", 10),
                pad("生效日期", 12),
                "来源"
            );
            for (cur, r) in &t.rates {
                println!(
                    "  {}  {}  {}  {}",
                    pad(cur, 6),
                    pad(&r.rate, 10),
                    pad(if r.as_of.is_empty() { "-" } else { &r.as_of }, 12),
                    if r.source.is_empty() { "-" } else { &r.source }
                );
            }
            println!("注：{} 为基准币种，汇率恒为 1:1（不在表里维护）。", cost::BASE_CURRENCY);
            0
        }
        "set" | "add" => {
            if args.len() < 3 {
                eprintln!("用法: costCraft rate set <CUR> <定点值> [--as-of YYYY-MM-DD] [--source manual]");
                return 2;
            }
            let cur = args[1].trim().to_uppercase();
            if !cost::is_currency_code(&cur) {
                eprintln!("币种代码无效: {}（应为 3 位大写字母，如 USD）", args[1]);
                return 2;
            }
            let value = args[2].trim();
            if let Err(e) = cost::parse_rate_fixed(value) {
                eprintln!("{}（如 7.1000，4 位小数的定点数）", e);
                return 2;
            }
            let mut as_of = String::new();
            let mut source = "manual".to_string();
            let mut i = 3usize;
            while i < args.len() {
                let Some(pr) = parse_common_flag(args, &mut i) else {
                    eprintln!("未知参数: {}（选项需以 -- 开头）", args[i]);
                    return 2;
                };
                let (k, v) = match pr {
                    Ok(kv) => kv,
                    Err(e) => {
                        eprintln!("{}", e);
                        return 2;
                    }
                };
                match k {
                    "as-of" => {
                        if !date::is_valid(v.trim()) {
                            eprintln!("--as-of 日期无效: {}（应为 YYYY-MM-DD）", v);
                            return 2;
                        }
                        as_of = v.trim().to_string();
                    }
                    "source" => source = v.trim().to_string(),
                    other => {
                        eprintln!("未知选项: --{}", other);
                        return 2;
                    }
                }
            }
            let mut t = match cost::load_rates() {
                Ok(v) => v.unwrap_or_default(),
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            t.version = 1;
            t.rates.insert(
                cur.clone(),
                cost::Rate {
                    rate: value.to_string(),
                    as_of: if as_of.is_empty() {
                        model::today()
                    } else {
                        as_of.clone()
                    },
                    source: source.clone(),
                },
            );
            match cost::save_rates(&t) {
                Ok(p) => {
                    println!(
                        "已设置 {} 汇率 = {}（1 {} = {} {}）→ {}",
                        cur,
                        value,
                        cur,
                        value,
                        cost::BASE_CURRENCY,
                        p.display()
                    );
                    0
                }
                Err(e) => {
                    eprintln!("{}", e);
                    1
                }
            }
        }
        "rm" | "remove" | "del" => {
            if args.len() < 2 {
                eprintln!("用法: costCraft rate rm <CUR>");
                return 2;
            }
            let cur = args[1].trim().to_uppercase();
            let mut t = match cost::load_rates() {
                Ok(v) => v.unwrap_or_default(),
                Err(e) => {
                    eprintln!("{}", e);
                    return 1;
                }
            };
            if t.rates.remove(&cur).is_none() {
                eprintln!("汇率表里没有 {}（当前：{}）", cur, {
                    let list = t.currencies().join("、");
                    if list.is_empty() {
                        "（空）".to_string()
                    } else {
                        list
                    }
                });
                return 1;
            }
            match cost::save_rates(&t) {
                Ok(p) => {
                    println!("已删除 {} 的汇率 → {}", cur, p.display());
                    0
                }
                Err(e) => {
                    eprintln!("{}", e);
                    1
                }
            }
        }
        other => {
            eprintln!(
                "未知子命令: {}（用法: costCraft rate list | set <CUR> <值> | rm <CUR>）",
                other
            );
            2
        }
    }
}
