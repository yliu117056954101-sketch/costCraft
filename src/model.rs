//! 订阅记录数据模型与 JSON 存储。
//! 口径：金额只记录不参与计算（M1 范围：到期监测 + 记录）；日期为本地日历日 `YYYY-MM-DD`。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Cycle {
    Monthly,
    Quarterly,
    Yearly,
    Once,
}

impl Cycle {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "monthly" | "month" => Some(Cycle::Monthly),
            "quarterly" => Some(Cycle::Quarterly),
            "yearly" | "annual" | "year" => Some(Cycle::Yearly),
            "once" => Some(Cycle::Once),
            _ => None,
        }
    }
    /// 续费推进的月数；一次性返回 None。
    pub fn months(self) -> Option<i64> {
        match self {
            Cycle::Monthly => Some(1),
            Cycle::Quarterly => Some(3),
            Cycle::Yearly => Some(12),
            Cycle::Once => None,
        }
    }
    pub fn zh(self) -> &'static str {
        match self {
            Cycle::Monthly => "月付",
            Cycle::Quarterly => "季付",
            Cycle::Yearly => "年付",
            Cycle::Once => "一次性",
        }
    }
}

/// 一条续费/变更记录（renew / sync 时追加）。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct RenewRecord {
    /// 操作发生日（today）
    pub date: String,
    /// 动作：add / renew / sync / set
    pub action: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Subscription {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub service: String,
    /// 账号同步来源键："chatgpt" / "google" / "workbuddy" / "deepseek" / 空（手工记录）；同步时按此匹配已有记录
    #[serde(default)]
    pub source: String,
    /// 记录类型（M5b）："" / "subscription" = 订阅型（有到期日）；"balance" = 余额型（如 DeepSeek，无到期日、无周期）
    #[serde(default)]
    pub kind: String,
    /// 余额型：当前余额（数值字符串，仅记录不参与计算；订阅型为 None）
    #[serde(default)]
    pub balance: Option<String>,
    /// 余额型：累计消费（可选，数值字符串；订阅型为 None）
    #[serde(default)]
    pub total_spent: Option<String>,
    /// 余额型：赠送余额（M10 新增，DeepSeek API granted_balance；可选；GUI 余额卡片与 `show` 读取）
    #[serde(default)]
    #[allow(dead_code)] // 字段由 sync 写入、GUI/CLI 读取——编译器因条件路径误报
    pub balance_granted: Option<String>,
    /// 余额型：充值余额（M10 新增，DeepSeek API topped_up_balance；可选；GUI 余额卡片与 `show` 读取）
    #[serde(default)]
    #[allow(dead_code)] // 字段由 sync 写入、GUI/CLI 读取——编译器因条件路径误报
    pub balance_topup: Option<String>,
    #[serde(default)]
    pub plan: String,
    /// 原始价格字符串（仅记录；M1 不做花费计算）
    #[serde(default)]
    pub price: Option<String>,
    #[serde(default)]
    pub currency: String,
    /// 计价基准（M11）：`""` / `"sync"` = 按现有价格字段计价（默认，老数据兼容）；
    /// `"official_usd"` = 按官方美元标价计价（`official_price`，币种固定 USD；
    /// 同步拉到的 price/currency 照常更新，作为「实际扣款」参考展示，不参与月均/年化/累计）
    #[serde(default)]
    pub pricing: String,
    /// 官方美元标价（M11）：USD 数字字符串（如 "20.00"）；只由用户设置（CLI `price set` / GUI），同步不改写
    #[serde(default)]
    pub official_price: Option<String>,
    #[serde(default)]
    pub cycle: Option<Cycle>,
    #[serde(default)]
    pub start: String,
    /// 到期日 / 下次扣费日（YYYY-MM-DD）
    pub expire: String,
    /// 锚定扣费日（1–31，首次由 expire 的日号确定；续费推进不漂移）
    #[serde(default)]
    pub anchor_day: Option<u32>,
    #[serde(default)]
    pub auto_renew: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub history: Vec<RenewRecord>,
}

