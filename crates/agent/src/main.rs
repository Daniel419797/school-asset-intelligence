use std::{env, error::Error, path::PathBuf, time::Duration};

use chrono::Utc;
use reqwest::{Client, StatusCode};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::process::Command;
use sysinfo::{Disks, System};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Observation {
    idempotency_key: Uuid,
    observed_at: chrono::DateTime<Utc>,
    hostname: String,
    manufacturer: Option<String>,
    model: Option<String>,
    os_name: Option<String>,
    os_version: Option<String>,
    cpu_name: Option<String>,
    memory_bytes: i64,
    storage_bytes: i64,
}

#[derive(Debug, Deserialize)]
struct ScanRun {
    id: Uuid,
    status: String,
}

#[derive(Debug, Deserialize)]
struct ClaimedScanJob {
    job_id: Uuid,
    external_run_id: Uuid,
    batch_name: String,
}

#[derive(Debug, Deserialize)]
struct BatchResult {
    accepted: usize,
    duplicates: usize,
    rejected: usize,
    rejections: Vec<Rejection>,
}

#[derive(Debug, Deserialize)]
struct Rejection {
    idempotency_key: Uuid,
    reason: String,
}

fn state_path() -> PathBuf {
    env::var_os("SAI_AGENT_STATE_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sai-agent.db"))
}

fn open_queue() -> Result<Connection> {
    let path = state_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let connection = Connection::open(path)?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         CREATE TABLE IF NOT EXISTS observation_queue (
             idempotency_key TEXT PRIMARY KEY NOT NULL,
             payload TEXT NOT NULL,
             state TEXT NOT NULL DEFAULT 'pending',
             last_error TEXT,
             attempts INTEGER NOT NULL DEFAULT 0,
             next_attempt_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
             queued_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
         );
         CREATE INDEX IF NOT EXISTS idx_observation_queue_state
             ON observation_queue(state, queued_at);
         CREATE INDEX IF NOT EXISTS idx_observation_queue_retry
             ON observation_queue(state, next_attempt_at, queued_at);",
    )?;
    // Upgrade existing installations without requiring the operator to delete the outbox.
    let mut columns = connection.prepare("PRAGMA table_info(observation_queue)")?;
    let names = columns
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(columns);
    if !names.iter().any(|name| name == "attempts") {
        connection.execute(
            "ALTER TABLE observation_queue ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !names.iter().any(|name| name == "next_attempt_at") {
        connection.execute(
            "ALTER TABLE observation_queue ADD COLUMN next_attempt_at TEXT NOT NULL DEFAULT '1970-01-01 00:00:00'",
            [],
        )?;
    }
    Ok(connection)
}

#[cfg(windows)]
#[derive(Debug, Deserialize)]
struct WindowsSystemIdentity {
    manufacturer: Option<String>,
    model: Option<String>,
}

#[cfg(windows)]
fn collect_device_identity() -> (Option<String>, Option<String>) {
    // Static PowerShell command: no user-controlled input is interpolated.
    // CIM provides SMBIOS-backed manufacturer/model values on supported Windows hosts.
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference='Stop'; Get-CimInstance -ClassName Win32_ComputerSystem | Select-Object Manufacturer,Model | ConvertTo-Json -Compress",
        ])
        .output();

    let Ok(output) = output else {
        return (None, None);
    };
    if !output.status.success() {
        return (None, None);
    }
    let Ok(identity) = serde_json::from_slice::<WindowsSystemIdentity>(&output.stdout) else {
        return (None, None);
    };
    let clean = |value: Option<String>| {
        value.and_then(|item| {
            let item = item.trim().to_owned();
            if item.is_empty()
                || item.eq_ignore_ascii_case("system manufacturer")
                || item.eq_ignore_ascii_case("system product name")
                || item.eq_ignore_ascii_case("to be filled by o.e.m.")
                || item.eq_ignore_ascii_case("default string")
                || item.eq_ignore_ascii_case("not specified")
            {
                None
            } else {
                Some(item)
            }
        })
    };
    (clean(identity.manufacturer), clean(identity.model))
}

