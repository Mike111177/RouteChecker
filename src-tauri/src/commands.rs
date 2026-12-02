//! Commands callable from the frontend with `invoke`.

use crate::{
    commutes::{Channel, Commutes},
    geocoding::{self, Place},
    http::ApiClient,
    routing::{self, Commute, Mode, Point},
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

/// One row per origin, one entry per destination, `None` where there is no route.
#[tauri::command]
pub async fn commute_matrix(
    client: State<'_, ApiClient>,
    commutes: State<'_, Commutes>,
    origins: Vec<Point>,
    destinations: Vec<Point>,
    mode: Mode,
    channel: Channel,
) -> Result<Vec<Vec<Option<Commute>>>, String> {
    commutes
        .matrix(&client, &origins, &destinations, mode, channel)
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
    from: Point,
    to: Point,
    mode: Mode,
) -> Result<Vec<[f64; 2]>, String> {
    routing::geometry(&client, from, to, mode).await
}
