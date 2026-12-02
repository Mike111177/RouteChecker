//! Commands callable from the frontend with `invoke`.

use crate::{
    commutes::{Channel, Commutes, Matrix, Traffic},
    geocoding::{self, Place},
    http::ApiClient,
    routing::{Mode, Point},
    tomtom::{Status, TomTom},
};
use tauri::State;

#[tauri::command]
pub async fn search_places(
    client: State<'_, ApiClient>,
    query: String,
) -> Result<Vec<Place>, String> {
    geocoding::search(&client, &query).await
}

#[tauri::command]
pub async fn reverse_geocode(
    client: State<'_, ApiClient>,
    lat: f64,
    lon: f64,
) -> Result<Option<Place>, String> {
    geocoding::reverse(&client, lat, lon).await
}

/// Times from every origin to every destination. `traffic` asks for typical
/// traffic from TomTom, one departure per destination; it is only used for
/// driving on the list channel.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn commute_matrix(
    client: State<'_, ApiClient>,
    commutes: State<'_, Commutes>,
    tomtom: State<'_, TomTom>,
    origins: Vec<Point>,
    destinations: Vec<Point>,
    mode: Mode,
    channel: Channel,
    traffic: Option<Vec<Traffic>>,
) -> Result<Matrix, String> {
    commutes
        .matrix(
            &client,
            &tomtom,
            &origins,
            &destinations,
            mode,
            channel,
            traffic.as_deref(),
        )
        .await
}

/// How many travel times are cached.
#[tauri::command]
pub fn cache_size(commutes: State<'_, Commutes>) -> usize {
    commutes.len()
}

/// Deletes every cached travel time, in memory and on disk.
#[tauri::command]
pub fn clear_cache(commutes: State<'_, Commutes>) -> Result<(), String> {
    commutes.clear()
}

#[tauri::command]
pub async fn route_geometry(
    client: State<'_, ApiClient>,
    commutes: State<'_, Commutes>,
    tomtom: State<'_, TomTom>,
    from: Point,
    to: Point,
    mode: Mode,
    traffic: Option<Traffic>,
) -> Result<Vec<[f64; 2]>, String> {
    commutes
        .geometry(&client, &tomtom, from, to, mode, traffic.as_ref())
        .await
}

/// Whether a TomTom key is saved, and this month's use of it. Never the key itself.
#[tauri::command]
pub fn tomtom_status(tomtom: State<'_, TomTom>) -> Status {
    tomtom.status()
}

/// Checks a key with one short request, then saves it. `None` removes the saved key.
#[tauri::command]
pub async fn set_tomtom_key(
    client: State<'_, ApiClient>,
    tomtom: State<'_, TomTom>,
    key: Option<String>,
) -> Result<Status, String> {
    match key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(key) => {
            tomtom.check_key(&client, key).await?;
            tomtom.store_key(Some(key))?;
        }
        None => tomtom.store_key(None)?,
    }
    Ok(tomtom.status())
}
