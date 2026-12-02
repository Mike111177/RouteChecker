//! Requests to the public OSRM servers: time tables, single routes and route lines.

use crate::http::{ApiClient, Service};
use serde::{Deserialize, Serialize};

/// The servers refuse URLs much over 4 KB, which is about this many points.
pub const MAX_POINTS: usize = 150;
/// A point further than this from any road counts as unreachable. OSRM itself
/// snaps any distance, so it would "drive" from London to Honolulu via Lisbon.
pub const MAX_SNAP_M: f64 = 20_000.0;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Car,
    Bike,
    Foot,
}

impl Mode {
    fn base(self) -> &'static str {
        match self {
            Mode::Car => "https://router.project-osrm.org",
            Mode::Bike => "https://routing.openstreetmap.de/routed-bike",
            Mode::Foot => "https://routing.openstreetmap.de/routed-foot",
        }
    }

    fn table_service(self, client: &ApiClient) -> &Service {
        match self {
            Mode::Car => &client.osrm,
            Mode::Bike | Mode::Foot => &client.fossgis_table,
        }
    }

    fn route_service(self, client: &ApiClient) -> &Service {
        match self {
            Mode::Car => &client.osrm,
            Mode::Bike | Mode::Foot => &client.fossgis_route,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Point {
    pub(crate) lat: f64,
    pub(crate) lon: f64,
}

impl Point {
    fn is_valid(self) -> bool {
        (-90.0..=90.0).contains(&self.lat) && (-180.0..=180.0).contains(&self.lon)
    }

    /// OSRM order: longitude first. Also the cache key, so equal points share entries.
    pub fn coordinate(self) -> String {
        format!("{:.6},{:.6}", self.lon, self.lat)
    }
}

pub fn validate(points: &[Point]) -> Result<(), String> {
    if points.iter().all(|p| p.is_valid()) {
        Ok(())
    } else {
        Err("A location has invalid coordinates".into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Commute {
    pub(crate) duration_s: f64,
    pub(crate) distance_m: f64,
    /// How far the worse of the two ends is from the road the router snapped it to.
    pub(crate) snap_m: f64,
    /// For times with traffic: the same route's time without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) no_traffic_s: Option<f64>,
}

/// One entry of a time table.
#[derive(Debug, PartialEq)]
pub enum Cell {
    Found(Option<Commute>),
    /// An end was moved far away. OSRM snaps every point of a table into one
    /// road network, so a list spanning continents moves points across the
    /// ocean. Asking for the pair on its own gives the true answer.
    Moved,
}

#[derive(Deserialize)]
struct Waypoint {
    distance: f64,
}

#[derive(Deserialize)]
struct TableResponse {
    durations: Vec<Vec<Option<f64>>>,
    distances: Vec<Vec<Option<f64>>>,
    sources: Vec<Waypoint>,
    destinations: Vec<Waypoint>,
}

impl TableResponse {
    /// One row per source, one cell per destination.
    fn into_cells(self, sources: usize, destinations: usize) -> Result<Vec<Vec<Cell>>, String> {
        let complete = self.sources.len() == sources
            && self.destinations.len() == destinations
            && self.durations.len() == sources
            && self.distances.len() == sources
            && self
                .durations
                .iter()
                .chain(&self.distances)
                .all(|row| row.len() == destinations);
        if !complete {
            return Err("The routing service returned an incomplete table".into());
        }

        Ok(self
            .durations
            .iter()
            .zip(&self.distances)
            .zip(&self.sources)
            .map(|((durations, distances), source)| {
                durations
                    .iter()
                    .zip(distances)
                    .zip(&self.destinations)
                    .map(|((duration, distance), destination)| {
                        let snap_m = source.distance.max(destination.distance);
                        if snap_m > MAX_SNAP_M {
                            return Cell::Moved;
                        }
                        Cell::Found(duration.zip(*distance).map(|(duration_s, distance_m)| {
                            Commute {
                                duration_s,
                                distance_m,
                                snap_m,
                                no_traffic_s: None,
                            }
                        }))
                    })
                    .collect()
            })
            .collect())
    }
}

/// Also the body of a "no route" error, which has neither field.
#[derive(Deserialize)]
struct RouteResponse {
    #[serde(default)]
    routes: Vec<Route>,
    #[serde(default)]
    waypoints: Vec<Waypoint>,
}

#[derive(Deserialize)]
struct Route {
    duration: f64,
    distance: f64,
    geometry: Option<LineString>,
}

impl RouteResponse {
    fn into_commute(self) -> Option<Commute> {
        let route = self.routes.into_iter().next()?;
        let commute = Commute {
            duration_s: route.duration,
            distance_m: route.distance,
            snap_m: self
                .waypoints
                .iter()
                .map(|w| w.distance)
                .fold(0.0, f64::max),
            no_traffic_s: None,
        };
        (commute.snap_m <= MAX_SNAP_M).then_some(commute)
    }
}

#[derive(Deserialize)]
struct LineString {
    /// GeoJSON order: longitude, latitude.
    coordinates: Vec<[f64; 2]>,
}

fn coordinates(points: impl IntoIterator<Item = Point>) -> String {
    points
        .into_iter()
        .map(Point::coordinate)
        .collect::<Vec<_>>()
        .join(";")
}

fn indexes(range: std::ops::Range<usize>) -> String {
    range.map(|i| i.to_string()).collect::<Vec<_>>().join(";")
}

/// Times from every source to every destination, in one request.
/// Callers keep `sources.len() + destinations.len()` within `MAX_POINTS`.
pub async fn table(
    client: &ApiClient,
    is_wanted: impl Fn() -> bool,
    sources: &[Point],
    destinations: &[Point],
    mode: Mode,
) -> Result<Vec<Vec<Cell>>, String> {
    let points = coordinates(sources.iter().chain(destinations).copied());
    let split = sources.len();
    let response: TableResponse = client
        .get(
            mode.table_service(client),
            is_wanted,
            &format!("{}/table/v1/driving/{points}", mode.base()),
            &[
                ("sources", indexes(0..split)),
                ("destinations", indexes(split..split + destinations.len())),
                ("annotations", "duration,distance".into()),
            ],
        )
        .await?;
    response.into_cells(sources.len(), destinations.len())
}

/// One commute through the route service, which allows more requests than tables.
pub async fn single(
    client: &ApiClient,
    is_wanted: impl Fn() -> bool,
    from: Point,
    to: Point,
    mode: Mode,
) -> Result<Option<Commute>, String> {
    let response: RouteResponse = client
        .get(
            mode.route_service(client),
            is_wanted,
            &format!(
                "{}/route/v1/driving/{}",
                mode.base(),
                coordinates([from, to])
            ),
            &[("overview", "false".into())],
        )
        .await?;
    Ok(response.into_commute())
}

/// The route as latitude/longitude pairs, the order Leaflet expects.
pub async fn geometry(
    client: &ApiClient,
    from: Point,
    to: Point,
    mode: Mode,
) -> Result<Vec<[f64; 2]>, String> {
    validate(&[from, to])?;
    let response: RouteResponse = client
        .get(
            mode.route_service(client),
            || true,
            &format!(
                "{}/route/v1/driving/{}",
                mode.base(),
                coordinates([from, to])
            ),
            &[
                ("overview", "full".into()),
                ("geometries", "geojson".into()),
            ],
        )
        .await?;
    let line = response
        .routes
        .into_iter()
        .next()
        .and_then(|route| route.geometry)
        .ok_or("No route found")?;
    Ok(line
        .coordinates
        .into_iter()
        .map(|[lon, lat]| [lat, lon])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(lat: f64, lon: f64) -> Point {
        Point { lat, lon }
    }

    fn response(json: &str) -> TableResponse {
        serde_json::from_str(json).unwrap()
    }

    fn commute(duration_s: f64, distance_m: f64, snap_m: f64) -> Commute {
        Commute {
            duration_s,
            distance_m,
            snap_m,
            no_traffic_s: None,
        }
    }

    #[test]
    fn coordinates_are_longitude_first() {
        assert_eq!(
            coordinates([point(51.5, -0.12), point(48.0, 2.0)]),
            "-0.120000,51.500000;2.000000,48.000000"
        );
        assert_eq!(indexes(2..5), "2;3;4");
    }

    #[test]
    fn rejects_out_of_range_points() {
        assert!(validate(&[point(91.0, 0.0)]).is_err());
        assert!(validate(&[point(0.0, f64::NAN)]).is_err());
        assert!(validate(&[point(90.0, -180.0)]).is_ok());
    }

    #[test]
    fn tables_become_rows_of_cells() {
        let cells = response(
            r#"{"durations":[[60.0,null,90.0],[30.0,40.0,50.0]],
                "distances":[[500.0,null,700.0],[300.0,400.0,500.0]],
                "sources":[{"distance":2.0},{"distance":30000.0}],
                "destinations":[{"distance":7.0},{"distance":1.0},{"distance":14000000.0}]}"#,
        )
        .into_cells(2, 3)
        .unwrap();
        assert_eq!(
            cells,
            vec![
                vec![
                    Cell::Found(Some(commute(60.0, 500.0, 7.0))),
                    Cell::Found(None),
                    Cell::Moved
                ],
                vec![Cell::Moved, Cell::Moved, Cell::Moved],
            ]
        );
    }

    #[test]
    fn short_tables_are_an_error() {
        let short = response(
            r#"{"durations":[[60.0]],"distances":[[500.0]],
                "sources":[{"distance":2.0}],"destinations":[{"distance":7.0}]}"#,
        );
        assert!(short.into_cells(1, 2).is_err());
    }

    #[test]
    fn route_responses_become_commutes() {
        let found: RouteResponse = serde_json::from_str(
            r#"{"code":"Ok","routes":[{"duration":600.0,"distance":4000.0}],
                "waypoints":[{"distance":3.0},{"distance":12.0}]}"#,
        )
        .unwrap();
        assert_eq!(found.into_commute(), Some(commute(600.0, 4000.0, 12.0)));

        let none: RouteResponse =
            serde_json::from_str(r#"{"code":"NoRoute","message":"Impossible route"}"#).unwrap();
        assert_eq!(none.into_commute(), None);
    }
}
