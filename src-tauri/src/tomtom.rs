//! Driving times with typical traffic from TomTom, using the user's own key.
//!
//! Used only for the times from the user's starts to their places, never the
//! heatmap, and capped below the free monthly allowance.

use crate::{
    http::ApiClient,
    routing::{Commute, MAX_SNAP_M, Point},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const BASE: &str = "https://api.tomtom.com/routing/1/calculateRoute";
/// TomTom's free Routing API allowance.
const FREE_PER_MONTH: u32 = 20_000;
/// Stop a little short of it, so the user is never billed.
pub const LIMIT_PER_MONTH: u32 = 19_000;
/// The credential's user name in the OS credential store.
const KEY_ENTRY: &str = "tomtom-api-key";

#[derive(Default, Serialize, Deserialize)]
struct Usage {
    /// "2026-12"
    month: String,
    requests: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    has_key: bool,
    used_this_month: u32,
    limit: u32,
    free_allowance: u32,
}

pub struct TomTom {
    key: Mutex<Option<String>>,
    /// The app identifier, so a test build keeps its own credential.
    credential_service: String,
    usage: Mutex<Usage>,
    usage_file: Option<PathBuf>,
}

/// Year and month in UTC, from days since 1970 (Howard Hinnant's civil_from_days).
fn current_month() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}")
}

impl TomTom {
    pub fn load(credential_service: String, usage_file: Option<PathBuf>) -> Self {
        let key = keyring::Entry::new(&credential_service, KEY_ENTRY)
            .and_then(|entry| entry.get_password())
            .ok()
            .filter(|key| !key.is_empty());
        let usage = usage_file
            .as_ref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            key: Mutex::new(key),
            credential_service,
            usage: Mutex::new(usage),
            usage_file,
        }
    }

    pub fn has_key(&self) -> bool {
        self.key.lock().unwrap().is_some()
    }

    pub fn status(&self) -> Status {
        let usage = self.usage.lock().unwrap();
        let month = current_month();
        Status {
            has_key: self.has_key(),
            used_this_month: if usage.month == month {
                usage.requests
            } else {
                0
            },
            limit: LIMIT_PER_MONTH,
            free_allowance: FREE_PER_MONTH,
        }
    }

    /// Saves the key in the OS credential store, or removes it.
    pub fn store_key(&self, key: Option<&str>) -> Result<(), String> {
        let entry = keyring::Entry::new(&self.credential_service, KEY_ENTRY)
            .map_err(|e| format!("Could not open the credential store: {e}"))?;
        match key {
            Some(key) => entry
                .set_password(key)
                .map_err(|e| format!("Could not save the key: {e}"))?,
            None => match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(format!("Could not remove the key: {e}")),
            },
        }
        *self.key.lock().unwrap() = key.map(str::to_owned);
        Ok(())
    }

    /// Counts one request against this month, refusing once the limit is reached.
    fn count_request(&self) -> Result<(), String> {
        let mut usage = self.usage.lock().unwrap();
        let month = current_month();
        if usage.month != month {
            *usage = Usage { month, requests: 0 };
        }
        if usage.requests >= LIMIT_PER_MONTH {
            return Err(format!(
                "this month's TomTom requests reached {LIMIT_PER_MONTH}, just under the free \
                 {FREE_PER_MONTH}. Traffic times return next month"
            ));
        }
        usage.requests += 1;
        if let (Some(file), Ok(bytes)) = (&self.usage_file, serde_json::to_vec(&*usage)) {
            if let Some(dir) = file.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(file, bytes);
        }
        Ok(())
    }

    /// One drive with traffic, using the saved key: the time and the route line.
    pub async fn route(
        &self,
        client: &ApiClient,
        is_wanted: impl Fn() -> bool,
        from: Point,
        to: Point,
        depart_at: &str,
    ) -> Result<(Option<Commute>, Vec<[f64; 2]>), String> {
        let key = self
            .key
            .lock()
            .unwrap()
            .clone()
            .ok_or("no TomTom key is saved")?;
        self.count_request()?;
        request(client, is_wanted, &key, from, to, depart_at).await
    }

    /// Tries a short drive with a key before it is saved.
    pub async fn check_key(&self, client: &ApiClient, key: &str) -> Result<(), String> {
        self.count_request()?;
        // Two points a few streets apart in central Amsterdam, where TomTom is based.
        let from = Point {
            lat: 52.37245,
            lon: 4.89406,
        };
        let to = Point {
            lat: 52.37940,
            lon: 4.90000,
        };
        request(client, || true, key, from, to, "now")
            .await
            .map(|_| ())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    #[serde(default)]
    routes: Vec<Route>,
    /// Set on errors, which come with HTTP 400.
    detailed_error: Option<DetailedError>,
}

