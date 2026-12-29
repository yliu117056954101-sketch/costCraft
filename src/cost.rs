//! M7 花费计算：多币种统一折算成人民币（CNY）。
//!
//! 口径（老大 2026-12-29 定，本单默认）：
//! - **基准币种 CNY**：所有金额先折算成人民币再汇总。
//! - **汇率来源**：手动维护的汇率表 `<数据目录>\rates.json`（本单不联网取汇率，只留接口与说明）。
//!   汇率用**定点字符串**（4 位小数，如 `"7.1000"`），内部转成放大 10000 倍的整数，**禁止 f64**。
//! - **月均成本（折合 CNY）**：monthly = 原价；quarterly = 原价/3；yearly = 原价/12；
//!   **once（一次性）与余额型（kind="balance"）不计入月均**（DeepSeek 余额按需充值，单列说明）。
//! - **年化（折合 CNY）** = 月均 × 12。
//! - **累计已花费（折合 CNY）· 保守口径**：从 `start`（无 start 则用 `created_at`，都无则不算）到今天
//!   之间**已完成的整周期数 × 原价 × 汇率**；当前未走完的周期不计；已取消自动续费（`auto_renew=false`）
//!   的记录到 `expire` 为止（expire 已过则按 expire 截断计算）。年费先折月均再乘周期数。
//! - **金额精度**：全程整数最小单位（分）运算，中间值 `i128`；展示层才四舍五入到分；明细之和 = 总额。
//! - **缺汇率**：某条记录的原币种没有汇率时，该条显示「缺汇率 XXX」并**排除出汇总**，
//!   同时在汇总行明确提示缺哪几种币种；**不允许按 1:1 蒙混**。

use crate::date;
use crate::model::{Cycle, Subscription};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// 基准币种（所有金额统一折算到此币种）。
pub const BASE_CURRENCY: &str = "CNY";
/// 汇率定点放大倍数（4 位小数：`7.1000` → `71000`）。
pub const RATE_UNIT: i64 = 10_000;
/// 金额单位：**分**（基准币种的最小单位）。中间运算用 `i128`。
pub type Cents = i128;

/// 一条汇率记录（`rates.json` 里 `rates` 对象的值）。
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Rate {
    /// 定点汇率字符串（4 位小数，如 `"7.1000"`）。
    pub rate: String,
    /// 生效日期 `YYYY-MM-DD`（可空）。
    #[serde(default)]
    pub as_of: String,
    /// 来源标记（`manual` / 其它；本单只支持手动维护）。
    #[serde(default)]
    pub source: String,
}

impl Rate {
    /// 定点汇率字符串 → 放大 10000 倍的整数（`"7.1000"` → `71000`）。
    pub fn fixed(&self) -> Result<i64, String> {
        parse_rate_fixed(&self.rate)
    }
}

/// 汇率表（`<数据目录>\rates.json`）。
///
/// ```json
/// {"version":1,"rates":{"USD":{"rate":"7.1000","as_of":"2026-12-29","source":"manual"}}}
/// ```
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RateTable {
    #[serde(default = "default_rate_version")]
    pub version: u32,
    #[serde(default)]
    pub rates: BTreeMap<String, Rate>,
}

fn default_rate_version() -> u32 {
    1
}

impl Default for RateTable {
    fn default() -> Self {
        RateTable {
            version: default_rate_version(),
            rates: BTreeMap::new(),
        }
    }
}

impl RateTable {
    /// 取某币种的定点汇率（放大 10000 倍）。
    /// - 基准币种 CNY 恒为 `1.0000`（`RATE_UNIT`），**不需要**在表里维护；
    /// - 其它币种必须在表里有条目，且值能解析为定点数；缺失或非法 → `None`（**不按 1:1 蒙混**）。
    pub fn fixed_rate(&self, currency: &str) -> Option<i64> {
        let cur = currency.trim().to_uppercase();
        if cur.is_empty() {
            return None;
        }
        if cur == BASE_CURRENCY {
            return Some(RATE_UNIT);
        }
        self.rates.get(&cur).and_then(|r| r.fixed().ok())
    }

    /// 升序列出币种代码。
    pub fn currencies(&self) -> Vec<String> {
        self.rates.keys().cloned().collect()
    }
}

// ---------------------------------------------------------------------------
// 解析：价格 / 汇率（全程整数，不用 f64）
// ---------------------------------------------------------------------------

/// 内置官方美元标价建议表（M11，纯函数）：按 服务商 + 套餐/名称 模糊匹配，返回建议 USD 金额。
/// **仅作 GUI「官方价」弹窗预填与 CLI 提示，不自动写入任何记录**；老大定的口径（2026-12-29）：
/// ChatGPT Plus = $20.00/月、Google AI Pro = $19.99/月。无匹配 → `None`（用户自填）。
pub fn suggested_official_price(service: &str, plan: &str, name: &str) -> Option<&'static str> {
    let s = format!("{} {} {}", service, plan, name).to_lowercase();
    if s.contains("chatgpt") && s.contains("plus") {
        Some("20.00")
    } else if s.contains("google") && s.contains("ai pro") {
        Some("19.99")
    } else {
        None
    }
}

/// 设置官方美元标价（M11，纯逻辑）：校验 USD 数字并写入 `pricing = "official_usd"` / `official_price`。
/// 只由用户设置（CLI `price set` / GUI「官方价」弹窗）；同步不改动这两个字段。
pub fn set_official_price(sub: &mut Subscription, usd: &str) -> Result<(), String> {
    let s = usd.trim();
    if parse_price_cents(s).is_none() {
        return Err("官方美元标价需为 USD 数字（如 20.00）".into());
    }
    sub.pricing = "official_usd".to_string();
    sub.official_price = Some(s.to_string());
    Ok(())
}

/// 回退按同步价格计价（M11，纯逻辑）：清空 `pricing` 与 `official_price`。
pub fn clear_pricing_basis(sub: &mut Subscription) {
    sub.pricing.clear();
    sub.official_price = None;
}

/// 计价基准标签（M11）：`官方 $20.00` / `官方价未设置`（pricing=official_usd 但缺值）/ `实际`。
pub fn pricing_label(sub: &Subscription) -> String {
    if sub.pricing.trim() == "official_usd" {
        match sub
            .official_price
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(p) => format!("官方 ${}", p),
            None => "官方价未设置".to_string(),
        }
    } else {
        "实际".to_string()
    }
}

/// 价格字符串 → **分**（`i64`）。
/// - 允许千分位逗号、货币符号与空格（`"$1,234.56"` → `123456`）；
/// - 超过 2 位小数按四舍五入截到分；
/// - 非法 / 负数 → `None`。
pub fn parse_price_cents(raw: &str) -> Option<i64> {
    let s: String = raw
        .trim()
        .chars()
        .filter(|c| {
            !matches!(
                c,
                ',' | ' ' | '\u{a0}' | '\t' | '¥' | '$' | '￥' | '€' | '£' | '₱' | '₩'
            )
        })
        .collect();
    if s.is_empty() {
        return None;
    }
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s),
    };
    let mut it = s.splitn(2, '.');
    let int_part = it.next().unwrap_or("");
    let frac_part = it.next().unwrap_or("");
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if !frac_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let int_v: i64 = if int_part.is_empty() {
        0
    } else {
        int_part.parse().ok()?
    };
    let digits: Vec<char> = frac_part.chars().collect();
    let mut frac: i64 = 0;
    for (i, c) in digits.iter().take(2).enumerate() {
        frac += c.to_digit(10)? as i64 * 10i64.pow((1 - i) as u32);
    }
    if digits.len() > 2 && digits[2].to_digit(10).unwrap_or(0) >= 5 {
        frac += 1;
    }
    let total = int_v.checked_mul(100)?.checked_add(frac)?;
    if neg {
        Some(-total)
    } else {
        Some(total)
    }
}

/// 定点汇率字符串 → 放大 10000 倍的整数（`"7.1000"` → `71000`；`"0.5"` → `5000`；`"1"` → `10000`）。
/// - 必须是正数、最多 4 位小数；非法 → `Err`（**不静默当 1**）。
pub fn parse_rate_fixed(raw: &str) -> Result<i64, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("汇率值不能为空".into());
    }
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s.to_string()),
    };
    let mut it = s.splitn(2, '.');
    let int_part = it.next().unwrap_or("");
    let frac_part = it.next().unwrap_or("");
    if int_part.is_empty() && frac_part.is_empty() {
        return Err(format!("汇率值不是数字: {}", raw));
    }
    if !int_part.chars().all(|c| c.is_ascii_digit())
        || !frac_part.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!("汇率值不是数字: {}", raw));
    }
    if frac_part.len() > 4 {
        return Err(format!("汇率最多 4 位小数: {}", raw));
    }
    let int_v: i64 = if int_part.is_empty() {
        0
    } else {
        int_part
            .parse()
            .map_err(|_| format!("汇率值过大: {}", raw))?
    };
    let mut fixed = int_v.checked_mul(RATE_UNIT).ok_or("汇率值过大")?;
    let mut scale = RATE_UNIT;
    for c in frac_part.chars() {
        scale /= 10;
        fixed += c.to_digit(10).unwrap_or(0) as i64 * scale;
    }
    if fixed <= 0 {
        return Err(format!("汇率必须大于 0: {}", raw));
    }
    if neg {
        return Err(format!("汇率必须大于 0: {}", raw));
    }
    Ok(fixed)
}