impl Subscription {
    /// 是否余额型记录（DeepSeek 等「显示余额」型：无到期日/周期，不参与到期统计与续费）。
    pub fn is_balance(&self) -> bool {
        self.kind == "balance"
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Db {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
    /// 上次**成功**同步（四家全部解析成功并写库）的 UNIX 秒（M6）；0 = 从未同步。老数据缺省为 0。
    #[serde(default)]
    pub last_sync_ts: i64,
    /// 上次成功同步的本地时间展示串 `YYYY-MM-DD HH:MM`（M6）；老数据缺省为空。
    #[serde(default)]
    pub last_sync_at: String,
}

fn default_version() -> u32 {
    1
}

impl Default for Db {
    fn default() -> Self {
        Db {
            version: 1,
            subscriptions: Vec::new(),
            last_sync_ts: 0,
            last_sync_at: String::new(),
        }
    }
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// 纯函数：数据目录候选（不读环境变量，便于单测）。
/// - `override_dir`（`COSTCRAFT_DATA_DIR`）设了 → 只有它（测试/覆盖行为不变）；
/// - 否则 → `[%APPDATA%\costCraft, %LOCALAPPDATA%\costCraft, <exe目录>\costCraft-data]`（按序去重）。
fn data_dir_candidates_with(
    override_dir: Option<&str>,
    appdata: Option<&str>,
    localappdata: Option<&str>,
    userprofile: Option<&str>,
    exe_dir: Option<&std::path::Path>,
) -> Vec<PathBuf> {
    if let Some(d) = override_dir.map(str::trim).filter(|d| !d.is_empty()) {
        return vec![PathBuf::from(d)];
    }
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(a) = appdata.map(str::trim).filter(|s| !s.is_empty()) {
        push(PathBuf::from(a).join("costCraft"));
    } else if let Some(up) = userprofile.map(str::trim).filter(|s| !s.is_empty()) {
        push(PathBuf::from(up).join("AppData").join("Roaming").join("costCraft"));
    }
    if let Some(l) = localappdata.map(str::trim).filter(|s| !s.is_empty()) {
        push(PathBuf::from(l).join("costCraft"));
    } else if let Some(up) = userprofile.map(str::trim).filter(|s| !s.is_empty()) {
        push(PathBuf::from(up).join("AppData").join("Local").join("costCraft"));
    }
    if let Some(ed) = exe_dir {
        push(ed.join("costCraft-data"));
    }
    if out.is_empty() {
        out.push(PathBuf::from("costCraft-data"));
    }
    out
}

/// 纯函数：WebView2 登录态/配置目录候选（`sync.rs` 与 `webprobe.rs` 共用，不读环境变量，便于单测）。
/// - `override_dir`（`COSTCRAFT_DATA_DIR`）设了 → 只有 `<data_dir>/web`（测试/覆盖行为不变）；
/// - 否则 → `[%LOCALAPPDATA%\costCraft\web, <exe目录>\costCraft-data\web]`。
///   WebView2 用户数据目录放 Roaming 不可靠（实测 `%APPDATA%\Roaming\costCraft\web` 报
///   0x800700AA「请求的资源在使用中」），故本地缓存放 LocalAppData，第一候选失败就退到 exe 旁。
fn web_profile_candidates_with(
    override_dir: Option<&str>,
    localappdata: Option<&str>,
    userprofile: Option<&str>,
    exe_dir: Option<&std::path::Path>,
) -> Vec<PathBuf> {
    if let Some(d) = override_dir.map(str::trim).filter(|d| !d.is_empty()) {
        return vec![PathBuf::from(d).join("web")];
    }
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    if let Some(l) = localappdata.map(str::trim).filter(|s| !s.is_empty()) {
        push(PathBuf::from(l).join("costCraft").join("web"));
    } else if let Some(up) = userprofile.map(str::trim).filter(|s| !s.is_empty()) {
        push(
            PathBuf::from(up)
                .join("AppData")
                .join("Local")
                .join("costCraft")
                .join("web"),
        );
    }
    if let Some(ed) = exe_dir {
        push(ed.join("costCraft-data").join("web"));
    }
    if out.is_empty() {
        out.push(PathBuf::from("costCraft-data").join("web"));
    }
    out
}

/// 数据目录候选（Windows 三级回退）：`COSTCRAFT_DATA_DIR` 覆盖（单目录）→
/// `%APPDATA%\costCraft` → `%LOCALAPPDATA%\costCraft` → `<exe目录>\costCraft-data`。
pub fn data_dir_candidates() -> Vec<PathBuf> {
    data_dir_candidates_with(
        env_non_empty("COSTCRAFT_DATA_DIR").as_deref(),
        env_non_empty("APPDATA").as_deref(),
        env_non_empty("LOCALAPPDATA").as_deref(),
        env_non_empty("USERPROFILE").as_deref(),
        exe_dir().as_deref(),
    )
}

/// WebView2 登录态目录候选：`COSTCRAFT_DATA_DIR` 覆盖时只有 `<data_dir>/web`；
/// 否则 `[%LOCALAPPDATA%\costCraft\web, <exe目录>\costCraft-data\web]`。
pub fn web_profile_candidates() -> Vec<PathBuf> {
    web_profile_candidates_with(
        env_non_empty("COSTCRAFT_DATA_DIR").as_deref(),
        env_non_empty("LOCALAPPDATA").as_deref(),
        env_non_empty("USERPROFILE").as_deref(),
        exe_dir().as_deref(),
    )
}

/// 数据目录（首选候选：`COSTCRAFT_DATA_DIR` 覆盖 → `%APPDATA%\costCraft`）；用于日志/默认展示。
/// 实际读以 `load_db` 选中的、写以 `save_db` 返回的路径为准，故暂未在流程内直接调用。
#[allow(dead_code)]
pub fn data_dir() -> PathBuf {
    data_dir_candidates()
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("costCraft-data"))
}

/// 今天的本地日期（可用 `COSTCRAFT_TODAY=YYYY-MM-DD` 覆盖，便于测试）。
pub fn today() -> String {
    if let Ok(t) = std::env::var("COSTCRAFT_TODAY") {
        if super::date::is_valid(t.trim()) {
            return t.trim().to_string();
        }
    }
    // 本地日期：用系统本地时间（Windows 上 std::time 无本地时区 API；经 GetLocalTime 获取）
    #[cfg(windows)]
    {
        if let Some((y, m, d, _, _)) = local_now_windows() {
            return super::date::fmt(y, m, d);
        }
    }
    // 回退：UTC 日期（明确记录在案，不作为首选）
    let secs = now_unix();
    let (y, m, d) = super::date::from_days(secs.div_euclid(86400));
    super::date::fmt(y, m, d)
}

/// Windows 本地时间：(年, 月, 日, 时, 分)。GetLocalTime → SYSTEMTIME。
#[cfg(windows)]
fn local_now_windows() -> Option<(i32, u32, u32, u32, u32)> {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lpSystemTime: *mut SystemTime);
    }
    let mut st = SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe { GetLocalTime(&mut st) };
    if st.year >= 1970
        && (1..=12).contains(&st.month)
        && (1..=31).contains(&st.day)
        && st.hour < 24
        && st.minute < 60
    {
        Some((st.year as i32, st.month as u32, st.day as u32, st.hour as u32, st.minute as u32))
    } else {
        None
    }
}

