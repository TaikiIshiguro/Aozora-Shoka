//! エクスポート / インポート（仕様書 4.7）。
//!
//! 書き出すもの: library.json・settings.json・annotations/*.json を1つの JSON にまとめる。
//! 「本文も含める」場合は zip にし、backup.json と books/{id}/ のファイルを入れる。
//! 読み込みは、まず中身を読んで画面に要約を出し、利用者が統合か置き換えかを選んでから
//! 画面側で反映する（ここでは検証と、zip 内の本文の展開だけを行う）。

use serde::Serialize;
use serde_json::{Map, Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

pub const FORMAT: &str = "aozora-shoka-backup";
pub const VERSION: u64 = 1;

fn read_value(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).or_else(|_| fs::read(path.with_extension("json.bak"))).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_file(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// データフォルダから書き出す内容を集める
pub fn collect(root: &Path, app_version: &str) -> Value {
    let mut annotations = Map::new();
    if let Ok(rd) = fs::read_dir(root.join("annotations")) {
        for e in rd.flatten() {
            let p = e.path();
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
            let Some(id) = name.strip_suffix(".json") else { continue };
            if !valid_id(id) {
                continue;
            }
            if let Some(v) = read_value(&p) {
                annotations.insert(id.to_string(), v);
            }
        }
    }
    json!({
        "format": FORMAT,
        "version": VERSION,
        "app": app_version,
        "exportedAt": crate::books::now_ms(),
        "library": read_value(&root.join("library.json")).unwrap_or(Value::Null),
        "settings": read_value(&root.join("settings.json")).unwrap_or(Value::Null),
        "annotations": annotations,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: String,
    pub books: usize,
    pub annotations: usize,
}

pub fn export(root: &Path, dest: &Path, include_books: bool, app_version: &str) -> Result<ExportResult, String> {
    let data = collect(root, app_version);
    let annotations = data["annotations"].as_object().map(|m| m.len()).unwrap_or(0);
    let body = serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?;
    let tmp = dest.with_file_name(format!("{}.tmp", dest.file_name().and_then(|n| n.to_str()).unwrap_or("export")));
    let mut books = 0;
    if include_books {
        let file = fs::File::create(&tmp).map_err(|e| format!("書き出し先に書き込めません: {e}"))?;
        let mut z = zip::ZipWriter::new(file);
        let opt = zip::write::SimpleFileOptions::default();
        z.start_file("backup.json", opt).map_err(|e| e.to_string())?;
        z.write_all(&body).map_err(|e| e.to_string())?;
        if let Ok(rd) = fs::read_dir(root.join("books")) {
            for e in rd.flatten() {
                let Some(id) = e.file_name().to_str().map(str::to_string) else { continue };
                if !valid_id(&id) || !e.path().is_dir() {
                    continue;
                }
                let mut any = false;
                for f in fs::read_dir(e.path()).map_err(|e| e.to_string())?.flatten() {
                    let Some(name) = f.file_name().to_str().map(str::to_string) else { continue };
                    if !valid_file(&name) || !f.path().is_file() {
                        continue;
                    }
                    let bytes = fs::read(f.path()).map_err(|e| e.to_string())?;
                    z.start_file(format!("books/{id}/{name}"), opt).map_err(|e| e.to_string())?;
                    z.write_all(&bytes).map_err(|e| e.to_string())?;
                    any = true;
                }
                if any {
                    books += 1;
                }
            }
        }
        z.finish().map_err(|e| e.to_string())?;
    } else {
        fs::write(&tmp, &body).map_err(|e| format!("書き出し先に書き込めません: {e}"))?;
    }
    fs::rename(&tmp, dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("書き出し先に保存できません: {e}")
    })?;
    Ok(ExportResult { path: dest.display().to_string(), books, annotations })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupContents {
    pub backup: Value,
    /// zip に本文が入っている本の ID
    pub books_included: Vec<String>,
}

fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

/// zip の books/{id}/{file} を (id, file) に分ける。不正な名前は None
fn book_entry(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix("books/")?;
    let (id, file) = rest.split_once('/')?;
    (valid_id(id) && valid_file(file)).then(|| (id.to_string(), file.to_string()))
}

fn validate(v: &Value) -> Result<(), String> {
    if v["format"] != FORMAT {
        return Err("青空書架のエクスポートファイルではありません".into());
    }
    match v["version"].as_u64() {
        Some(n) if n <= VERSION => {}
        _ => return Err("新しい版の青空書架で書き出されたファイルです。アプリを更新してから読み込んでください".into()),
    }
    if !v["library"].is_object() {
        return Err("書架のデータが含まれていません".into());
    }
    Ok(())
}

/// エクスポートファイルを読んで検証する（まだ何も変更しない）
pub fn read(path: &Path) -> Result<BackupContents, String> {
    let bytes = fs::read(path).map_err(|e| format!("ファイルを読めません: {e}"))?;
    if !is_zip(&bytes) {
        let backup: Value = serde_json::from_slice(&bytes).map_err(|_| "ファイルの形式が正しくありません")?;
        validate(&backup)?;
        return Ok(BackupContents { backup, books_included: Vec::new() });
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(|e| format!("zip を開けません: {e}"))?;
    let mut backup: Option<Value> = None;
    let mut ids = std::collections::BTreeSet::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().unwrap_or_default().to_string();
        if name == "backup.json" {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            backup = Some(serde_json::from_slice(&buf).map_err(|_| "backup.json の形式が正しくありません")?);
        } else if let Some((id, file)) = book_entry(&name)
            && file == "content.html"
        {
            ids.insert(id);
        }
    }
    let backup = backup.ok_or("zip 内に backup.json がありません")?;
    validate(&backup)?;
    Ok(BackupContents { backup, books_included: ids.into_iter().collect() })
}

/// zip 内の本文を books/ へ展開する。手元に既にある本は上書きしない。展開した本の ID を返す
pub fn install_books(root: &Path, path: &Path) -> Result<Vec<String>, String> {
    let bytes = fs::read(path).map_err(|e| format!("ファイルを読めません: {e}"))?;
    if !is_zip(&bytes) {
        return Ok(Vec::new());
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(|e| format!("zip を開けません: {e}"))?;
    let books = root.join("books");
    let mut installed = std::collections::BTreeSet::new();
    let mut skipped = std::collections::BTreeSet::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().unwrap_or_default().to_string();
        let Some((id, file)) = book_entry(&name) else { continue };
        if skipped.contains(&id) {
            continue;
        }
        let dir = books.join(&id);
        if !installed.contains(&id) && dir.join("content.html").exists() {
            skipped.insert(id);
            continue;
        }
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        fs::write(dir.join(&file), buf).map_err(|e| e.to_string())?;
        installed.insert(id);
    }
    Ok(installed.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("aozora-bk-{name}-{}-{}-{n}", std::process::id(), crate::books::now_ms()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample_root() -> std::path::PathBuf {
        let root = temp("src");
        fs::write(root.join("library.json"), r#"{"version":1,"shelves":[],"books":{}}"#).unwrap();
        fs::write(root.join("settings.json"), r#"{"version":1,"reader":{}}"#).unwrap();
        fs::create_dir_all(root.join("annotations")).unwrap();
        fs::write(root.join("annotations/000773.json"), r#"{"bookmarks":[],"highlights":[]}"#).unwrap();
        fs::write(root.join("annotations/../evil.json"), "{}").unwrap();
        fs::create_dir_all(root.join("books/000773")).unwrap();
        fs::write(root.join("books/000773/content.html"), "<p>本文</p>").unwrap();
        fs::write(root.join("books/000773/meta.json"), "{}").unwrap();
        root
    }

    #[test]
    fn json_round_trip() {
        let root = sample_root();
        let out = temp("out").join("b.json");
        let r = export(&root, &out, false, "test").unwrap();
        assert_eq!(r.annotations, 1);
        let c = read(&out).unwrap();
        assert_eq!(c.backup["format"], FORMAT);
        assert!(c.backup["annotations"]["000773"].is_object());
        assert!(c.books_included.is_empty());
    }

    #[test]
    fn zip_round_trip_and_install() {
        let root = sample_root();
        let out = temp("out").join("b.zip");
        let r = export(&root, &out, true, "test").unwrap();
        assert_eq!(r.books, 1);
        let c = read(&out).unwrap();
        assert_eq!(c.books_included, vec!["000773".to_string()]);
        // 手元に無い場合だけ展開する
        let dest = temp("dest");
        assert_eq!(install_books(&dest, &out).unwrap(), vec!["000773".to_string()]);
        assert_eq!(fs::read_to_string(dest.join("books/000773/content.html")).unwrap(), "<p>本文</p>");
        assert!(install_books(&dest, &out).unwrap().is_empty());
    }

    #[test]
    fn rejects_foreign_files_and_bad_paths() {
        let p = temp("bad").join("x.json");
        fs::write(&p, r#"{"format":"other"}"#).unwrap();
        assert!(read(&p).is_err());
        fs::write(&p, r#"{"format":"aozora-shoka-backup","version":99,"library":{}}"#).unwrap();
        assert!(read(&p).is_err());
        assert!(book_entry("books/../x/content.html").is_none());
        assert!(book_entry("books/abc/../../x").is_none());
        assert!(book_entry("books/abc/.hidden").is_none());
        assert_eq!(book_entry("books/abc/meta.json"), Some(("abc".into(), "meta.json".into())));
    }
}