/// 定点整数 → 4 位小数字符串（`71000` → `"7.1000"`）。
pub fn format_rate_fixed(fixed: i64) -> String {
    let neg = fixed < 0;
    let a = fixed.unsigned_abs();
    let yuan = a / RATE_UNIT as u64;
    let frac = a % RATE_UNIT as u64;
    let s = format!("{}.{:04}", yuan, frac);
    if neg {
        format!("-{}", s)
    } else {
        s
    }
}

/// 四舍五入除法（分母为正时 `round half up`；负数按绝对值对称处理）。
pub fn round_div_half_up(num: Cents, den: Cents) -> Cents {
    if den == 0 {
        return 0;
    }
    let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
    let sign = if num < 0 { -1 } else { 1 };
    let a = num.abs();
    sign * ((a + den / 2) / den)
}

/// 原价（分）× 定点汇率 → 人民币（分）。
/// `price_cents`（1e-2）× `rate_fixed`（1e-4）= 1e-6 CNY，除以 1e4 回到分并四舍五入。
pub fn convert_cents(price_cents: i64, rate_fixed: i64) -> Cents {
    let prod = (price_cents as Cents) * (rate_fixed as Cents);
    round_div_half_up(prod, RATE_UNIT as Cents)
}

// ---------------------------------------------------------------------------
// 金额展示（分 → 文本）
// ---------------------------------------------------------------------------

fn with_thousands(n: u128) -> String {
    let s = n.to_string();
    let mut out = String::new();
    let bytes = s.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

/// 分 → `¥1,234.56`（带千分位）。
pub fn fmt_cny(cents: Cents) -> String {
    let neg = cents < 0;
    let a = cents.unsigned_abs();
    let yuan = a / 100;
    let cent = (a % 100) as u32;
    let s = format!("{}.{:02}", with_thousands(yuan), cent);
    if neg {
        format!("-¥{}", s)
    } else {
        format!("¥{}", s)
    }
}

/// 分 → `1,234.56`（不带货币符号）。
pub fn fmt_amount(cents: Cents) -> String {
    let neg = cents < 0;
    let a = cents.unsigned_abs();
    let s = format!("{}.{:02}", with_thousands(a / 100), (a % 100) as u32);
    if neg {
        format!("-{}", s)
    } else {
        s
    }
}

// ---------------------------------------------------------------------------
// 汇率表读写
// ---------------------------------------------------------------------------

/// 汇率表候选目录（与 `subscriptions.json` 同目录规则：`COSTCRAFT_DATA_DIR` 覆盖 → `%APPDATA%` → `%LOCALAPPDATA%` → exe 旁）。
pub fn rates_candidates() -> Vec<PathBuf> {
    crate::model::data_dir_candidates()
}

/// 汇率表路径：候选目录里已存在的 `rates.json`（取 mtime 最新）优先，否则用首选候选目录。
pub fn rates_path() -> PathBuf {
    let cands = rates_candidates();
    let mut best: Option<(PathBuf, std::time::SystemTime)> = None;
    for dir in &cands {
        let p = dir.join("rates.json");
        if !p.is_file() {
            continue;
        }
        let mtime = std::fs::metadata(&p)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let newer = match &best {
            Some((_, t)) => mtime > *t,
            None => true,
        };
        if newer {
            best = Some((p, mtime));
        }
    }
    match best {
        Some((p, _)) => p,
        None => cands
            .first()
            .cloned()
            .unwrap_or_else(|| PathBuf::from("costCraft-data"))
            .join("rates.json"),
    }
}

/// 校验汇率表内容（币种代码、汇率值、版本）。任一项不合法 → `Err`（**不静默当 1**）。
pub fn validate_table(t: &RateTable) -> Result<(), String> {
    if t.version != 1 {
        return Err(format!(
            "汇率表版本不支持: {}（当前支持 1）",
            t.version
        ));
    }
    for (cur, r) in &t.rates {
        if !is_currency_code(cur) {
            return Err(format!("币种代码无效: {}（应为 3 位大写字母）", cur));
        }
        if let Err(e) = r.fixed() {
            return Err(format!("{} 的汇率值无效: {}", cur, e));
        }
    }
    Ok(())
}

/// 币种代码校验：3 位大写字母。
pub fn is_currency_code(cur: &str) -> bool {
    cur.len() == 3 && cur.chars().all(|c| c.is_ascii_uppercase())
}

/// 读取汇率表（指定路径）。文件不存在 → `Ok(None)`；文件坏了 → `Err`（带原因）。
pub fn load_rates_from(path: &Path) -> Result<Option<RateTable>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取 {} 失败: {}", path.display(), e))?;
    if text.trim().is_empty() {
        return Ok(Some(RateTable::default()));
    }
    let t: RateTable =
        serde_json::from_str(&text).map_err(|e| format!("解析 {} 失败: {}", path.display(), e))?;
    validate_table(&t).map_err(|e| format!("{} 内容无效: {}", path.display(), e))?;
    Ok(Some(t))
}

/// 读取汇率表（数据目录候选里 mtime 最新的一份）。都不存在 → `Ok(None)`。
pub fn load_rates() -> Result<Option<RateTable>, String> {
    let mut best: Option<(PathBuf, std::time::SystemTime)> = None;
    for dir in rates_candidates() {
        let p = dir.join("rates.json");
        if !p.is_file() {
            continue;
        }
        let mtime = std::fs::metadata(&p)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let newer = match &best {
            Some((_, t)) => mtime > *t,
            None => true,
        };
        if newer {
            best = Some((p, mtime));
        }
    }
    match best {
        Some((p, _)) => load_rates_from(&p),
        None => Ok(None),
    }
}

/// 写汇率表到指定路径（原子写：临时文件 + rename）。
pub fn save_rates_to(path: &Path, t: &RateTable) -> Result<(), String> {
    validate_table(t)?;
    let text = serde_json::to_string_pretty(t).map_err(|e| format!("序列化汇率表失败: {}", e))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建数据目录失败 {}: {}", dir.display(), e))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("写入 {} 失败: {}", tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("替换 {} 失败: {}", path.display(), e)
    })?;
    Ok(())
}

/// 写汇率表（按候选目录顺序尝试，第一个成功的返回实际写入路径）。
pub fn save_rates(t: &RateTable) -> Result<PathBuf, String> {
    validate_table(t)?;
    let cands = rates_candidates();
    let mut last_err: Option<String> = None;
    for dir in &cands {
        let p = dir.join("rates.json");
        match save_rates_to(&p, t) {
            Ok(()) => return Ok(p),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| "没有可写的数据目录".to_string()))
}

// ---------------------------------------------------------------------------
// 花费计算（纯函数，便于单测）
// ---------------------------------------------------------------------------

/// 一条记录的花费明细。
#[derive(Clone, Debug)]
pub struct ItemCost {
    pub id: String,
    pub name: String,
    /// 服务商（空则回落用名称）。
    pub service: String,
    /// 币种（大写；空表示未填）——记录自身的「实际扣款」币种（M11：官方计价时折算币种见 `basis_currency`）。
    pub currency: String,
    /// 原价原文（仅展示）——记录自身的「实际扣款」价格原文（M11：官方计价时为同步价，仅参考）。
    pub price_raw: String,
    /// 计价基准（M11）：`true` = 按 `official_price`（USD）计价；`false` = 按记录自身价格字段。
    pub official_priced: bool,
    /// 官方美元标价原文（M11，仅 `official_priced` 时有值，如 "20.00"）。
    pub official_price_raw: Option<String>,
    /// 计价币种（M11）：官方计价时为 "USD"，否则同 `currency`（按币种汇总/缺汇率提示用）。
    pub basis_currency: String,
    /// 原价（分）。
    pub price_cents: Option<i64>,
    pub cycle: Option<Cycle>,
    /// 定点汇率（放大 10000 倍）；`None` = 缺汇率。
    pub rate_fixed: Option<i64>,
    /// 折合月均（分）。
    pub monthly_cny: Option<Cents>,
    /// 折合年化（分）= 月均 × 12。
    pub annual_cny: Option<Cents>,
    /// 累计已花费（分）· 保守口径。
    pub spent_cny: Option<Cents>,
    /// 已完成的整周期数。
    pub cycles_done: i64,
    /// 是否余额型（按需充值，不计入月均）。
    pub is_balance: bool,
    /// 余额型：当前余额（原文）。
    pub balance: Option<String>,
    /// 余额型：累计消费（原文）。
    pub total_spent: Option<String>,
    /// 是否计入汇总（缺价格 / 缺汇率 / 一次性 / 余额型 → 否）。
    pub counted: bool,
    /// 说明（CLI / GUI 展示用）。
    pub note: String,
}

/// 按币种汇总。
#[derive(Clone, Debug, Default)]
pub struct CurrencyTotal {
    pub currency: String,
    pub count: usize,
    /// 原币原价合计（分）。
    pub original_cents: i128,
    pub monthly_cny: Cents,
    pub annual_cny: Cents,
    pub spent_cny: Cents,
}

/// 按服务汇总（占比按折合月均）。
#[derive(Clone, Debug, Default)]
pub struct ServiceTotal {
    pub service: String,
    pub monthly_cny: Cents,
    pub count: usize,
}

