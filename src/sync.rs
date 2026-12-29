//! 账号同步（M3 / M5a / M5b / M10）：用 WebView2（wry）依次打开 ChatGPT 账单页、Google 订阅页、WorkBuddy「套餐与积分」页；DeepSeek 余额优先走官方 API 直连（M10），无 key / API 失败则回退打开 DeepSeek「用量信息」网页。
//! 读取页面文字后用**纯函数**解析出套餐 / 到期(续订)日 / 价格 / 周期 / 自动续费，
//! 再按 `source` 合并写回本地 `subscriptions.json`（保留用户备注、起始日与历史）。
//!
//! 平台口径（2026-12-29 实测页面结构）：
//! - ChatGPT 账单页 `https://chatgpt.com/settings/billing`（source = "chatgpt"）
//!   - 套餐：独占一行的 `ChatGPT Plus / Pro / Go / Team / Business / Enterprise / Free`；
//!   - 已取消：「将不再续订…直至 YYYY年M月D日」→ `auto_renew=false`，日期取「直至」后的中文日期；
//!   - 自动续费（**未实测分支**，按关键词尽力解析）：「下次续订日期 / 续订日期 / 将于 …」后的中文日期 → `auto_renew=true`；
//!   - 价格：交易记录里最近一笔「已支付 CUR 金额」行（按 `\t` 分列）；
//!   - 周期：用「已支付日期 +1/+3/+12 月」与到期日比对推断（monthly / quarterly / yearly）。
//! - Google 订阅页 `https://myaccount.google.com/subscriptions`（`one.google.com/subscriptions` 是 404，别用；source = "google"）
//!   - 方案行：含 `Google AI` 的行（如 `Google AI Pro (5 TB)`）；
//!   - 续订：「续订日期：YYYY年M月D日」→ `auto_renew=true`；
//!   - 该页不显示金额与周期：`price=None`、`currency` 空、`cycle=None`（合并时不覆盖已有值）；
//!   - 「与您的 Google 账号相关联的订阅」小节里的「非活跃」不是当前方案状态，解析时先截掉该小节。
//! - WorkBuddy 个人中心「套餐与积分」页 `https://www.workbuddy.cn/profile/plans-usage`（source = "workbuddy"，M5a 新增）
//!   - 必须含页标「套餐与积分」，否则按未登录 / 页面改版报错（登录页需等用户在窗口里登录）；
//!   - 套餐名：含 `Buddy One` 的行（如 `Buddy One VIP` / `Buddy One 标准版`），`name = "WorkBuddy " + plan`，`service = "腾讯"`；
//!   - 周期：「连续包月 / 连续包季 / 连续包年 / 月付 / 季付 / 年付」→ monthly / quarterly / yearly；
//!   - 自动续费：出现「关闭自动续费」→ 当前开启 = true；出现「开启自动续费 / 已关闭自动续费」→ false；无关键字时「连续包月 / 包年」默认 true；
//!   - 到期：「到期时间 YYYY/MM/DD HH:MM:SS」→ `YYYY-MM-DD`（优先取套餐块后的第一条）；
//!   - 该页不显示金额：`price=None`、`currency` 空，不猜。
//! - DeepSeek 开放平台「用量信息」页 `https://platform.deepseek.com/usage`（source = "deepseek"，kind = "balance"，M5b 新增，余额型记录）
//!   - 未登录会跳 `/sign_in`（窗口里登录后自动回 `/usage`）；必须出现「充值余额」否则报错（登录页 / 改版）；
//!   - 余额：`充值余额` 之后第一条 `¥1,234.56`（也接受 `$` 等）金额 → `balance = "1234.56"`，紧随的 `CNY` / `USD` 等大写币种 → `currency`；
//!   - 累计消费：`累计消费金额` 之后第一条金额 → `total_spent`（可选，解析不到为 None，不报错）；
//!   - 余额型无到期日/周期/价格/自动续费：`expire=""`、`cycle=None`、`price=None`、`auto_renew=false`；`name="DeepSeek 余额"`、`service="DeepSeek"`、`plan=""`；
//!   - 「赠送余额」等额外项忽略；「消费金额（近 30 天）」统计块不当作余额；金额只存字符串（去符号与千分位逗号，保留原小数位），不参与计算。
//!
//! 失败（超时 / 关窗 / 解析不到）一律**保留旧数据不动**。

use crate::date;
use crate::model::{self, Cycle, Db, RenewRecord, Subscription};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

pub const CHATGPT_URL: &str = "https://chatgpt.com/settings/billing";
pub const GOOGLE_URL: &str = "https://myaccount.google.com/subscriptions";
pub const WORKBUDDY_URL: &str = "https://www.workbuddy.cn/profile/plans-usage";
pub const DEEPSEEK_URL: &str = "https://platform.deepseek.com/usage";
pub const DEEPSEEK_BALANCE_URL: &str = "https://api.deepseek.com/user/balance";
/// API 超时（秒）。
const API_TIMEOUT_SECS: u64 = 15;
/// 同步窗口默认屏幕外位置（不抢前台不占屏幕；需要登录时 set_outer_position 移回）。
const OFFSCREEN_X: f32 = -3400.0;
const OFFSCREEN_Y: f32 = -2400.0;
/// 屏幕内可见位置（需要用户操作时移回）。
const ONSCREEN_X: f32 = 100.0;
const ONSCREEN_Y: f32 = 100.0;
/// 单页等待上限（秒）；可用 `COSTCRAFT_SYNC_TIMEOUT` 覆盖（调试/测试用，最小 5 秒）。
const DEFAULT_TIMEOUT_SECS: u64 = 240;

/// 注入到每个页面的采集脚本：定时把 location.href / title / body.innerText 投给宿主。
const SYNC_JS: &str = r#"
(function () {
  function post() {
    try {
      var t = (document.body && document.body.innerText) || '';
      if (t.length > 40000) t = t.slice(0, 40000);
      window.ipc.postMessage(JSON.stringify({ url: location.href, title: document.title, text: t }));
    } catch (e) {}
  }
  setInterval(post, 1200);
  setTimeout(post, 400);
})();
"#;

// ---------------------------------------------------------------------------
// 纯函数：解析结果与解析器（不依赖网络/窗口，便于单测）
// ---------------------------------------------------------------------------

/// 从页面文字解析出的一条记录（订阅型或余额型；`source` 为匹配已有记录用的平台键）。
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedSub {
    /// "chatgpt" / "google" / "workbuddy" / "deepseek"
    pub source: String,
    /// "subscription"（订阅型）/ "balance"（余额型，DeepSeek）
    pub kind: String,
    pub name: String,
    pub service: String,
    pub plan: String,
    pub price: Option<String>,
    /// 余额型：当前余额（数值字符串，仅记录）
    pub balance: Option<String>,
    /// 余额型：累计消费（可选，数值字符串）
    pub total_spent: Option<String>,
    /// 余额型：赠送余额（M10，DeepSeek API）
    pub balance_granted: Option<String>,
    /// 余额型：充值余额（M10，DeepSeek API）
    pub balance_topup: Option<String>,
    pub currency: String,
    pub cycle: Option<Cycle>,
    pub expire: String,
    pub auto_renew: bool,
}

/// 以 `s` 开头匹配 `YYYY年M月D日`，返回标准化 `YYYY-MM-DD` 与匹配的字节长度。
fn parse_cn_date_at(s: &str) -> Option<(String, usize)> {
    let b = s.as_bytes();
    let mut p = 0usize;
    while p < b.len() && b[p].is_ascii_digit() && p < 4 {
        p += 1;
    }
    if p != 4 {
        return None;
    }
    let y: i32 = s[..p].parse().ok()?;
    if !s[p..].starts_with('年') {
        return None;
    }
    p += '年'.len_utf8();
    let ms = p;
    while p < b.len() && b[p].is_ascii_digit() && p - ms < 2 {
        p += 1;
    }
    if p == ms {
        return None;
    }
    let m: u32 = s[ms..p].parse().ok()?;
    if !s[p..].starts_with('月') {
        return None;
    }
    p += '月'.len_utf8();
    let ds = p;
    while p < b.len() && b[p].is_ascii_digit() && p - ds < 2 {
        p += 1;
    }
    if p == ds {
        return None;
    }
    let d: u32 = s[ds..p].parse().ok()?;
    if !s[p..].starts_with('日') {
        return None;
    }
    p += '日'.len_utf8();
    let out = date::fmt(y, m, d);
    if !date::is_valid(&out) {
        return None;
    }
    Some((out, p))
}

/// 从 `from` 字节下标起找第一个 `YYYY年M月D日`，返回 (标准化日期, 起始字节, 结束字节)。
fn find_cn_date(s: &str, from: usize) -> Option<(String, usize, usize)> {
    if from > s.len() || !s.is_char_boundary(from) {
        return None;
    }
    let mut idx = from;
    while idx < s.len() {
        if let Some((d, len)) = parse_cn_date_at(&s[idx..]) {
            return Some((d, idx, idx + len));
        }
        let ch = s[idx..].chars().next()?;
        idx += ch.len_utf8();
    }
    None
}

/// 解析 `YYYY/MM/DD`（或 `YYYY-MM-DD`）为 `YYYY-MM-DD`，非法日期返回 None。
fn parse_slash_date(s: &str) -> Option<String> {
    let s = s.trim();
    let sep = if s.contains('/') {
        '/'
    } else if s.contains('-') {
        '-'
    } else {
        return None;
    };
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() != 3 {
        return None;
    }
    if parts[0].len() != 4
        || parts[1].is_empty()
        || parts[1].len() > 2
        || parts[2].is_empty()
        || parts[2].len() > 2
    {
        return None;
    }
    if !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let y: i32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let d: u32 = parts[2].parse().ok()?;
    let out = date::fmt(y, m, d);
    if date::is_valid(&out) {
        Some(out)
    } else {
        None
    }
}

/// 金额文本规范化：去掉千分位逗号，只接受非负十进制数字（如 `1,234.56` → `1234.56`）。
fn normalize_amount(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let mut out = String::new();
    for c in t.chars() {
        if c.is_ascii_digit() {
            out.push(c);
        } else if c == '.' && !out.contains('.') {
            out.push(c);
        } else if c == ',' {
            continue;
        } else {
            return None;
        }
    }
    if out.is_empty() || out == "." {
        return None;
    }
    match out.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Some(out),
        _ => None,
    }
}

/// 解析金额单元格（如 `PHP 500.00` / `USD 1,234.56` / `500.00 USD`）→ (币种代码, 金额)。
fn parse_money(s: &str) -> Option<(String, String)> {
    let toks: Vec<&str> = s.split_whitespace().collect();
    if toks.len() != 2 {
        return None;
    }
    let is_cur = |t: &str| t.len() == 3 && t.chars().all(|c| c.is_ascii_alphabetic());
    let (cur, amt) = if is_cur(toks[0]) {
        (toks[0], toks[1])
    } else if is_cur(toks[1]) {
        (toks[1], toks[0])
    } else {
        return None;
    };
    let norm = normalize_amount(amt)?;
    Some((cur.to_ascii_uppercase(), norm))
}

/// 交易记录里的一笔已支付金额。
struct PaidRow {
    date: String,
    currency: String,
    amount: String,
}

/// 找最近一笔「已支付」交易（按日期取最大）。
fn find_last_paid(text: &str) -> Option<PaidRow> {
    let mut best: Option<PaidRow> = None;
    let mut prev_line = "";
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.contains("已支付") {
            let mut date_seen: Option<String> = None;
            let mut money: Option<(String, String)> = None;
            for part in trimmed.split('\t') {
                let p = part.trim();
                if p.is_empty() || p == "已支付" {
                    continue;
                }
                if date_seen.is_none() {
                    if let Some(d) = parse_slash_date(p) {
                        date_seen = Some(d);
                        continue;
                    }
                }
                if money.is_none() {
                    if let Some(m) = parse_money(p) {
                        money = Some(m);
                        continue;
                    }
                }
            }
            // 日期单元格可能折到上一行
            if date_seen.is_none() {
                for part in prev_line.split('\t') {
                    if let Some(d) = parse_slash_date(part.trim()) {
                        date_seen = Some(d);
                    }
                }
            }
            if let (Some(d), Some((cur, amt))) = (date_seen, money) {
                let newer = best
                    .as_ref()
                    .map(|b| d.as_str() > b.date.as_str())
                    .unwrap_or(true);
                if newer {
                    best = Some(PaidRow {
                        date: d,
                        currency: cur,
                        amount: amt,
                    });
                }
            }
        }
        if !trimmed.is_empty() {
            prev_line = trimmed;
        }
    }
    best
}

