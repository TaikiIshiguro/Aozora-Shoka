//! 本の取り込み（ダウンロード・ローカルファイル）と保存。
//!
//! 保存形式: `AozoraShokaData/books/{bookId}/`
//!   - `source.{html|zip|txt}` 取得した原本
//!   - `content.html`          正規化済み本文
//!   - `meta.json`             書誌情報

use crate::aozora::{self, Parsed};
use crate::catalog::Catalog;
use base64::Engine;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookMeta {
    pub id: String,
    pub work_id: Option<String>,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub translator: String,
    pub char_count: usize,
    /// 文字遣い種別（新字新仮名など）
    pub kana: String,
    pub card_url: String,
    /// "xhtml" | "text"
    pub format: String,
    pub imported_at: u64,
    /// 書架内検索用の読み（作品リストにある場合のみ。正規化済み）
    #[serde(default)]
    pub yomi: String,
}

pub enum SourceKind {
    Xhtml,
    Text,
    Zip,
}

impl SourceKind {
    fn ext(&self) -> &'static str {
        match self {
            SourceKind::Xhtml => "html",
            SourceKind::Text => "txt",
            SourceKind::Zip => "zip",
        }
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn data_uri(name: &str, bytes: &[u8]) -> String {
    let lower = name.to_ascii_lowercase();
    let mime = if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        "image/jpeg"
    };
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// テキストの文字コード判定（UTF-8 として正しければ UTF-8、それ以外は Shift_JIS）
pub fn decode_text(bytes: &[u8]) -> String {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::SHIFT_JIS.decode(b).0.into_owned(),
    }
}

/// zip 内のテキストと画像を取り出す
pub fn read_zip(bytes: &[u8]) -> Result<(String, HashMap<String, Vec<u8>>), String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("zip を開けません: {e}"))?;
    let mut text: Option<String> = None;
    let mut images = HashMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().unwrap_or_default().replace('\\', "/");
        let base = name.rsplit('/').next().unwrap_or(&name).to_string();
        let lower = base.to_ascii_lowercase();
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if lower.ends_with(".txt") && text.is_none() {
            text = Some(decode_text(&buf));
        } else if [".png", ".jpg", ".jpeg", ".gif"].iter().any(|e| lower.ends_with(e)) {
            images.insert(base, buf);
        }
    }
    text.map(|t| (t, images)).ok_or("zip 内にテキストファイルがありません".into())
}

pub fn parse_zip(bytes: &[u8]) -> Result<Parsed, String> {
    let (text, images) = read_zip(bytes)?;
    let mut res = |rel: &str| {
        let base = rel.rsplit('/').next().unwrap_or(rel);
        images.get(base).map(|b| data_uri(base, b))
    };
    Ok(aozora::text::parse(&text, &mut res))
}

/// ローカルファイルを変換する。画像はファイルからの相対パスで探す
pub fn parse_local(path: &Path) -> Result<(Parsed, SourceKind, Vec<u8>), String> {
    let bytes = fs::read(path).map_err(|e| format!("読み込めません: {e}"))?;
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut res = |rel: &str| -> Option<String> {
        let p = dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        fs::read(&p).ok().map(|b| data_uri(rel, &b))
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" | "xhtml" => {
            let src = aozora::xhtml::decode(&bytes);
            Ok((aozora::xhtml::parse(&src, &mut res), SourceKind::Xhtml, bytes))
        }
        "txt" => {
            let src = decode_text(&bytes);
            Ok((aozora::text::parse(&src, &mut res), SourceKind::Text, bytes))
        }
        "zip" => Ok((parse_zip(&bytes)?, SourceKind::Zip, bytes)),
        _ => Err("対応していない形式です（.zip / .txt / .html）".into()),
    }
}

static WORK_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)_").unwrap());

/// ファイル名（例: 128_ruby_2046.zip, 128_15261.html）から作品IDを推定
pub fn work_id_from_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let n: u32 = WORK_ID.captures(name)?[1].parse().ok()?;
    Some(format!("{n:06}"))
}

pub struct Library {
    pub root: PathBuf,
}

impl Library {
    fn dir(&self, id: &str) -> Result<PathBuf, String> {
        let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !ok {
            return Err(format!("不正な本のID: {id}"));
        }
        Ok(self.root.join("books").join(id))
    }

    /// 変換結果を保存して書誌情報を返す
    pub fn save(
        &self,
        id: &str,
        work_id: Option<String>,
        parsed: &Parsed,
        kind: SourceKind,
        source: &[u8],
        catalog: Option<&Catalog>,
    ) -> Result<BookMeta, String> {
        let dir = self.dir(id)?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // 形式が変わった場合に古い原本を残さない
        for e in ["html", "txt", "zip"] {
            let _ = fs::remove_file(dir.join(format!("source.{e}")));
        }
        fs::write(dir.join(format!("source.{}", kind.ext())), source).map_err(|e| e.to_string())?;
        fs::write(dir.join("content.html"), &parsed.html).map_err(|e| e.to_string())?;

        let work = work_id.as_deref().and_then(|w| catalog.and_then(|c| c.get(w)));
        let meta = BookMeta {
            id: id.to_string(),
            work_id: work_id.clone(),
            title: work.map(|w| w.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| parsed.title.clone()),
            subtitle: work.map(|w| w.subtitle.clone()).unwrap_or_else(|| parsed.subtitle.clone()),
            author: work.map(|w| w.authors()).filter(|a| !a.is_empty()).unwrap_or_else(|| parsed.author.clone()),
            translator: parsed.translator.clone(),
            char_count: parsed.char_count,
            kana: work.map(|w| w.kana.clone()).unwrap_or_default(),
            card_url: work.map(|w| w.card_url.clone()).unwrap_or_default(),
            format: match kind {
                SourceKind::Xhtml => "xhtml".into(),
                _ => "text".into(),
            },
            imported_at: now_ms(),
            yomi: work.map(|w| w.search_key().to_string()).unwrap_or_default(),
        };
        let json = serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(dir.join("meta.json"), json).map_err(|e| e.to_string())?;
        Ok(meta)
    }