/// 汇总结果。
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub total_monthly_cny: Cents,
    pub total_annual_cny: Cents,
    pub total_spent_cny: Cents,
    /// 缺汇率的币种（去重、升序）。
    pub missing_currencies: Vec<String>,
    /// 因缺汇率被排除的记录条数。
    pub missing_records: usize,
    /// 缺价格而未计入的条数。
    pub missing_price_count: usize,
    /// 计入汇总的条数。
    pub counted_count: usize,
    /// 按官方美元标价计价且计入汇总的条数（M11）。
    pub official_priced_count: usize,
    pub per_currency: Vec<CurrencyTotal>,
    pub per_service: Vec<ServiceTotal>,
    /// 订阅型明细（含未计入的）。
    pub items: Vec<ItemCost>,
    /// 余额型明细（单列，不计入月均）。
    pub balance_items: Vec<ItemCost>,
}

/// 记录的有效起始日：`start`（无则 `created_at`），都没有 → `None`。
pub fn effective_start(sub: &Subscription) -> Option<String> {
    let s = sub.start.trim();
    if !s.is_empty() && date::is_valid(s) {
        return Some(s.to_string());
    }
    let c = sub.created_at.trim();
    if !c.is_empty() && date::is_valid(c) {
        return Some(c.to_string());
    }
    None
}

/// 累计口径的截止日：默认今天；**已取消自动续费**（`auto_renew=false`）且 `expire` 已过 → 截断到 `expire`。
pub fn effective_end(sub: &Subscription, today: &str) -> String {
    if !sub.auto_renew {
        let e = sub.expire.trim();
        if !e.is_empty() && date::is_valid(e) {
            // `date::diff(today, e)` = e - today：负数表示 expire 已过 → 截断到 expire
            if let Some(d) = date::diff(today, e) {
                if d < 0 {
                    return e.to_string();
                }
            }
        }
    }
    today.to_string()
}

/// 已完成的整周期数：从 `base` 起按周期月数逐期推进（`date::add_months` 锚定 `base` 的日号），
/// 数出**到期日 ≤ end** 的周期数；当前未走完的周期不计。
pub fn completed_cycles(base: &str, months: i64, end: &str) -> i64 {
    if months <= 0 || !date::is_valid(base) || !date::is_valid(end) {
        return 0;
    }
    let mut count = 0i64;
    // 上限 1200 期（100 年），防止异常数据导致死循环
    for k in 1..=1200i64 {
        let Some(boundary) = date::add_months(base, k * months, None) else {
            break;
        };
        if boundary.as_str() <= end {
            count = k;
        } else {
            break;
        }
    }
    count
}

/// 计价基准解析（M11，纯函数）：返回 `(计价金额原文, 计价币种, 是否官方价)`。
/// - `pricing == "official_usd"` 且 `official_price` 为合法数字 → `(official_price, "USD", true)`；
/// - `pricing == "official_usd"` 但官方价缺失/非法 → 回退 `(记录 price, 记录 currency, false)`（调用方标注「官方价未设置」）；
/// - 其余（默认 `""`/`"sync"`/未知值）→ `(记录 price, 记录 currency, false)`（老数据兼容）。
pub fn pricing_basis(sub: &Subscription) -> (Option<String>, String, bool) {
    let raw_price = sub.price.clone();
    let raw_cur = sub.currency.trim().to_uppercase();
    if sub.pricing.trim() == "official_usd" {
        if let Some(op) = sub
            .official_price
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if parse_price_cents(op).is_some() {
                // 官方美元标价固定按 USD 计价（注意：不是基准币种 BASE_CURRENCY=CNY）
                return (Some(op.to_string()), "USD".to_string(), true);
            }
        }
        return (raw_price, raw_cur, false);
    }
    (raw_price, raw_cur, false)
}

/// 月均成本（折合 CNY，分）。
/// `None` = 不计入月均（余额型 / 一次性 / 无周期 / 缺价格 / 缺汇率）。
/// 单条记录的公开纯函数（CLI / 桌面端走 `totals()` 批量口径；此处供单测与外部调用）。
#[allow(dead_code)]
pub fn monthly_cny(sub: &Subscription, rates: &RateTable) -> Option<Cents> {
    if sub.is_balance() {
        return None;
    }
    let months = sub.cycle?.months()?;
    let (price_raw, currency, _) = pricing_basis(sub);
    let price = parse_price_cents(price_raw.as_deref()?)?;
    let rate = rates.fixed_rate(&currency)?;
    let cny = convert_cents(price, rate);
    Some(if months == 1 {
        cny
    } else {
        round_div_half_up(cny, months as Cents)
    })
}

/// 年化成本（折合 CNY，分）= 月均 × 12。
#[allow(dead_code)]
pub fn annual_cny(sub: &Subscription, rates: &RateTable) -> Option<Cents> {
    monthly_cny(sub, rates).map(|m| m * 12)
}

/// 累计已花费（折合 CNY，分）· 保守口径。
/// `None` = 不可计（余额型 / 一次性 / 无周期 / 缺价格 / 缺汇率 / 无起始日）。
#[allow(dead_code)]
pub fn spent_cny(sub: &Subscription, today: &str, rates: &RateTable) -> Option<Cents> {
    spent_detail(sub, today, rates).map(|(_, v)| v)
}

/// 累计已花费 + 已完成周期数。
pub fn spent_detail(sub: &Subscription, today: &str, rates: &RateTable) -> Option<(i64, Cents)> {
    if sub.is_balance() {
        return None;
    }
    let months = sub.cycle?.months()?;
    let base = effective_start(sub)?;
    let (price_raw, currency, _) = pricing_basis(sub);
    let price = parse_price_cents(price_raw.as_deref()?)?;
    let rate = rates.fixed_rate(&currency)?;
    let cny = convert_cents(price, rate);
    let end = effective_end(sub, today);
    let cycles = completed_cycles(&base, months, &end);
    Some((cycles, cny * cycles as Cents))
}

/// 单条记录的花费分析（不汇总）。
pub fn analyze(sub: &Subscription, rates: &RateTable, today: &str) -> ItemCost {
    let currency = sub.currency.trim().to_uppercase();
    let price_raw = sub.price.clone().unwrap_or_default();
    // 计价基准（M11）：官方美元标价（pricing=="official_usd"）优先，缺失时回退原价格字段
    let (basis_price_raw, basis_currency, official) = pricing_basis(sub);
    let mut item = ItemCost {
        id: sub.id.clone(),
        name: sub.name.clone(),
        service: if sub.service.trim().is_empty() {
            sub.name.clone()
        } else {
            sub.service.clone()
        },
        currency: currency.clone(),
        price_raw: price_raw.clone(),
        official_priced: official,
        official_price_raw: if official {
            basis_price_raw.clone()
        } else {
            None
        },
        basis_currency: basis_currency.clone(),
        price_cents: parse_price_cents(&basis_price_raw.clone().unwrap_or_default()),
        cycle: sub.cycle,
        rate_fixed: rates.fixed_rate(&basis_currency),
        monthly_cny: None,
        annual_cny: None,
        spent_cny: None,
        cycles_done: 0,
        is_balance: sub.is_balance(),
        balance: sub.balance.clone(),
        total_spent: sub.total_spent.clone(),
        counted: false,
        note: String::new(),
    };
    if item.is_balance {
        item.note = "按需充值，不计入月均".into();
        return item;
    }
    if sub.cycle == Some(Cycle::Once) {
        item.note = "一次性，不计入月均与累计".into();
        return item;
    }
    // M11：官方计价但官方价缺失 → 回退按实际扣款计价并标注
    if sub.pricing.trim() == "official_usd" && !official {
        item.note = "官方价未设置，按实际扣款计价".into();
    }
    let Some(cycle) = sub.cycle else {
        if item.note.is_empty() {
            item.note = "未设置周期，不计入月均".into();
        }
        return item;
    };
    if item.price_cents.is_none() {
        if item.note.is_empty() {
            item.note = "缺价格，未计入汇总".into();
        }
        return item;
    }
    if item.rate_fixed.is_none() {
        if item.note.is_empty() {
            item.note = if basis_currency.is_empty() {
                "缺币种（未填币种），未计入汇总".into()
            } else {
                format!("缺汇率 {}，未计入汇总", basis_currency)
            };
        }
        return item;
    }
    let months = cycle.months().unwrap_or(1);
    let cny = convert_cents(item.price_cents.unwrap_or(0), item.rate_fixed.unwrap_or(RATE_UNIT));
    let monthly = if months == 1 {
        cny
    } else {
        round_div_half_up(cny, months as Cents)
    };
    item.monthly_cny = Some(monthly);
    item.annual_cny = Some(monthly * 12);
    match spent_detail(sub, today, rates) {
        Some((cycles, spent)) => {
            item.cycles_done = cycles;
            item.spent_cny = Some(spent);
            if cycles == 0 && item.note.is_empty() {
                item.note = "未走完首个周期，累计按 0 计".into();
            }
        }
        None => {
            if item.note.is_empty() {
                item.note = "无起始日（start / created_at 均缺），累计不计".into();
            }
        }
    }
    item.counted = true;
    item
}