/// 真实当前时间（UNIX 秒）。**不读 `COSTCRAFT_TODAY`**（M6：同步时间戳必须用真实时钟）。
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 真实当前本地时间展示串 `YYYY-MM-DD HH:MM`（Windows 用 GetLocalTime；非 Windows / 失败回退 UTC）。
/// **不读 `COSTCRAFT_TODAY`**（M6：只用于 `last_sync_at` 展示与写库）。
pub fn now_local_stamp() -> String {
    #[cfg(windows)]
    {
        if let Some((y, m, d, hh, mm)) = local_now_windows() {
            return format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, hh, mm);
        }
    }
    // 回退：UTC
    let secs = now_unix();
    let (y, m, d) = super::date::from_days(secs.div_euclid(86400));
    let rem = secs.rem_euclid(86400);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, rem / 3600, (rem % 3600) / 60)
}

/// 自动同步是否到期（M6）：从未成功同步（`last_ts == 0`）→ 到期；
/// 否则距上次成功同步满 24 小时（86400 秒）→ 到期。`last_ts` 在未来（时钟回拨）→ 不到期。
pub fn sync_due(last_ts: i64, now_ts: i64) -> bool {
    last_ts == 0 || now_ts.saturating_sub(last_ts) >= 86400
}

/// 标记一次成功同步（M6）：只在 sync 四家全部解析成功且写库成功后调用；失败/超时/解析失败不得调用。
/// 拆成纯函数便于单测（时间由调用方传入真实值）。
pub fn mark_synced(db: &mut Db, now_ts: i64, now_at: &str) {
    db.last_sync_ts = now_ts;
    db.last_sync_at = now_at.to_string();
}

