//! Travel times between many points, cached on disk so that the slow public
//! servers are asked about each pair only once.
//!
//! Driving times from the user's starts can instead come from TomTom with
//! typical traffic, when the user has saved a key. The heatmap never uses it.

use crate::{
    http::ApiClient,
    routing::{self, Cell, Commute, MAX_POINTS, Mode, Point, validate},
    tomtom::TomTom,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    hash::Hash,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// Roads change, so entries older than this are fetched again.
const MAX_AGE_DAYS: u32 = 90;
const MAX_ENTRIES: usize = 300_000;
/// Destinations per request, leaving the rest of `MAX_POINTS` for sources.
const MAX_DESTINATIONS: usize = 50;
/// Route lines from TomTom, kept in memory only.
const MAX_LINES: usize = 500;

/// Requests on one channel replace that channel's earlier waiting requests,
/// so the heatmap and the list of starts do not cancel each other.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    List,
    Heatmap,
}

/// Typical traffic for a departure time, from TomTom.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Traffic {
    /// What the cached times are kept under, so they last from week to week:
    /// "08:00" for a Tuesday, or "6-10:00" with the weekday (0 is Sunday) for other days.
    time: String,
    /// "2026-12-08T08:00:00", the next such departure, in the start's local time.
    depart_at: String,
}

impl Traffic {
    fn validate(&self) -> Result<(), String> {
        let digits = |s: &str, pattern: &str| {
            s.len() == pattern.len()
                && s.chars()
                    .zip(pattern.chars())
                    .all(|(c, p)| if p == '9' { c.is_ascii_digit() } else { c == p })
        };
        let time = digits(&self.time, "99:99") || digits(&self.time, "9-99:99");
        if time && digits(&self.depart_at, "9999-99-99T99:99:99") {
            Ok(())
        } else {
            Err("Invalid departure time".into())
        }
    }
}

/// One row per origin, one entry per destination, `None` where there is no route.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Matrix {
    rows: Vec<Vec<Option<Commute>>>,
    /// Whether the times include traffic.
    traffic: bool,
    /// Why traffic was asked for but not used.
    note: Option<String>,
}

type Key = (Mode, String, String);
/// Departure time, from, to.
type TrafficKey = (String, String, String);

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    commute: Option<Commute>,
    /// Days since 1970, when it was fetched.
    day: u32,
}

fn today() -> u32 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (seconds / 86_400) as u32
}

/// A cache of times kept in one file.
struct Store<K> {
    entries: Mutex<HashMap<K, Entry>>,
    changed: AtomicBool,
    file: Option<PathBuf>,
}

impl<K: Eq + Hash + Clone + Serialize + for<'de> Deserialize<'de>> Store<K> {
    /// A missing or unreadable file just means starting empty.
    fn load(file: Option<PathBuf>) -> Self {
        let oldest = today().saturating_sub(MAX_AGE_DAYS);
        let entries = file
            .as_ref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<(K, Entry)>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, entry)| entry.day >= oldest)
            .collect();
        Self {
            entries: Mutex::new(entries),
            changed: AtomicBool::new(false),
            file,
        }
    }

    fn save(&self) -> Result<(), String> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if !self.changed.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        let bytes = {
            let entries = self.entries.lock().unwrap();
            let list: Vec<(&K, &Entry)> = entries.iter().collect();
            serde_json::to_vec(&list).map_err(|e| e.to_string())?
        };
        // Write then rename, so a crash cannot leave a half-written cache.
        let partial = file.with_extension("json.partial");
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&partial, bytes).map_err(|e| e.to_string())?;
        fs::rename(&partial, file).map_err(|e| e.to_string())
    }

    fn clear(&self) -> Result<(), String> {
        self.entries.lock().unwrap().clear();
        self.changed.store(false, Ordering::SeqCst);
        match &self.file {
            Some(file) if file.exists() => fs::remove_file(file).map_err(|e| e.to_string()),
            _ => Ok(()),
        }
    }

    fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    fn contains(&self, key: &K) -> bool {
        self.entries.lock().unwrap().contains_key(key)
    }

    fn get(&self, key: &K) -> Option<Commute> {
        self.entries
            .lock()
            .unwrap()
            .get(key)
            .and_then(|e| e.commute.clone())
    }

    fn insert(&self, key: K, commute: Option<Commute>) {
        let mut entries = self.entries.lock().unwrap();
        if entries.len() >= MAX_ENTRIES {
            let recent = today().saturating_sub(7);
            entries.retain(|_, entry| entry.day >= recent);
            if entries.len() >= MAX_ENTRIES {
                entries.clear();
            }
        }
        entries.insert(
            key,
            Entry {
                commute,
                day: today(),
            },
        );
        self.changed.store(true, Ordering::SeqCst);
    }
}

