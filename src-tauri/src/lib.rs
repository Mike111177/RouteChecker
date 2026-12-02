mod commands;
mod commutes;
mod geocoding;
mod http;
mod routing;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let client = http::ApiClient::new().expect("failed to build HTTP client");

    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(client)
        .setup(|app| {
            let file = app
                .path()
                .app_cache_dir()
                .ok()
                .map(|d| d.join("commutes.json"));
            app.manage(commutes::Commutes::load(file));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search_places,
            commands::reverse_geocode,
            commands::commute_matrix,
            commands::cache_size,
            commands::clear_cache,
            commands::route_geometry,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