/// 周期推断：已支付日期 +1 月 = 到期日 → 月付；+3 → 季付；+12 → 年付；都不匹配 → None。
fn infer_cycle(paid_iso: &str, expire: &str) -> Option<Cycle> {
    let anchor = date::parse(paid_iso).map(|(_, _, d)| d);
    for (months, c) in [
        (1i64, Cycle::Monthly),
        (3, Cycle::Quarterly),
        (12, Cycle::Yearly),
    ] {
        if let Some(next) = date::add_months(paid_iso, months, anchor) {
            if next == expire {
                return Some(c);
            }
        }
    }
    None
}

const CHATGPT_PLANS: [&str; 7] = [
    "Plus",
    "Pro",
    "Go",
    "Team",
    "Business",
    "Enterprise",
    "Free",
];

/// 识别 ChatGPT 套餐名（独占一行的 `ChatGPT <Plan>`）。
fn detect_chatgpt_plan(text: &str) -> Option<String> {
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() == 2 && toks[0].eq_ignore_ascii_case("ChatGPT") {
            if let Some(p) = CHATGPT_PLANS
                .iter()
                .find(|p| p.eq_ignore_ascii_case(toks[1]))
            {
                return Some(format!("ChatGPT {}", p));
            }
        }
    }
    None
}

/// 解析 ChatGPT 账单页文字（`https://chatgpt.com/settings/billing`）。
pub fn parse_chatgpt(text: &str) -> Result<ParsedSub, String> {
    let name = detect_chatgpt_plan(text).ok_or_else(|| {
        "ChatGPT 账单页未识别到套餐名（如 ChatGPT Plus / Pro / Go / Team）".to_string()
    })?;
    let plan = name
        .strip_prefix("ChatGPT ")
        .unwrap_or(name.as_str())
        .to_string();

    let cancelled = text.contains("不再续订")
        || text.contains("已取消续订")
        || text.contains("已取消自动续订")
        || text.contains("将取消续订");

    let (expire, auto_renew) = if cancelled {
        // 已取消：「…将不再续订。你可以继续使用 ChatGPT Plus，直至 2027年1月25日」
        let mut found = None;
        for kw in ["直至", "直到", "有效期至", "可使用至", "可用至"] {
            if let Some(pos) = text.find(kw) {
                if let Some((d, _, _)) = find_cn_date(text, pos + kw.len()) {
                    found = Some(d);
                    break;
                }
            }
        }
        let d = found
            .or_else(|| find_cn_date(text, 0).map(|(d, _, _)| d))
            .ok_or_else(|| {
                "ChatGPT 账单页：已取消续订，但未识别到「直至 YYYY年M月D日」的到期日期".to_string()
            })?;
        (d, false)
    } else {
        // 自动续费分支（未实测）：按「下次续订日期 / 续订日期 / 将于 …」关键词取日期
        let mut found = None;
        for kw in [
            "下次续订日期",
            "下次续订",
            "续订日期",
            "下次扣费日期",
            "下次扣款日期",
            "将于",
            "有效期至",
            "到期日期",
        ] {
            if let Some(pos) = text.find(kw) {
                if let Some((d, _, _)) = find_cn_date(text, pos + kw.len()) {
                    found = Some(d);
                    break;
                }
            }
        }
        let d = found
            .or_else(|| find_cn_date(text, 0).map(|(d, _, _)| d))
            .ok_or_else(|| "ChatGPT 账单页：未识别到续订/到期日期".to_string())?;
        (d, true)
    };

    let paid = find_last_paid(text);
    let (price, currency, cycle) = match &paid {
        Some(p) => (
            Some(p.amount.clone()),
            p.currency.clone(),
            infer_cycle(&p.date, &expire),
        ),
        None => (None, String::new(), None),
    };

    Ok(ParsedSub {
        source: "chatgpt".to_string(),
        kind: "subscription".to_string(),
        name,
        service: "OpenAI".to_string(),
        balance: None,
        total_spent: None,
        balance_granted: None,
        balance_topup: None,
        plan,
        price,
        currency,
        cycle,
        expire,
        auto_renew,
    })
}

/// 解析 Google 订阅页文字（`https://myaccount.google.com/subscriptions`）。
pub fn parse_google(text: &str) -> Result<ParsedSub, String> {
    // 「与您的 Google 账号相关联的订阅」小节是关联订阅（常带「非活跃」），不是当前方案，整段忽略
    let main_part = match text.find("与您的 Google 账号相关联的订阅") {
        Some(pos) => &text[..pos],
        None => text,
    };
    let lines: Vec<&str> = main_part.lines().map(|l| l.trim()).collect();

    let mut plan_idx: Option<usize> = None;
    for (i, l) in lines.iter().enumerate() {
        if l.contains("Google AI") && l.chars().count() <= 60 {
            plan_idx = Some(i);
            break;
        }
    }
    let pi = plan_idx
        .ok_or_else(|| "Google 订阅页未识别到 Google AI 方案行（如 Google AI Pro (5 TB)）".to_string())?;
    let name = lines[pi].to_string();
    let plan = name.strip_prefix("Google ").unwrap_or(&name).to_string();

    let mut expire: Option<String> = None;
    let mut auto_renew = true;
    for l in &lines[pi + 1..] {
        if l.contains("不再续订") || l.contains("已取消") {
            if let Some((d, _, _)) = find_cn_date(l, 0) {
                expire = Some(d);
                auto_renew = false;
                break;
            }
        }
        if (l.contains("到期日") || l.contains("到期日期") || l.contains("有效期至"))
            && !l.contains("续订")
        {
            if let Some((d, _, _)) = find_cn_date(l, 0) {
                expire = Some(d);
                auto_renew = false;
                break;
            }
        }
        if l.contains("续订日期") || l.contains("下次续订") || l.contains("将于") || l.contains("自动续订")
        {
            if let Some((d, _, _)) = find_cn_date(l, 0) {
                expire = Some(d);
                auto_renew = true;
                break;
            }
        }
    }
    let expire = expire.ok_or_else(|| {
        "Google 订阅页未识别到续订日期（如「续订日期：YYYY年M月D日」）".to_string()
    })?;

    Ok(ParsedSub {
        source: "google".to_string(),
        kind: "subscription".to_string(),
        name,
        service: "Google".to_string(),
        balance: None,
        total_spent: None,
        balance_granted: None,
        balance_topup: None,
        plan,
        price: None,
        currency: String::new(),
        cycle: None,
        expire,
        auto_renew,
    })
}

/// 在一段文字里找 `YYYY/MM/DD`（也接受 `YYYY-MM-DD`）日期，返回标准化 `YYYY-MM-DD`。
/// 用于 WorkBuddy 页面「到期时间 2027/02/15 10:00:00」这类带时分秒的行。
fn find_slash_date(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut start = 0usize;
    while start < b.len() {
        if !b[start].is_ascii_digit() {
            start += 1;
            continue;
        }
        // 不从一段数字中间起步（避免把 "20271/01/15" 截成 "0271/01/15" 之类）
        if start > 0 && b[start - 1].is_ascii_digit() {
            while start < b.len() && b[start].is_ascii_digit() {
                start += 1;
            }
            continue;
        }
        let mut p = start;
        while p < b.len() && b[p].is_ascii_digit() {
            p += 1;
        }
        if p - start == 4 && p < b.len() && (b[p] == b'/' || b[p] == b'-') {
            let sep = b[p];
            let ms = p + 1;
            let mut q = ms;
            while q < b.len() && b[q].is_ascii_digit() {
                q += 1;
            }
            if q > ms && q - ms <= 2 && q < b.len() && b[q] == sep {
                let me = q;
                let ds = q + 1;
                let mut r = ds;
                while r < b.len() && b[r].is_ascii_digit() {
                    r += 1;
                }
                if r > ds && r - ds <= 2 {
                    if let (Ok(y), Ok(m), Ok(d)) = (
                        s[start..p].parse::<i32>(),
                        s[ms..me].parse::<u32>(),
                        s[ds..r].parse::<u32>(),
                    ) {
                        let out = date::fmt(y, m, d);
                        if date::is_valid(&out) {
                            return Some(out);
                        }
                    }
                }
            }
        }
        start = p.max(start + 1);
    }
    None
}

/// WorkBuddy 页面一行文字 → 计费周期（连续包月 / 连续包季 / 连续包年 / 月付 / 季付 / 年付）。
fn workbuddy_cycle_of(line: &str) -> Option<Cycle> {
    if line.contains("连续包月") || line.contains("月付") {
        Some(Cycle::Monthly)
    } else if line.contains("连续包季") || line.contains("季付") {
        Some(Cycle::Quarterly)
    } else if line.contains("连续包年") || line.contains("年付") {
        Some(Cycle::Yearly)
    } else {
        None
    }
}

/// 解析 WorkBuddy 个人中心「套餐与积分」页文字（`https://www.workbuddy.cn/profile/plans-usage`）。
/// 该页不显示金额与币种：`price=None`、`currency` 空（不猜）。
pub fn parse_workbuddy(text: &str) -> Result<ParsedSub, String> {
    // 页标：未登录（登录页）或页面改版时没有「套餐与积分」，直接报错让调用方继续等登录/超时
    if !text.contains("套餐与积分") {
        return Err("WorkBuddy 页面不是「套餐与积分」（可能未登录或页面改版）".to_string());
    }
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();

    // 套餐名：含「Buddy One」的行（Buddy One VIP / Buddy One 标准版 / Buddy One 高级版 …）
    let plan_idx = lines
        .iter()
        .position(|l| l.contains("Buddy One") && l.chars().count() <= 40)
        .ok_or_else(|| "WorkBuddy 页面未识别到套餐名（如 Buddy One VIP）".to_string())?;
    let plan = lines[plan_idx].to_string();

    // 周期：优先看套餐行之后紧邻的若干行（「连续包月 · 到期自动续费」），兜底全文
    let mut cycle: Option<Cycle> = None;
    for l in lines.iter().skip(plan_idx + 1).take(12) {
        if let Some(c) = workbuddy_cycle_of(l) {
            cycle = Some(c);
            break;
        }
    }
    if cycle.is_none() {
        for l in &lines {
            if let Some(c) = workbuddy_cycle_of(l) {
                cycle = Some(c);
                break;
            }
        }
    }

    // 自动续费：页面出现「关闭自动续费」按钮 → 当前是开启状态（true）；
    // 出现「开启自动续费」或「已关闭自动续费」→ 当前已关闭（false）；
    // 都没有时按「连续包月 / 包年」默认开启（有周期即 true）。
    // 注意先判否定词：「已关闭自动续费」里含「关闭自动续费」子串。
    let auto_renew = if text.contains("已关闭自动续费") || text.contains("开启自动续费") {
        false
    } else if text.contains("关闭自动续费") || text.contains("自动续费") {
        true
    } else {
        cycle.is_some()
    };

    // 到期时间：优先取套餐块后的第一条「到期时间 YYYY/MM/DD ...」（积分明细里的其它到期时间通常同日，不优先）
    let mut expire: Option<String> = None;
    for l in lines.iter().skip(plan_idx + 1) {
        if (l.contains("到期时间") || l.contains("到期日期")) && find_slash_date(l).is_some() {
            expire = find_slash_date(l);
            break;
        }
    }
    if expire.is_none() {
        for l in &lines {
            if (l.contains("到期时间") || l.contains("到期日期")) && find_slash_date(l).is_some() {
                expire = find_slash_date(l);
                break;
            }
        }
    }
    let expire = expire.ok_or_else(|| {
        "WorkBuddy 页面未识别到到期时间（如「到期时间 YYYY/MM/DD HH:MM:SS」）".to_string()
    })?;

    Ok(ParsedSub {
        source: "workbuddy".to_string(),
        kind: "subscription".to_string(),
        name: format!("WorkBuddy {}", plan),
        service: "腾讯".to_string(),
        balance: None,
        total_spent: None,
        balance_granted: None,
        balance_topup: None,
        plan,
        price: None,
        currency: String::new(),
        cycle,
        expire,
        auto_renew,
    })
}

/// 金额前的货币符号（DeepSeek 余额页为 `¥`；兼容 `￥` 与 `$`/`€`/`£`）。
fn is_currency_symbol(c: char) -> bool {
    matches!(c, '¥' | '￥' | '$' | '€' | '£')
}

