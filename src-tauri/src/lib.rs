mod aozora;
mod backup;
mod books;
mod catalog;
mod fonts;
mod net;
mod storage;

use books::{BookMeta, Library, SourceKind};
use catalog::{Catalog, SearchResult};
use net::Net;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use storage::{DataInfo, Storage};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

#[derive(Default)]
struct CatalogState(RwLock<Option<Arc<Catalog>>>);

impl CatalogState {
    fn get(&self) -> Option<Arc<Catalog>> {
        self.0.read().unwrap().clone()
    }
    fn set(&self, c: Catalog) -> Arc<Catalog> {
        let c = Arc::new(c);
        *self.0.write().unwrap() = Some(c.clone());
        c
    }
}

fn catalog_path(root: &Path) -> PathBuf {
    root.join("index").join(catalog::CSV_NAME)
}

fn mtime_ms(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 作品リストの zip / csv から CSV 本体を取り出す
pub fn catalog_csv_from(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !bytes.starts_with(b"PK") {
        return Ok(bytes.to_vec());
    }
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.name().unwrap_or_default().to_ascii_lowercase().ends_with(".csv") {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            return Ok(buf);
        }
    }
    Err("作品リストの zip に CSV がありません".into())
}

/// CSV を保存して読み込む
fn install_catalog(root: &Path, csv: &[u8]) -> Result<Catalog, String> {
    let cat = Catalog::from_csv(csv, books::now_ms())?;
    let path = catalog_path(root);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, csv).map_err(|e| e.to_string())?;
    Ok(cat)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogStatus {
    loaded: bool,
    count: usize,
    updated: Option<u64>,
}

fn status_of(c: Option<&Catalog>) -> CatalogStatus {
    CatalogStatus { loaded: c.is_some(), count: c.map_or(0, |c| c.works.len()), updated: c.map(|c| c.updated) }
}

#[tauri::command]
fn data_info(storage: State<Storage>) -> DataInfo {
    storage.info()
}

#[tauri::command]
fn read_json(storage: State<Storage>, name: String) -> Result<Option<Value>, String> {
    storage.read_json(&name)
}

#[tauri::command]
fn write_json(storage: State<Storage>, name: String, value: Value) -> Result<(), String> {
    storage.write_json(&name, &value)
}

/// 作品リストの状態（未読み込みなら保存済みの CSV を読む）
#[tauri::command]
async fn catalog_status(storage: State<'_, Storage>, cat: State<'_, CatalogState>) -> Result<CatalogStatus, String> {
    if let Some(c) = cat.get() {
        return Ok(status_of(Some(&c)));
    }
    let path = catalog_path(storage.root());
    if !path.exists() {
        return Ok(status_of(None));
    }
    let loaded = tauri::async_runtime::spawn_blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        Catalog::from_csv(&bytes, mtime_ms(&path))
    })
    .await
    .map_err(|e| e.to_string())??;
    let c = cat.set(loaded);
    Ok(status_of(Some(&c)))
}

/// 青空文庫から最新の作品リストを取得する
#[tauri::command]
async fn catalog_update(storage: State<'_, Storage>, net: State<'_, Net>, cat: State<'_, CatalogState>) -> Result<CatalogStatus, String> {
    let bytes = net.get(catalog::LIST_URL).await?;
    let root = storage.root().to_path_buf();
    let c = tauri::async_runtime::spawn_blocking(move || install_catalog(&root, &catalog_csv_from(&bytes)?))
        .await
        .map_err(|e| e.to_string())??;
    let c = cat.set(c);
    Ok(status_of(Some(&c)))
}

#[tauri::command]
fn catalog_search(cat: State<CatalogState>, query: String, kana: String, person_id: String, limit: usize) -> SearchResult {
    match cat.get() {
        Some(c) => c.search(&query, &kana, &person_id, limit.min(1000)),
        None => SearchResult { total: 0, works: Vec::new() },
    }
}

/// 作品をダウンロードして取り込む（XHTML 版優先、無ければテキスト版）
#[tauri::command]
async fn download_work(
    work_id: String,
    storage: State<'_, Storage>,
    net: State<'_, Net>,
    cat: State<'_, CatalogState>,
) -> Result<BookMeta, String> {
    let catalog = cat.get().ok_or("作品リストがありません")?;
    let lib = Library { root: storage.root().to_path_buf() };
    download(&net, &catalog, &lib, &work_id).await
}

