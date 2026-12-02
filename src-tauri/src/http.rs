//! Shared HTTP client for the public OpenStreetMap services.
//!
//! The services ask for an identifying User-Agent and a low request rate,
//! which is why these calls are made from Rust and not the webview.

use serde::de::DeserializeOwned;
use std::time::Duration;
use tokio::{
    sync::Mutex,
    time::{Instant, sleep_until},
};

/// Change this if you distribute the app, so the service operators can identify it.
const USER_AGENT: &str = concat!("tauri-commute-app/", env!("CARGO_PKG_VERSION"));

/// Requests to one service start at least `interval` apart.
pub struct Service {
    interval: Duration,
    next: Mutex<Instant>,
}

impl Service {
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            next: Mutex::new(Instant::now()),
        }
    }

    /// Waits for a free slot. Returns false, leaving the slot unused, if the
    /// request is no longer wanted by the time its turn comes.
    async fn acquire(&self, is_wanted: impl Fn() -> bool) -> bool {
        let mut next = self.next.lock().await;
        if !is_wanted() {
            return false;
        }
        sleep_until(*next).await;
        if !is_wanted() {
            return false;
        }
        *next = Instant::now() + self.interval;
        true
    }
}

pub struct ApiClient {
    http: reqwest::Client,
    pub nominatim: Service,
    /// router.project-osrm.org
    pub osrm: Service,
    /// Route requests to routing.openstreetmap.de
    pub fossgis_route: Service,
    /// TomTom, with the user's own key: its free plan allows a few requests a second.
    pub tomtom: Service,
    /// Table requests to routing.openstreetmap.de: it serves about one per 10 seconds.
    pub fossgis_table: Service,
}

impl ApiClient {
    pub fn new() -> reqwest::Result<Self> {
        let one_per_second = Duration::from_millis(1100);
        Ok(Self {
            http: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(20))
                .build()?,
            nominatim: Service::new(one_per_second),
            osrm: Service::new(one_per_second),
            fossgis_route: Service::new(one_per_second),
            fossgis_table: Service::new(Duration::from_millis(10_500)),
            tomtom: Service::new(Duration::from_millis(250)),
        })
    }

    pub async fn get<T: DeserializeOwned>(
        &self,
        service: &Service,
        is_wanted: impl Fn() -> bool,
        url: &str,
        query: &[(&str, String)],
    ) -> Result<T, String> {
        if !service.acquire(is_wanted).await {
            return Err("Replaced by a newer request".into());
        }

        let response = self
            .http
            .get(url)
            .query(query)
            .send()
            .await
            .map_err(|e| format!("Could not reach the service: {}", e.without_url()))?;

        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("The service is rate limiting requests. Wait a minute and retry.".into());
        }
        if status == reqwest::StatusCode::BAD_REQUEST {
            // OSRM reports "no route" as a 400 with a JSON body the caller can read.
            return response
                .json()
                .await
                .map_err(|_| format!("The service returned {status}"));
        }
        if !status.is_success() {
            return Err(format!("The service returned {status}"));
        }
        response
            .json()
            .await
            .map_err(|e| format!("Unexpected response: {}", e.without_url()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwanted_requests_do_not_use_up_a_slot() {
        tauri::async_runtime::block_on(async {
            let service = Service::new(Duration::from_millis(200));
            let start = Instant::now();
            assert!(!service.acquire(|| false).await);
            assert!(service.acquire(|| true).await);
            assert!(start.elapsed() < Duration::from_millis(150));
            assert!(service.acquire(|| true).await);
            assert!(start.elapsed() >= Duration::from_millis(200));
        });
    }
}