/// 在 `s` 的字节区间 `[from, limit)` 内找第一个「货币符号 + 金额」（如 `¥1,234.56` / `$56.78`）：
/// 返回 (规范金额字符串：去符号与千分位逗号、保留原小数位, 紧随的币种代码（2–4 位纯大写字母，如 CNY/USD；缺失则 None))。
fn find_currency_amount(s: &str, from: usize, limit: usize) -> Option<(String, Option<String>)> {
    if from >= s.len() || !s.is_char_boundary(from) {
        return None;
    }
    let limit = limit.min(s.len());
    for (off, ch) in s[from..limit].char_indices() {
        if !is_currency_symbol(ch) {
            continue;
        }
        let start = from + off + ch.len_utf8();
        let rest = s[start..limit].trim_start();
        let mut digits = String::new();
        let mut seen_digit = false;
        let mut seen_dot = false;
        let mut consumed = 0usize; // 只累计 ASCII 数字/逗号/点，字符数 == 字节数
        for c in rest.chars() {
            if c.is_ascii_digit() {
                digits.push(c);
                seen_digit = true;
                consumed += 1;
            } else if c == ',' && seen_digit && !seen_dot {
                consumed += 1;
            } else if c == '.' && seen_digit && !seen_dot {
                digits.push('.');
                seen_dot = true;
                consumed += 1;
            } else {
                break;
            }
        }
        if !seen_digit {
            continue;
        }
        if digits.ends_with('.') {
            digits.pop();
        }
        // 紧随的币种：跳过空白读一个字母数字 token，恰为 2–4 位纯大写字母才认作币种代码
        let trimmed = rest[consumed..].trim_start();
        let tok: String = trimmed
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        let currency = if (2..=4).contains(&tok.len()) && tok.chars().all(|c| c.is_ascii_uppercase()) {
            Some(tok)
        } else {
            None
        };
        return Some((digits, currency));
    }
    None
}

/// 解析 DeepSeek 开放平台「用量信息」页文字（`https://platform.deepseek.com/usage`）——余额型记录（M5b）。
/// 该页只有余额（充值余额）与累计消费金额，没有到期日/周期/价格。
pub fn parse_deepseek(text: &str) -> Result<ParsedSub, String> {
    // 页标 / 关键区块：必须出现「充值余额」（登录页 /sign_in、跳转页或改版后没有它）
    let Some(b_pos) = text.find("充值余额") else {
        return Err("DeepSeek 页面未找到「充值余额」（可能未登录或页面改版）".to_string());
    };
    let b_from = b_pos + "充值余额".len();
    // 余额只在其后 240 字节且「累计消费金额」之前找，避免把「消费金额（近 30 天）」统计块错当余额
    let mut b_limit = (b_from + 240).min(text.len());
    if let Some(rel) = text[b_from..].find("累计消费金额") {
        b_limit = b_limit.min(b_from + rel);
    }
    let (balance, currency) = find_currency_amount(text, b_from, b_limit)
        .ok_or_else(|| "DeepSeek 余额页未识别到「充值余额」后的金额（如 ¥88.66）".to_string())?;

    // 累计消费金额（可选）：只在其后 200 字节内找；找不到就 None，不报错
    let total_spent = text.find("累计消费金额").and_then(|p| {
        let from = p + "累计消费金额".len();
        let limit = (from + 200).min(text.len());
        find_currency_amount(text, from, limit).map(|(amt, _)| amt)
    });

    Ok(ParsedSub {
        source: "deepseek".to_string(),
        kind: "balance".to_string(),
        name: "DeepSeek 余额".to_string(),
        service: "DeepSeek".to_string(),
        plan: String::new(),
        price: None,
        balance: Some(balance),
        total_spent,
        balance_granted: None,
        balance_topup: None,
        currency: currency.unwrap_or_default(),
        cycle: None,
        expire: String::new(),
        auto_renew: false,
    })
}

// ---------------------------------------------------------------------------
// DeepSeek 官方余额 API（M10：优先于网页读取）
// ---------------------------------------------------------------------------

/// DeepSeek API 调用结果（纯函数返回值，便于单测）。
#[derive(Clone, Debug, PartialEq)]
pub enum ApiOutcome {
    /// 成功：余额 / 币种 / 赠送 / 充值 / is_available
    Success {
        balance: String,
        currency: String,
        granted: Option<String>,
        topup: Option<String>,
        is_available: bool,
    },
    /// 401 / 403 → key 无效，回退网页
    AuthError,
    /// 网络错误 / 5xx / 解析失败 → 回退网页
    Fallback(String),
}

/// 解析 DeepSeek 余额 API 的 JSON 响应体（纯函数）。
pub fn parse_deepseek_api(body: &str) -> Result<ApiOutcome, String> {
    let v: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| format!("JSON 解析失败: {}", e))?;
    let is_available = v.get("is_available").and_then(|x| x.as_bool()).unwrap_or(true);
    let infos = v
        .get("balance_infos")
        .and_then(|x| x.as_array())
        .ok_or_else(|| "balance_infos 缺失或不是数组".to_string())?;
    if infos.is_empty() {
        return Err("balance_infos 为空数组".to_string());
    }
    let entry = infos
        .iter()
        .find(|e| e.get("currency").and_then(|x| x.as_str()) == Some("CNY"))
        .or_else(|| infos.first())
        .ok_or_else(|| "balance_infos 空条目".to_string())?;
    let balance = entry
        .get("total_balance")
        .and_then(|x| x.as_str())
        .ok_or_else(|| "total_balance 缺失".to_string())?
        .to_string();
    let currency = entry
        .get("currency")
        .and_then(|x| x.as_str())
        .unwrap_or("CNY")
        .to_string();
    let granted = entry
        .get("granted_balance")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let topup = entry
        .get("topped_up_balance")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    Ok(ApiOutcome::Success {
        balance,
        currency,
        granted,
        topup,
        is_available,
    })
}

/// 根据 HTTP 状态码 + 响应体判断 DeepSeek API 结果（纯函数，便于单测）。
pub fn deepseek_api_outcome(status: u16, body: &str) -> ApiOutcome {
    match status {
        200 => match parse_deepseek_api(body) {
            Ok(outcome) => outcome,
            Err(e) => ApiOutcome::Fallback(format!("API 响应解析失败: {}", e)),
        },
        401 | 403 => ApiOutcome::AuthError,
        code => ApiOutcome::Fallback(format!("HTTP {}", code)),
    }
}

/// 尝试 DeepSeek API 余额查询（阻塞调用，超时 15s）。
pub fn try_deepseek_api(api_key: &str) -> Result<ParsedSub, String> {
    let url = std::env::var("DEEPSEEK_BALANCE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| DEEPSEEK_BALANCE_URL.to_string());
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(API_TIMEOUT_SECS))
        .user_agent(&format!("costCraft/{}", env!("CARGO_PKG_VERSION")))
        .build();
    let resp = agent
        .get(&url)
        .set("Authorization", &format!("Bearer {}", api_key))
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format!("HTTP 请求失败: {}", e))?;
    let status = resp.status();
    let body = resp.into_string().map_err(|e| format!("读取响应失败: {}", e))?;
    match deepseek_api_outcome(status, &body) {
        ApiOutcome::Success {
            balance,
            currency,
            granted,
            topup,
            is_available,
        } => {
            let mut p = ParsedSub {
                source: "deepseek".to_string(),
                kind: "balance".to_string(),
                name: "DeepSeek 余额".to_string(),
                service: "DeepSeek".to_string(),
                plan: String::new(),
                price: None,
                balance: Some(balance.clone()),
                total_spent: None,
                balance_granted: granted,
                balance_topup: topup,
                currency,
                cycle: None,
                expire: String::new(),
                auto_renew: false,
            };
            if !is_available {
                p.balance = Some("0.00".to_string());
            }
            Ok(p)
        }
        ApiOutcome::AuthError => Err("DeepSeek API Key 无效（已脱敏），本次改用网页读取".to_string()),
        ApiOutcome::Fallback(reason) => Err(format!("DeepSeek API 回退网页: {}", reason)),
    }
}

// ---------------------------------------------------------------------------
// 合并写库（纯函数，便于单测）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeAction {
    Added,
    Updated,
    Unchanged,
}

/// 一条同步结果（用于 stdout 摘要与测试断言）。
#[derive(Clone, Debug)]
pub struct MergeOutcome {
    pub id: String,
    pub source: String,
    /// "subscription" / "balance"
    pub kind: String,
    pub name: String,
    pub action: MergeAction,
    pub expire: String,
    pub auto_renew: bool,
    pub price: Option<String>,
    pub balance: Option<String>,
    pub total_spent: Option<String>,
    /// 赠送余额（M10；仅余额型，摘要输出时展示）
    #[allow(dead_code)]
    pub balance_granted: Option<String>,
    /// 充值余额（M10；仅余额型）
    #[allow(dead_code)]
    pub balance_topup: Option<String>,
    pub currency: String,
    pub cycle: Option<Cycle>,
}

/// 金额展示：`¥88.66 CNY`（无币种时仅 `¥88.66`）。
fn money_text(amount: &str, currency: &str) -> String {
    if currency.is_empty() {
        format!("¥{}", amount)
    } else {
        format!("¥{} {}", amount, currency)
    }
}

/// 按 `source` 合并同步结果：
/// - 订阅型（kind != "balance"）：无同 `source` 记录 → 新建（id 数字自增，history 记 `add`）；
///   有 → 更新 name/service/plan/expire/anchor_day/auto_renew，price/currency/cycle 只在解析到时覆盖；
///   **保留 note、start、history**；`expire` 变化时追加 `sync` 历史；无任何变化则不动 `updated_at`、不追加历史。
/// - 余额型（kind == "balance"，DeepSeek）：无记录 → 新建（history 记 `{action:"add", to:"", note:"账号同步"}`，expire 空）；
///   有 → 就地更新 name/service/balance/currency/total_spent/updated_at，**不碰 expire、不追加 history**（余额每次都在变，不刷历史）；
///   余额与累计消费都没变则算 Unchanged（不动 updated_at）。空值不覆盖已有 price/currency/cycle。
pub fn apply_parsed(db: &mut Db, parsed: &[ParsedSub], today: &str) -> Vec<MergeOutcome> {
    let mut outcomes = Vec::new();
    for p in parsed {
        let is_balance = p.kind == "balance";
        let existing = db
            .subscriptions
            .iter()
            .position(|s| !s.source.is_empty() && s.source == p.source);
        match existing {
            Some(idx) => {
                let s = &mut db.subscriptions[idx];
                if is_balance {
                    let old_name = s.name.clone();
                    let old_service = s.service.clone();
                    let old_balance = s.balance.clone();
                    let old_total = s.total_spent.clone();
                    let old_currency = s.currency.clone();
                    let old_kind = s.kind.clone();
                    let old_granted = s.balance_granted.clone();
                    let old_topup = s.balance_topup.clone();
                    s.name = p.name.clone();
                    s.service = p.service.clone();
                    s.kind = "balance".to_string();
                    if p.balance.is_some() {
                        s.balance = p.balance.clone();
                    }
                    // 累计消费只在本次解析出值时覆盖（API 直连路径不带 total_spent，须保留旧值）
                    if p.total_spent.is_some() {
                        s.total_spent = p.total_spent.clone();
                    }
                    // 余额明细（赠金 / 充值余额）：API 直连与网页解析都可能给出
                    if p.balance_granted.is_some() || p.balance_topup.is_some() {
                        s.balance_granted = p.balance_granted.clone();
                        s.balance_topup = p.balance_topup.clone();
                    }
                    if !p.currency.is_empty() {
                        s.currency = p.currency.clone();
                    }
                    let changed = old_name != s.name
                        || old_service != s.service
                        || old_balance != s.balance
                        || old_total != s.total_spent
                        || old_currency != s.currency
                        || old_kind != s.kind
                        || old_granted != s.balance_granted
                        || old_topup != s.balance_topup;
                    if changed {
                        s.updated_at = today.to_string();
                    }
                    outcomes.push(MergeOutcome {
                        id: s.id.clone(),
                        source: p.source.clone(),
                        kind: s.kind.clone(),
                        name: s.name.clone(),
                        action: if changed {
                            MergeAction::Updated
                        } else {
                            MergeAction::Unchanged
                        },
                        expire: s.expire.clone(),
                        auto_renew: s.auto_renew,
                        price: s.price.clone(),
                        balance: s.balance.clone(),
                        total_spent: s.total_spent.clone(),
                        balance_granted: s.balance_granted.clone(),
                        balance_topup: s.balance_topup.clone(),
                        currency: s.currency.clone(),
                        cycle: s.cycle,
                    });
                    continue;
                }
                let old_expire = s.expire.clone();
                let old_name = s.name.clone();
                let old_service = s.service.clone();
                let old_plan = s.plan.clone();
                let old_price = s.price.clone();
                let old_currency = s.currency.clone();
                let old_cycle = s.cycle;
                let old_auto = s.auto_renew;
                let old_kind = s.kind.clone();

                s.kind = if p.kind.is_empty() {
                    "subscription".to_string()
                } else {
                    p.kind.clone()
                };
                s.name = p.name.clone();
                s.service = p.service.clone();
                s.plan = p.plan.clone();
                if p.price.is_some() {
                    s.price = p.price.clone();
                }
                if !p.currency.is_empty() {
                    s.currency = p.currency.clone();
                }
                if p.cycle.is_some() {
                    s.cycle = p.cycle;
                }
                s.expire = p.expire.clone();
                s.anchor_day = date::parse(&p.expire).map(|(_, _, d)| d);
                s.auto_renew = p.auto_renew;
                if old_expire != p.expire {
                    s.history.push(RenewRecord {
                        date: today.to_string(),
                        action: "sync".to_string(),
                        from: old_expire.clone(),
                        to: p.expire.clone(),
                        note: "账号同步".to_string(),
                    });
                }
                // kind 归一化比较："" 与 "subscription" 视为同一种（老数据升级为显式 kind 不算变更）
                let norm_kind = |k: &str| {
                    if k == "balance" {
                        "balance"
                    } else {
                        "subscription"
                    }
                };
                let changed = old_expire != s.expire
                    || old_name != s.name
                    || old_service != s.service
                    || old_plan != s.plan
                    || old_price != s.price
                    || old_currency != s.currency
                    || old_cycle != s.cycle
                    || old_auto != s.auto_renew
                    || norm_kind(&old_kind) != norm_kind(&s.kind);
                if changed {
                    s.updated_at = today.to_string();
                }
                outcomes.push(MergeOutcome {
                    id: s.id.clone(),
                    source: p.source.clone(),
                    kind: s.kind.clone(),
                    name: s.name.clone(),
                    action: if changed {
                        MergeAction::Updated
                    } else {
                        MergeAction::Unchanged
                    },
                    expire: s.expire.clone(),
                    auto_renew: s.auto_renew,
                    price: s.price.clone(),
                    balance: s.balance.clone(),
                    total_spent: s.total_spent.clone(),
                    balance_granted: None,
                    balance_topup: None,
                    currency: s.currency.clone(),
                    cycle: s.cycle,
                });
            }
            None => {
                let next_id = db
                    .subscriptions
                    .iter()
                    .filter_map(|s| s.id.parse::<u64>().ok())
                    .max()
                    .unwrap_or(0)
                    + 1;
                let id = next_id.to_string();
                let sub = if is_balance {
                    Subscription {
                        id: id.clone(),
                        name: p.name.clone(),
                        service: p.service.clone(),
                        source: p.source.clone(),
                        kind: "balance".to_string(),
                        balance: p.balance.clone(),
                        total_spent: p.total_spent.clone(),
                        balance_granted: p.balance_granted.clone(),
                        balance_topup: p.balance_topup.clone(),
                        plan: String::new(),
                        price: None,
                        currency: p.currency.clone(),
                        pricing: String::new(),
                        official_price: None,
                        cycle: None,
                        start: String::new(),
                        expire: String::new(),
                        anchor_day: None,
                        auto_renew: false,
                        note: String::new(),
                        created_at: today.to_string(),
                        updated_at: today.to_string(),
                        history: vec![RenewRecord {
                            date: today.to_string(),
                            action: "add".to_string(),
                            from: String::new(),
                            to: String::new(),
                            note: "账号同步".to_string(),
                        }],
                    }
                } else {
                    Subscription {
                        id: id.clone(),
                        name: p.name.clone(),
                        service: p.service.clone(),
                        source: p.source.clone(),
                        kind: if p.kind.is_empty() {
                            "subscription".to_string()
                        } else {
                            p.kind.clone()
                        },
                        balance: None,
                        total_spent: None,
                        balance_granted: None,
                        balance_topup: None,
                        plan: p.plan.clone(),
                        price: p.price.clone(),
                        currency: p.currency.clone(),
                        pricing: String::new(),
                        official_price: None,
                        cycle: p.cycle,
                        start: String::new(),
                        expire: p.expire.clone(),
                        anchor_day: date::parse(&p.expire).map(|(_, _, d)| d),
                        auto_renew: p.auto_renew,
                        note: String::new(),
                        created_at: today.to_string(),
                        updated_at: today.to_string(),
                        history: vec![RenewRecord {
                            date: today.to_string(),
                            action: "add".to_string(),
                            from: String::new(),
                            to: p.expire.clone(),
                            note: "账号同步".to_string(),
                        }],
                    }
                };
                outcomes.push(MergeOutcome {
                    id,
                    source: sub.source.clone(),
                    kind: sub.kind.clone(),
                    name: sub.name.clone(),
                    action: MergeAction::Added,
                    expire: sub.expire.clone(),
                    auto_renew: sub.auto_renew,
                    price: sub.price.clone(),
                    balance: sub.balance.clone(),
                    total_spent: sub.total_spent.clone(),
                    balance_granted: sub.balance_granted.clone(),
                    balance_topup: sub.balance_topup.clone(),
                    currency: sub.currency.clone(),
                    cycle: sub.cycle,
                });
                db.subscriptions.push(sub);
            }
        }
    }
    outcomes
}