#[derive(Deserialize)]
struct DetailedError {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct Route {
    summary: Summary,
    #[serde(default)]
    legs: Vec<Leg>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    length_in_meters: f64,
    /// With traffic: typical traffic for a future departure.
    travel_time_in_seconds: f64,
    /// The same route without traffic, returned with computeTravelTimeFor=all.
    #[serde(default)]
    no_traffic_travel_time_in_seconds: Option<f64>,
}

#[derive(Deserialize)]
struct Leg {
    #[serde(default)]
    points: Vec<LatLon>,
}

#[derive(Deserialize)]
struct LatLon {
    latitude: f64,
    longitude: f64,
}

/// Straight-line distance in metres.
fn metres(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lon1) = (a.0.to_radians(), a.1.to_radians());
    let (lat2, lon2) = (b.0.to_radians(), b.1.to_radians());
    let h = ((lat2 - lat1) / 2.0).sin().powi(2)
        + lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().asin()
}

impl Response {
    fn into_result(
        self,
        from: Point,
        to: Point,
    ) -> Result<(Option<Commute>, Vec<[f64; 2]>), String> {
        let Some(route) = self.routes.into_iter().next() else {
            return match self.detailed_error {
                // No road route, or a point too far from any road.
                Some(e) if e.code == "NO_ROUTE_FOUND" || e.message.contains("road") => {
                    Ok((None, Vec::new()))
                }
                Some(e) => Err(format!("TomTom: {}", e.message)),
                None => Ok((None, Vec::new())),
            };
        };
        let line: Vec<[f64; 2]> = route
            .legs
            .into_iter()
            .flat_map(|leg| leg.points)
            .map(|p| [p.latitude, p.longitude])
            .collect();
        // How far the route starts and ends from the chosen points.
        let snap_m = match (line.first(), line.last()) {
            (Some(a), Some(b)) => metres((from.lat, from.lon), (a[0], a[1]))
                .max(metres((to.lat, to.lon), (b[0], b[1]))),
            _ => 0.0,
        };
        let commute = Commute {
            duration_s: route.summary.travel_time_in_seconds,
            distance_m: route.summary.length_in_meters,
            snap_m,
            no_traffic_s: route.summary.no_traffic_travel_time_in_seconds,
        };
        Ok(((snap_m <= MAX_SNAP_M).then_some(commute), line))
    }
}

async fn request(
    client: &ApiClient,
    is_wanted: impl Fn() -> bool,
    key: &str,
    from: Point,
    to: Point,
    depart_at: &str,
) -> Result<(Option<Commute>, Vec<[f64; 2]>), String> {
    // TomTom takes latitude first.
    let url = format!(
        "{BASE}/{:.6},{:.6}:{:.6},{:.6}/json",
        from.lat, from.lon, to.lat, to.lon
    );
    let response: Response = client
        .get(
            &client.tomtom,
            is_wanted,
            &url,
            &[
                ("key", key.to_owned()),
                ("travelMode", "car".into()),
                ("traffic", "true".into()),
                ("departAt", depart_at.to_owned()),
                ("routeRepresentation", "polyline".into()),
                // Also the time without traffic, to show what traffic adds.
                ("computeTravelTimeFor", "all".into()),
            ],
        )
        .await
        .map_err(|e| {
            // TomTom answers an unknown key with 401, an unauthorised one with 403.
            if e.contains("401") || e.contains("403") {
                "TomTom did not accept the key. Check it and try again".to_owned()
            } else {
                format!("TomTom: {e}")
            }
        })?;
    response.into_result(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: Point = Point {
        lat: 52.0,
        lon: 4.0,
    };
    const TO: Point = Point {
        lat: 52.01,
        lon: 4.01,
    };

    fn parse(json: &str) -> Result<(Option<Commute>, Vec<[f64; 2]>), String> {
        serde_json::from_str::<Response>(json)
            .unwrap()
            .into_result(FROM, TO)
    }

    #[test]
    fn routes_give_a_time_and_a_line() {
        let (commute, line) = parse(
            r#"{"formatVersion":"0.0.12","routes":[{"summary":{"lengthInMeters":1500,
                "travelTimeInSeconds":300,"trafficDelayInSeconds":20,
                "noTrafficTravelTimeInSeconds":240},
                "legs":[{"points":[{"latitude":52.0,"longitude":4.0},
                {"latitude":52.01,"longitude":4.01}]}]}]}"#,
        )
        .unwrap();
        let commute = commute.unwrap();
        assert_eq!((commute.duration_s, commute.distance_m), (300.0, 1500.0));
        assert_eq!(commute.no_traffic_s, Some(240.0));
        assert!(commute.snap_m < 1.0);
        assert_eq!(line, vec![[52.0, 4.0], [52.01, 4.01]]);
    }

    #[test]
    fn no_route_is_none_but_other_errors_are_errors() {
        let no_route = parse(
            r#"{"detailedError":{"code":"NO_ROUTE_FOUND","message":"No valid route could be found."}}"#,
        );
        assert!(matches!(no_route, Ok((None, _))));
        let bad = parse(r#"{"detailedError":{"code":"INVALID_REQUEST","message":"Bad departAt"}}"#);
        assert_eq!(bad.unwrap_err(), "TomTom: Bad departAt");
    }

    #[test]
    fn months_are_formatted() {
        let month = current_month();
        assert_eq!(month.len(), 7);
        assert_eq!(&month[4..5], "-");
    }

    #[test]
    fn distances_are_roughly_right() {
        // One degree of latitude is about 111 km.
        let d = metres((52.0, 4.0), (53.0, 4.0));
        assert!((d - 111_195.0).abs() < 100.0);
    }
}
