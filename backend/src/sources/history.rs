//! Per-user advisor history in PostgreSQL (e.g. Tiger Data). Without `DATABASE_URL` history is off:
//! nothing is saved and the history endpoints answer that it needs a database.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls};

use super::health::Health;
use crate::error::AppError;

const DB_TIMEOUT: Duration = Duration::from_secs(5);

/// One advisor question and its answer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Turn {
    /// Unix milliseconds; also the turn's id.
    pub at: i64,
    pub question: String,
    pub answer: String,
    pub sector: String,
    pub verdict: Option<String>,
    pub roi: Option<f64>,
    pub footfall: Option<i32>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

pub struct HistoryStore {
    url: Option<String>,
    client: Mutex<Option<Arc<Client>>>,
    pub health: Health,
}

impl HistoryStore {
    pub fn new(database_url: Option<String>) -> Self {
        Self {
            url: database_url,
            client: Mutex::new(None),
            health: Health::default(),
        }
    }

    pub fn configured(&self) -> bool {
        self.url.is_some()
    }

    /// Connects and creates the table up front, so a bad database shows up at startup.
    pub async fn init(&self) -> Result<(), AppError> {
        if self.configured() {
            self.client().await?;
            tracing::info!("Chat history stored in PostgreSQL");
        }
        Ok(())
    }

    pub async fn add(&self, user: &str, turn: &Turn) -> Result<(), AppError> {
        let client = self.client().await?;
        self.run(client.execute(
            "INSERT INTO chat_history
               (at, user_id, question, answer, sector, verdict, roi, footfall, lat, lng)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                &turn.at,
                &user,
                &turn.question,
                &turn.answer,
                &turn.sector,
                &turn.verdict,
                &turn.roi,
                &turn.footfall,
                &turn.lat,
                &turn.lng,
            ],
        ))
        .await
        .map(|_| ())
    }

    /// The user's latest turns, oldest first.
    pub async fn list(&self, user: &str, limit: usize) -> Result<Vec<Turn>, AppError> {
        let client = self.client().await?;
        let limit = limit as i64;
        let rows = self
            .run(client.query(
                "SELECT at, question, answer, sector, verdict, roi, footfall, lat, lng
                   FROM chat_history WHERE user_id = $1
                  ORDER BY at DESC LIMIT $2",
                &[&user, &limit],
            ))
            .await?;
        Ok(rows
            .iter()
            .rev()
            .map(|r| Turn {
                at: r.get(0),
                question: r.get(1),
                answer: r.get(2),
                sector: r.get(3),
                verdict: r.get(4),
                roi: r.get(5),
                footfall: r.get(6),
                lat: r.get(7),
                lng: r.get(8),
            })
            .collect())
    }

    /// Deletes the user's turn saved at `at`. Returns how many rows were removed (0 or 1).
    pub async fn delete_one(&self, user: &str, at: i64) -> Result<u64, AppError> {
        let client = self.client().await?;
        self.run(client.execute(
            "DELETE FROM chat_history WHERE user_id = $1 AND at = $2",
            &[&user, &at],
        ))
        .await
    }

    /// Deletes every turn of the user. Returns how many rows were removed.
    pub async fn delete_all(&self, user: &str) -> Result<u64, AppError> {
        let client = self.client().await?;
        self.run(client.execute("DELETE FROM chat_history WHERE user_id = $1", &[&user]))
            .await
    }

    async fn run<T>(
        &self,
        query: impl std::future::Future<Output = Result<T, tokio_postgres::Error>>,
    ) -> Result<T, AppError> {
        let error = match tokio::time::timeout(DB_TIMEOUT, query).await {
            Ok(Ok(v)) => {
                self.health.ok();
                return Ok(v);
            }
            Ok(Err(e)) => {
                self.health.fail("Query failed");
                AppError::Unavailable(format!("database: {e}"))
            }
            Err(_) => {
                self.health.fail("Timed out");
                AppError::Unavailable("database timed out".into())
            }
        };
        // The connection may be broken or hung: the next query reconnects.
        *self.client.lock().await = None;
        Err(error)
    }

    async fn client(&self) -> Result<Arc<Client>, AppError> {
        let Some(url) = &self.url else {
            return Err(AppError::Unavailable(
                "history needs a database: DATABASE_URL is not set".into(),
            ));
        };
        let mut cached = self.client.lock().await;
        if let Some(c) = cached.as_ref().filter(|c| !c.is_closed()) {
            return Ok(c.clone());
        }
        let connected = match tokio::time::timeout(DB_TIMEOUT, connect(url)).await {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                let rejected = e.code() == Some(&tokio_postgres::error::SqlState::INVALID_PASSWORD);
                self.health.fail(if rejected {
                    "Credentials rejected"
                } else {
                    "Cannot connect"
                });
                return Err(AppError::Unavailable(format!("database: {e}")));
            }
            Err(_) => {
                self.health.fail("Connection timed out");
                return Err(AppError::Unavailable(
                    "database connection timed out".into(),
                ));
            }
        };
        create_schema(&connected).await;
        let connected = Arc::new(connected);
        *cached = Some(connected.clone());
        Ok(connected)
    }
}