#[cfg(not(windows))]
fn collect_device_identity() -> (Option<String>, Option<String>) {
    (None, None)
}

fn collect_observation() -> Result<Observation> {
    let mut system = System::new_all();
    system.refresh_all();

    let disks = Disks::new_with_refreshed_list();
    let storage_bytes = disks
        .iter()
        .map(|disk| disk.total_space() as i64)
        .fold(0_i64, i64::saturating_add);
    let memory_bytes = system.total_memory() as i64;
    if memory_bytes <= 0 {
        return Err("scanner could not determine physical memory".into());
    }

    let hostname = System::host_name().unwrap_or_else(|| "unknown-host".to_owned());
    let cpu_name = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_owned());
    let (manufacturer, model) = collect_device_identity();

    Ok(Observation {
        idempotency_key: Uuid::new_v4(),
        observed_at: Utc::now(),
        hostname,
        manufacturer,
        model,
        os_name: System::name(),
        os_version: System::long_os_version().or_else(System::os_version),
        cpu_name,
        memory_bytes,
        storage_bytes: storage_bytes.max(0),
    })
}

fn enqueue(connection: &Connection, observation: &Observation) -> Result<()> {
    connection.execute(
        "INSERT OR IGNORE INTO observation_queue (idempotency_key, payload) VALUES (?1, ?2)",
        params![
            observation.idempotency_key.to_string(),
            serde_json::to_string(observation)?
        ],
    )?;
    Ok(())
}

fn pending(connection: &Connection) -> Result<Vec<Observation>> {
    let transaction = connection.unchecked_transaction()?;
    let mut statement = transaction.prepare(
        "SELECT idempotency_key, payload FROM observation_queue
         WHERE state = 'pending' AND next_attempt_at <= CURRENT_TIMESTAMP
         ORDER BY queued_at ASC LIMIT 100",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut observations = Vec::new();
    let mut keys = Vec::new();
    for row in rows {
        let (key, payload) = row?;
        keys.push(key);
        observations.push(serde_json::from_str(&payload)?);
    }
    drop(statement);
    // Reserve the attempt before network I/O. A process crash therefore still
    // observes the same bounded retry schedule on the next invocation.
    for key in keys {
        transaction.execute(
            "UPDATE observation_queue
             SET attempts = attempts + 1,
                 next_attempt_at = datetime(
                     'now',
                     '+' || min(900, (15 * (1 << min(attempts, 6))) + abs(random() % 16)) || ' seconds'
             )
             WHERE idempotency_key = ?1 AND state = 'pending'",
            [key],
        )?;
    }
    transaction.commit()?;
    Ok(observations)
}

fn print_queue_status(connection: &Connection) -> Result<()> {
    let pending_count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM observation_queue WHERE state = 'pending'",
        [],
        |row| row.get(0),
    )?;
    let rejected_count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM observation_queue WHERE state = 'rejected'",
        [],
        |row| row.get(0),
    )?;
    println!("Outbox: {pending_count} pending, {rejected_count} rejected");
    let mut statement = connection.prepare(
        "SELECT idempotency_key, last_error, attempts
         FROM observation_queue WHERE state = 'rejected'
         ORDER BY queued_at ASC LIMIT 100",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (key, reason, attempts) = row?;
        println!(
            "REJECTED {key} (attempts: {attempts}): {}",
            reason.unwrap_or_else(|| "no reason supplied".into())
        );
    }
    Ok(())
}

fn acknowledge(
    connection: &Connection,
    submitted: &[Observation],
    result: &BatchResult,
) -> Result<()> {
    let accounted = result.accepted + result.duplicates + result.rejected;
    if accounted != submitted.len() || result.rejections.len() != result.rejected {
        return Err(format!(
            "server batch accounting mismatch: submitted {}, accepted {}, duplicates {}, rejected {}",
            submitted.len(), result.accepted, result.duplicates, result.rejected
        ).into());
    }

    let transaction = connection.unchecked_transaction()?;
    for observation in submitted {
        if let Some(rejection) = result
            .rejections
            .iter()
            .find(|item| item.idempotency_key == observation.idempotency_key)
        {
            transaction.execute(
                "UPDATE observation_queue SET state = 'rejected', last_error = ?2 WHERE idempotency_key = ?1",
                params![rejection.idempotency_key.to_string(), rejection.reason],
            )?;
        } else {
            transaction.execute(
                "DELETE FROM observation_queue WHERE idempotency_key = ?1 AND state = 'pending'",
                [observation.idempotency_key.to_string()],
            )?;
        }
    }
    transaction.commit()?;
    Ok(())
}