    pub fn content(&self, id: &str) -> Result<String, String> {
        fs::read_to_string(self.dir(id)?.join("content.html")).map_err(|_| "本文が見つかりません。取り込み直してください".into())
    }

    /// 本を削除する（本文・原本・書誌情報と、しおり等の読書データ）
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let dir = self.dir(id)?;
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("本を削除できません: {e}"))?;
        }
        let ann = self.root.join("annotations");
        for ext in ["json", "json.bak", "json.tmp"] {
            let _ = fs::remove_file(ann.join(format!("{id}.{ext}")));
        }
        Ok(())
    }

    /// 取り込み済みの本の書誌情報をすべて読む（library.json の再構築用）
    pub fn list(&self) -> Vec<BookMeta> {
        let Ok(rd) = fs::read_dir(self.root.join("books")) else { return Vec::new() };
        rd.filter_map(|e| e.ok())
            .filter_map(|e| fs::read(e.path().join("meta.json")).ok())
            .filter_map(|b| serde_json::from_slice(&b).ok())
            .collect()
    }
}

/// ローカル取り込み用の本のID（作品IDが分からない場合は内容から）
#[cfg(test)]
mod delete_tests {
    use super::*;

    #[test]
    fn delete_removes_book_and_annotations() {
        let root = std::env::temp_dir().join(format!("aozora-del-{}", now_ms()));
        let lib = Library { root: root.clone() };
        fs::create_dir_all(root.join("books/abc-1")).unwrap();
        fs::write(root.join("books/abc-1/content.html"), "x").unwrap();
        fs::create_dir_all(root.join("annotations")).unwrap();
        fs::write(root.join("annotations/abc-1.json"), "{}").unwrap();
        fs::write(root.join("annotations/abc-1.json.bak"), "{}").unwrap();
        lib.delete("abc-1").unwrap();
        assert!(!root.join("books/abc-1").exists());
        assert!(!root.join("annotations/abc-1.json").exists());
        assert!(!root.join("annotations/abc-1.json.bak").exists());
        assert!(lib.delete("../x").is_err());
        let _ = fs::remove_dir_all(root);
    }
}

pub fn local_id(bytes: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("local-{:016x}", h.finish())
}

/// フォルダを再帰的にたどって取り込み対象を集める。
/// 同じ作品の XHTML とテキストがあれば XHTML を優先する。
pub fn collect_files(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut books: Vec<PathBuf> = Vec::new();
    let mut lists: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<PathBuf> = paths.to_vec();
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                stack.extend(rd.filter_map(|e| e.ok()).map(|e| e.path()));
            }
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        if name.starts_with("list_person_all") && (name.ends_with(".zip") || name.ends_with(".csv")) {
            lists.push(p);
        } else if [".zip", ".txt", ".html", ".htm", ".xhtml"].iter().any(|e| name.ends_with(e)) {
            // フォルダ取り込みでは青空文庫の付属ファイル（index.html など）を除く
            if paths.contains(&p) || work_id_from_name(&p).is_some() {
                books.push(p);
            }
        }
    }
    // 作品IDごとに1つ（html > zip > txt）
    let rank = |p: &Path| match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" | "xhtml" => 0,
        "zip" => 1,
        _ => 2,
    };
    let mut best: HashMap<String, PathBuf> = HashMap::new();
    let mut others = Vec::new();
    for p in books {
        match work_id_from_name(&p) {
            Some(id) => {
                let replace = best.get(&id).is_none_or(|cur| rank(&p) < rank(cur));
                if replace {
                    best.insert(id, p);
                }
            }
            None => others.push(p),
        }
    }
    let mut out: Vec<PathBuf> = best.into_values().collect();
    out.sort();
    out.extend(others);
    (out, lists)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(work_id_from_name(Path::new("C:/x/128_ruby_2046.zip")).as_deref(), Some("000128"));
        assert_eq!(work_id_from_name(Path::new("43737_19215.html")).as_deref(), Some("043737"));
        assert_eq!(work_id_from_name(Path::new("rashomon.txt")), None);
        assert!(local_id(b"abc").starts_with("local-"));
    }

    #[test]
    fn decode() {
        assert_eq!(decode_text("あ".as_bytes()), "あ");
        assert_eq!(decode_text(&[0x82, 0xA0]), "あ"); // Shift_JIS
    }
}
