mod convert;
mod engines;
mod formats;
mod packs;

use convert::{FileInfo, Output};
use tauri::Manager;

fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> impl std::future::Future<Output = T> {
    async move {
        tauri::async_runtime::spawn_blocking(f)
            .await
            .expect("conversion worker panicked")
    }
}

#[tauri::command]
fn inspect_files(paths: Vec<String>) -> Vec<FileInfo> {
    paths.iter().filter_map(|p| convert::inspect(p)).collect()
}

#[tauri::command]
async fn thumbnail(app: tauri::AppHandle, path: String) -> Option<String> {
    let cache = app.path().app_cache_dir().ok()?;
    blocking(move || convert::thumbnail(&path, &cache)).await
}

#[tauri::command]
async fn convert_file(path: String, target: String, quality: formats::Quality) -> Result<Output, String> {
    blocking(move || convert::convert(&path, &target, quality)).await
}

#[tauri::command]
async fn move_outputs(paths: Vec<String>, dest: String) -> Result<Vec<String>, String> {
    blocking(move || convert::move_outputs(&paths, &dest)).await
}

#[tauri::command]
fn list_packs() -> Vec<packs::PackStatus> {
    packs::list()
}

#[tauri::command]
async fn install_pack(app: tauri::AppHandle, id: String) -> Result<(), String> {
    blocking(move || packs::install(&app, &id)).await
}

#[tauri::command]
fn cancel_pack_install(id: String) {
    packs::cancel(&id);
}

#[tauri::command]
async fn remove_pack(id: String) -> Result<(), String> {
    blocking(move || packs::remove(&id)).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Ok(dir) = app.path().app_data_dir() {
                engines::set_pack_root(dir.join("packs"));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            inspect_files,
            thumbnail,
            convert_file,
            move_outputs,
            list_packs,
            install_pack,
            cancel_pack_install,
            remove_pack
        ])
        .run(tauri::generate_context!())
        .expect("error while running Easy2File Converter");
}
