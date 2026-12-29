//! 账号同步（M3 / M5a）：用 WebView2（wry）依次打开 ChatGPT 账单页、Google 订阅页与 WorkBuddy「套餐与积分」页，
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

/// 从页面文字解析出的一条订阅（`source` 为匹配已有记录用的平台键）。
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedSub {
    /// "chatgpt" / "google" / "workbuddy"
    pub source: String,
    pub name: String,
    pub service: String,
    pub plan: String,
    pub price: Option<String>,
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

/// 解析金额单元格（如 `PHP 982.14` / `USD 1,234.56` / `982.14 USD`）→ (币种代码, 金额)。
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
        name,
        service: "OpenAI".to_string(),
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
        name,
        service: "Google".to_string(),
        plan,
        price: None,
        currency: String::new(),
        cycle: None,
        expire,
        auto_renew,
    })
}

/// 在一段文字里找 `YYYY/MM/DD`（也接受 `YYYY-MM-DD`）日期，返回标准化 `YYYY-MM-DD`。
/// 用于 WorkBuddy 页面「到期时间 2027/01/15 12:25:28」这类带时分秒的行。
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
        name: format!("WorkBuddy {}", plan),
        service: "腾讯".to_string(),
        plan,
        price: None,
        currency: String::new(),
        cycle,
        expire,
        auto_renew,
    })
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
    pub name: String,
    pub action: MergeAction,
    pub expire: String,
    pub auto_renew: bool,
    pub price: Option<String>,
    pub currency: String,
    pub cycle: Option<Cycle>,
}

