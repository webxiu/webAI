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

/// 清理单个子 webview 当前站点的缓存，并刷新页面：
/// 1. 经原生 cookie 存储删除该站点（含子域）的 cookie（HttpOnly 的 JS 删不掉）；
/// 2. 在页面内清空 localStorage / sessionStorage / Cache Storage / IndexedDB / Service Worker；
/// 3. 刷新页面。
///
/// Windows 上 cookie API 在同步命令里会死锁，必须放到独立线程的 async 命令里执行。
#[tauri::command]
async fn ai_webview_clear_cache(app: tauri::AppHandle, label: String) -> Result<(), String> {
    const CLEAR_SCRIPT: &str = r#"
(async () => {
  try {
    localStorage.clear();
    sessionStorage.clear();
    document.cookie.split(";").forEach((item) => {
      const name = item.split("=")[0].trim();
      if (!name) return;
      document.cookie = name + "=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/";
      document.cookie = name + "=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/; domain=" + location.hostname;
    });
    if (window.caches) {
      const keys = await caches.keys();
      await Promise.all(keys.map((key) => caches.delete(key)));
    }
    if (window.indexedDB && indexedDB.databases) {
      const dbs = await indexedDB.databases();
      await Promise.all(
        dbs.map(
          (db) =>
            db.name &&
            new Promise((resolve) => {
              const req = indexedDB.deleteDatabase(db.name);
              req.onsuccess = req.onerror = req.onblocked = () => resolve(true);
            })
        )
      );
    }
    if (navigator.serviceWorker) {
      const regs = await navigator.serviceWorker.getRegistrations();
      await Promise.all(regs.map((reg) => reg.unregister()));
    }
  } catch (err) {
    console.warn("[webAI] 清理页面缓存失败", err);
  }
  location.reload();
})();
"#;

    tauri::async_runtime::spawn_blocking(move || {
        let webview = app
            .get_webview(&label)
            .ok_or_else(|| format!("webview `{label}` 不存在"))?;

        // 按当前页面域名删除 cookie：cookie 的 domain 可能是父域（如 .deepseek.com）
        if let Ok(url) = webview.url() {
            if let Some(host) = url.host_str() {
                let cookies = webview.cookies().map_err(|err| err.to_string())?;
                for cookie in cookies {
                    let matched = match cookie.domain() {
                        Some(domain) => {
                            let domain = domain.trim_start_matches('.').to_ascii_lowercase();
                            host.eq_ignore_ascii_case(&domain)
                                || host.to_ascii_lowercase().ends_with(&format!(".{domain}"))
                        }
                        None => true,
                    };
                    if matched {
                        let _ = webview.delete_cookie(cookie);
                    }
                }
            }
        }

        webview.eval(CLEAR_SCRIPT).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            ai_webview_eval,
            ai_webview_clear_cache
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