pub struct Commutes {
    plain: Store<Key>,
    traffic: Store<TrafficKey>,
    lines: Mutex<HashMap<TrafficKey, Vec<[f64; 2]>>>,
    latest: [AtomicU64; 2],
}

impl Commutes {
    pub fn load(plain_file: Option<PathBuf>, traffic_file: Option<PathBuf>) -> Self {
        Self {
            plain: Store::load(plain_file),
            traffic: Store::load(traffic_file),
            lines: Mutex::new(HashMap::new()),
            latest: Default::default(),
        }
    }

    fn save(&self) -> Result<(), String> {
        let plain = self.plain.save();
        self.traffic.save()?;
        plain
    }

    /// How many pairs are cached.
    pub fn len(&self) -> usize {
        self.plain.len() + self.traffic.len()
    }

    /// Forgets every cached time, in memory and on disk, and stops requests
    /// still waiting their turn.
    pub fn clear(&self) -> Result<(), String> {
        for counter in &self.latest {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        self.lines.lock().unwrap().clear();
        let plain = self.plain.clear();
        self.traffic.clear()?;
        plain
    }

    /// Times from every origin to every destination. Only pairs not in the
    /// cache are fetched. `traffic`, when given, has one departure per
    /// destination: the time the user usually leaves for that place.
    #[allow(clippy::too_many_arguments)]
    pub async fn matrix(
        &self,
        client: &ApiClient,
        tomtom: &TomTom,
        origins: &[Point],
        destinations: &[Point],
        mode: Mode,
        channel: Channel,
        traffic: Option<&[Traffic]>,
    ) -> Result<Matrix, String> {
        validate(origins)?;
        validate(destinations)?;
        let counter = &self.latest[channel as usize];
        let request = counter.fetch_add(1, Ordering::SeqCst) + 1;
        let is_wanted = || counter.load(Ordering::SeqCst) == request;

        let mut note = None;
        if let (Channel::List, Mode::Car, Some(traffic)) = (channel, mode, traffic) {
            if traffic.len() != destinations.len() {
                return Err("Expected one departure time per place".into());
            }
            for departure in traffic {
                departure.validate()?;
            }
            if tomtom.has_key() {
                let fetched = self
                    .fetch_traffic(client, tomtom, &is_wanted, origins, destinations, traffic)
                    .await;
                let saved = self.save();
                match fetched {
                    Ok(()) => {
                        saved?;
                        return Ok(Matrix {
                            rows: origins
                                .iter()
                                .map(|from| {
                                    destinations
                                        .iter()
                                        .zip(traffic)
                                        .map(|(to, departure)| {
                                            self.traffic.get(&(
                                                departure.time.clone(),
                                                from.coordinate(),
                                                to.coordinate(),
                                            ))
                                        })
                                        .collect()
                                })
                                .collect(),
                            traffic: true,
                            note: None,
                        });
                    }
                    Err(e) if !is_wanted() => return Err(e),
                    // Fall back to times without traffic, and say why.
                    Err(e) => note = Some(format!("Driving times are without traffic: {e}.")),
                }
            }
        }

        let key = |from: Point, to: Point| (mode, from.coordinate(), to.coordinate());
        let (sources, targets) = missing(origins, destinations, |f, t| {
            self.plain.contains(&key(f, t))
        });
        let fetched = self
            .fetch(client, &is_wanted, &sources, &targets, mode, channel)
            .await;
        // Keep whatever was fetched, even if a later request failed.
        let saved = self.save();
        fetched?;
        saved?;
        Ok(Matrix {
            rows: rows(origins, destinations, |f, t| self.plain.get(&key(f, t))),
            traffic: false,
            note,
        })
    }

    async fn fetch_traffic(
        &self,
        client: &ApiClient,
        tomtom: &TomTom,
        is_wanted: &impl Fn() -> bool,
        origins: &[Point],
        destinations: &[Point],
        traffic: &[Traffic],
    ) -> Result<(), String> {
        for &from in origins {
            for (&to, departure) in destinations.iter().zip(traffic) {
                let key = (departure.time.clone(), from.coordinate(), to.coordinate());
                if self.traffic.contains(&key) {
                    continue;
                }
                let (commute, line) = tomtom
                    .route(client, is_wanted, from, to, &departure.depart_at)
                    .await?;
                self.keep_line(key.clone(), line);
                self.traffic.insert(key, commute);
            }
        }
        Ok(())
    }

    fn keep_line(&self, key: TrafficKey, line: Vec<[f64; 2]>) {
        if line.is_empty() {
            return;
        }
        let mut lines = self.lines.lock().unwrap();
        if lines.len() >= MAX_LINES {
            lines.clear();
        }
        lines.insert(key, line);
    }

    /// The route line for one start and place. With traffic it is TomTom's
    /// route, so the line matches the time shown.
    pub async fn geometry(
        &self,
        client: &ApiClient,
        tomtom: &TomTom,
        from: Point,
        to: Point,
        mode: Mode,
        traffic: Option<&Traffic>,
    ) -> Result<Vec<[f64; 2]>, String> {
        if let (Mode::Car, Some(traffic)) = (mode, traffic) {
            traffic.validate()?;
            if tomtom.has_key() {
                let key = (traffic.time.clone(), from.coordinate(), to.coordinate());
                if let Some(line) = self.lines.lock().unwrap().get(&key) {
                    return Ok(line.clone());
                }
                // On any TomTom problem, draw the line without traffic instead.
                if let Ok((commute, line)) = tomtom
                    .route(client, || true, from, to, &traffic.depart_at)
                    .await
                {
                    self.traffic.insert(key.clone(), commute);
                    let _ = self.save();
                    self.keep_line(key, line.clone());
                    if !line.is_empty() {
                        return Ok(line);
                    }
                }
            }
        }
        routing::geometry(client, from, to, mode).await
    }

    async fn fetch(
        &self,
        client: &ApiClient,
        is_wanted: &impl Fn() -> bool,
        sources: &[Point],
        targets: &[Point],
        mode: Mode,
        channel: Channel,
    ) -> Result<(), String> {
        let key = |from: Point, to: Point| (mode, from.coordinate(), to.coordinate());
        let mut moved = Vec::new();
        for target_batch in targets.chunks(MAX_DESTINATIONS) {
            for source_batch in sources.chunks(MAX_POINTS - target_batch.len()) {
                let rows =
                    routing::table(client, is_wanted, source_batch, target_batch, mode).await?;
                for (&from, row) in source_batch.iter().zip(rows) {
                    for (&to, cell) in target_batch.iter().zip(row) {
                        match (cell, channel) {
                            (Cell::Found(commute), _) => self.plain.insert(key(from, to), commute),
                            // Too many heatmap cells to ask about one by one.
                            (Cell::Moved, Channel::Heatmap) => {
                                self.plain.insert(key(from, to), None)
                            }
                            (Cell::Moved, Channel::List) => moved.push((from, to)),
                        }
                    }
                }
            }
        }
        for (from, to) in moved {
            let commute = routing::single(client, is_wanted, from, to, mode).await?;
            self.plain.insert(key(from, to), commute);
        }
        Ok(())
    }
}

/// The origins with any uncached pair, and the destinations they are missing.
fn missing(
    origins: &[Point],
    destinations: &[Point],
    cached: impl Fn(Point, Point) -> bool,
) -> (Vec<Point>, Vec<Point>) {
    let mut sources: Vec<Point> = Vec::new();
    let mut targets: Vec<Point> = Vec::new();
    for &from in origins {
        let gaps: Vec<Point> = destinations
            .iter()
            .copied()
            .filter(|&to| !cached(from, to))
            .collect();
        if gaps.is_empty() {
            continue;
        }
        sources.push(from);
        for to in gaps {
            if !targets.iter().any(|t| t.coordinate() == to.coordinate()) {
                targets.push(to);
            }
        }
    }
    (sources, targets)
}

fn rows(
    origins: &[Point],
    destinations: &[Point],
    get: impl Fn(Point, Point) -> Option<Commute>,
) -> Vec<Vec<Option<Commute>>> {
    origins
        .iter()
        .map(|&from| destinations.iter().map(|&to| get(from, to)).collect())
        .collect()
}