/// 按 `source` 合并同步结果：
/// - 无同 `source` 记录 → 新建（id 数字自增，history 记 `add`）；
/// - 有 → 更新 name/service/plan/expire/anchor_day/auto_renew，price/currency/cycle 只在解析到时覆盖；
///   **保留 note、start、history**；`expire` 变化时追加 `sync` 历史；无任何变化则不动 `updated_at`、不追加历史。
pub fn apply_parsed(db: &mut Db, parsed: &[ParsedSub], today: &str) -> Vec<MergeOutcome> {
    let mut outcomes = Vec::new();
    for p in parsed {
        let existing = db
            .subscriptions
            .iter()
            .position(|s| !s.source.is_empty() && s.source == p.source);
        match existing {
            Some(idx) => {
                let s = &mut db.subscriptions[idx];
                let old_expire = s.expire.clone();
                let old_name = s.name.clone();
                let old_service = s.service.clone();
                let old_plan = s.plan.clone();
                let old_price = s.price.clone();
                let old_currency = s.currency.clone();
                let old_cycle = s.cycle;
                let old_auto = s.auto_renew;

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
                let changed = old_expire != s.expire
                    || old_name != s.name
                    || old_service != s.service
                    || old_plan != s.plan
                    || old_price != s.price
                    || old_currency != s.currency
                    || old_cycle != s.cycle
                    || old_auto != s.auto_renew;
                if changed {
                    s.updated_at = today.to_string();
                }
                outcomes.push(MergeOutcome {
                    id: s.id.clone(),
                    source: p.source.clone(),
                    name: s.name.clone(),
                    action: if changed {
                        MergeAction::Updated
                    } else {
                        MergeAction::Unchanged
                    },
                    expire: s.expire.clone(),
                    auto_renew: s.auto_renew,
                    price: s.price.clone(),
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
                let sub = Subscription {
                    id: id.clone(),
                    name: p.name.clone(),
                    service: p.service.clone(),
                    plan: p.plan.clone(),
                    price: p.price.clone(),
                    currency: p.currency.clone(),
                    cycle: p.cycle,
                    start: String::new(),
                    expire: p.expire.clone(),
                    anchor_day: date::parse(&p.expire).map(|(_, _, d)| d),
                    auto_renew: p.auto_renew,
                    note: String::new(),
                    source: p.source.clone(),
                    created_at: today.to_string(),
                    updated_at: today.to_string(),
                    history: vec![RenewRecord {
                        date: today.to_string(),
                        action: "add".to_string(),
                        from: String::new(),
                        to: p.expire.clone(),
                        note: "账号同步".to_string(),
                    }],
                };
                outcomes.push(MergeOutcome {
                    id,
                    source: sub.source.clone(),
                    name: sub.name.clone(),
                    action: MergeAction::Added,
                    expire: sub.expire.clone(),
                    auto_renew: sub.auto_renew,
                    price: sub.price.clone(),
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
// WebView2 拉取（单窗口顺序：ChatGPT 账单页 → Google 订阅页 → WorkBuddy 套餐与积分页）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    ChatGpt,
    Google,
    WorkBuddy,
    Done,
    Failed,
}

struct Shared {
    stage: Stage,
    chatgpt: Option<ParsedSub>,
    google: Option<ParsedSub>,
    workbuddy: Option<ParsedSub>,
    need_nav: Option<&'static str>,
    status: String,
    last_log_sig: String,
    error: Option<String>,
    /// 连续两次轮询文本一致才认定「页面文本稳定」
    chatgpt_stable_text: Option<String>,
    google_stable_text: Option<String>,
    workbuddy_stable_text: Option<String>,
    /// 登录后若落在 chatgpt.com 其他页面，回到账单页再读一次（只做一次）
    chatgpt_renav: bool,
    /// 登录后若落在 WorkBuddy 其它页面，回到「套餐与积分」再读一次（只做一次）
    workbuddy_renav: bool,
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

/// CLI `costCraft sync` 入口：打开 WebView2 窗口顺序读取三家平台页面，解析后合并写库。
/// 说明：tao 的 `EventLoop::run` 不会返回（退出时直接 `std::process::exit`），
/// 因此合并写库与退出码在事件循环内完成，通过 `ControlFlow::ExitWithCode` 传出。
pub fn run_cli_sync() -> i32 {
    let event_loop = EventLoop::new();
    let window = match WindowBuilder::new()
        .with_title("costCraft · 账号同步（正在打开 ChatGPT 账单页…）")
        .with_inner_size(tao::dpi::LogicalSize::new(1100.0, 800.0))
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[sync] 创建窗口失败: {}（本地数据未改动）", e);
            return 1;
        }
    };

    let shared = Arc::new(Mutex::new(Shared {
        stage: Stage::ChatGpt,
        chatgpt: None,
        google: None,
        workbuddy: None,
        need_nav: None,
        status: "正在打开 ChatGPT 账单页…".to_string(),
        last_log_sig: String::new(),
        error: None,
        chatgpt_stable_text: None,
        google_stable_text: None,
        workbuddy_stable_text: None,
        chatgpt_renav: false,
        workbuddy_renav: false,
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
                                st.stage = Stage::Done;
                                st.status = "同步完成".to_string();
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
                    } else if wb_host && text.chars().count() > 200 && !st.workbuddy_renav {
                        // 登录后若落在 WorkBuddy 其它页面（如首页），回到「套餐与积分」再读一次
                        st.workbuddy_renav = true;
                        st.need_nav = Some(WORKBUDDY_URL);
                        st.status = "正在打开 WorkBuddy 套餐与积分页…".to_string();
                    } else {
                        st.status = "正在打开 WorkBuddy 套餐与积分页…".to_string();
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
    println!(
        "[sync] 依次读取 ChatGPT 账单页（{}）、Google 订阅页（{}）与 WorkBuddy 套餐与积分页（{}）",
        CHATGPT_URL, GOOGLE_URL, WORKBUDDY_URL
    );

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
                let (stage, status, error, chatgpt, google, workbuddy) = {
                    let Ok(mut st) = shared.lock() else {
                        eprintln!("[sync] 内部状态异常（本地数据未改动）");
                        *control_flow = ControlFlow::ExitWithCode(1);
                        return;
                    };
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
                            _ => format!(
                                "等待 WorkBuddy 套餐与积分页超时（{} 秒；请在窗口里完成登录后重试）",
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
            cycle: Some(Cycle::Monthly),
            start: "2027-01-01".into(),
            expire: "2028-02-09".into(),
            anchor_day: Some(9),
            auto_renew: true,
            note: "我的备注".into(),
            source: "chatgpt".into(),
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
            cycle: Some(Cycle::Monthly),
            start: "2027-01-01".into(),
            expire: "2028-03-05".into(),
            anchor_day: Some(5),
            auto_renew: true,
            note: "老数据无 source".into(),
            source: String::new(),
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
}