/// 从候选目录里读库：找已存在的 `subscriptions.json`，**取 mtime 最新**的一份（同 mtime 取靠前候选）；
/// 都不存在 → 空库。
fn load_db_from(candidates: &[PathBuf]) -> Result<Db, String> {
    let mut best: Option<(PathBuf, std::time::SystemTime)> = None;
    for dir in candidates {
        let p = dir.join("subscriptions.json");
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
    let Some((p, _)) = best else {
        return Ok(Db::default());
    };
    let text = std::fs::read_to_string(&p).map_err(|e| format!("读取 {} 失败: {}", p.display(), e))?;
    if text.trim().is_empty() {
        return Ok(Db::default());
    }
    serde_json::from_str::<Db>(&text).map_err(|e| format!("解析 {} 失败: {}", p.display(), e))
}

/// 读取订阅库（候选目录里 mtime 最新的 `subscriptions.json`；都不存在 → 空库）。
pub fn load_db() -> Result<Db, String> {
    load_db_from(&data_dir_candidates())
}

/// 按候选顺序写库（create_dir_all → 写 tmp → rename 原子替换），第一个成功的返回**实际写入路径**；
/// 全失败返回最后一次错误。
fn save_db_to(db: &Db, candidates: &[PathBuf]) -> Result<PathBuf, String> {
    let text = serde_json::to_string_pretty(db).map_err(|e| format!("序列化失败: {}", e))?;
    let mut last_err: Option<String> = None;
    for dir in candidates {
        let p = dir.join("subscriptions.json");
        let attempt = (|| -> Result<PathBuf, String> {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("创建数据目录失败 {}: {}", dir.display(), e))?;
            // 原子写：先写临时文件再替换，避免中途断电写坏台账
            let tmp = dir.join("subscriptions.json.tmp");
            std::fs::write(&tmp, text.as_bytes())
                .map_err(|e| format!("写入 {} 失败: {}", tmp.display(), e))?;
            std::fs::rename(&tmp, &p).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("替换 {} 失败: {}", p.display(), e)
            })?;
            Ok(p.clone())
        })();
        match attempt {
            Ok(p) => return Ok(p),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| format!("没有可写的数据目录（候选 {} 个）", candidates.len())))
}