// ---------------------------------------------------------------------------
// 摘要输出
// ---------------------------------------------------------------------------

fn platform_zh(source: &str) -> &'static str {
    match source {
        "chatgpt" => "ChatGPT",
        "google" => "Google",
        "workbuddy" => "WorkBuddy",
        "deepseek" => "DeepSeek",
        _ => "其他",
    }
}

fn price_text(price: &Option<String>, currency: &str) -> String {
    match (price, currency.is_empty()) {
        (Some(p), false) => format!("{} {}", currency, p),
        (Some(p), true) => p.clone(),
        _ => "价格未知".to_string(),
    }
}

fn cycle_text(cycle: Option<Cycle>) -> String {
    cycle
        .map(|c| c.zh().to_string())
        .unwrap_or_else(|| "周期未知".to_string())
}

fn one_line(p: &ParsedSub) -> String {
    if p.kind == "balance" {
        let bal = p.balance.as_deref().unwrap_or("-");
        let mut out = format!(
            "{} · 余额 {}",
            platform_zh(&p.source),
            money_text(bal, &p.currency)
        );
        if let Some(ts) = &p.total_spent {
            out.push_str(&format!(" · 累计消费 {}", money_text(ts, &p.currency)));
        }
        return out;
    }
    format!(
        "{} · {} · {} {} · {} · {} · {}",
        platform_zh(&p.source),
        p.name,
        if p.auto_renew { "续订" } else { "到期" },
        p.expire,
        if p.auto_renew {
            "自动续费"
        } else {
            "不自动续费"
        },
        price_text(&p.price, &p.currency),
        cycle_text(p.cycle),
    )
}

fn outcome_line(o: &MergeOutcome) -> String {
    let act = match o.action {
        MergeAction::Added => "新建",
        MergeAction::Updated => "更新",
        MergeAction::Unchanged => "未变",
    };
    if o.kind == "balance" {
        let bal = o.balance.as_deref().unwrap_or("-");
        let mut out = format!(
            "#{} {} · {} · 余额 {}",
            o.id,
            platform_zh(&o.source),
            o.name,
            money_text(bal, &o.currency)
        );
        if let Some(ts) = &o.total_spent {
            out.push_str(&format!(" · 累计消费 {}", money_text(ts, &o.currency)));
        }
        out.push_str(&format!(" · {}", act));
        return out;
    }
    format!(
        "#{} {} · {} · {} {} · {} · {} · {} · {}",
        o.id,
        platform_zh(&o.source),
        o.name,
        if o.auto_renew { "续订" } else { "到期" },
        o.expire,
        if o.auto_renew {
            "自动续费"
        } else {
            "不自动续费"
        },
        price_text(&o.price, &o.currency),
        cycle_text(o.cycle),
        act,
    )
}

// ---------------------------------------------------------------------------
// WebView2 拉取（单窗口顺序：ChatGPT 账单页 → Google 订阅页 → WorkBuddy 套餐与积分页 → DeepSeek 用量页）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    ChatGpt,
    Google,
    WorkBuddy,
    DeepSeek,
    Done,
    Failed,
}

struct Shared {
    stage: Stage,
    chatgpt: Option<ParsedSub>,
    google: Option<ParsedSub>,
    workbuddy: Option<ParsedSub>,
    deepseek: Option<ParsedSub>,
    need_nav: Option<&'static str>,
    status: String,
    last_log_sig: String,
    error: Option<String>,
    /// 连续两次轮询文本一致才认定「页面文本稳定」
    chatgpt_stable_text: Option<String>,
    google_stable_text: Option<String>,
    workbuddy_stable_text: Option<String>,
    deepseek_stable_text: Option<String>,
    /// 登录后若落在 chatgpt.com 其他页面，回到账单页再读一次（只做一次）
    chatgpt_renav: bool,
    /// 登录后若落在 WorkBuddy 其它页面，回到「套餐与积分」再读一次（只做一次）
    workbuddy_renav: bool,
    /// 登录后若落在 DeepSeek 其它页面，回到 /usage 再读一次（只做一次）
    deepseek_renav: bool,
    /// M10：需要用户操作（登录页）→ 事件循环把窗口移回屏幕内
    need_onscreen: bool,
}

fn chatgpt_login_like(url: &str, title: &str, text: &str) -> bool {
    let u = url.to_ascii_lowercase();
    if u.contains("auth.openai.com")
        || u.contains("auth0")
        || u.contains("/auth/")
        || u.contains("login")
        || u.contains("signin")
        || u.contains("sign-in")
        || u.contains("sign_in")
    {
        return true;
    }
    let t = text.to_ascii_lowercase();
    if t.contains("交易记录") || t.contains("billing") {
        return false;
    }
    title.contains("登录")
        || title.contains("Log in")
        || title.contains("Sign in")
        || title.contains("Sign up")
        || t.contains("登录以")
        || t.contains("log in to chatgpt")
        || t.contains("sign up to chatgpt")
}

fn google_login_like(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    u.contains("accounts.google.com")
        || u.contains("signin")
        || u.contains("servicelogin")
        || u.contains("/signup")
}

/// WorkBuddy 未登录时的登录页判断（页面出现「套餐与积分」就一定不是登录页）。
fn workbuddy_login_like(url: &str, title: &str, text: &str) -> bool {
    if text.contains("套餐与积分") {
        return false;
    }
    let u = url.to_ascii_lowercase();
    if u.contains("login")
        || u.contains("passport")
        || u.contains("signin")
        || u.contains("sign-in")
        || u.contains("sign_in")
        || u.contains("sso")
    {
        return true;
    }
    title.contains("登录")
        || title.contains("Log in")
        || title.contains("Sign in")
        || text.contains("登录")
        || text.contains("扫码")
}

/// DeepSeek 未登录时的登录页判断（未登录会跳 `platform.deepseek.com/sign_in`；页面出现「充值余额」就一定不是登录页）。
fn deepseek_login_like(url: &str, title: &str, text: &str) -> bool {
    if text.contains("充值余额") {
        return false;
    }
    let u = url.to_ascii_lowercase();
    if u.contains("sign_in")
        || u.contains("sign-in")
        || u.contains("signin")
        || u.contains("/login")
        || u.contains("passport")
        || u.contains("auth")
    {
        return true;
    }
    title.contains("登录")
        || title.contains("Log in")
        || title.contains("Sign in")
        || text.contains("登录")
        || text.contains("Sign in")
}

/// 写出最终结果：合并写库并打印摘要，返回进程退出码（0 成功 / 1 失败）。
fn finalize(parsed: Vec<ParsedSub>) -> i32 {
    if parsed.is_empty() {
        eprintln!("[sync] 未获取到任何订阅信息（本地数据未改动）");
        return 1;
    }
    let mut db = match model::load_db() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("[sync] {}（本地数据未改动）", e);
            return 1;
        }
    };
    let today = model::today();
    let outcomes = apply_parsed(&mut db, &parsed, &today);
    // M6：只有四家全部解析成功、走到这里（即将写库）才更新「上次同步」时间戳；
    // 用真实时钟（now_unix / now_local_stamp，不读 COSTCRAFT_TODAY）。若 save_db 失败则磁盘不落新值，旧数据不动。
    let now_ts = model::now_unix();
    let now_at = model::now_local_stamp();
    model::mark_synced(&mut db, now_ts, &now_at);
    let path = match model::save_db(&db) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[sync] 写入失败：{}（本地数据未改动）", e);
            return 1;
        }
    };
    println!("[sync] 已写入数据库: {}", path.display());
    let added = outcomes
        .iter()
        .filter(|o| o.action == MergeAction::Added)
        .count();
    let updated = outcomes
        .iter()
        .filter(|o| o.action == MergeAction::Updated)
        .count();
    let unchanged = outcomes
        .iter()
        .filter(|o| o.action == MergeAction::Unchanged)
        .count();
    println!(
        "同步完成：共 {} 条（新增 {}，更新 {}，未变 {}）",
        outcomes.len(),
        added,
        updated,
        unchanged
    );
    for o in &outcomes {
        println!("  - {}", outcome_line(o));
    }
    0
}

/// CLI `costCraft sync` 入口：打开 WebView2 窗口顺序读取四家平台页面，解析后合并写库。
/// 说明：tao 的 `EventLoop::run` 不会返回（退出时直接 `std::process::exit`），
/// 因此合并写库与退出码在事件循环内完成，通过 `ControlFlow::ExitWithCode` 传出。
/// `sync --if-due` / `sync --auto` 的跳过判断（纯函数，便于单测）：
/// 距上次成功同步不足 24 小时 → 返回要打印的跳过提示；到期（或从未同步）→ None。
fn due_skip_line(last_ts: i64, last_at: &str, now_ts: i64) -> Option<String> {
    if model::sync_due(last_ts, now_ts) {
        return None;
    }
    let at = if last_at.trim().is_empty() {
        "—"
    } else {
        last_at.trim()
    };
    Some(format!("未到同步时间（上次 {}），跳过", at))
}

