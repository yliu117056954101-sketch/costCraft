//! M10：API Key 凭据存储（`<数据目录>/keys.json`）。
//! 本机敏感文件，不入 git；CLI / GUI 读写；日志与错误信息一律脱敏（不回显明文）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct KeysStore {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
}

fn default_version() -> u32 {
    1
}

/// keys.json 路径：首选数据目录（`COSTCRAFT_DATA_DIR` 覆盖 → `%LOCALAPPDATA%\costCraft`）。
pub fn keys_path() -> PathBuf {
    crate::model::data_dir().join("keys.json")
}

/// 从指定路径读 keys.json；不存在 → Ok(None)；解析失败 → Err。
pub fn load_keys_from(path: &Path) -> Result<Option<KeysStore>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取 {} 失败: {}", path.display(), e))?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str::<KeysStore>(&text).map(Some).map_err(|e| format!("解析 {} 失败: {}", path.display(), e))
}

/// 读取 keys.json（走 model::data_dir_candidates 首选路径）。
pub fn load_keys() -> Result<Option<KeysStore>, String> {
    load_keys_from(&keys_path())
}

/// 写 keys.json 到指定路径（原子写：tmp → rename）。
pub fn save_keys_to(path: &Path, store: &KeysStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}: {}", parent.display(), e))?;
    }
    let text = serde_json::to_string_pretty(store).map_err(|e| format!("序列化失败: {}", e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text.as_bytes()).map_err(|e| format!("写入 {} 失败: {}", tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("替换 {} 失败: {}", path.display(), e)
    })
}

/// 写 keys.json（走 model::data_dir_candidates 首选路径）。
pub fn save_keys(store: &KeysStore) -> Result<PathBuf, String> {
    let dir = crate::model::data_dir();
    let path = dir.join("keys.json");
    save_keys_to(&path, store)?;
    Ok(path)
}

/// JSON key 名：`<service>_api_key`（如 `"deepseek_api_key"`）。
pub fn api_key_json_name(service: &str) -> String {
    format!("{}_api_key", service)
}

/// 读取指定服务的 API key（如 `"deepseek"` → `"sk-..."`）；未配置 → None。
pub fn get_api_key(service: &str) -> Option<String> {
    let store = load_keys().ok()??;
    store.keys.get(&api_key_json_name(service)).cloned()
}

/// 设置指定服务的 API key（读-改-写）。
pub fn set_api_key(service: &str, key: &str) -> Result<PathBuf, String> {
    let path = keys_path();
    let mut store = load_keys_from(&path)?.unwrap_or_default();
    store.keys.insert(api_key_json_name(service), key.to_string());
    save_keys(&store)
}

/// 清除指定服务的 API key。
pub fn clear_api_key(service: &str) -> Result<PathBuf, String> {
    let path = keys_path();
    let mut store = load_keys_from(&path)?.unwrap_or_default();
    store.keys.remove(&api_key_json_name(service));
    save_keys(&store)
}

/// 脱敏 API key（只显示前 5 字符 + `…` + 后 4 字符，中间隐藏）。
pub fn mask_key(key: &str) -> String {
    if key.len() <= 10 {
        return "…".to_string();
    }
    format!("{}…{}", &key[..5], &key[key.len() - 4..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_keys(tag: &str) -> PathBuf {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-tmp")
            .join(format!("keys_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p.join("keys.json")
    }

    #[test]
    fn keys_roundtrip_and_missing() {
        let path = tmp_keys("roundtrip");
        // 不存在 → None
        assert!(load_keys_from(&path).unwrap().is_none());
        // 写入 → 读回一致
        let mut store = KeysStore::default();
        store.keys.insert("deepseek".into(), "sk-TEST1234567890abcdef".into());
        save_keys_to(&path, &store).unwrap();
        let back = load_keys_from(&path).unwrap().unwrap();
        assert_eq!(back.keys["deepseek"], "sk-TEST1234567890abcdef");
        // 清除
        store.keys.remove("deepseek");
        save_keys_to(&path, &store).unwrap();
        assert!(load_keys_from(&path).unwrap().unwrap().keys.is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn keys_bad_file_errors() {
        let path = tmp_keys("bad");
        std::fs::write(&path, b"not json{{{").unwrap();
        assert!(load_keys_from(&path).is_err());
        // 空文件 → None
        std::fs::write(&path, b"").unwrap();
        assert!(load_keys_from(&path).unwrap().is_none());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn mask_key_never_reveals_full() {
        let masked = mask_key("sk-TEST1234567890abcdef");
        assert!(!masked.contains("sk-TEST1234567890abcdef"), "masked={}", masked);
        assert!(masked.contains("…"));
        // 短 key → 全脱敏
        assert_eq!(mask_key("sk-ab"), "…");
    }
}