/// 写订阅库：按数据目录候选顺序尝试（`COSTCRAFT_DATA_DIR` 覆盖时为单目录），返回实际写入路径。
pub fn save_db(db: &Db) -> Result<PathBuf, String> {
    save_db_to(db, &data_dir_candidates())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn tmp_base(tag: &str) -> PathBuf {
        // 放项目 target/ 下（gitignored 且可写；工具会话里系统 %TEMP% 常不可写）
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn sample_sub(name: &str, source: &str) -> Subscription {
        Subscription {
            id: "1".into(),
            name: name.into(),
            service: "OpenAI".into(),
            source: source.into(),
            kind: String::new(),
            balance: None,
            total_spent: None,
            balance_granted: None,
            balance_topup: None,
            plan: "Plus".into(),
            price: Some("20.00".into()),
            currency: "USD".into(),
            pricing: String::new(),
            official_price: None,
            cycle: Some(Cycle::Monthly),
            start: String::new(),
            expire: "2027-02-01".into(),
            anchor_day: Some(5),
            auto_renew: true,
            note: String::new(),
            created_at: "2026-12-29".into(),
            updated_at: "2026-12-29".into(),
            history: Vec::new(),
        }
    }

    fn set_mtime(p: &std::path::Path, t: SystemTime) {
        let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(t)).unwrap();
    }

    #[test]
    fn candidates_env_override_and_default_order() {
        // 数据目录：env 覆盖 → 单候选
        let c = data_dir_candidates_with(
            Some(r"D:\tmp\cc"),
            Some(r"C:\Users\demo\AppData\Roaming"),
            Some(r"C:\Users\demo\AppData\Local"),
            Some(r"C:\Users\demo"),
            Some(std::path::Path::new(r"F:\app")),
        );
        assert_eq!(c, vec![PathBuf::from(r"D:\tmp\cc")]);

        // 数据目录：默认顺序 = Roaming → Local → exe 旁
        let c = data_dir_candidates_with(
            None,
            Some(r"C:\Users\demo\AppData\Roaming"),
            Some(r"C:\Users\demo\AppData\Local"),
            Some(r"C:\Users\demo"),
            Some(std::path::Path::new(r"F:\app")),
        );
        assert_eq!(
            c,
            vec![
                PathBuf::from(r"C:\Users\demo\AppData\Roaming\costCraft"),
                PathBuf::from(r"C:\Users\demo\AppData\Local\costCraft"),
                PathBuf::from(r"F:\app\costCraft-data"),
            ]
        );

        // 空白 env 覆盖等同未设
        let c = data_dir_candidates_with(
            Some("   "),
            Some(r"C:\Users\demo\AppData\Roaming"),
            Some(r"C:\Users\demo\AppData\Local"),
            None,
            Some(std::path::Path::new(r"F:\app")),
        );
        assert_eq!(c[0], PathBuf::from(r"C:\Users\demo\AppData\Roaming\costCraft"));

        // WebView profile：env 覆盖 → 只有 <data_dir>/web
        let w = web_profile_candidates_with(
            Some(r"D:\tmp\cc"),
            Some(r"C:\Users\demo\AppData\Local"),
            Some(r"C:\Users\demo"),
            Some(std::path::Path::new(r"F:\app")),
        );
        assert_eq!(w, vec![PathBuf::from(r"D:\tmp\cc\web")]);

        // WebView profile：默认顺序 = LocalAppData → exe 旁；不含 Roaming
        let w = web_profile_candidates_with(
            None,
            Some(r"C:\Users\demo\AppData\Local"),
            Some(r"C:\Users\demo"),
            Some(std::path::Path::new(r"F:\app")),
        );
        assert_eq!(
            w,
            vec![
                PathBuf::from(r"C:\Users\demo\AppData\Local\costCraft\web"),
                PathBuf::from(r"F:\app\costCraft-data\web"),
            ]
        );
        assert!(!w.iter().any(|p| p.to_string_lossy().contains("Roaming")));
    }

    #[test]
    fn old_data_without_pricing_fields_defaults() {
        // M11：老数据 JSON 没有 pricing / official_price 字段 → serde default（"" / None）
        let old = r#"{"id":"1","name":"旧记录","expire":"2027-02-01","auto_renew":true}"#;
        let sub: Subscription = serde_json::from_str(old).unwrap();
        assert_eq!(sub.pricing, "");
        assert_eq!(sub.official_price, None);
        // 带字段的正常反序列化
        let with_pricing = r#"{"id":"2","name":"ChatGPT Plus","expire":"2027-02-01","auto_renew":true,"pricing":"official_usd","official_price":"20.00"}"#;
        let sub2: Subscription = serde_json::from_str(with_pricing).unwrap();
        assert_eq!(sub2.pricing, "official_usd");
        assert_eq!(sub2.official_price.as_deref(), Some("20.00"));
    }

    #[test]
    fn save_db_falls_back_to_next_candidate_when_first_blocked() {
        let base = tmp_base("save");
        // 第一候选：用同名「文件」堵住目录创建 → create_dir_all 失败
        let blocked = base.join("blocked");
        std::fs::write(&blocked, b"x").unwrap();
        let c1 = blocked.join("costCraft");
        let c2 = base.join("second").join("costCraft");

        let db = Db {
            version: 1,
            subscriptions: vec![sample_sub("ChatGPT Plus", "chatgpt")],
            last_sync_ts: 0,
            last_sync_at: String::new(),
        };
        let got = save_db_to(&db, &[c1.clone(), c2.clone()]).unwrap();
        assert_eq!(got, c2.join("subscriptions.json"));
        assert!(got.is_file());
        assert!(!c1.join("subscriptions.json").exists());

        // 写成功后又回读：应读 mtime 最新的那份（即 c2）
        let loaded = load_db_from(&[c1.clone(), c2.clone()]).unwrap();
        assert_eq!(loaded.subscriptions.len(), 1);
        assert_eq!(loaded.subscriptions[0].name, "ChatGPT Plus");

        // 全部候选都不可写 → Err（带路径与原因）
        let err = save_db_to(&db, &[blocked.join("a"), blocked.join("b")]).unwrap_err();
        assert!(err.contains("创建数据目录失败"), "unexpected err: {}", err);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn load_db_picks_latest_mtime_and_reads_old_data() {
        let base = tmp_base("load");
        let c1 = base.join("a");
        let c2 = base.join("b");
        std::fs::create_dir_all(&c1).unwrap();
        std::fs::create_dir_all(&c2).unwrap();
        let p1 = c1.join("subscriptions.json");
        let p2 = c2.join("subscriptions.json");

        let db1 = Db {
            version: 1,
            subscriptions: vec![sample_sub("c1 的记录", "")],
            last_sync_ts: 0,
            last_sync_at: String::new(),
        };
        let db2 = Db {
            version: 1,
            subscriptions: vec![sample_sub("c2 的记录", "chatgpt")],
            last_sync_ts: 0,
            last_sync_at: String::new(),
        };
        std::fs::write(&p1, serde_json::to_string_pretty(&db1).unwrap()).unwrap();
        std::fs::write(&p2, serde_json::to_string_pretty(&db2).unwrap()).unwrap();

        let now = SystemTime::now();
        let old = now - Duration::from_secs(120);

        // c1 旧、c2 新 → 取 c2
        set_mtime(&p1, old);
        set_mtime(&p2, now - Duration::from_secs(60));
        let loaded = load_db_from(&[c1.clone(), c2.clone()]).unwrap();
        assert_eq!(loaded.subscriptions[0].name, "c2 的记录");

        // c1 新、c2 旧 → 取 c1
        set_mtime(&p1, now);
        set_mtime(&p2, old);
        let loaded = load_db_from(&[c1.clone(), c2.clone()]).unwrap();
        assert_eq!(loaded.subscriptions[0].name, "c1 的记录");

        // 同 mtime → 取靠前候选 c1
        let same = now - Duration::from_secs(300);
        set_mtime(&p1, same);
        set_mtime(&p2, same);
        let loaded = load_db_from(&[c1.clone(), c2.clone()]).unwrap();
        assert_eq!(loaded.subscriptions[0].name, "c1 的记录");

        // 候选都没有文件 → 空库
        let empty = load_db_from(&[base.join("x"), base.join("y")]).unwrap();
        assert!(empty.subscriptions.is_empty());

        // 无 source 字段的老数据（mtime 更新）仍能正常读取，source 为空
        std::fs::write(
            &p2,
            r#"{"version":1,"subscriptions":[{"id":"1","name":"老数据","expire":"2027-01-01"}]}"#,
        )
        .unwrap();
        set_mtime(&p2, now + Duration::from_secs(10));
        let loaded = load_db_from(&[c1.clone(), c2.clone()]).unwrap();
        assert_eq!(loaded.subscriptions.len(), 1);
        assert_eq!(loaded.subscriptions[0].name, "老数据");
        assert_eq!(loaded.subscriptions[0].source, "");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn old_data_without_kind_balance_deserializes() {
        // v0.5.x 及更早的订阅记录没有 kind / balance / total_spent 字段：默认空 / None，按订阅型处理
        let old = r#"{
            "id": "7",
            "name": "旧订阅",
            "service": "OpenAI",
            "source": "chatgpt",
            "plan": "Plus",
            "price": "20.00",
            "currency": "USD",
            "cycle": "monthly",
            "expire": "2027-03-01",
            "anchor_day": 1,
            "auto_renew": true,
            "note": "老数据",
            "created_at": "2026-12-01",
            "updated_at": "2026-12-01",
            "history": []
        }"#;
        let sub: Subscription = serde_json::from_str(old).unwrap();
        assert_eq!(sub.kind, "");
        assert!(sub.balance.is_none());
        assert!(sub.total_spent.is_none());
        assert!(!sub.is_balance());
        // 新字段回写后仍能正常读回
        let back: Subscription = serde_json::from_str(&serde_json::to_string(&sub).unwrap()).unwrap();
        assert_eq!(back.name, "旧订阅");
        assert_eq!(back.kind, "");
        // 余额型
        let bal = r#"{"id":"8","name":"DeepSeek 余额","service":"DeepSeek","source":"deepseek","kind":"balance","balance":"123.45","total_spent":"678.90","currency":"CNY","plan":"","price":null,"cycle":null,"start":"","expire":"","auto_renew":false,"note":"","created_at":"2026-12-29","updated_at":"2026-12-29","history":[]}"#;
        let b: Subscription = serde_json::from_str(bal).unwrap();
        assert!(b.is_balance());
        assert_eq!(b.balance.as_deref(), Some("123.45"));
        assert_eq!(b.total_spent.as_deref(), Some("678.90"));
        assert_eq!(b.currency, "CNY");
    }

    #[test]
    fn sync_due_boundaries() {
        // 从未同步 → 到期
        assert!(sync_due(0, 0));
        assert!(sync_due(0, 1_800_000_000));
        let t = 1_800_000_000i64;
        // 刚同步完 / 差 1 秒满 24h → 不到期
        assert!(!sync_due(t, t));
        assert!(!sync_due(t, t + 3600));
        assert!(!sync_due(t, t + 86_399)); // 23:59:59
        // 满 24h → 到期
        assert!(sync_due(t, t + 86_400));
        assert!(sync_due(t, t + 200_000));
        // last_ts 在未来（时钟回拨）→ 不到期
        assert!(!sync_due(t + 1000, t));
        assert!(!sync_due(t + 86_400 * 3, t));
    }

    #[test]
    fn mark_synced_updates_fields_and_old_db_defaults() {
        // 老数据没有 last_sync_ts / last_sync_at → 默认 0 / 空，可正常反序列化
        let mut db: Db = serde_json::from_str(r#"{"version":1,"subscriptions":[]}"#).unwrap();
        assert_eq!(db.last_sync_ts, 0);
        assert_eq!(db.last_sync_at, "");
        assert!(sync_due(db.last_sync_ts, 1_800_000_000));

        // 成功写库才调用 mark_synced：写入 ts 与本地展示串后不到期
        mark_synced(&mut db, 1_800_000_000, "2026-12-29 14:44");
        assert_eq!(db.last_sync_ts, 1_800_000_000);
        assert_eq!(db.last_sync_at, "2026-12-29 14:44");
        assert!(!sync_due(db.last_sync_ts, 1_800_000_000 + 3600));
        assert!(sync_due(db.last_sync_ts, 1_800_000_000 + 86_400));

        // 序列化往返保留新字段
        let text = serde_json::to_string(&db).unwrap();
        let back: Db = serde_json::from_str(&text).unwrap();
        assert_eq!(back.last_sync_ts, 1_800_000_000);
        assert_eq!(back.last_sync_at, "2026-12-29 14:44");

        // 再标记一次（更新到更晚时间）覆盖旧值
        mark_synced(&mut db, 1_800_003_600, "2026-12-29 15:44");
        assert_eq!(db.last_sync_ts, 1_800_003_600);
        assert_eq!(db.last_sync_at, "2026-12-29 15:44");
    }

    #[test]
    fn now_unix_and_local_stamp_use_real_clock() {
        // 真实时钟（不读 COSTCRAFT_TODAY）：UNIX 秒应晚于 2026-01-01，展示串应为 `YYYY-MM-DD HH:MM`
        let ts = now_unix();
        assert!(ts > 1_767_225_600, "now_unix suspiciously small: {}", ts);
        let stamp = now_local_stamp();
        assert_eq!(stamp.len(), 16, "stamp: {}", stamp);
        let bytes = stamp.as_bytes();
        assert_eq!(bytes[4], b'-');
        assert_eq!(bytes[7], b'-');
        assert_eq!(bytes[10], b' ');
        assert_eq!(bytes[13], b':');
        assert!(crate::date::is_valid(&stamp[..10]), "stamp date invalid: {}", stamp);
        let hh: u32 = stamp[11..13].parse().unwrap();
        let mm: u32 = stamp[14..16].parse().unwrap();
        assert!(hh < 24 && mm < 60);
    }
}
