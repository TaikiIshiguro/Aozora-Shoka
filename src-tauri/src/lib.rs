mod storage;

use serde_json::Value;
use storage::{DataInfo, Storage};
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder};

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let storage = Storage::init();
            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("青空書架")
                .inner_size(1200.0, 820.0)
                .min_inner_size(640.0, 480.0);
            // WebView2 のキャッシュ類も EXE フォルダ内に置き、フォルダごと持ち運べるようにする
            if let Some(dir) = storage.webview_dir() {
                builder = builder.data_directory(dir);
            }
            builder.build()?;
            app.manage(storage);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![data_info, read_json, write_json])
        .run(tauri::generate_context!())
        .expect("青空書架の起動に失敗しました");
}
