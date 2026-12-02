//! Travel times between many points, cached on disk so that the slow public
//! servers are asked about each pair only once.

use crate::{
    http::ApiClient,
    routing::{self, Cell, Commute, MAX_POINTS, Mode, Point, validate},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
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

/// Requests on one channel replace that channel's earlier waiting requests,
/// so the heatmap and the list of starts do not cancel each other.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    List,
    Heatmap,
}

type Key = (Mode, String, String);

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

pub struct Commutes {
    cache: Mutex<HashMap<Key, Entry>>,
    changed: AtomicBool,
    latest: [AtomicU64; 2],
    file: Option<PathBuf>,
}

impl Commutes {
    /// Reads the cache file, if there is one. A missing or unreadable file
    /// just means starting with an empty cache.
    pub fn load(file: Option<PathBuf>) -> Self {
        let oldest = today().saturating_sub(MAX_AGE_DAYS);
        let cache = file
            .as_ref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<(Key, Entry)>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, entry)| entry.day >= oldest)
            .collect();
        Self {
            cache: Mutex::new(cache),
            changed: AtomicBool::new(false),
            latest: Default::default(),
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
            let cache = self.cache.lock().unwrap();
            let entries: Vec<(&Key, &Entry)> = cache.iter().collect();
            serde_json::to_vec(&entries).map_err(|e| e.to_string())?
        };
        // Write then rename, so a crash cannot leave a half-written cache.
        let partial = file.with_extension("json.partial");
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&partial, bytes).map_err(|e| e.to_string())?;
        fs::rename(&partial, file).map_err(|e| e.to_string())
    }

    /// How many pairs are cached.
    pub fn len(&self) -> usize {
        self.cache.lock().unwrap().len()
    }

    /// Forgets every cached time, in memory and on disk, and stops requests
    /// still waiting their turn.
    pub fn clear(&self) -> Result<(), String> {
        self.cache.lock().unwrap().clear();
        self.changed.store(false, Ordering::SeqCst);
        for counter in &self.latest {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        match &self.file {
            Some(file) if file.exists() => fs::remove_file(file).map_err(|e| e.to_string()),
            _ => Ok(()),
        }
    }

    fn store(&self, key: Key, commute: Option<Commute>) {
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= MAX_ENTRIES {
            let recent = today().saturating_sub(7);
            cache.retain(|_, entry| entry.day >= recent);
            if cache.len() >= MAX_ENTRIES {
                cache.clear();
            }
        }
        cache.insert(
            key,
            Entry {
                commute,
                day: today(),
            },
        );
        self.changed.store(true, Ordering::SeqCst);
    }

    /// Times from every origin to every destination: one row per origin, `None`
    /// where there is no route. Only pairs not in the cache are fetched.
    pub async fn matrix(
        &self,
        client: &ApiClient,
        origins: &[Point],
        destinations: &[Point],
        mode: Mode,
        channel: Channel,
    ) -> Result<Vec<Vec<Option<Commute>>>, String> {
        validate(origins)?;
        validate(destinations)?;
        let counter = &self.latest[channel as usize];
        let request = counter.fetch_add(1, Ordering::SeqCst) + 1;
        let is_wanted = || counter.load(Ordering::SeqCst) == request;
        let key = |from: Point, to: Point| (mode, from.coordinate(), to.coordinate());

        let (sources, targets) = {
            let cache = self.cache.lock().unwrap();
            let mut sources: Vec<Point> = Vec::new();
            let mut targets: Vec<Point> = Vec::new();
            for &from in origins {
                let missing: Vec<Point> = destinations
                    .iter()
                    .copied()
                    .filter(|&to| !cache.contains_key(&key(from, to)))
                    .collect();
                if missing.is_empty() {
                    continue;
                }
                sources.push(from);
                for to in missing {
                    if !targets.iter().any(|t| t.coordinate() == to.coordinate()) {
                        targets.push(to);
                    }
                }
            }
            (sources, targets)
        };

        let fetched = self
            .fetch(client, &is_wanted, &sources, &targets, mode, channel)
            .await;
        // Keep whatever was fetched, even if a later request failed.
        let saved = self.save();
        fetched?;
        saved?;

        let cache = self.cache.lock().unwrap();
        Ok(origins
            .iter()
            .map(|&from| {
                destinations
                    .iter()
                    .map(|&to| cache.get(&key(from, to)).and_then(|e| e.commute.clone()))
                    .collect()
            })
            .collect())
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
                            (Cell::Found(commute), _) => self.store(key(from, to), commute),
                            // Too many heatmap cells to ask about one by one.
                            (Cell::Moved, Channel::Heatmap) => self.store(key(from, to), None),
                            (Cell::Moved, Channel::List) => moved.push((from, to)),
                        }
                    }
                }
            }
        }
        for (from, to) in moved {
            let commute = routing::single(client, is_wanted, from, to, mode).await?;
            self.store(key(from, to), commute);
        }
        Ok(())
    }
}