async fn connect(url: &str) -> Result<Client, tokio_postgres::Error> {
    if url.contains("sslmode=disable") {
        let (client, connection) = tokio_postgres::connect(url, NoTls).await?;
        tokio::spawn(connection);
        return Ok(client);
    }
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("default TLS versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tls = tokio_postgres_rustls::MakeRustlsConnect::new(config);
    let (client, connection) = tokio_postgres::connect(url, tls).await?;
    tokio::spawn(connection);
    Ok(client)
}

/// Creates the table; on TimescaleDB (Tiger Data) it also becomes a hypertable.
async fn create_schema(client: &Client) {
    let table = client
        .batch_execute(
            "CREATE TABLE IF NOT EXISTS chat_history (
                 at       BIGINT NOT NULL,
                 user_id  TEXT NOT NULL,
                 question TEXT NOT NULL,
                 answer   TEXT NOT NULL,
                 sector   TEXT NOT NULL,
                 verdict  TEXT,
                 roi      DOUBLE PRECISION,
                 footfall INTEGER,
                 lat      DOUBLE PRECISION,
                 lng      DOUBLE PRECISION
             );
             CREATE INDEX IF NOT EXISTS chat_history_user_at ON chat_history (user_id, at DESC);",
        )
        .await;
    if let Err(e) = table {
        tracing::warn!("Creating chat_history: {e}");
        return;
    }
    let hypertable = client
        .batch_execute(
            "SELECT create_hypertable('chat_history', 'at', chunk_time_interval => 604800000, if_not_exists => TRUE)",
        )
        .await;
    if hypertable.is_ok() {
        tracing::info!("chat_history is a TimescaleDB hypertable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(at: i64, question: &str) -> Turn {
        Turn {
            at,
            question: question.into(),
            answer: "Not recommended".into(),
            sector: "Cafés".into(),
            verdict: Some("NOT_RECOMMENDED".into()),
            roi: Some(-3.5),
            footfall: Some(80),
            lat: Some(41.6),
            lng: Some(0.6),
        }
    }

    #[tokio::test]
    async fn without_a_database_history_is_off() {
        let store = HistoryStore::new(None);
        assert!(!store.configured());
        assert!(store.add("u", &turn(1, "q")).await.is_err());
        assert!(store.list("u", 10).await.is_err());
        assert!(store.delete_one("u", 1).await.is_err());
    }

    /// Against a real database: `DATABASE_URL=… cargo test history_db_live -- --ignored`.
    /// Uses its own test users and deletes every row it creates.
    #[tokio::test]
    #[ignore]
    async fn history_db_live() {
        let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
        let store = HistoryStore::new(Some(url));
        let id = now_ms();
        let (alice, bob) = (format!("test|alice-{id}"), format!("test|bob-{id}"));

        store.add(&alice, &turn(1, "first")).await.unwrap();
        store.add(&alice, &turn(2, "second")).await.unwrap();
        store.add(&bob, &turn(3, "other")).await.unwrap();
        assert_eq!(
            store.list(&alice, 10).await.unwrap(),
            vec![turn(1, "first"), turn(2, "second")]
        );
        assert_eq!(
            store.list(&alice, 1).await.unwrap(),
            vec![turn(2, "second")]
        );

        // Deleting one turn touches only that row of that user.
        assert_eq!(store.delete_one(&alice, 1).await.unwrap(), 1);
        assert_eq!(store.delete_one(&alice, 3).await.unwrap(), 0);
        assert_eq!(
            store.list(&alice, 10).await.unwrap(),
            vec![turn(2, "second")]
        );
        assert_eq!(store.delete_all(&alice).await.unwrap(), 1);
        assert!(store.list(&alice, 10).await.unwrap().is_empty());
        assert_eq!(store.list(&bob, 10).await.unwrap().len(), 1);
        assert_eq!(store.delete_all(&bob).await.unwrap(), 1);
    }
}