/// 汇总全部记录：总月均 / 总年化 / 累计已花费 + 按币种 / 按服务明细 + 缺汇率提示。
/// 缺汇率的记录**排除出汇总**并记入 `missing_currencies`。
pub fn totals(subs: &[Subscription], rates: &RateTable, today: &str) -> Totals {
    let mut t = Totals::default();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    let mut cur_map: BTreeMap<String, CurrencyTotal> = BTreeMap::new();
    let mut svc_map: BTreeMap<String, ServiceTotal> = BTreeMap::new();

    for sub in subs {
        let item = analyze(sub, rates, today);
        if item.is_balance {
            t.balance_items.push(item);
            continue;
        }
        let is_once = item.cycle == Some(Cycle::Once);
        if !item.counted && !is_once {
            // 缺价格 / 缺汇率 / 无周期 → 排除出汇总并记原因
            if item.note.starts_with("缺价格") {
                t.missing_price_count += 1;
            }
            if item.note.starts_with("缺汇率") || item.note.starts_with("缺币种") {
                // M11：缺的是**计价币种**的汇率（官方计价 → USD）
                let cur = if item.basis_currency.is_empty() {
                    "（未填币种）".to_string()
                } else {
                    item.basis_currency.clone()
                };
                missing.insert(cur);
                t.missing_records += 1;
            }
        }
        if item.counted {
            t.counted_count += 1;
            if item.official_priced {
                t.official_priced_count += 1;
            }
            let monthly = item.monthly_cny.unwrap_or(0);
            let annual = item.annual_cny.unwrap_or(0);
            let spent = item.spent_cny.unwrap_or(0);
            t.total_monthly_cny += monthly;
            t.total_annual_cny += annual;
            t.total_spent_cny += spent;

            // 按币种汇总用**计价币种**（M11：官方计价的记录归入 USD，按官方价金额）
            let ct = cur_map
                .entry(item.basis_currency.clone())
                .or_insert_with(|| CurrencyTotal {
                    currency: item.basis_currency.clone(),
                    ..Default::default()
                });
            ct.count += 1;
            ct.original_cents += item.price_cents.unwrap_or(0) as i128;
            ct.monthly_cny += monthly;
            ct.annual_cny += annual;
            ct.spent_cny += spent;

            let st = svc_map
                .entry(item.service.clone())
                .or_insert_with(|| ServiceTotal {
                    service: item.service.clone(),
                    ..Default::default()
                });
            st.count += 1;
            st.monthly_cny += monthly;
        }
        t.items.push(item);
    }

    t.missing_currencies = missing.into_iter().collect();
    t.per_currency = cur_map.into_values().collect();
    let mut svc: Vec<ServiceTotal> = svc_map.into_values().collect();
    // 占比按折合月均降序（总额为 0 时按名称排序）
    if t.total_monthly_cny > 0 {
        svc.sort_by(|a, b| b.monthly_cny.cmp(&a.monthly_cny).then(a.service.cmp(&b.service)));
    } else {
        svc.sort_by(|a, b| a.service.cmp(&b.service));
    }
    t.per_service = svc;
    t
}

/// 服务占比（万分比，整数运算；总额为 0 → 0）。
pub fn share_basis_points(part: Cents, total: Cents) -> u32 {
    if total <= 0 {
        return 0;
    }
    let v = (part as i128) * 10_000 / total;
    v.clamp(0, 10_000) as u32
}

