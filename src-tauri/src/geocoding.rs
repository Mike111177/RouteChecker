//! Place search through Nominatim.

use crate::http::ApiClient;
use serde::{Deserialize, Serialize};

const BASE: &str = "https://nominatim.openstreetmap.org";

#[derive(Deserialize)]
struct NominatimPlace {
    lat: String,
    lon: String,
    #[serde(default)]
    name: Option<String>,
    display_name: String,
}

/// Nominatim answers a reverse lookup with either a place or `{"error": ...}`.
#[derive(Deserialize)]
#[serde(untagged)]
enum ReverseResponse {
    Found(NominatimPlace),
    NotFound {
        #[allow(dead_code)]
        error: String,
    },
}

#[derive(Debug, Serialize)]
pub struct Place {
    name: String,
    address: String,
    lat: f64,
    lon: f64,
}

impl NominatimPlace {
    fn into_place(self) -> Option<Place> {
        let name = match self.name.filter(|n| !n.is_empty()) {
            Some(name) => name,
            // Plain street addresses have no name: use "12, High Street".
            None => self
                .display_name
                .split(", ")
                .take(2)
                .collect::<Vec<_>>()
                .join(", "),
        };
        Some(Place {
            name,
            lat: self.lat.parse().ok()?,
            lon: self.lon.parse().ok()?,
            address: self.display_name,
        })
    }
}

pub async fn search(client: &ApiClient, query: &str) -> Result<Vec<Place>, String> {
    let places: Vec<NominatimPlace> = client
        .get(
            &client.nominatim,
            || true,
            &format!("{BASE}/search"),
            &[
                ("q", query.to_owned()),
                ("format", "jsonv2".into()),
                ("limit", "6".into()),
            ],
        )
        .await?;
    Ok(places
        .into_iter()
        .filter_map(NominatimPlace::into_place)
        .collect())
}

pub async fn reverse(client: &ApiClient, lat: f64, lon: f64) -> Result<Option<Place>, String> {
    let response: ReverseResponse = client
        .get(
            &client.nominatim,
            || true,
            &format!("{BASE}/reverse"),
            &[
                ("lat", lat.to_string()),
                ("lon", lon.to_string()),
                ("format", "jsonv2".into()),
            ],
        )
        .await?;
    Ok(match response {
        ReverseResponse::Found(place) => place.into_place(),
        ReverseResponse::NotFound { .. } => None,
    })
}