/// CLI `costCraft sync [--if-due|--auto]`：`if_due=true` 时先查 `last_sync_ts`，
/// 距上次成功同步不足 24 小时直接打印「未到同步时间（上次 …），跳过」返回 0（不建窗口、不建 WebView）。
pub fn run_cli_sync(if_due: bool, show_window: bool) -> i32 {
    if if_due {
        let (last_ts, last_at) = match model::load_db() {
            Ok(db) => (db.last_sync_ts, db.last_sync_at),
            Err(e) => {
                eprintln!("[sync] {}（本地数据未改动）", e);
                return 1;
            }
        };
        if let Some(line) = due_skip_line(last_ts, &last_at, model::now_unix()) {
            println!("{}", line);
            return 0;
        }
    }
    let event_loop = EventLoop::new();
    let mut wb = WindowBuilder::new()
        .with_title("costCraft · 账号同步（正在打开 ChatGPT 账单页…）")
        .with_inner_size(tao::dpi::LogicalSize::new(1100.0, 800.0));
    if show_window {
        // --show：强制窗口可见（屏幕内固定位置）
        wb = wb.with_position(tao::dpi::LogicalPosition::new(ONSCREEN_X, ONSCREEN_Y));
    } else {
        // M10：默认屏幕外（不抢前台不占屏幕），需要登录时 set_outer_position 移回
        wb = wb.with_position(tao::dpi::LogicalPosition::new(OFFSCREEN_X, OFFSCREEN_Y));
    }
    let window = match wb.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[sync] 创建窗口失败: {}（本地数据未改动）", e);
            return 1;
        }
    };

    // M10：DeepSeek API 直连（在 WebView 之前尝试，成功则跳过 DeepSeek 网页读取）
    let mut pre_deepseek: Option<ParsedSub> = None;
    if let Some(key) = crate::keys::get_api_key("deepseek") {
        println!("[sync] DeepSeek 检测到 API Key（keys.json），余额走官方 API 直连");
        match try_deepseek_api(&key) {
            Ok(p) => {
                println!("[sync] 已解析 DeepSeek 余额（API 直连）：{}", one_line(&p));
                pre_deepseek = Some(p);
            }
            Err(e) => {
                println!("[sync] {}", e);
            }
        }
    }

    let shared = Arc::new(Mutex::new(Shared {
        stage: Stage::ChatGpt,
        chatgpt: None,
        google: None,
        workbuddy: None,
        deepseek: pre_deepseek.clone(),
        need_nav: None,
        status: "正在打开 ChatGPT 账单页…".to_string(),
        last_log_sig: String::new(),
        error: None,
        chatgpt_stable_text: None,
        google_stable_text: None,
        workbuddy_stable_text: None,
        deepseek_stable_text: None,
        chatgpt_renav: false,
        workbuddy_renav: false,
        deepseek_renav: false,
    need_onscreen: false,
    }));

    // WebView2 用户数据目录候选（登录态跨进程持久、独立于用户日常浏览器）：
    // 设了 COSTCRAFT_DATA_DIR → 只有 <data_dir>/web；
    // 否则 [%LOCALAPPDATA%\costCraft\web, <exe目录>\costCraft-data\web]。
    // 实测 profile 放 Roaming 会报 0x800700AA「请求的资源在使用中」，故不放 Roaming；第一候选失败按序回退。
    let candidates = model::web_profile_candidates();
    // 建成的 WebContext 需与 WebView 同生命周期，留到进程退出（事件循环不返回）
    let mut contexts: Vec<WebContext> = Vec::new();
    let mut built: Option<wry::WebView> = None;
    let mut active_dir: Option<PathBuf> = None;
    let mut failures: Vec<String> = Vec::new();
    let mut last_err = String::from("没有可用的 WebView2 数据目录候选");
    for dir in &candidates {
        if let Err(e) = std::fs::create_dir_all(dir) {
            let msg = format!("创建目录失败: {}", e);
            failures.push(format!(
                "[sync] 候选 {} 创建 WebView 失败: {}，换下一个",
                dir.display(),
                msg
            ));
            last_err = msg;
            continue;
        }
        contexts.push(WebContext::new(Some(dir.clone())));
        let ctx = contexts.last_mut().expect("just pushed");
        let sh = shared.clone();
        let mut builder = WebViewBuilder::new_with_web_context(ctx)
        .with_url(CHATGPT_URL)
        .with_initialization_script(SYNC_JS)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let body = req.body();
            let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
                return;
            };
            let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("");
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let Ok(mut st) = sh.lock() else {
                return;
            };
            let sig = format!("{}|{}|{}", st.stage as u8, url, text.chars().count());
            if st.last_log_sig != sig {
                st.last_log_sig = sig;
                println!(
                    "[sync] 页面: {} title={:?} text_chars={}",
                    url,
                    title,
                    text.chars().count()
                );
            }
            match st.stage {
                Stage::ChatGpt => {
                    if let Ok(p) = parse_chatgpt(text) {
                        if st.chatgpt_stable_text.as_deref() == Some(text) {
                            println!("[sync] 已解析 ChatGPT 账单页：{}", one_line(&p));
                            st.chatgpt = Some(p);
                            st.chatgpt_stable_text = None;
                            st.stage = Stage::Google;
                            st.need_nav = Some(GOOGLE_URL);
                            st.status = "正在打开 Google 订阅页…".to_string();
                        } else {
                            st.chatgpt_stable_text = Some(text.to_string());
                            st.status = "正在确认 ChatGPT 账单页内容…".to_string();
                        }
                    } else {
                        st.chatgpt_stable_text = None;
                        if chatgpt_login_like(url, title, text) {
                            st.status = "请在窗口中登录 ChatGPT（登录后会自动读取）".to_string();
st.need_onscreen = true;
                        } else if url.contains("chatgpt.com")
                            && !url.contains("/settings/billing")
                            && text.chars().count() > 200
                            && !st.chatgpt_renav
                        {
                            // 登录后若落在首页/其他页，回到账单页再读一次
                            st.chatgpt_renav = true;
                            st.need_nav = Some(CHATGPT_URL);
                            st.status = "正在打开 ChatGPT 账单页…".to_string();
                        } else if url.contains("chatgpt.com") {
                            st.status = "正在读取 ChatGPT 账单页…".to_string();
                        } else if !url.is_empty() {
                            st.status = "等待 ChatGPT 账单页加载…".to_string();
                        }
                    }
                }
                Stage::Google => {
                    let on_google_subs = url.contains("myaccount.google.com/subscriptions")
                        || url.contains("one.google.com");
                    if on_google_subs {
                        if let Ok(p) = parse_google(text) {
                            if st.google_stable_text.as_deref() == Some(text) {
                                println!("[sync] 已解析 Google 订阅页：{}", one_line(&p));
                                st.google = Some(p);
                                st.google_stable_text = None;
                                st.stage = Stage::WorkBuddy;
                                st.need_nav = Some(WORKBUDDY_URL);
                                st.status = "正在打开 WorkBuddy 套餐与积分页…".to_string();
                            } else {
                                st.google_stable_text = Some(text.to_string());
                                st.status = "正在确认 Google 订阅页内容…".to_string();
                            }
                        } else {
                            st.google_stable_text = None;
                            st.status = "正在读取 Google 订阅页…".to_string();
                        }
                    } else if google_login_like(url) {
                        st.status = "请在窗口中登录 Google（登录后会自动读取）".to_string();
st.need_onscreen = true;
                    } else {
                        st.status = "正在打开 Google 订阅页…".to_string();
                    }
                }
                Stage::WorkBuddy => {
                    let wb_host = url.contains("workbuddy.cn");
                    let on_wb_plans = url.contains("workbuddy.cn/profile/plans-usage")
                        || (wb_host && text.contains("套餐与积分"));
                    if on_wb_plans {
                        if let Ok(p) = parse_workbuddy(text) {
                            if st.workbuddy_stable_text.as_deref() == Some(text) {
                                println!("[sync] 已解析 WorkBuddy 套餐与积分页：{}", one_line(&p));
                                st.workbuddy = Some(p);
                                st.workbuddy_stable_text = None;
                                if st.deepseek.is_some() {
                                    // M10：API 直连已成功，跳过 DeepSeek 网页
                                    st.stage = Stage::Done;
                                    st.status = "同步完成".to_string();
                                } else {
                                    // API 失败或无 key → 网页流程
                                    st.stage = Stage::DeepSeek;
                                    st.need_nav = Some(DEEPSEEK_URL);
                                    st.status = "正在打开 DeepSeek 用量页…".to_string();
                                }
                            } else {
                                st.workbuddy_stable_text = Some(text.to_string());
                                st.status = "正在确认 WorkBuddy 套餐与积分页内容…".to_string();
                            }
                        } else {
                            st.workbuddy_stable_text = None;
                            st.status = "正在读取 WorkBuddy 套餐与积分页…".to_string();
                        }
                    } else if workbuddy_login_like(url, title, text) {
                        st.status = "请在窗口中登录 WorkBuddy（登录后会自动读取）".to_string();
                        st.need_onscreen = true;
                    } else if wb_host && text.chars().count() > 200 && !st.workbuddy_renav {
                        // 登录后若落在 WorkBuddy 其它页面（如首页），回到「套餐与积分」再读一次
                        st.workbuddy_renav = true;
                        st.need_nav = Some(WORKBUDDY_URL);
                        st.status = "正在打开 WorkBuddy 套餐与积分页…".to_string();
                    } else {
                        st.status = "正在打开 WorkBuddy 套餐与积分页…".to_string();
                    }
                }
                Stage::DeepSeek => {
                    let ds_host = url.contains("platform.deepseek.com");
                    let on_ds_usage = url.contains("platform.deepseek.com/usage")
                        || (ds_host && text.contains("充值余额"));
                    if on_ds_usage {
                        if let Ok(p) = parse_deepseek(text) {
                            if st.deepseek_stable_text.as_deref() == Some(text) {
                                println!("[sync] 已解析 DeepSeek 余额页：{}", one_line(&p));
                                st.deepseek = Some(p);
                                st.deepseek_stable_text = None;
                                st.stage = Stage::Done;
                                st.status = "同步完成".to_string();
                            } else {
                                st.deepseek_stable_text = Some(text.to_string());
                                st.status = "正在确认 DeepSeek 用量页内容…".to_string();
                            }
                        } else {
                            st.deepseek_stable_text = None;
                            st.status = "正在读取 DeepSeek 用量页…".to_string();
                        }
                    } else if deepseek_login_like(url, title, text) {
                        st.status = "请在窗口中登录 DeepSeek（登录后会自动读取）".to_string();
                        // M10：需要用户操作时移回屏幕内（不抢前台，只用 set_outer_position）
st.need_onscreen = true;
                    } else if ds_host && text.chars().count() > 200 && !st.deepseek_renav {
                        // 登录后若落在 DeepSeek 其它页面，回到 /usage 再读一次
                        st.deepseek_renav = true;
                        st.need_nav = Some(DEEPSEEK_URL);
                        st.status = "正在打开 DeepSeek 用量页…".to_string();
                    } else {
                        st.status = "正在打开 DeepSeek 用量页…".to_string();
                    }
                }
                Stage::Done | Stage::Failed => {}
            }
        });
        #[cfg(target_os = "windows")]
        {
            use wry::WebViewBuilderExtWindows;
            // 本机 WebView2 渲染进程沙箱起不来（只有 browser/gpu/utility、无 renderer，窗口白屏，
            // 与艾特阅读白屏同症状）；实测 --no-sandbox 后正常加载渲染（同 --web-probe，见 pitfalls）。
            builder = builder.with_additional_browser_args("--no-sandbox");
        }
        match builder.build(&window) {
            Ok(w) => {
                built = Some(w);
                active_dir = Some(dir.clone());
                break;
            }
            Err(e) => {
                failures.push(format!(
                    "[sync] 候选 {} 创建 WebView 失败: {}，换下一个",
                    dir.display(),
                    e
                ));
                last_err = e.to_string();
            }
        }
    }
    let (Some(webview), Some(active_dir)) = (built, active_dir) else {
        for f in &failures {
            println!("{}", f);
        }
        eprintln!("[sync] 创建 WebView 失败: {}（本地数据未改动）", last_err);
        return 1;
    };
    println!("[sync] 登录态数据目录: {}", active_dir.display());
    for f in &failures {
        println!("{}", f);
    }
    println!("[sync] 正在同步，请在窗口里完成登录（如已登录会自动读取并关闭）");
    let ds_api_ok = pre_deepseek.is_some();
    if ds_api_ok {
        println!(
            "[sync] 依次读取 ChatGPT 账单页（{}）、Google 订阅页（{}）、WorkBuddy 套餐与积分页（{}）；DeepSeek 已通过 API 直连",
            CHATGPT_URL, GOOGLE_URL, WORKBUDDY_URL
        );
    } else {
        println!(
            "[sync] 依次读取 ChatGPT 账单页（{}）、Google 订阅页（{}）、WorkBuddy 套餐与积分页（{}）与 DeepSeek 用量页（{}）",
            CHATGPT_URL, GOOGLE_URL, WORKBUDDY_URL, DEEPSEEK_URL
        );
    }

    let timeout_secs = std::env::var("COSTCRAFT_SYNC_TIMEOUT")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v >= 5)
        .unwrap_or(DEFAULT_TIMEOUT_SECS);
    let timeout = Duration::from_secs(timeout_secs);
    let mut phase_start = Instant::now();
    let mut last_title = String::new();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(200));
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                eprintln!("[sync] 已关闭同步窗口，取消同步（本地数据未改动）");
                *control_flow = ControlFlow::ExitWithCode(1);
            }
            Event::MainEventsCleared => {
                let (stage, status, error, chatgpt, google, workbuddy, deepseek) = {
                    let Ok(mut st) = shared.lock() else {
                        eprintln!("[sync] 内部状态异常（本地数据未改动）");
                        *control_flow = ControlFlow::ExitWithCode(1);
                        return;
                    };
                    // M10：需要用户操作（登录页）→ 窗口移回屏幕内（set_outer_position，不抢前台）
                    if st.need_onscreen {
                        st.need_onscreen = false;
                        window.set_outer_position(tao::dpi::LogicalPosition::new(ONSCREEN_X, ONSCREEN_Y));
                    }
                    if let Some(u) = st.need_nav.take() {
                        if let Err(e) = webview.load_url(u) {
                            st.error = Some(format!("打开 {} 失败: {}", u, e));
                            st.stage = Stage::Failed;
                        } else {
                            phase_start = Instant::now();
                        }
                    }
                    if !matches!(st.stage, Stage::Done | Stage::Failed)
                        && phase_start.elapsed() > timeout
                    {
                        st.error = Some(match st.stage {
                            Stage::ChatGpt => format!(
                                "等待 ChatGPT 账单页超时（{} 秒；请在窗口里完成登录后重试）",
                                timeout_secs
                            ),
                            Stage::Google => format!(
                                "等待 Google 订阅页超时（{} 秒；请在窗口里完成登录后重试）",
                                timeout_secs
                            ),
                            Stage::WorkBuddy => format!(
                                "等待 WorkBuddy 套餐与积分页超时（{} 秒；请在窗口里完成登录后重试）",
                                timeout_secs
                            ),
                            _ => format!(
                                "等待 DeepSeek 用量页超时（{} 秒；请在窗口里完成登录后重试）",
                                timeout_secs
                            ),
                        });
                        st.stage = Stage::Failed;
                    }
                    (
                        st.stage,
                        st.status.clone(),
                        st.error.clone(),
                        st.chatgpt.clone(),
                        st.google.clone(),
                        st.workbuddy.clone(),
                        st.deepseek.clone(),
                    )
                };
                let want_title = if status.is_empty() {
                    "costCraft · 账号同步".to_string()
                } else {
                    format!("costCraft · 账号同步 — {}", status)
                };
                if want_title != last_title {
                    window.set_title(&want_title);
                    last_title = want_title;
                }
                match stage {
                    Stage::Done => {
                        let mut parsed = Vec::new();
                        if let Some(p) = chatgpt {
                            parsed.push(p);
                        }
                        if let Some(p) = google {
                            parsed.push(p);
                        }
                        if let Some(p) = workbuddy {
                            parsed.push(p);
                        }
                        if let Some(p) = deepseek {
                            parsed.push(p);
                        }
                        let code = finalize(parsed);
                        *control_flow = ControlFlow::ExitWithCode(code);
                    }
                    Stage::Failed => {
                        let msg = error.unwrap_or_else(|| "同步失败".to_string());
                        eprintln!("[sync] 同步失败：{}（本地数据未改动）", msg);
                        *control_flow = ControlFlow::ExitWithCode(1);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // 全部为**编造**的合成 fixture（邮箱/日期/金额/卡号均非真实数据），结构照实测页面文本。
    const FIXTURE_CHATGPT_CANCELLED: &str = "\
账单
查看你的订阅和付款详情
ChatGPT Plus

你的套餐已取消，将不再续订。你可以继续使用 ChatGPT Plus，直至 2028年3月9日

续订套餐
交易记录
类型\t日期\t状态\t金额\t操作
ChatGPT Plus
\t2028/02/09\t已支付\tUSD 23.50\t
报销这笔费用
账单电子邮箱
sample@example.com
万事达卡
•••• 1111
";

    const FIXTURE_CHATGPT_AUTO_RENEW_YEARLY: &str = "\
账单
查看你的订阅和付款详情
ChatGPT Pro
你的套餐将于 2028年6月15日 自动续订
交易记录
类型\t日期\t状态\t金额\t操作
ChatGPT Pro
\t2027/06/15\t已支付\tUSD 210.00\t
";

    const FIXTURE_CHATGPT_AUTO_RENEW_QUARTERLY: &str = "\
账单
ChatGPT Team
下次续订日期：2028年4月10日
交易记录
类型\t日期\t状态\t金额\t操作
ChatGPT Team
\t2028/01/10\t已支付\tUSD 1,234.56\t
";

    const FIXTURE_GOOGLE: &str = "\
跳至主要内容
账号
帮助
返回上一页
订阅
由 Google 管理
部分订阅可能未在此列出。您可改为在 Google 支付中心内管理这些订阅。
Google One
Google AI Pro (5 TB)
续订日期：2028年4月5日
与您的 Google 账号相关联的订阅
非活跃
隐私权条款帮助关于
";

    // WorkBuddy「套餐与积分」页 fixture（结构照实测页面，套餐/日期/积分数值均为编造）
    const FIXTURE_WORKBUDDY_MONTHLY: &str = "\
套餐与积分
查看订阅计划、积分余额与使用明细。
会员中心
Buddy One VIP
连续包月 · 到期自动续费
· 
关闭自动续费
到期时间 2028/01/15 10:20:30
查看套餐权益
套餐管理
套餐积分
下次刷新时间：2028/01/15 10:20:31
基础积分
到期时间：2028/01/15 10:20:30
可用积分
12,345.67 / 50,000
";

    const FIXTURE_WORKBUDDY_YEARLY_OFF: &str = "\
套餐与积分
查看订阅计划、积分余额与使用明细。
Buddy One 标准版
连续包年
开启自动续费
到期时间 2028/09/30 23:59:59
套餐管理
套餐积分
可用积分
0.00 / 1,000
";

    // DeepSeek「用量信息」页 fixture（结构照实测页面，余额/累计消费/统计数值均为编造）
    const FIXTURE_DEEPSEEK_CNY: &str = "\
用量信息
API keys
项目
充值
账单
示例用户
用量信息
所有日期均按 GMT+8 时间显示，数据可能有 5 分钟延迟。
充值余额
余额预警已开启
去设置
¥1,234.56
CNY
去充值
累计消费金额
¥8,888.88
CNY
时间维度
近 30 天
消费金额
¥99.00
CNY
API 请求次数
1,200
";

    const FIXTURE_DEEPSEEK_USD_NO_TOTAL: &str = "\
用量信息
充值余额
去设置
$56.78
USD
去充值
时间维度
近 30 天
消费金额
$12.34
USD
";

    #[test]
    fn chatgpt_cancelled_parsed() {
        let p = parse_chatgpt(FIXTURE_CHATGPT_CANCELLED).unwrap();
        assert_eq!(p.source, "chatgpt");
        assert_eq!(p.name, "ChatGPT Plus");
        assert_eq!(p.service, "OpenAI");
        assert_eq!(p.plan, "Plus");
        assert_eq!(p.expire, "2028-03-09");
        assert!(!p.auto_renew);
        assert_eq!(p.price.as_deref(), Some("23.50"));
        assert_eq!(p.currency, "USD");
        assert_eq!(p.cycle, Some(Cycle::Monthly));
    }

    #[test]
    fn chatgpt_auto_renew_yearly_branch() {
        // 未实测分支：无「不再续订」，有「将于 … 自动续订」
        let p = parse_chatgpt(FIXTURE_CHATGPT_AUTO_RENEW_YEARLY).unwrap();
        assert_eq!(p.name, "ChatGPT Pro");
        assert_eq!(p.plan, "Pro");
        assert_eq!(p.expire, "2028-06-15");
        assert!(p.auto_renew);
        assert_eq!(p.price.as_deref(), Some("210.00"));
        assert_eq!(p.currency, "USD");
        assert_eq!(p.cycle, Some(Cycle::Yearly));
    }

    #[test]
    fn chatgpt_auto_renew_quarterly_branch() {
        let p = parse_chatgpt(FIXTURE_CHATGPT_AUTO_RENEW_QUARTERLY).unwrap();
        assert_eq!(p.name, "ChatGPT Team");
        assert_eq!(p.plan, "Team");
        assert_eq!(p.expire, "2028-04-10");
        assert!(p.auto_renew);
        // 千分位逗号被去掉，只记录数字
        assert_eq!(p.price.as_deref(), Some("1234.56"));
        assert_eq!(p.currency, "USD");
        assert_eq!(p.cycle, Some(Cycle::Quarterly));
    }

    #[test]
    fn chatgpt_invalid_text_errors() {
        assert!(parse_chatgpt("").is_err());
        assert!(parse_chatgpt("登录\n请登录以继续使用").is_err());
        // 有套餐名但没有日期
        assert!(parse_chatgpt("ChatGPT Plus\n交易记录").is_err());
    }

    #[test]
    fn google_parsed_and_inactive_ignored() {
        let p = parse_google(FIXTURE_GOOGLE).unwrap();
        assert_eq!(p.source, "google");
        assert_eq!(p.name, "Google AI Pro (5 TB)");
        assert_eq!(p.service, "Google");
        assert_eq!(p.plan, "AI Pro (5 TB)");
        assert_eq!(p.expire, "2028-04-05");
        assert!(p.auto_renew);
        assert!(p.price.is_none());
        assert_eq!(p.currency, "");
        assert_eq!(p.cycle, None);
    }

    #[test]
    fn google_invalid_text_errors() {
        assert!(parse_google("").is_err());
        assert!(parse_google("订阅\n由 Google 管理\nGoogle One\n").is_err());
        // 「非活跃」属于关联订阅小节，不能当成续订日期/失效状态
        let only_inactive = "\
订阅
由 Google 管理
Google AI Plus
与您的 Google 账号相关联的订阅
非活跃
";
        assert!(parse_google(only_inactive).is_err());
    }

    fn fixture_chatgpt() -> ParsedSub {
        parse_chatgpt(FIXTURE_CHATGPT_CANCELLED).unwrap()
    }

    fn fixture_google() -> ParsedSub {
        parse_google(FIXTURE_GOOGLE).unwrap()
    }

    #[test]
    fn old_data_without_source_deserializes() {
        let old = r#"{
            "id": "1",
            "name": "旧记录",
            "service": "OpenAI",
            "plan": "Plus",
            "price": "20.00",
            "currency": "USD",
            "cycle": "monthly",
            "start": "2026-01-01",
            "expire": "2026-02-01",
            "anchor_day": 1,
            "auto_renew": true,
            "note": "手工记录",
            "created_at": "2026-01-01",
            "updated_at": "2026-01-01",
            "history": []
        }"#;
        let sub: Subscription = serde_json::from_str(old).unwrap();
        assert_eq!(sub.source, "");
        assert_eq!(sub.note, "手工记录");
    }

    #[test]
    fn merge_creates_new_records_and_is_idempotent() {
        let mut db = Db::default();
        let parsed = vec![fixture_chatgpt(), fixture_google()];
        let out = apply_parsed(&mut db, &parsed, "2026-12-29");
        assert_eq!(out.len(), 2);
        assert_eq!(db.subscriptions.len(), 2);
        assert_eq!(db.subscriptions[0].id, "1");
        assert_eq!(db.subscriptions[0].source, "chatgpt");
        assert_eq!(db.subscriptions[0].created_at, "2026-12-29");
        assert_eq!(db.subscriptions[0].updated_at, "2026-12-29");
        assert_eq!(db.subscriptions[0].expire, "2028-03-09");
        assert_eq!(db.subscriptions[0].anchor_day, Some(9));
        assert_eq!(db.subscriptions[0].history.len(), 1);
        assert_eq!(db.subscriptions[0].history[0].action, "add");
        assert_eq!(db.subscriptions[1].id, "2");
        assert_eq!(db.subscriptions[1].source, "google");
        assert_eq!(db.subscriptions[1].expire, "2028-04-05");
        assert!(db.subscriptions[1].price.is_none());

        // 重复同步：不产生重复记录、不追加历史、不改 updated_at
        let out2 = apply_parsed(&mut db, &parsed, "2026-12-30");
        assert_eq!(db.subscriptions.len(), 2);
        assert!(out2.iter().all(|o| o.action == MergeAction::Unchanged));
        assert_eq!(db.subscriptions[0].history.len(), 1);
        assert_eq!(db.subscriptions[0].updated_at, "2026-12-29");
        assert_eq!(db.subscriptions[1].history.len(), 1);
        assert_eq!(db.subscriptions[1].updated_at, "2026-12-29");
    }

    #[test]
    fn merge_updates_existing_and_preserves_user_fields() {
        let mut db = Db::default();
        // 已有一条手工维护过备注/起始日/历史、且已带 source 的记录 + 一条老数据（无 source）
        db.subscriptions.push(Subscription {
            id: "1".into(),
            name: "ChatGPT Plus".into(),
            service: "OpenAI".into(),
            plan: "Plus".into(),
            price: Some("20.00".into()),
            currency: "USD".into(),
            pricing: String::new(),
            official_price: None,
            cycle: Some(Cycle::Monthly),
            start: "2027-01-01".into(),
            expire: "2028-02-09".into(),
            anchor_day: Some(9),
            auto_renew: true,
            note: "我的备注".into(),
            source: "chatgpt".into(),
            kind: String::new(),
            balance: None,
            total_spent: None,
            balance_granted: None,
            balance_topup: None,
            created_at: "2027-01-01".into(),
            updated_at: "2027-01-01".into(),
            history: vec![RenewRecord {
                date: "2027-01-01".into(),
                action: "add".into(),
                from: String::new(),
                to: "2028-02-09".into(),
                note: String::new(),
            }],
        });
        db.subscriptions.push(Subscription {
            id: "2".into(),
            name: "手工加的 Google 记录".into(),
            service: "Google".into(),
            plan: "旧方案".into(),
            price: Some("9.99".into()),
            currency: "USD".into(),
            pricing: String::new(),
            official_price: None,
            cycle: Some(Cycle::Monthly),
            start: "2027-01-01".into(),
            expire: "2028-03-05".into(),
            anchor_day: Some(5),
            auto_renew: true,
            note: "老数据无 source".into(),
            source: String::new(),
            kind: String::new(),
            balance: None,
            total_spent: None,
            balance_granted: None,
            balance_topup: None,
            created_at: "2027-01-01".into(),
            updated_at: "2027-01-01".into(),
            history: Vec::new(),
        });

        let parsed = vec![fixture_chatgpt(), fixture_google()];
        let out = apply_parsed(&mut db, &parsed, "2026-12-29");

        // ChatGPT：按 source 匹配更新；保留 note/start/history，追加 sync 历史
        let c = &db.subscriptions[0];
        assert_eq!(c.id, "1");
        assert_eq!(c.expire, "2028-03-09");
        assert!(!c.auto_renew);
        assert_eq!(c.price.as_deref(), Some("23.50"));
        assert_eq!(c.cycle, Some(Cycle::Monthly));
        assert_eq!(c.note, "我的备注");
        assert_eq!(c.start, "2027-01-01");
        assert_eq!(c.created_at, "2027-01-01");
        assert_eq!(c.updated_at, "2026-12-29");
        assert_eq!(c.history.len(), 2);
        assert_eq!(c.history[1].action, "sync");
        assert_eq!(c.history[1].from, "2028-02-09");
        assert_eq!(c.history[1].to, "2028-03-09");
        assert_eq!(c.history[1].note, "账号同步");
        assert_eq!(out[0].action, MergeAction::Updated);

        // Google：无 source 的老数据不匹配 → 新建 #3；老数据原样保留
        assert_eq!(db.subscriptions.len(), 3);
        let g = &db.subscriptions[2];
        assert_eq!(g.id, "3");
        assert_eq!(g.source, "google");
        assert_eq!(g.expire, "2028-04-05");
        assert!(g.price.is_none());
        assert_eq!(out[1].action, MergeAction::Added);
        let old = &db.subscriptions[1];
        assert_eq!(old.name, "手工加的 Google 记录");
        assert_eq!(old.note, "老数据无 source");

        // 再次对已有 source=google 的记录同步：price/currency/cycle 解析不到时保留已有值
        let parsed_again = vec![fixture_google()];
        let out2 = apply_parsed(&mut db, &parsed_again, "2026-12-30");
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].id, "3");
        assert_eq!(out2[0].action, MergeAction::Unchanged);
        assert_eq!(db.subscriptions.len(), 3);
        let g = &db.subscriptions[2];
        assert!(g.price.is_none());
        assert_eq!(g.cycle, None);

        // 已有 price/cycle 的 google 记录更新时不被空值覆盖
        db.subscriptions[2].price = Some("12.99".into());
        db.subscriptions[2].currency = "USD".into();
        db.subscriptions[2].cycle = Some(Cycle::Yearly);
        let _ = apply_parsed(&mut db, &parsed_again, "2026-12-30");
        let g = &db.subscriptions[2];
        assert_eq!(g.price.as_deref(), Some("12.99"));
        assert_eq!(g.currency, "USD");
        assert_eq!(g.cycle, Some(Cycle::Yearly));
    }

    fn fixture_workbuddy() -> ParsedSub {
        parse_workbuddy(FIXTURE_WORKBUDDY_MONTHLY).unwrap()
    }

    #[test]
    fn workbuddy_monthly_parsed() {
        let p = parse_workbuddy(FIXTURE_WORKBUDDY_MONTHLY).unwrap();
        assert_eq!(p.source, "workbuddy");
        assert_eq!(p.name, "WorkBuddy Buddy One VIP");
        assert_eq!(p.service, "腾讯");
        assert_eq!(p.plan, "Buddy One VIP");
        assert_eq!(p.cycle, Some(Cycle::Monthly));
        assert!(p.auto_renew);
        assert_eq!(p.expire, "2028-01-15");
        assert!(p.price.is_none());
        assert_eq!(p.currency, "");
    }

    #[test]
    fn workbuddy_yearly_and_auto_renew_off() {
        // 连续包年 + 「开启自动续费」（说明当前已关闭）→ yearly、auto_renew=false
        let p = parse_workbuddy(FIXTURE_WORKBUDDY_YEARLY_OFF).unwrap();
        assert_eq!(p.plan, "Buddy One 标准版");
        assert_eq!(p.name, "WorkBuddy Buddy One 标准版");
        assert_eq!(p.cycle, Some(Cycle::Yearly));
        assert!(!p.auto_renew);
        assert_eq!(p.expire, "2028-09-30");
        assert!(p.price.is_none());
        assert_eq!(p.currency, "");
        // 「已关闭自动续费」也判为关闭（不能因子串「关闭自动续费」误判为开启）
        let off2 = FIXTURE_WORKBUDDY_YEARLY_OFF.replace("开启自动续费", "已关闭自动续费");
        let p2 = parse_workbuddy(&off2).unwrap();
        assert!(!p2.auto_renew);
        assert_eq!(p2.cycle, Some(Cycle::Yearly));
        // 「连续包月」+「开启自动续费」→ monthly、关闭
        let m_off = FIXTURE_WORKBUDDY_MONTHLY.replace("关闭自动续费", "开启自动续费");
        let p3 = parse_workbuddy(&m_off).unwrap();
        assert_eq!(p3.cycle, Some(Cycle::Monthly));
        assert!(!p3.auto_renew);
        // 没有任何自动续费字样 + 连续包月 → 默认开启
        let m_default = FIXTURE_WORKBUDDY_MONTHLY
            .replace("连续包月 · 到期自动续费", "连续包月")
            .replace("关闭自动续费", "");
        let p4 = parse_workbuddy(&m_default).unwrap();
        assert!(p4.auto_renew);
        assert_eq!(p4.cycle, Some(Cycle::Monthly));
    }

    #[test]
    fn workbuddy_invalid_text_errors() {
        assert!(parse_workbuddy("").is_err());
        assert!(parse_workbuddy("登录\n请扫码登录 WorkBuddy").is_err());
        // 有页标但无套餐名
        assert!(parse_workbuddy("套餐与积分\n查看订阅计划、积分余额与使用明细。\n到期时间 2028/01/15 10:20:30").is_err());
        // 有套餐名但无到期时间
        assert!(parse_workbuddy("套餐与积分\nBuddy One VIP\n连续包月 · 到期自动续费\n关闭自动续费").is_err());
    }

    #[test]
    fn slash_date_parsing() {
        assert_eq!(find_slash_date("到期时间 2028/01/15 10:20:30").as_deref(), Some("2028-01-15"));
        assert_eq!(find_slash_date("到期时间：2028/9/5 00:00:00").as_deref(), Some("2028-09-05"));
        assert_eq!(find_slash_date("下次刷新时间：2028/01/15 10:20:31").as_deref(), Some("2028-01-15"));
        assert_eq!(find_slash_date("2028/02/30 00:00:00"), None);
        assert_eq!(find_slash_date("没有日期"), None);
    }

    #[test]
    fn merge_workbuddy_new_then_update() {
        let mut db = Db::default();
        let out = apply_parsed(&mut db, &[fixture_workbuddy()], "2026-12-29");
        assert_eq!(out.len(), 1);
        assert_eq!(db.subscriptions.len(), 1);
        let w = &db.subscriptions[0];
        assert_eq!(w.id, "1");
        assert_eq!(w.source, "workbuddy");
        assert_eq!(w.name, "WorkBuddy Buddy One VIP");
        assert_eq!(w.service, "腾讯");
        assert_eq!(w.plan, "Buddy One VIP");
        assert_eq!(w.cycle, Some(Cycle::Monthly));
        assert!(w.auto_renew);
        assert_eq!(w.expire, "2028-01-15");
        assert_eq!(w.anchor_day, Some(15));
        assert!(w.price.is_none());
        assert_eq!(w.currency, "");
        assert_eq!(w.history.len(), 1);
        assert_eq!(w.history[0].action, "add");
        assert_eq!(out[0].action, MergeAction::Added);

        // 用户手动改过到期日 / 加过备注与起始日 → 再同步应更新并保留 note/start，追加 sync 历史
        db.subscriptions[0].expire = "2028-02-15".into();
        db.subscriptions[0].note = "已开票备注".into();
        db.subscriptions[0].start = "2027-01-01".into();
        let out2 = apply_parsed(&mut db, &[fixture_workbuddy()], "2026-12-30");
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].action, MergeAction::Updated);
        assert_eq!(db.subscriptions.len(), 1);
        let w = &db.subscriptions[0];
        assert_eq!(w.expire, "2028-01-15");
        assert!(w.auto_renew);
        assert_eq!(w.note, "已开票备注");
        assert_eq!(w.start, "2027-01-01");
        assert_eq!(w.updated_at, "2026-12-30");
        assert_eq!(w.history.len(), 2);
        assert_eq!(w.history[1].action, "sync");
        assert_eq!(w.history[1].from, "2028-02-15");
        assert_eq!(w.history[1].to, "2028-01-15");
        assert_eq!(w.history[1].note, "账号同步");

        // 再同步一次：幂等（仍 1 条、无新历史）
        let out3 = apply_parsed(&mut db, &[fixture_workbuddy()], "2026-12-31");
        assert_eq!(out3[0].action, MergeAction::Unchanged);
        assert_eq!(db.subscriptions.len(), 1);
        assert_eq!(db.subscriptions[0].history.len(), 2);
    }

    #[test]
    fn merge_three_platforms_one_record_per_source() {
        let mut db = Db::default();
        let parsed = vec![fixture_chatgpt(), fixture_google(), fixture_workbuddy()];
        let out = apply_parsed(&mut db, &parsed, "2026-12-29");
        assert_eq!(out.len(), 3);
        assert_eq!(db.subscriptions.len(), 3);
        let sources: Vec<&str> = db.subscriptions.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(sources, vec!["chatgpt", "google", "workbuddy"]);
        let ids: Vec<&str> = db.subscriptions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2", "3"]);
        let out2 = apply_parsed(&mut db, &parsed, "2026-12-30");
        assert_eq!(db.subscriptions.len(), 3);
        assert!(out2.iter().all(|o| o.action == MergeAction::Unchanged));
    }

    fn fixture_deepseek() -> ParsedSub {
        parse_deepseek(FIXTURE_DEEPSEEK_CNY).unwrap()
    }

    #[test]
    fn deepseek_balance_parsed() {
        let p = parse_deepseek(FIXTURE_DEEPSEEK_CNY).unwrap();
        assert_eq!(p.source, "deepseek");
        assert_eq!(p.kind, "balance");
        assert_eq!(p.name, "DeepSeek 余额");
        assert_eq!(p.service, "DeepSeek");
        assert_eq!(p.plan, "");
        assert_eq!(p.balance.as_deref(), Some("1234.56"));
        assert_eq!(p.currency, "CNY");
        assert_eq!(p.total_spent.as_deref(), Some("8888.88"));
        assert!(p.price.is_none());
        assert_eq!(p.cycle, None);
        assert_eq!(p.expire, "");
        assert!(!p.auto_renew);
        // 展示行：DeepSeek · 余额 ¥1234.56 CNY · 累计消费 ¥8888.88 CNY
        assert_eq!(
            one_line(&p),
            "DeepSeek · 余额 ¥1234.56 CNY · 累计消费 ¥8888.88 CNY"
        );
        // 不会把「近 30 天 消费金额 ¥99.00」错当余额或累计消费
        assert_ne!(p.balance.as_deref(), Some("99.00"));
        assert_ne!(p.total_spent.as_deref(), Some("99.00"));
    }

    #[test]
    fn deepseek_usd_variant_without_total_spent() {
        let p = parse_deepseek(FIXTURE_DEEPSEEK_USD_NO_TOTAL).unwrap();
        assert_eq!(p.kind, "balance");
        assert_eq!(p.balance.as_deref(), Some("56.78"));
        assert_eq!(p.currency, "USD");
        assert!(p.total_spent.is_none());
        assert_eq!(one_line(&p), "DeepSeek · 余额 ¥56.78 USD");
        assert_ne!(p.balance.as_deref(), Some("12.34"));
    }

    #[test]
    fn deepseek_invalid_text_errors() {
        assert!(parse_deepseek("").is_err());
        assert!(parse_deepseek("登录\n请使用手机号登录 DeepSeek 开放平台").is_err());
        // 只有累计消费 / 消费统计、没有「充值余额」→ Err
        assert!(parse_deepseek("用量信息\n累计消费金额\n¥1.00\nCNY\n消费金额\n¥2.00\nCNY").is_err());
        // 有「充值余额」但附近没有金额
        assert!(parse_deepseek("用量信息\n充值余额\n余额预警已开启\n去设置\n去充值\n").is_err());
    }

    #[test]
    fn merge_deepseek_balance_new_then_update_without_history() {
        let mut db = Db::default();
        let out = apply_parsed(&mut db, &[fixture_deepseek()], "2026-12-29");
        assert_eq!(out.len(), 1);
        assert_eq!(db.subscriptions.len(), 1);
        let d = &db.subscriptions[0];
        assert_eq!(d.id, "1");
        assert_eq!(d.source, "deepseek");
        assert_eq!(d.kind, "balance");
        assert!(d.is_balance());
        assert_eq!(d.name, "DeepSeek 余额");
        assert_eq!(d.service, "DeepSeek");
        assert_eq!(d.plan, "");
        assert_eq!(d.balance.as_deref(), Some("1234.56"));
        assert_eq!(d.total_spent.as_deref(), Some("8888.88"));
        assert_eq!(d.currency, "CNY");
        assert!(d.price.is_none());
        assert_eq!(d.cycle, None);
        assert_eq!(d.expire, "");
        assert_eq!(d.anchor_day, None);
        assert!(!d.auto_renew);
        assert_eq!(d.created_at, "2026-12-29");
        assert_eq!(d.updated_at, "2026-12-29");
        assert_eq!(d.history.len(), 1);
        assert_eq!(d.history[0].action, "add");
        assert_eq!(d.history[0].to, "");
        assert_eq!(d.history[0].note, "账号同步");
        assert_eq!(out[0].action, MergeAction::Added);
        assert_eq!(out[0].kind, "balance");
        assert_eq!(
            outcome_line(&out[0]),
            "#1 DeepSeek · DeepSeek 余额 · 余额 ¥1234.56 CNY · 累计消费 ¥8888.88 CNY · 新建"
        );

        // 二次同步同值：幂等（Unchanged、不刷 updated_at、不增 history）
        let out2 = apply_parsed(&mut db, &[fixture_deepseek()], "2026-12-30");
        assert_eq!(out2[0].action, MergeAction::Unchanged);
        assert_eq!(db.subscriptions.len(), 1);
        assert_eq!(db.subscriptions[0].updated_at, "2026-12-29");
        assert_eq!(db.subscriptions[0].history.len(), 1);

        // 余额变化：就地更新，不追加 history，expire 仍为空
        let changed_text = FIXTURE_DEEPSEEK_CNY
            .replace("¥1,234.56", "¥1,000.00")
            .replace("¥8,888.88", "¥9,000.00");
        let parsed_changed = parse_deepseek(&changed_text).unwrap();
        let out3 = apply_parsed(&mut db, &[parsed_changed], "2026-12-30");
        assert_eq!(out3[0].action, MergeAction::Updated);
        assert_eq!(db.subscriptions.len(), 1);
        let d = &db.subscriptions[0];
        assert_eq!(d.balance.as_deref(), Some("1000.00"));
        assert_eq!(d.total_spent.as_deref(), Some("9000.00"));
        assert_eq!(d.currency, "CNY");
        assert_eq!(d.expire, "");
        assert_eq!(d.updated_at, "2026-12-30");
        assert_eq!(d.history.len(), 1); // 余额型不追加 sync 历史
        assert_eq!(out3[0].balance.as_deref(), Some("1000.00"));
        assert_eq!(
            outcome_line(&out3[0]),
            "#1 DeepSeek · DeepSeek 余额 · 余额 ¥1000.00 CNY · 累计消费 ¥9000.00 CNY · 更新"
        );
    }

    #[test]
    fn merge_deepseek_api_path_preserves_total_spent_and_writes_details() {
        // M10：API 直连路径的 ParsedSub（无 total_spent，带赠金/充值余额明细）
        let api_parsed = ParsedSub {
            source: "deepseek".into(),
            kind: "balance".into(),
            name: "DeepSeek 余额".into(),
            service: "DeepSeek".into(),
            plan: String::new(),
            price: None,
            balance: Some("110.00".into()),
            total_spent: None, // API /user/balance 不返回累计消费
            balance_granted: Some("10.00".into()),
            balance_topup: Some("100.00".into()),
            currency: "CNY".into(),
            cycle: None,
            expire: String::new(),
            auto_renew: false,
        };
        let mut db = Db::default();
        // 第一次：新建（明细随记录写入）
        let out = apply_parsed(&mut db, &[api_parsed.clone()], "2026-12-29");
        assert_eq!(out[0].action, MergeAction::Added);
        assert_eq!(db.subscriptions[0].balance.as_deref(), Some("110.00"));
        assert_eq!(db.subscriptions[0].balance_granted.as_deref(), Some("10.00"));
        assert_eq!(db.subscriptions[0].balance_topup.as_deref(), Some("100.00"));
        assert_eq!(out[0].balance_granted.as_deref(), Some("10.00"));
        assert_eq!(out[0].balance_topup.as_deref(), Some("100.00"));
        // 第二次（模拟 API key 后配的网页同步历史）：库里已有累计消费，API 路径不得抹掉
        db.subscriptions[0].total_spent = Some("500.00".into());
        let out2 = apply_parsed(&mut db, &[api_parsed], "2026-12-30");
        assert_eq!(out2[0].action, MergeAction::Unchanged);
        assert_eq!(
            db.subscriptions[0].total_spent.as_deref(),
            Some("500.00"),
            "API 直连不带 total_spent，必须保留旧值"
        );
        assert_eq!(db.subscriptions[0].balance_granted.as_deref(), Some("10.00"));
        // 幂等：同值再同步 → Unchanged（含明细字段）
        let api_again = ParsedSub {
            source: "deepseek".into(),
            kind: "balance".into(),
            name: "DeepSeek 余额".into(),
            service: "DeepSeek".into(),
            plan: String::new(),
            price: None,
            balance: Some("110.00".into()),
            total_spent: None,
            balance_granted: Some("10.00".into()),
            balance_topup: Some("100.00".into()),
            currency: "CNY".into(),
            cycle: None,
            expire: String::new(),
            auto_renew: false,
        };
        let out3 = apply_parsed(&mut db, &[api_again], "2026-12-31");
        assert_eq!(out3[0].action, MergeAction::Unchanged);
        assert_eq!(db.subscriptions[0].total_spent.as_deref(), Some("500.00"));
    }

    #[test]
    fn merge_official_usd_record_keeps_pricing_and_updates_actual_price() {
        // M11：pricing=official_usd 的记录被同步更新 price/currency/expire 后，
        // pricing/official_price 不得被改写（官方价只由用户设置）
        let mut db = Db::default();
        let mut official = fixture_chatgpt();
        let out = apply_parsed(&mut db, &[official.clone()], "2026-12-29");
        assert_eq!(out[0].action, MergeAction::Added);
        db.subscriptions[0].pricing = "official_usd".into();
        db.subscriptions[0].official_price = Some("20.00".into());
        // 再同步一次（同值 + 官方价在库里）：价格字段照常更新/保持，pricing 不动
        let out2 = apply_parsed(&mut db, &[official], "2026-12-30");
        assert_eq!(out2[0].action, MergeAction::Unchanged);
        assert_eq!(db.subscriptions[0].pricing, "official_usd");
        assert_eq!(db.subscriptions[0].official_price.as_deref(), Some("20.00"));
        // 模拟平台改价（解析出新的实际扣款）：实际扣款更新，计价基准不变
        let mut changed = fixture_chatgpt();
        changed.price = Some("577.62".into());
        let out3 = apply_parsed(&mut db, &[changed], "2026-12-31");
        assert_eq!(out3[0].action, MergeAction::Updated);
        assert_eq!(db.subscriptions[0].price.as_deref(), Some("577.62"));
        assert_eq!(db.subscriptions[0].pricing, "official_usd");
        assert_eq!(db.subscriptions[0].official_price.as_deref(), Some("20.00"));
        // 汇总仍按官方价计：20.00 × USD 汇率（此处仅验证 analyze 语义，汇率表见 cost.rs 单测）
        assert_eq!(db.subscriptions[0].kind, "subscription");
    }

    #[test]
    fn merge_four_sources_subscription_and_balance() {
        let mut db = Db::default();
        let parsed = vec![
            fixture_chatgpt(),
            fixture_google(),
            fixture_workbuddy(),
            fixture_deepseek(),
        ];
        let out = apply_parsed(&mut db, &parsed, "2026-12-29");
        assert_eq!(out.len(), 4);
        assert_eq!(db.subscriptions.len(), 4);
        let sources: Vec<&str> = db.subscriptions.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(sources, vec!["chatgpt", "google", "workbuddy", "deepseek"]);
        assert_eq!(db.subscriptions[3].id, "4");
        assert!(db.subscriptions[3].is_balance());
        assert!(!db.subscriptions[0].is_balance());
        assert_eq!(db.subscriptions[0].kind, "subscription");
        // 再同步全部：四家均 Unchanged（含余额型）
        let out2 = apply_parsed(&mut db, &parsed, "2026-12-30");
        assert_eq!(db.subscriptions.len(), 4);
        assert!(out2.iter().all(|o| o.action == MergeAction::Unchanged));
    }

    #[test]
    fn legacy_kind_empty_subscription_stays_unchanged() {
        let mut db = Db::default();
        let out = apply_parsed(&mut db, &[fixture_google()], "2026-12-29");
        assert_eq!(out[0].action, MergeAction::Added);
        // 模拟 v0.5 老数据：没有 kind 字段（反序列化为空串）
        db.subscriptions[0].kind = String::new();
        let out2 = apply_parsed(&mut db, &[fixture_google()], "2026-12-30");
        assert_eq!(out2[0].action, MergeAction::Unchanged);
        assert_eq!(db.subscriptions[0].kind, "subscription");
        assert_eq!(db.subscriptions[0].updated_at, "2026-12-29");
    }

    #[test]
    fn auto_sync_due_gate_messages() {
        let now = 1_800_000_000i64;
        // 从未同步（last_sync_ts == 0）→ 到期，不跳过
        assert!(due_skip_line(0, "", now).is_none());
        assert!(due_skip_line(0, "2026-12-29 14:44", now).is_none());
        // 差 1 秒满 24h → 跳过，并带上次同步时间
        let msg = due_skip_line(now - 86_399, "2026-12-29 14:44", now).unwrap();
        assert_eq!(msg, "未到同步时间（上次 2026-12-29 14:44），跳过");
        // 恰好 24h → 到期，不跳过
        assert!(due_skip_line(now - 86_400, "2026-12-29 14:44", now).is_none());
        // 超过 24h → 到期
        assert!(due_skip_line(now - 200_000, "2026-12-28 14:44", now).is_none());
        // 上次时间串缺失时用 — 占位
        let msg2 = due_skip_line(now - 60, "", now).unwrap();
        assert_eq!(msg2, "未到同步时间（上次 —），跳过");
        // last_ts 在未来（时钟回拨）→ 不到期、跳过
        assert!(due_skip_line(now + 3600, "2026-12-30 00:00", now).is_some());
    }
}