async fn run_scan() -> Result<()> {
    let base_url = env::var("SAI_SERVER_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8080".to_owned())
        .trim_end_matches('/')
        .to_owned();
    let token = env::var("SAI_AGENT_TOKEN")
        .map_err(|_| "SAI_AGENT_TOKEN must contain the enrollment token")?;
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()?;

    let connection = open_queue()?;
    // Persist the fresh observation before any network request so an outage
    // cannot prevent local collection.
    let observation = collect_observation()?;
    enqueue(&connection, &observation)?;

    let claimed_response = client
        .post(format!("{base_url}/api/v1/agent/jobs/next"))
        .bearer_auth(&token)
        .send()
        .await?;
    if !claimed_response.status().is_success() {
        return Err(format!(
            "scan job polling failed: HTTP {}",
            claimed_response.status()
        )
        .into());
    }
    let claimed_job: Option<ClaimedScanJob> = claimed_response.json().await?;
    if let Some(job) = &claimed_job {
        println!("Claimed batch job {} ({})", job.job_id, job.batch_name);
    }

    let external_run_id = claimed_job
        .as_ref()
        .map(|job| job.external_run_id)
        .unwrap_or_else(Uuid::new_v4);
    let start = client
        .post(format!("{base_url}/api/v1/agent/scans"))
        .bearer_auth(&token)
        .json(&serde_json::json!({
            "external_run_id": external_run_id,
            "started_at": Utc::now()
        }))
        .send()
        .await?;
    if start.status() != StatusCode::OK {
        return Err(format!("server rejected scan start: HTTP {}", start.status()).into());
    }
    let scan: ScanRun = start.json().await?;

    if scan.status == "running" {
        let batch = pending(&connection)?;
        if !batch.is_empty() {
            let response = client
                .post(format!(
                    "{base_url}/api/v1/agent/scans/{}/observations",
                    scan.id
                ))
                .bearer_auth(&token)
                .json(&serde_json::json!({ "observations": &batch }))
                .send()
                .await?;
            if !response.status().is_success() {
                return Err(
                    format!("observation upload failed: HTTP {}", response.status()).into(),
                );
            }
            let result: BatchResult = response.json().await?;
            acknowledge(&connection, &batch, &result)?;
            println!(
                "Upload complete: {} accepted, {} duplicates, {} rejected",
                result.accepted, result.duplicates, result.rejected
            );
        }

        let completed = client
            .post(format!(
                "{base_url}/api/v1/agent/scans/{}/complete",
                scan.id
            ))
            .bearer_auth(&token)
            .send()
            .await?;
        if !completed.status().is_success() {
            return Err(format!("scan completion failed: HTTP {}", completed.status()).into());
        }
    } else {
        // A prior attempt may have completed the scan but crashed before acknowledging
        // its batch job. Reuse the closed run and finish the job without resubmitting.
        println!("Reusing previously completed scan run {}", scan.id);
    }
    if let Some(job) = claimed_job {
        let response = client
            .post(format!(
                "{base_url}/api/v1/agent/jobs/{}/complete",
                job.job_id
            ))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "scan_run_id": scan.id, "succeeded": true }))
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(format!(
                "scan job acknowledgement failed: HTTP {}",
                response.status()
            )
            .into());
        }
    }
    println!("Scan {} completed for {}", scan.id, observation.hostname);
    Ok(())
}

#[tokio::main]
async fn main() {
    let result = if env::args().nth(1).as_deref() == Some("--status") {
        open_queue().and_then(|connection| print_queue_status(&connection))
    } else {
        run_scan().await
    };
    if let Err(error) = result {
        eprintln!("sai-agent: {error}");
        std::process::exit(1);
    }
}
