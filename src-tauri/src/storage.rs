//! EXE と同じフォルダ内の `AozoraShokaData/` にデータを保存する。
//!
//! 書き込みは「一時ファイル → 既存を .bak に退避 → リネーム」で行い、
//! 途中で終了してもファイルが壊れないようにする。読み込み時に本体が
//! 壊れていれば .bak から復旧する。

use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub const DATA_DIR_NAME: &str = "AozoraShokaData";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataInfo {
    /// データフォルダの絶対パス
    pub root: String,
    /// 書き込み可能か
    pub writable: bool,
    /// 書き込めない場合の理由
    pub error: Option<String>,
}

pub struct Storage {
    root: PathBuf,
    writable: bool,
    error: Option<String>,
}

impl Storage {
    pub fn init() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let root = exe_dir.join(DATA_DIR_NAME);
        match check_writable(&root) {
            Ok(()) => Storage { root, writable: true, error: None },
            Err(e) => Storage { root, writable: false, error: Some(e) },
        }
    }

    pub fn info(&self) -> DataInfo {
        DataInfo {
            root: self.root.display().to_string(),
            writable: self.writable,
            error: self.error.clone(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// WebView2 のユーザーデータフォルダ（書き込めない場合は None = OS 既定）
    pub fn webview_dir(&self) -> Option<PathBuf> {
        self.writable.then(|| self.root.join("webview"))
    }

    fn json_path(&self, name: &str) -> Result<PathBuf, String> {
        validate_name(name)?;
        Ok(self.root.join(format!("{name}.json")))
    }

    pub fn read_json(&self, name: &str) -> Result<Option<Value>, String> {
        let path = self.json_path(name)?;
        let bak = path.with_extension("json.bak");
        for p in [&path, &bak] {
            match fs::read(p) {
                Ok(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(v) => return Ok(Some(v)),
                    Err(_) => continue, // 破損 → .bak を試す
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(None)
    }

    pub fn write_json(&self, name: &str, value: &Value) -> Result<(), String> {
        if !self.writable {
            return Err("データフォルダに書き込めません".into());
        }
        let path = self.json_path(name)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        let bak = path.with_extension("json.bak");
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        if path.exists() {
            // std::fs::rename は Windows では既存ファイルを置き換える
            fs::rename(&path, &bak).map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }
}

fn check_writable(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    let probe = root.join(".write-test");
    fs::write(&probe, b"ok").map_err(|e| format!("ファイルを書き込めません: {e}"))?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

/// `settings`、`annotations/000879` のような名前のみ許可する（パス走査防止）
fn validate_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 128
        && name.split('/').all(|seg| {
            !seg.is_empty()
                && seg != "."
                && seg != ".."
                && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        });
    if ok { Ok(()) } else { Err(format!("不正なデータ名: {name}")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_validation() {
        assert!(validate_name("settings").is_ok());
        assert!(validate_name("annotations/000879-html").is_ok());
        assert!(validate_name("../x").is_err());
        assert!(validate_name("a//b").is_err());
        assert!(validate_name("C:\\x").is_err());
        assert!(validate_name("").is_err());
    }

    #[test]
    fn atomic_write_and_recover() {
        let dir = std::env::temp_dir().join(format!("aozora-test-{}", std::process::id()));
        let s = Storage { root: dir.clone(), writable: true, error: None };
        s.write_json("a/b", &serde_json::json!({"v": 1})).unwrap();
        s.write_json("a/b", &serde_json::json!({"v": 2})).unwrap();
        assert_eq!(s.read_json("a/b").unwrap().unwrap()["v"], 2);
        // 本体を壊すと .bak（v=1）から復旧
        fs::write(dir.join("a/b.json"), b"{broken").unwrap();
        assert_eq!(s.read_json("a/b").unwrap().unwrap()["v"], 1);
        assert!(s.read_json("none").unwrap().is_none());
        let _ = fs::remove_dir_all(dir);
    }
}