/// 近 N 个月的折合支出（按周期推算：周期边界落在哪个月就记在哪个月）。
/// 返回 `[(YYYY-MM, 金额分)]`，从早到晚。
pub fn monthly_breakdown(
    subs: &[Subscription],
    rates: &RateTable,
    today: &str,
    months_back: usize,
) -> Vec<(String, Cents)> {
    // 生成最近 N 个月（含今天所在月）的 YYYY-MM 列表
    let mut months: Vec<String> = Vec::new();
    let (y, m, _) = date::parse(today).unwrap_or((2026, 1, 1));
    for k in (0..months_back.max(1)).rev() {
        let total_m = y as i64 * 12 + (m as i64 - 1) - k as i64;
        let ny = total_m.div_euclid(12);
        let nm = total_m.rem_euclid(12) + 1;
        months.push(format!("{:04}-{:02}", ny, nm));
    }
    let mut out: BTreeMap<String, Cents> = months.iter().map(|k| (k.clone(), 0)).collect();

    for sub in subs {
        if sub.is_balance() {
            continue;
        }
        let Some(months_per_cycle) = sub.cycle.and_then(|c| c.months()) else {
            continue;
        };
        let Some(base) = effective_start(sub) else {
            continue;
        };
        // M11：按计价基准取金额与币种（官方美元标价优先）
        let (basis_price, basis_cur, _) = pricing_basis(sub);
        let Some(price) = parse_price_cents(basis_price.as_deref().unwrap_or("")) else {
            continue;
        };
        let Some(rate) = rates.fixed_rate(&basis_cur) else {
            continue;
        };
        let cny = convert_cents(price, rate);
        let end = effective_end(sub, today);
        // 逐期推进，边界落在窗口内就计入该月
        for k in 1..=1200i64 {
            let Some(boundary) = date::add_months(&base, k * months_per_cycle, None) else {
                break;
            };
            if boundary.as_str() > end.as_str() {
                break;
            }
            let key = &boundary[..7];
            if let Some(v) = out.get_mut(key) {
                *v += cny;
            }
        }
    }
    months
        .into_iter()
        .map(|k| {
            let v = out.get(&k).copied().unwrap_or(0);
            (k, v)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 月度支出趋势（M8）：近 N 个月实际 + 未来 M 个月预计
// ---------------------------------------------------------------------------

/// 月度支出趋势（M8）：月桶 `YYYY-MM`，金额为折合 CNY 的**分**。
/// - `actual`：近 `past_months` 个月（含今天所在月），从早到晚；
/// - `forecast`：今天之后 `future_months` 个月，从早到晚；
/// - `missing_currencies`：缺汇率的币种（去重排序，未填币种记为「（未填币种）」），
///   相关记录从实际与预计中**整条排除**（不按 1:1 蒙混）。
#[derive(Clone, Debug, Default)]
pub struct TrendSeries {
    pub actual: Vec<(String, Cents)>,
    pub forecast: Vec<(String, Cents)>,
    pub missing_currencies: Vec<String>,
}

/// 月份序号（自公元 0 年 1 月起的月数）→ `YYYY-MM`。
fn month_key(total_months: i64) -> String {
    let y = total_months.div_euclid(12);
    let m = total_months.rem_euclid(12) + 1;
    format!("{:04}-{:02}", y, m)
}

/// 月度支出趋势（M8，纯函数）。
///
/// 口径：
/// - 仅订阅型记录（kind != "balance"、cycle 有值、price 有值、start / created_at 至少一个合法）；
///   **once（一次性）与余额型不计入**（与 M7 月均口径一致）；
/// - 扣费序列：第 k 期（k = 0,1,2,…）扣费日 = 第 0 期为起始日本身（**起始当月即扣 → 算**），
///   k ≥ 1 为 `date::add_months(起始日, k × 周期月数, anchor_day)`；月桶 = 扣费日的 `YYYY-MM`；
///   （与 M7「保守累计」从第 1 期起算不同：趋势把起始当月视为一次扣费）
/// - 实际（actual）：扣费日 ≤ today（含 today 当天），且 `auto_renew=false` 的记录到 `expire` 截断
///   （同 M7 `effective_end`）；
/// - 预计（forecast）：扣费日 > today 的后续各期，假设自动续费按当前周期与汇率持续；
///   `auto_renew=false` 的记录扣费日 ≤ expire 才计（expire 缺失 / 非法 → 不产生预计）；
/// - 缺汇率的币种：整条从实际与预计中排除并记入 `missing_currencies`。
pub fn monthly_series(
    subs: &[Subscription],
    rates: &RateTable,
    today: &str,
    past_months: usize,
    future_months: usize,
) -> TrendSeries {
    let (ty, tm, _) = date::parse(today).unwrap_or((1970, 1, 1));
    // 实际窗口：含今天所在月，往前 past_months 个月
    let mut actual_keys: Vec<String> = Vec::new();
    for k in (0..past_months.max(1)).rev() {
        let total = ty as i64 * 12 + (tm as i64 - 1) - k as i64;
        actual_keys.push(month_key(total));
    }
    // 预计窗口：今天之后 future_months 个月（跨年自动由月序号推进处理）
    let mut forecast_keys: Vec<String> = Vec::new();
    for k in 1..=future_months.max(1) {
        let total = ty as i64 * 12 + (tm as i64 - 1) + k as i64;
        forecast_keys.push(month_key(total));
    }
    let fc_last: Option<String> = forecast_keys.last().cloned();

    let mut actual_map: BTreeMap<String, Cents> =
        actual_keys.iter().map(|k| (k.clone(), 0)).collect();
    let mut forecast_map: BTreeMap<String, Cents> =
        forecast_keys.iter().map(|k| (k.clone(), 0)).collect();
    let mut missing: BTreeSet<String> = BTreeSet::new();

    for sub in subs {
        if sub.is_balance() || sub.cycle == Some(Cycle::Once) {
            continue;
        }
        let Some(mpc) = sub.cycle.and_then(|c| c.months()) else {
            continue;
        };
        let Some(base) = effective_start(sub) else {
            continue;
        };
        // M11：按计价基准取金额与币种（官方美元标价优先）
        let (basis_price, basis_cur, _) = pricing_basis(sub);
        let Some(price) = parse_price_cents(basis_price.as_deref().unwrap_or("")) else {
            continue;
        };
        let Some(rate) = rates.fixed_rate(&basis_cur) else {
            let key = if basis_cur.is_empty() {
                "（未填币种）".to_string()
            } else {
                basis_cur
            };
            missing.insert(key);
            continue;
        };
        let cny = convert_cents(price, rate);
        // 实际窗口截止：auto_renew=false 且 expire 已过 → expire（同 M7 effective_end）；否则 today
        let actual_end = effective_end(sub, today);
        // 预计窗口截止：auto_renew=false → 扣费日 ≤ expire（expire 缺失/非法 → 不产生预计）
        let forecast_end: Option<String> = if sub.auto_renew {
            None
        } else {
            let e = sub.expire.trim();
            if !e.is_empty() && date::is_valid(e) {
                Some(e.to_string())
            } else {
                None
            }
        };
        let anchor = sub.anchor_day;
        // 第 0 期 = 起始日当天；第 k 期 = add_months(起始日, k×月数, anchor_day)
        let mut k: i64 = 0;
        while k <= 1200 {
            let d = if k == 0 {
                base.clone()
            } else {
                match date::add_months(&base, k * mpc, anchor) {
                    Some(d) => d,
                    None => break,
                }
            };
            let bucket = &d[..7];
            if d.as_str() > today {
                // 预计区：扣费日已越过预计窗口（日期单调递增，后面更大）→ 结束
                let beyond = match &fc_last {
                    Some(last) => bucket > last.as_str(),
                    None => true,
                };
                if beyond {
                    break;
                }
                // forecast_end = None（自动续费）→ 无限期持续；Some(expire) → 扣费日 ≤ expire 才计
                let exceeds = match &forecast_end {
                    Some(fe) => d.as_str() > fe.as_str(),
                    None => false,
                };
                if !exceeds {
                    if let Some(v) = forecast_map.get_mut(bucket) {
                        *v += cny;
                    }
                }
            } else if d.as_str() <= actual_end.as_str() {
                if let Some(v) = actual_map.get_mut(bucket) {
                    *v += cny;
                }
            }
            k += 1;
        }
    }

    TrendSeries {
        actual: actual_keys
            .into_iter()
            .map(|k| {
                let v = actual_map.get(&k).copied().unwrap_or(0);
                (k, v)
            })
            .collect(),
        forecast: forecast_keys
            .into_iter()
            .map(|k| {
                let v = forecast_map.get(&k).copied().unwrap_or(0);
                (k, v)
            })
            .collect(),
        missing_currencies: missing.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(
        name: &str,
        price: Option<&str>,
        currency: &str,
        cycle: Option<Cycle>,
        start: &str,
        expire: &str,
        auto_renew: bool,
    ) -> Subscription {
        Subscription {
            id: "1".into(),
            name: name.into(),
            service: "Svc".into(),
            source: String::new(),
            kind: String::new(),
            balance: None,
            total_spent: None,
            balance_granted: None,
            balance_topup: None,
            plan: String::new(),
            price: price.map(|s| s.to_string()),
            currency: currency.into(),
            pricing: String::new(),
            official_price: None,
            cycle,
            start: start.into(),
            expire: expire.into(),
            anchor_day: None,
            auto_renew,
            note: String::new(),
            created_at: start.into(),
            updated_at: start.into(),
            history: Vec::new(),
        }
    }

    fn balance_sub(name: &str, cur: &str, balance: &str, spent: &str) -> Subscription {
        let mut s = sub(name, None, cur, None, "", "", false);
        s.kind = "balance".into();
        s.balance = Some(balance.into());
        s.total_spent = Some(spent.into());
        s
    }

    fn table(pairs: &[(&str, &str)]) -> RateTable {
        let mut t = RateTable::default();
        for (c, r) in pairs {
            t.rates.insert(
                c.to_string(),
                Rate {
                    rate: r.to_string(),
                    as_of: "2026-12-29".into(),
                    source: "manual".into(),
                },
            );
        }
        t
    }

    // ---------------- 定点解析 ----------------

    #[test]
    fn parse_rate_fixed_values() {
        assert_eq!(parse_rate_fixed("7.1000").unwrap(), 71_000);
        assert_eq!(parse_rate_fixed("7.1").unwrap(), 71_000);
        assert_eq!(parse_rate_fixed("0.5").unwrap(), 5_000);
        assert_eq!(parse_rate_fixed("1").unwrap(), 10_000);
        assert_eq!(parse_rate_fixed(" 12.3456 ").unwrap(), 123_456);
        assert_eq!(format_rate_fixed(71_000), "7.1000");
        assert_eq!(format_rate_fixed(5_000), "0.5000");
        assert_eq!(format_rate_fixed(10_000), "1.0000");
    }

    #[test]
    fn parse_rate_fixed_rejects_bad_values() {
        assert!(parse_rate_fixed("").is_err());
        assert!(parse_rate_fixed("abc").is_err());
        assert!(parse_rate_fixed("0").is_err());
        assert!(parse_rate_fixed("-1.5").is_err());
        assert!(parse_rate_fixed("1.23456").is_err(), "超过 4 位小数应报错");
    }

    #[test]
    fn parse_price_cents_handles_thousands_and_rounding() {
        assert_eq!(parse_price_cents("20.00"), Some(2000));
        assert_eq!(parse_price_cents("1,234.56"), Some(123_456));
        assert_eq!(parse_price_cents("$1,234.56"), Some(123_456));
        assert_eq!(parse_price_cents("500.00"), Some(50_000));
        assert_eq!(parse_price_cents("0.005"), Some(1)); // 四舍五入到分
        assert_eq!(parse_price_cents("0.004"), Some(0));
        assert_eq!(parse_price_cents("12"), Some(1200));
        assert_eq!(parse_price_cents("abc"), None);
        assert_eq!(parse_price_cents(""), None);
        assert_eq!(parse_price_cents("-5.00"), Some(-500));
    }

    #[test]
    fn convert_and_round_to_cent() {
        // USD 20 @ 7.1 → ¥142.00
        assert_eq!(convert_cents(2000, 71_000), 14_200);
        // USD 19.99 @ 7.1 → 141.929 → 141.93
        assert_eq!(convert_cents(1999, 71_000), 14_193);
        // 0.5 汇率：USD 100 → ¥50.00
        assert_eq!(convert_cents(10_000, 5_000), 5_000);
        assert_eq!(round_div_half_up(10_000, 3), 3_333);
        assert_eq!(round_div_half_up(10_000, 12), 833);
    }

    // ---------------- 周期折算 ----------------

    #[test]
    fn monthly_by_cycle() {
        let t = table(&[("USD", "7.1000")]);
        let m = sub("m", Some("20.00"), "USD", Some(Cycle::Monthly), "", "", true);
        assert_eq!(monthly_cny(&m, &t), Some(14_200));
        let q = sub("q", Some("90.00"), "USD", Some(Cycle::Quarterly), "", "", true);
        // 90 USD → 639.00 CNY / 3 = 213.00
        assert_eq!(monthly_cny(&q, &t), Some(21_300));
        let y = sub("y", Some("1200.00"), "CNY", Some(Cycle::Yearly), "", "", true);
        // 1200 CNY / 12 = 100
        assert_eq!(monthly_cny(&y, &t), Some(10_000));
        // 年化 = 月均 × 12
        assert_eq!(annual_cny(&y, &t), Some(120_000));
        assert_eq!(annual_cny(&m, &t), Some(14_200 * 12));
    }

    #[test]
    fn once_and_balance_excluded_from_monthly() {
        let t = table(&[("USD", "7.1000")]);
        let once = sub("once", Some("50.00"), "USD", Some(Cycle::Once), "", "", true);
        assert_eq!(monthly_cny(&once, &t), None);
        assert_eq!(annual_cny(&once, &t), None);
        assert_eq!(spent_cny(&once, "2027-06-01", &t), None);
        let bal = balance_sub("DeepSeek 余额", "CNY", "88.66", "321.45");
        assert_eq!(monthly_cny(&bal, &t), None);
        assert_eq!(annual_cny(&bal, &t), None);
        assert_eq!(spent_cny(&bal, "2027-06-01", &t), None);
        // 余额型在汇总里单列，不进总额
        let totals = totals(&[bal], &t, "2026-12-29");
        assert_eq!(totals.total_monthly_cny, 0);
        assert_eq!(totals.balance_items.len(), 1);
        assert_eq!(totals.items.len(), 0);
    }

    // ---------------- 缺汇率 ----------------

    #[test]
    fn missing_rate_excluded_and_reported() {
        let t = table(&[("USD", "7.1000")]);
        let usd = sub("usd", Some("20.00"), "USD", Some(Cycle::Monthly), "", "", true);
        let php = sub("php", Some("500.00"), "PHP", Some(Cycle::Monthly), "", "", true);
        let totals = totals(&[usd, php], &t, "2026-12-29");
        assert_eq!(totals.total_monthly_cny, 14_200);
        assert_eq!(totals.missing_currencies, vec!["PHP".to_string()]);
        assert_eq!(totals.counted_count, 1);
        let php_item = totals.items.iter().find(|i| i.currency == "PHP").unwrap();
        assert!(!php_item.counted);
        assert!(php_item.note.contains("缺汇率 PHP"));
        // 汇总仍然成立（不含缺汇率那条）
        assert_eq!(totals.per_currency.len(), 1);
        assert_eq!(totals.per_currency[0].currency, "USD");
    }

    #[test]
    fn base_currency_cny_needs_no_rate_entry() {
        let t = RateTable::default();
        let cny = sub("cny", Some("100.00"), "CNY", Some(Cycle::Monthly), "", "", true);
        assert_eq!(monthly_cny(&cny, &t), Some(10_000));
        // 空币种 → 缺币种，排除出汇总
        let none = sub("none", Some("100.00"), "", Some(Cycle::Monthly), "", "", true);
        assert_eq!(monthly_cny(&none, &t), None);
        let totals = totals(&[cny, none], &t, "2026-12-29");
        assert_eq!(totals.total_monthly_cny, 10_000);
        assert_eq!(totals.missing_currencies, vec!["（未填币种）".to_string()]);
    }

    #[test]
    fn detail_sum_equals_total() {
        let t = table(&[("USD", "7.1000"), ("PHP", "0.1280")]);
        let subs = vec![
            sub("a", Some("20.00"), "USD", Some(Cycle::Monthly), "", "", true),
            sub("b", Some("1200.00"), "CNY", Some(Cycle::Yearly), "", "", true),
            sub("c", Some("500.00"), "PHP", Some(Cycle::Monthly), "", "", true),
            sub("d", Some("99.00"), "USD", Some(Cycle::Once), "", "", true),
            balance_sub("DeepSeek 余额", "CNY", "88.66", "321.45"),
        ];
        let totals = totals(&subs, &t, "2026-12-29");
        let sum: Cents = totals.items.iter().filter(|i| i.counted).map(|i| i.monthly_cny.unwrap_or(0)).sum();
        assert_eq!(sum, totals.total_monthly_cny);
        let sum_a: Cents = totals.items.iter().filter(|i| i.counted).map(|i| i.annual_cny.unwrap_or(0)).sum();
        assert_eq!(sum_a, totals.total_annual_cny);
        // USD 20 → 142.00；CNY 1200 年付 → 月均 100；PHP 500 × 0.128 → 64.00
        assert_eq!(totals.total_monthly_cny, 14_200 + 10_000 + 6_400);
        assert_eq!(totals.total_annual_cny, (14_200 + 10_000 + 6_400) * 12);
    }

    // ---------------- 累计已花费（保守口径） ----------------

    #[test]
    fn spent_boundaries() {
        let t = table(&[("USD", "7.1000")]);
        // 起始日 = 今天 → 0
        let s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-12-29", "2027-01-29", true);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(0));
        // 起始后整 1 周期 → 1 × 价
        let s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-11-29", "2026-12-29", true);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(14_200));
        // 起始后 2 周期
        let s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-10-29", "2026-12-29", true);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(28_400));
        // 跨年：2025-12-29 起，到 2026-12-29 共 12 个周期
        let s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "2025-12-29", "2026-12-29", true);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(14_200 * 12));
        // 无 start / created_at → 不计
        let mut s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "", "", true);
        s.created_at = String::new();
        assert_eq!(spent_cny(&s, "2026-12-29", &t), None);
        // 只有 created_at 时用它
        let mut s2 = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "", "", true);
        s2.created_at = "2026-11-29".into();
        assert_eq!(spent_cny(&s2, "2026-12-29", &t), Some(14_200));
    }

    #[test]
    fn spent_leap_and_month_anchor() {
        let t = table(&[("CNY", "1.0000")]);
        // 闰年 2/28 起：边界 2024-02-28 + 1 月 → 2024-03-28（锚定 28）；到 2024-03-28 整 1 周期
        let s = sub("s", Some("100.00"), "CNY", Some(Cycle::Monthly), "2024-02-28", "2024-03-28", true);
        assert_eq!(spent_cny(&s, "2024-03-28", &t), Some(10_000));
        assert_eq!(spent_cny(&s, "2024-03-27", &t), Some(0));
        // 1/31 锚定：2024-01-31 起，第 1 期 2024-02-29（闰年夹取），第 2 期 2024-03-31
        let s = sub("s", Some("100.00"), "CNY", Some(Cycle::Monthly), "2024-01-31", "2024-03-31", true);
        assert_eq!(spent_cny(&s, "2024-02-29", &t), Some(10_000));
        assert_eq!(spent_cny(&s, "2024-03-30", &t), Some(10_000));
        assert_eq!(spent_cny(&s, "2024-03-31", &t), Some(20_000));
    }

    #[test]
    fn spent_truncated_by_expire_when_auto_renew_off() {
        let t = table(&[("USD", "7.1000")]);
        // 已取消自动续费：2026-10-29 起，到期 2026-12-29（今天之后不续）→ 计数到 2026-12-29
        let s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-10-29", "2026-12-29", false);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(28_400));
        // expire 已过：2026-09-29 起、expire 2026-11-29 → 到 11-29 截断（2 周期），即便今天是 12-29
        let s = sub("s", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-09-29", "2026-11-29", false);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(28_400));
    }

    #[test]
    fn spent_yearly_uses_monthly_times_cycles() {
        let t = table(&[("CNY", "1.0000")]);
        // 年费 1200：整 1 年 → 1200 CNY；月均 100 × 12
        let s = sub("y", Some("1200.00"), "CNY", Some(Cycle::Yearly), "2025-12-29", "2026-12-29", true);
        assert_eq!(spent_cny(&s, "2026-12-29", &t), Some(120_000));
        assert_eq!(spent_cny(&s, "2026-12-28", &t), Some(0));
    }

    // ---------------- 汇率表读写 ----------------

    #[test]
    fn rates_file_roundtrip_and_bad_file_error() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("rates_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("rates.json");

        // 不存在 → Ok(None)
        assert!(load_rates_from(&p).unwrap().is_none());

        // 写入 → 读回一致
        let mut t = RateTable::default();
        t.rates.insert(
            "USD".into(),
            Rate {
                rate: "7.1000".into(),
                as_of: "2026-12-29".into(),
                source: "manual".into(),
            },
        );
        save_rates_to(&p, &t).unwrap();
        let back = load_rates_from(&p).unwrap().unwrap();
        assert_eq!(back.rates["USD"].rate, "7.1000");
        assert_eq!(back.rates["USD"].as_of, "2026-12-29");
        assert_eq!(back.fixed_rate("USD"), Some(71_000));
        assert_eq!(back.fixed_rate("CNY"), Some(10_000));

        // 坏文件 → Err（不静默当 1）
        std::fs::write(&p, b"{ not json").unwrap();
        let err = load_rates_from(&p).unwrap_err();
        assert!(err.contains("解析"), "unexpected err: {}", err);
        std::fs::write(&p, br#"{"version":1,"rates":{"USD":{"rate":"abc"}}}"#).unwrap();
        let err = load_rates_from(&p).unwrap_err();
        assert!(err.contains("无效"), "unexpected err: {}", err);
        std::fs::write(&p, br#"{"version":1,"rates":{"usd":{"rate":"7.1"}}}"#).unwrap();
        let err = load_rates_from(&p).unwrap_err();
        assert!(err.contains("币种代码无效"), "unexpected err: {}", err);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_subscriptions_file_unaffected() {
        // 老 subscriptions.json（无 kind / balance / source 等新字段）仍能反序列化，且不影响花费计算
        let old = r#"{"version":1,"subscriptions":[{"id":"1","name":"旧订阅","expire":"2027-01-01"}]}"#;
        let db: crate::model::Db = serde_json::from_str(old).unwrap();
        let t = RateTable::default();
        let totals = totals(&db.subscriptions, &t, "2026-12-29");
        assert_eq!(totals.total_monthly_cny, 0);
        assert_eq!(totals.items.len(), 1);
        assert!(!totals.items[0].counted);
    }

    #[test]
    fn format_money_helpers() {
        assert_eq!(fmt_cny(14_200), "¥142.00");
        assert_eq!(fmt_cny(123_456_789), "¥1,234,567.89");
        assert_eq!(fmt_amount(0), "0.00");
        assert_eq!(fmt_amount(5), "0.05");
    }

    #[test]
    fn per_service_share_and_monthly_breakdown() {
        let t = table(&[("USD", "7.1000"), ("PHP", "0.1280")]);
        let mut a = sub("a", Some("20.00"), "USD", Some(Cycle::Monthly), "", "", true);
        a.service = "OpenAI".into();
        let mut b = sub("b", Some("1200.00"), "CNY", Some(Cycle::Yearly), "", "", true);
        b.service = "腾讯".into();
        let totals = totals(&[a, b], &t, "2026-12-29");
        assert_eq!(totals.per_service.len(), 2);
        assert_eq!(totals.per_service[0].service, "OpenAI");
        assert_eq!(totals.per_service[0].monthly_cny, 14_200);
        assert_eq!(totals.per_service[1].monthly_cny, 10_000);
        assert_eq!(share_basis_points(14_200, 24_200), 5_867);
        assert_eq!(share_basis_points(100, 0), 0);

        // 近 6 个月：月付从 2026-11-29 起，今天 2026-12-29 → 2026-12 有 1 次扣费
        let s = sub("m", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-11-29", "2026-12-29", true);
        let rows = monthly_breakdown(&[s], &t, "2026-12-29", 6);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0].0, "2026-07");
        assert_eq!(rows[5].0, "2026-12");
        assert_eq!(rows[5].1, 14_200);
        assert_eq!(rows[4].1, 0);
    }

    // ---------------- 月度趋势（M8） ----------------

    #[test]
    fn trend_monthly_across_months_and_years() {
        let t = table(&[("USD", "7.1000")]);
        // 月付 20 USD，起始 2026-09-05（第 0 期 = 起始当天，当月即扣），自动续费
        let s = sub(
            "m",
            Some("20.00"),
            "USD",
            Some(Cycle::Monthly),
            "2026-09-05",
            "2027-09-05",
            true,
        );
        let series = monthly_series(&[s], &t, "2026-12-29", 6, 6);
        // 实际窗口：2026-07 .. 2026-12
        let keys: Vec<&str> = series.actual.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(keys, vec!["2026-07", "2026-08", "2026-09", "2026-10", "2026-11", "2026-12"]);
        // 扣费日 09-05 / 10-05 / 11-05 / 12-05 → 各 ¥142.00；07 / 08 无扣费
        assert_eq!(series.actual[0].1, 0);
        assert_eq!(series.actual[1].1, 0);
        assert_eq!(series.actual[2].1, 14_200);
        assert_eq!(series.actual[3].1, 14_200);
        assert_eq!(series.actual[4].1, 14_200);
        assert_eq!(series.actual[5].1, 14_200);
        // 预计窗口：2027-01 .. 2027-06（跨年），每月一期
        let fkeys: Vec<&str> = series.forecast.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(fkeys, vec!["2027-01", "2027-02", "2027-03", "2027-04", "2027-05", "2027-06"]);
        for r in &series.forecast {
            assert_eq!(r.1, 14_200, "forecast {}", r.0);
        }
        assert!(series.missing_currencies.is_empty());
    }

    #[test]
    fn trend_quarterly_yearly_and_once_balance_excluded() {
        let t = table(&[("CNY", "1.0000")]);
        // 季付 300 CNY，起始 2026-02-10 → 扣费 02-10 / 05-10 / 08-10 / 11-10（实际）与 2027-02-10（预计）
        let q = sub("q", Some("300.00"), "CNY", Some(Cycle::Quarterly), "2026-02-10", "2027-11-10", true);
        // 年付 488 CNY，起始 2026-01-10 → 实际窗口内无扣费，预计 2027-01-10 一期
        let y = sub("y", Some("488.00"), "CNY", Some(Cycle::Yearly), "2026-01-10", "2027-01-10", true);
        // 一次性与余额型不计入
        let once = sub("once", Some("50.00"), "CNY", Some(Cycle::Once), "2026-08-01", "", false);
        let bal = balance_sub("bal", "CNY", "88.66", "321.45");
        let series = monthly_series(&[q, y, once, bal], &t, "2026-12-29", 6, 6);
        // 实际窗口 2026-07 .. 2026-12：季付扣费月为 08（08-10）与 11（11-10）
        let get = |rows: &[(String, Cents)], k: &str| -> Cents {
            rows.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or(-1)
        };
        for k in ["2026-07", "2026-09", "2026-10", "2026-12"] {
            assert_eq!(get(&series.actual, k), 0, "actual {}", k);
        }
        assert_eq!(get(&series.actual, "2026-08"), 30_000);
        assert_eq!(get(&series.actual, "2026-11"), 30_000);
        // 预计窗口 2027-01 .. 2027-06：年付 2027-01（¥488.00）；季付 2027-02 与 2027-05（¥300.00，自动续费按季持续）
        assert_eq!(get(&series.forecast, "2027-01"), 48_800);
        assert_eq!(get(&series.forecast, "2027-02"), 30_000);
        assert_eq!(get(&series.forecast, "2027-03"), 0);
        assert_eq!(get(&series.forecast, "2027-04"), 0);
        assert_eq!(get(&series.forecast, "2027-05"), 30_000);
        assert_eq!(get(&series.forecast, "2027-06"), 0);
    }

    #[test]
    fn trend_auto_renew_false_truncates_at_expire() {
        let t = table(&[("CNY", "1.0000")]);
        // 已取消自动续费、expire 已过：实际到 expire 截断，且不产生预计
        let past = sub("p", Some("30.00"), "CNY", Some(Cycle::Monthly), "2026-08-01", "2026-10-01", false);
        let s1 = monthly_series(&[past], &t, "2026-12-29", 6, 6);
        let get = |rows: &[(String, Cents)], k: &str| -> Cents {
            rows.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or(-1)
        };
        assert_eq!(get(&s1.actual, "2026-08"), 3_000);
        assert_eq!(get(&s1.actual, "2026-09"), 3_000);
        assert_eq!(get(&s1.actual, "2026-10"), 3_000); // 扣费日 10-01 ≤ expire（含当天）
        assert_eq!(get(&s1.actual, "2026-11"), 0);      // expire 之后不再扣
        for r in &s1.forecast {
            assert_eq!(r.1, 0, "取消续费不应有预计 {}", r.0);
        }
        // 已取消自动续费、expire 在未来：实际照常，预计只到 expire（2027-03-01）
        let future = sub("f", Some("30.00"), "CNY", Some(Cycle::Monthly), "2026-11-01", "2027-03-01", false);
        let s2 = monthly_series(&[future], &t, "2026-12-29", 6, 6);
        assert_eq!(get(&s2.actual, "2026-11"), 3_000);
        assert_eq!(get(&s2.actual, "2026-12"), 3_000);
        assert_eq!(get(&s2.forecast, "2027-01"), 3_000);
        assert_eq!(get(&s2.forecast, "2027-02"), 3_000);
        assert_eq!(get(&s2.forecast, "2027-03"), 3_000); // 扣费日 03-01 ≤ expire（含当天）
        assert_eq!(get(&s2.forecast, "2027-04"), 0);
        assert_eq!(get(&s2.forecast, "2027-05"), 0);
    }

    #[test]
    fn trend_start_today_counts_and_deduction_on_today() {
        let t = table(&[("CNY", "1.0000")]);
        // start = 今天：起始当月即扣（第 0 期），落在实际窗口最后一个月
        let s = sub("s", Some("100.00"), "CNY", Some(Cycle::Monthly), "2026-12-29", "2027-01-29", true);
        let series = monthly_series(&[s], &t, "2026-12-29", 6, 6);
        let get = |rows: &[(String, Cents)], k: &str| -> Cents {
            rows.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or(-1)
        };
        assert_eq!(get(&series.actual, "2026-12"), 10_000);
        // 预计从下个月起继续
        assert_eq!(get(&series.forecast, "2027-01"), 10_000);
        // start 在上月、扣费日恰好 = 今天（含当天 → 计入实际）
        let s2 = sub("s2", Some("100.00"), "CNY", Some(Cycle::Monthly), "2026-11-29", "2027-11-29", true);
        let series2 = monthly_series(&[s2], &t, "2026-12-29", 6, 6);
        assert_eq!(get(&series2.actual, "2026-12"), 10_000);
    }

    #[test]
    fn trend_leap_year_feb_29() {
        let t = table(&[("CNY", "1.0000")]);
        // 月付起始 2024-01-31：锚定推进 2024-02-29（闰年）/ 03-31 / 04-30（月末夹取）
        let s = sub("s", Some("100.00"), "CNY", Some(Cycle::Monthly), "2024-01-31", "2025-01-31", true);
        // today = 2024-04-30：扣费日 04-30 恰为今天（含当天 → 实际）；预计 05/06/07 各一期
        let series = monthly_series(&[s], &t, "2024-04-30", 3, 3);
        let get = |rows: &[(String, Cents)], k: &str| -> Cents {
            rows.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or(-1)
        };
        assert_eq!(get(&series.actual, "2024-02"), 10_000); // 2024-02-29（闰年锚定夹取）
        assert_eq!(get(&series.actual, "2024-03"), 10_000); // 2024-03-31
        assert_eq!(get(&series.actual, "2024-04"), 10_000); // 2024-04-30（= 今天，含当天）
        assert_eq!(get(&series.forecast, "2024-05"), 10_000); // 05-31
        assert_eq!(get(&series.forecast, "2024-06"), 10_000); // 06-30（夹取）
        assert_eq!(get(&series.forecast, "2024-07"), 10_000); // 07-31
    }

    #[test]
    fn trend_missing_currency_excluded_and_listed() {
        // 汇率表只有 CNY：USD 记录整条排除并出现在 missing 列表
        let t = table(&[("CNY", "1.0000")]);
        let usd = sub("usd", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-10-05", "2027-10-05", true);
        let cny = sub("cny", Some("30.00"), "CNY", Some(Cycle::Monthly), "2026-11-05", "2027-11-05", true);
        let series = monthly_series(&[usd, cny], &t, "2026-12-29", 6, 6);
        assert_eq!(series.missing_currencies, vec!["USD".to_string()]);
        let get = |rows: &[(String, Cents)], k: &str| -> Cents {
            rows.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or(-1)
        };
        // 只有 CNY 记录计入
        assert_eq!(get(&series.actual, "2026-11"), 3_000);
        assert_eq!(get(&series.actual, "2026-12"), 3_000);
        assert_eq!(get(&series.forecast, "2027-01"), 3_000);
    }

    #[test]
    fn trend_series_additive_across_records() {
        // 明细和 = 月桶和：两条记录分别计算再逐桶相加 == 合并计算
        let t = table(&[("USD", "7.1000"), ("CNY", "1.0000")]);
        let a = sub("a", Some("20.00"), "USD", Some(Cycle::Monthly), "2026-09-05", "2027-09-05", true);
        let b = sub("b", Some("488.00"), "CNY", Some(Cycle::Yearly), "2026-01-10", "2027-01-10", true);
        let sa = monthly_series(&[a.clone()], &t, "2026-12-29", 6, 6);
        let sb = monthly_series(&[b.clone()], &t, "2026-12-29", 6, 6);
        let both = monthly_series(&[a.clone(), b.clone()], &t, "2026-12-29", 6, 6);
        for i in 0..both.actual.len() {
            assert_eq!(both.actual[i].0, sa.actual[i].0);
            assert_eq!(both.actual[i].1, sa.actual[i].1 + sb.actual[i].1);
        }
        for i in 0..both.forecast.len() {
            assert_eq!(both.forecast[i].0, sa.forecast[i].0);
            assert_eq!(both.forecast[i].1, sa.forecast[i].1 + sb.forecast[i].1);
        }
    }

    // ------------------------------------------------------------------
    // M11 计价基准（官方美元标价 = 标准成本；实际扣款仅参考）
    // ------------------------------------------------------------------

    #[test]
    fn pricing_basis_resolution() {
        // 默认（""/未知）：按记录自身价格字段
        let mut s = sub("ChatGPT Plus", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-01-06", "2027-01-06", true);
        let (p, c, official) = pricing_basis(&s);
        assert_eq!(p.as_deref(), Some("500.00"));
        assert_eq!(c, "PHP");
        assert!(!official);
        s.pricing = "sync".into();
        assert!(!pricing_basis(&s).2);
        s.pricing = "whatever".into();
        assert!(!pricing_basis(&s).2);
        // official_usd + 合法官方价 → (official_price, USD, true)
        s.pricing = "official_usd".into();
        s.official_price = Some("20.00".into());
        let (p, c, official) = pricing_basis(&s);
        assert_eq!(p.as_deref(), Some("20.00"));
        assert_eq!(c, "USD");
        assert!(official);
        // official_usd + 官方价缺失 → 回退原价格字段
        s.official_price = None;
        let (p, c, official) = pricing_basis(&s);
        assert_eq!(p.as_deref(), Some("500.00"));
        assert_eq!(c, "PHP");
        assert!(!official);
        // official_usd + 官方价非法 → 回退
        s.official_price = Some("abc".into());
        assert!(!pricing_basis(&s).2);
        s.official_price = Some("  ".into());
        assert!(!pricing_basis(&s).2);
    }

    #[test]
    fn official_pricing_uses_usd_rate_and_ignores_actual_currency() {
        // 只有 USD 汇率；记录实际扣款 PHP 500.00（无 PHP 汇率）
        let rates = table(&[("USD", "7.1000")]);
        let mut s = sub("ChatGPT Plus", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-01-06", "2027-01-06", true);
        s.pricing = "official_usd".into();
        s.official_price = Some("20.00".into());
        let t = totals(&[s.clone()], &rates, "2026-12-29");
        // 官方 $20.00 × 7.1000 = ¥142.00/月，年化 ¥1,704.00
        assert_eq!(t.total_monthly_cny, 14_200);
        assert_eq!(t.total_annual_cny, 170_400);
        assert_eq!(t.official_priced_count, 1);
        assert!(t.missing_currencies.is_empty(), "PHP 不再参与折算，不应缺汇率");
        // 逐条明细：计价币种 USD、官方价原文、实际扣款原文保留
        let it = &t.items[0];
        assert!(it.official_priced);
        assert_eq!(it.official_price_raw.as_deref(), Some("20.00"));
        assert_eq!(it.basis_currency, "USD");
        assert_eq!(it.currency, "PHP");
        assert_eq!(it.price_raw, "500.00");
        // 按币种汇总归入 USD（按官方价金额）
        assert_eq!(t.per_currency.len(), 1);
        assert_eq!(t.per_currency[0].currency, "USD");
        // 月均/累计纯函数口径一致
        assert_eq!(monthly_cny(&s, &rates), Some(14_200));
        assert_eq!(annual_cny(&s, &rates), Some(170_400));
    }

    #[test]
    fn official_price_missing_falls_back_and_is_marked() {
        let rates = table(&[("PHP", "0.1280")]);
        let mut s = sub("ChatGPT Plus", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-01-06", "2027-01-06", true);
        s.pricing = "official_usd".into();
        s.official_price = None;
        let t = totals(&[s], &rates, "2026-12-29");
        // 回退按实际扣款计价：500 × 0.1280 = ¥64.00/月
        assert_eq!(t.total_monthly_cny, 6_400);
        assert_eq!(t.official_priced_count, 0);
        let it = &t.items[0];
        assert!(!it.official_priced);
        assert!(it.note.contains("官方价未设置"), "note={}", it.note);
        assert!(it.counted, "回退后仍应计入汇总");
    }

    #[test]
    fn official_pricing_excluded_when_usd_rate_missing() {
        // 官方计价只需 USD 汇率；无 USD 汇率 → 缺汇率 USD（而非 PHP）
        let rates = table(&[("PHP", "0.1280")]);
        let mut s = sub("ChatGPT Plus", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-01-06", "2027-01-06", true);
        s.pricing = "official_usd".into();
        s.official_price = Some("20.00".into());
        let t = totals(&[s], &rates, "2026-12-29");
        assert_eq!(t.missing_currencies, vec!["USD".to_string()]);
        assert!(!t.items[0].counted);
        assert!(t.items[0].note.contains("缺汇率 USD"), "note={}", t.items[0].note);
    }

    #[test]
    fn monthly_series_uses_official_pricing() {
        let rates = table(&[("USD", "7.1000")]);
        let mut s = sub("ChatGPT Plus", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-12-05", "2027-06-05", true);
        s.pricing = "official_usd".into();
        s.official_price = Some("20.00".into());
        let series = monthly_series(&[s], &rates, "2026-12-29", 2, 2);
        // 起始当月即扣：2026-11 无扣费（起始日 12-05 在 12 月）；2026-12 实际 ¥142.00
        assert_eq!(series.missing_currencies, Vec::<String>::new());
        let actual: Vec<(String, i128)> = series.actual.iter().map(|(k, v)| (k.clone(), *v)).collect();
        assert_eq!(actual, vec![("2026-11".into(), 0), ("2026-12".into(), 14_200)]);
        let fc: Vec<(String, i128)> = series.forecast.iter().map(|(k, v)| (k.clone(), *v)).collect();
        assert_eq!(fc, vec![("2027-01".into(), 14_200), ("2027-02".into(), 14_200)]);
    }

    #[test]
    fn set_and_clear_official_price_helpers() {
        let mut s = sub("ChatGPT Plus", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-01-06", "2027-01-06", true);
        // 非法输入 → Err 且不改动（"-5" 经 parse_price_cents 剥离符号后为 5.00，视作合法 5 美元，
        // 与价格字段「允许货币符号/千分位」口径一致；负数语义不存在——符号会被剥离）
        assert!(set_official_price(&mut s, "abc").is_err());
        assert!(set_official_price(&mut s, "").is_err());
        assert_eq!(s.pricing, "");
        assert!(s.official_price.is_none());
        // 合法 → 写入 pricing 与 official_price
        set_official_price(&mut s, "20.00").unwrap();
        assert_eq!(s.pricing, "official_usd");
        assert_eq!(s.official_price.as_deref(), Some("20.00"));
        // 千分位/符号兼容：$1,234.5 → 合法
        set_official_price(&mut s, "$1,234.5").unwrap();
        assert_eq!(s.official_price.as_deref(), Some("$1,234.5"));
        // 清除 → 回退
        clear_pricing_basis(&mut s);
        assert_eq!(s.pricing, "");
        assert!(s.official_price.is_none());
    }

    #[test]
    fn pricing_label_variants() {
        let mut s = sub("A", Some("500.00"), "PHP", Some(Cycle::Monthly), "2026-01-06", "2027-01-06", true);
        assert_eq!(pricing_label(&s), "实际");
        s.pricing = "official_usd".into();
        s.official_price = Some("19.99".into());
        assert_eq!(pricing_label(&s), "官方 $19.99");
        s.official_price = None;
        assert_eq!(pricing_label(&s), "官方价未设置");
    }

    #[test]
    fn suggested_official_price_matches_builtin_table() {
        assert_eq!(suggested_official_price("OpenAI", "Plus", "ChatGPT Plus"), Some("20.00"));
        assert_eq!(suggested_official_price("OpenAI", "", "ChatGPT Plus"), Some("20.00"));
        assert_eq!(suggested_official_price("Google", "AI Pro (5 TB)", "Google AI Pro (5 TB)"), Some("19.99"));
        assert_eq!(suggested_official_price("腾讯", "Buddy One VIP", "WorkBuddy Buddy One VIP"), None);
        assert_eq!(suggested_official_price("DeepSeek", "", "DeepSeek 余额"), None);
    }
}