/// 作品をダウンロードして保存する（XHTML 版優先、無ければテキスト版）
pub async fn download(net: &Net, catalog: &Catalog, lib: &Library, work_id: &str) -> Result<BookMeta, String> {
    let work = catalog.get(work_id).cloned().ok_or("作品が見つかりません")?;
    let work_id = work_id.to_string();
    if net::allowed(&work.html_url) {
        let bytes = net.get(&work.html_url).await?;
        let src = aozora::xhtml::decode(&bytes);
        // 1回目: 必要な画像（文字に変換できない外字・挿絵）を調べる
        let mut needed: Vec<String> = Vec::new();
        {
            let mut res = |rel: &str| {
                needed.push(rel.to_string());
                None
            };
            aozora::xhtml::parse(&src, &mut res);
        }
        needed.sort();
        needed.dedup();
        let mut images: HashMap<String, String> = HashMap::new();
        for rel in needed.iter().take(60) {
            let url = net::join_url(&work.html_url, rel);
            if let Ok(b) = net.get(&url).await {
                images.insert(rel.clone(), books::data_uri(rel, &b));
            }
        }
        let mut res = |rel: &str| images.get(rel).cloned();
        let parsed = aozora::xhtml::parse(&src, &mut res);
        return lib.save(&work_id, Some(work_id.clone()), &parsed, SourceKind::Xhtml, &bytes, Some(catalog));
    }
    if net::allowed(&work.text_url) {
        let bytes = net.get(&work.text_url).await?;
        let parsed = books::parse_zip(&bytes)?;
        return lib.save(&work_id, Some(work_id.clone()), &parsed, SourceKind::Zip, &bytes, Some(catalog));
    }
    Err("この作品は青空文庫以外のサイトで公開されているため、取り込めません".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResult {
    path: String,
    meta: Option<BookMeta>,
    error: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ImportProgress {
    done: usize,
    total: usize,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportSummary {
    results: Vec<ImportResult>,
    catalog: Option<CatalogStatus>,
}

/// ファイル・フォルダから取り込む（作品リストの zip/csv も可）
#[tauri::command]
async fn import_paths(
    app: AppHandle,
    paths: Vec<String>,
    storage: State<'_, Storage>,
    cat: State<'_, CatalogState>,
) -> Result<ImportSummary, String> {
    let root = storage.root().to_path_buf();
    let catalog_before = cat.get();
    let (summary, new_catalog) = tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let (files, lists) = books::collect_files(&paths);
        let mut catalog = catalog_before;
        let mut new_catalog = None;
        let mut results = Vec::new();
        for l in lists {
            let r = std::fs::read(&l).map_err(|e| e.to_string()).and_then(|b| catalog_csv_from(&b)).and_then(|csv| install_catalog(&root, &csv));
            match r {
                Ok(c) => {
                    let c = Arc::new(c);
                    catalog = Some(c.clone());
                    new_catalog = Some(c);
                }
                Err(e) => results.push(ImportResult { path: l.display().to_string(), meta: None, error: Some(e) }),
            }
        }
        let lib = Library { root: root.clone() };
        let total = files.len();
        for (i, f) in files.iter().enumerate() {
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            let _ = app.emit("import-progress", ImportProgress { done: i, total, name });
            let r = books::parse_local(f).and_then(|(parsed, kind, bytes)| {
                let work_id = books::work_id_from_name(f);
                let id = work_id.clone().unwrap_or_else(|| books::local_id(&bytes));
                lib.save(&id, work_id, &parsed, kind, &bytes, catalog.as_deref())
            });
            let path = f.display().to_string();
            results.push(match r {
                Ok(meta) => ImportResult { path, meta: Some(meta), error: None },
                Err(e) => ImportResult { path, meta: None, error: Some(e) },
            });
        }
        let _ = app.emit("import-progress", ImportProgress { done: total, total, name: String::new() });
        (results, new_catalog)
    })
    .await
    .map_err(|e| e.to_string())?;
    let catalog = new_catalog.map(|c| {
        *cat.0.write().unwrap() = Some(c.clone());
        status_of(Some(&c))
    });
    Ok(ImportSummary { results: summary, catalog })
}

#[tauri::command]
async fn read_book(id: String, storage: State<'_, Storage>) -> Result<String, String> {
    Library { root: storage.root().to_path_buf() }.content(&id)
}

#[tauri::command]
async fn list_fonts() -> Result<Vec<fonts::FontInfo>, String> {
    tauri::async_runtime::spawn_blocking(fonts::japanese_fonts).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_books(storage: State<Storage>) -> Vec<BookMeta> {
    Library { root: storage.root().to_path_buf() }.list()
}

#[tauri::command]
fn delete_book(storage: State<Storage>, id: String) -> Result<(), String> {
    Library { root: storage.root().to_path_buf() }.delete(&id)
}

#[tauri::command]
async fn export_backup(app: AppHandle, storage: State<'_, Storage>, path: String, include_books: bool) -> Result<backup::ExportResult, String> {
    let root = storage.root().to_path_buf();
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || backup::export(&root, Path::new(&path), include_books, &version))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn read_backup(path: String) -> Result<backup::BackupContents, String> {
    tauri::async_runtime::spawn_blocking(move || backup::read(Path::new(&path))).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_backup_books(storage: State<'_, Storage>, path: String) -> Result<Vec<String>, String> {
    let root = storage.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || backup::install_books(&root, Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

/// 開発用（examples/fetch.rs）: Tauri を介さずに取得処理を試す
pub mod dev {
    pub use crate::books::Library;
    pub use crate::catalog::Catalog;
    pub use crate::net::Net;
    pub use crate::{catalog_csv_from, download};
    pub const LIST_URL: &str = crate::catalog::LIST_URL;
}

/// 開発用（examples/convert.rs）
pub fn convert_file_for_dev(path: &Path) -> Result<aozora::Parsed, String> {
    books::parse_local(path).map(|r| r.0)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let storage = Storage::init();
            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("青空書架")
                .inner_size(1200.0, 820.0)
                .min_inner_size(640.0, 480.0)
                // 起動時は最大化（元に戻したときは 1200×820）
                .maximized(true);
            // WebView2 のキャッシュ類も EXE フォルダ内に置き、フォルダごと持ち運べるようにする
            if let Some(dir) = storage.webview_dir() {
                builder = builder.data_directory(dir);
            }
            builder.build()?;
            app.manage(storage);
            app.manage(Net::new());
            app.manage(CatalogState::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            data_info,
            read_json,
            write_json,
            catalog_status,
            catalog_update,
            catalog_search,
            download_work,
            import_paths,
            read_book,
            list_books,
            list_fonts,
            delete_book,
            export_backup,
            read_backup,
            install_backup_books
        ])
        .run(tauri::generate_context!())
        .expect("青空書架の起動に失敗しました");
}
