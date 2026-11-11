use tauri::Manager;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

/// 在指定的子 webview（按 label 定位）内执行 JS。
///
/// 前端 JS API 只暴露了子 webview 的位置/尺寸/显隐能力，没有提供执行脚本的入口，
/// 因此注入类能力必须经由 Rust 侧转发（等效 Electron 的 webview.executeJavaScript）。
#[tauri::command]
fn ai_webview_eval(app: tauri::AppHandle, label: String, script: String) -> Result<(), String> {
    let webview = app
        .get_webview(&label)
        .ok_or_else(|| format!("webview `{label}` 不存在"))?;
    webview.eval(script).map_err(|err| err.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet, ai_webview_eval])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
