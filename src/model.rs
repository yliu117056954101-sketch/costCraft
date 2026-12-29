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
    /// 账号同步来源键："chatgpt" / "google" / 空（手工记录）；同步时按此匹配已有记录
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub plan: String,
    /// 原始价格字符串（仅记录；M1 不做花费计算）
    #[serde(default)]
    pub price: Option<String>,
    #[serde(default)]
    pub currency: String,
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

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Db {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
}

fn default_version() -> u32 {
    1
}

impl Default for Db {
    fn default() -> Self {
        Db {
            version: 1,
            subscriptions: Vec::new(),
        }
    }
}

/// 数据目录：`COSTCRAFT_DATA_DIR` 覆盖 → `%APPDATA%\costCraft` → `%USERPROFILE%\AppData\Roaming\costCraft`。
pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("COSTCRAFT_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    if let Ok(d) = std::env::var("APPDATA") {
        if !d.trim().is_empty() {
            return PathBuf::from(d).join("costCraft");
        }
    }
    if let Ok(up) = std::env::var("USERPROFILE") {
        if !up.trim().is_empty() {
            return PathBuf::from(up).join("AppData").join("Roaming").join("costCraft");
        }
    }
    PathBuf::from("costCraft-data")
}

pub fn db_path() -> PathBuf {
    data_dir().join("subscriptions.json")
}

/// 今天的本地日期（可用 `COSTCRAFT_TODAY=YYYY-MM-DD` 覆盖，便于测试）。
pub fn today() -> String {
    if let Ok(t) = std::env::var("COSTCRAFT_TODAY") {
        if super::date::is_valid(t.trim()) {
            return t.trim().to_string();
        }
    }
    // 本地日期：用系统本地时间（Windows 上 std::time 无本地时区 API；经 UTC 偏移获取）
    #[cfg(windows)]
    {
        if let Some(d) = local_today_windows() {
            return d;
        }
    }
    // 回退：UTC 日期（明确记录在案，不作为首选）
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = super::date::from_days(secs.div_euclid(86400));
    super::date::fmt(y, m, d)
}

#[cfg(windows)]
fn local_today_windows() -> Option<String> {
    // GetLocalTime → SYSTEMTIME { year, month, day_of_week, day, hour, minute, second, ms }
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
    if st.year >= 1970 && (1..=12).contains(&st.month) && (1..=31).contains(&st.day) {
        Some(format!("{:04}-{:02}-{:02}", st.year, st.month, st.day))
    } else {
        None
    }
}

pub fn load_db() -> Result<Db, String> {
    let p = db_path();
    if !p.is_file() {
        return Ok(Db::default());
    }
    let text = std::fs::read_to_string(&p).map_err(|e| format!("读取 {} 失败: {}", p.display(), e))?;
    if text.trim().is_empty() {
        return Ok(Db::default());
    }
    serde_json::from_str::<Db>(&text).map_err(|e| format!("解析 {} 失败: {}", p.display(), e))
}

pub fn save_db(db: &Db) -> Result<(), String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建数据目录失败 {}: {}", dir.display(), e))?;
    let p = db_path();
    let text = serde_json::to_string_pretty(db).map_err(|e| format!("序列化失败: {}", e))?;
    // 原子写：先写临时文件再替换，避免中途断电写坏台账
    let tmp = dir.join("subscriptions.json.tmp");
    std::fs::write(&tmp, text.as_bytes()).map_err(|e| format!("写入 {} 失败: {}", tmp.display(), e))?;
    std::fs::rename(&tmp, &p).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("替换 {} 失败: {}", p.display(), e)
    })
}
