mod commands;
mod commutes;
mod geocoding;
mod http;
mod routing;
mod tomtom;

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
            let cache = app.path().app_cache_dir().ok();
            // Replaced by v2, which also keeps each route's time without traffic.
            if let Some(dir) = &cache {
                let _ = std::fs::remove_file(dir.join("commutes-traffic.json"));
            }
            app.manage(commutes::Commutes::load(
                cache.as_ref().map(|d| d.join("commutes.json")),
                cache.as_ref().map(|d| d.join("commutes-traffic-v2.json")),
            ));
            // The credential is named after the app identifier, so a test build
            // never reads or replaces the real one.
            let identifier = app.config().identifier.clone();
            let usage = app
                .path()
                .app_data_dir()
                .ok()
                .map(|d| d.join("tomtom-usage.json"));
            app.manage(tomtom::TomTom::load(identifier, usage));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search_places,
            commands::reverse_geocode,
            commands::commute_matrix,
            commands::cache_size,
            commands::clear_cache,
            commands::route_geometry,
            commands::tomtom_status,
            commands::set_tomtom_key,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
