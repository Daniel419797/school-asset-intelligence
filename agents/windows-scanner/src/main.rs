use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, Utc};
use reqwest::{Client, Url};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::process::Command;
use sysinfo::{Disks, System};
use uuid::Uuid;

#[cfg(windows)]
#[derive(Debug, Deserialize)]
struct WindowsSystemIdentity {
    manufacturer: Option<String>,
    model: Option<String>,
}

#[cfg(windows)]
fn collect_device_identity() -> (Option<String>, Option<String>) {
    // Static PowerShell command: no user-controlled input is interpolated.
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

#[cfg(windows)]
mod token_protection {
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        slice,
    };

    use anyhow::{bail, Result};
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_LOCAL_MACHINE,
        CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };

        let success = unsafe {
            CryptProtectData(
                &input,
                null(),
                null(),
                null::<c_void>(),
                null(),
                CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            bail!("Windows DPAPI protection failed with error {}", unsafe {
                GetLastError()
            });
        }

        let protected =
            unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        unsafe {
            LocalFree(output.pbData as HLOCAL);
        }
        Ok(protected)
    }

    pub fn unprotect(protected: &[u8]) -> Result<String> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: protected.len() as u32,
            pbData: protected.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let mut description = null_mut();

        let success = unsafe {
            CryptUnprotectData(
                &input,
                &mut description,
                null(),
                null::<c_void>(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            bail!("Windows DPAPI unprotection failed with error {}", unsafe {
                GetLastError()
            });
        }

        let plain =
            unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        unsafe {
            LocalFree(output.pbData as HLOCAL);
            if !description.is_null() {
                LocalFree(description as HLOCAL);
            }
        }
        Ok(String::from_utf8(plain)?)
    }
}

#[cfg(not(windows))]
mod token_protection {
    use anyhow::{bail, Result};

    pub fn protect(_plain: &[u8]) -> Result<Vec<u8>> {
        bail!("DPAPI token provisioning is available only on Windows")
    }

    pub fn unprotect(_protected: &[u8]) -> Result<String> {
        bail!("DPAPI token files can be decrypted only on Windows")
    }
}

const SYNC_BATCH_SIZE: usize = 100;
const SCAN_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone)]
struct Config {
    server_url: Url,
    agent_token: String,
    queue_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ObservationInput {
    idempotency_key: Uuid,
    observed_at: DateTime<Utc>,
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
struct ScanRunResponse {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct BatchResponse {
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

#[derive(Debug)]
struct LocalScanRun {
    external_run_id: Uuid,
    started_at: DateTime<Utc>,
    server_scan_id: Option<Uuid>,
}

#[derive(Debug)]
struct QueuedObservation {
    idempotency_key: Uuid,
    payload: ObservationInput,
}

fn load_config() -> Result<Config> {
    let server = env::var("SAI_SERVER_URL")
        .context("SAI_SERVER_URL must point to the school inventory server")?;
    let server_url = Url::parse(&server).context("SAI_SERVER_URL is not a valid URL")?;
    let host = server_url
        .host_str()
        .ok_or_else(|| anyhow!("SAI_SERVER_URL has no host"))?;
    let is_loopback = matches!(host, "localhost" | "127.0.0.1" | "::1");
    let insecure_lan_allowed = env::var("SAI_ALLOW_INSECURE_LAN")
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if server_url.scheme() != "https" && server_url.scheme() != "http" {
        bail!("SAI_SERVER_URL must use HTTPS or HTTP");
    }
    if server_url.scheme() != "https" && !is_loopback && !insecure_lan_allowed {
        bail!("plain HTTP is disabled for LAN hosts; use HTTPS or explicitly set SAI_ALLOW_INSECURE_LAN=true on a trusted isolated test network");
    }
    if !server_url.username().is_empty()
        || server_url.password().is_some()
        || server_url.query().is_some()
        || server_url.fragment().is_some()
    {
        bail!("SAI_SERVER_URL must not contain credentials, query parameters, or a fragment");
    }

    let agent_token = load_agent_token()?;
    if !(32..=128).contains(&agent_token.len()) {
        bail!("SAI_AGENT_TOKEN has an invalid length");
    }

    let queue_path = env::var_os("SAI_AGENT_QUEUE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(default_queue_path);

    Ok(Config {
        server_url,
        agent_token,
        queue_path,
    })
}

fn default_queue_path() -> PathBuf {
    if let Some(program_data) = env::var_os("PROGRAMDATA") {
        PathBuf::from(program_data)
            .join("SchoolAssetIntelligence")
            .join("queue.sqlite")
    } else {
        PathBuf::from("sai-agent-queue.sqlite")
    }
}

fn default_token_path() -> PathBuf {
    if let Some(program_data) = env::var_os("PROGRAMDATA") {
        PathBuf::from(program_data)
            .join("SchoolAssetIntelligence")
            .join("agent-token.dpapi")
    } else {
        PathBuf::from("sai-agent-token.dpapi")
    }
}

fn token_file_path() -> PathBuf {
    env::var_os("SAI_AGENT_TOKEN_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(default_token_path)
}

fn load_agent_token() -> Result<String> {
    if let Ok(token) = env::var("SAI_AGENT_TOKEN") {
        return Ok(token);
    }
    let path = token_file_path();
    let protected = fs::read(&path)
        .with_context(|| format!("could not read protected agent token {}", path.display()))?;
    token_protection::unprotect(&protected)
}

fn store_agent_token(token: &str) -> Result<()> {
    if !(32..=128).contains(&token.len()) {
        bail!("agent token has an invalid length");
    }
    let protected = token_protection::protect(token.as_bytes())?;
    let path = token_file_path();
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, protected)
        .with_context(|| format!("could not write protected token {}", path.display()))?;
    println!("Protected agent token saved to {}", path.display());
    println!("The raw token was not written to disk.");
    Ok(())
}

fn provision_token() -> Result<()> {
    let token = rpassword::prompt_password("Paste the one-time scanner agent token: ")?;
    store_agent_token(&token)
}

fn provision_token_from_stdin() -> Result<()> {
    let mut token = String::new();
    std::io::stdin().read_to_string(&mut token)?;
    store_agent_token(token.trim())
}

fn endpoint(base: &Url, path: &str) -> Result<Url> {
    let mut url = base.clone();
    let base_path = url.path().trim_end_matches('/');
    url.set_path(&format!("{base_path}{path}"));
    Ok(url)
}

fn open_queue(path: &Path) -> Result<Connection> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("could not create queue directory {}", parent.display()))?;
    }
    let connection = Connection::open(path)
        .with_context(|| format!("could not open local queue {}", path.display()))?;
    connection.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS local_scan_runs (
            external_run_id TEXT PRIMARY KEY,
            started_at TEXT NOT NULL,
            server_scan_id TEXT,
            completed_at TEXT
        );

        CREATE TABLE IF NOT EXISTS pending_observations (
            idempotency_key TEXT PRIMARY KEY,
            external_run_id TEXT NOT NULL REFERENCES local_scan_runs(external_run_id),
            payload_json TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'sent', 'rejected')),
            last_error TEXT,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS pending_observations_run_status_idx
            ON pending_observations (external_run_id, status);
        ",
    )?;
    Ok(connection)
}

fn collect_local_observation() -> ObservationInput {
    let mut system = System::new_all();
    system.refresh_all();

    let hostname = System::host_name().unwrap_or_else(|| "unknown-host".to_owned());
    let os_name = System::name();
    let os_version = System::os_version();
    let cpu_name = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_owned());

    let (manufacturer, model) = collect_device_identity();
    let disks = Disks::new_with_refreshed_list();
    let storage_bytes = disks
        .list()
        .iter()
        .filter(|disk| !disk.is_removable())
        .map(|disk| disk.total_space())
        .sum::<u64>()
        .min(i64::MAX as u64) as i64;

    ObservationInput {
        idempotency_key: Uuid::new_v4(),
        observed_at: Utc::now(),
        hostname,
        manufacturer,
        model,
        os_name,
        os_version,
        cpu_name,
        memory_bytes: system.total_memory().min(i64::MAX as u64) as i64,
        storage_bytes,
    }
}

fn enqueue_observation(
    connection: &mut Connection,
    external_run_id: Uuid,
    started_at: DateTime<Utc>,
    observation: &ObservationInput,
) -> Result<()> {
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT OR IGNORE INTO local_scan_runs (external_run_id, started_at) VALUES (?1, ?2)",
        params![external_run_id.to_string(), started_at.to_rfc3339()],
    )?;
    transaction.execute(
        "
        INSERT OR IGNORE INTO pending_observations (
            idempotency_key, external_run_id, payload_json, created_at
        ) VALUES (?1, ?2, ?3, ?4)
        ",
        params![
            observation.idempotency_key.to_string(),
            external_run_id.to_string(),
            serde_json::to_string(observation)?,
            Utc::now().to_rfc3339(),
        ],
    )?;
    transaction.commit()?;
    Ok(())
}

fn pending_scan_runs(connection: &Connection) -> Result<Vec<LocalScanRun>> {
    let mut statement = connection.prepare(
        "
        SELECT external_run_id, started_at, server_scan_id
        FROM local_scan_runs
        WHERE completed_at IS NULL
        ORDER BY started_at ASC
        ",
    )?;
    let rows = statement.query_map([], |row| {
        let external_id: String = row.get(0)?;
        let started_at: String = row.get(1)?;
        let server_id: Option<String> = row.get(2)?;
        Ok((external_id, started_at, server_id))
    })?;

    let mut runs = Vec::new();
    for row in rows {
        let (external_id, started_at, server_id) = row?;
        runs.push(LocalScanRun {
            external_run_id: Uuid::parse_str(&external_id)?,
            started_at: DateTime::parse_from_rfc3339(&started_at)?.with_timezone(&Utc),
            server_scan_id: server_id.map(|value| Uuid::parse_str(&value)).transpose()?,
        });
    }
    Ok(runs)
}

fn pending_observations(
    connection: &Connection,
    external_run_id: Uuid,
) -> Result<Vec<QueuedObservation>> {
    let mut statement = connection.prepare(
        "
        SELECT idempotency_key, payload_json
        FROM pending_observations
        WHERE external_run_id = ?1 AND status = 'pending'
        ORDER BY created_at ASC
        ",
    )?;
    let rows = statement.query_map([external_run_id.to_string()], |row| {
        let id: String = row.get(0)?;
        let payload: String = row.get(1)?;
        Ok((id, payload))
    })?;

    let mut observations = Vec::new();
    for row in rows {
        let (id, payload) = row?;
        observations.push(QueuedObservation {
            idempotency_key: Uuid::parse_str(&id)?,
            payload: serde_json::from_str(&payload)?,
        });
    }
    Ok(observations)
}

async fn sync_queue(config: &Config, connection: &mut Connection) -> Result<()> {
    let client = Client::builder().timeout(Duration::from_secs(20)).build()?;

    for run in pending_scan_runs(connection)? {
        let scan_id = match run.server_scan_id {
            Some(id) => id,
            None => {
                let url = endpoint(&config.server_url, "/api/v1/agent/scans")?;
                let response = client
                    .post(url)
                    .bearer_auth(&config.agent_token)
                    .json(&serde_json::json!({
                        "external_run_id": run.external_run_id,
                        "started_at": run.started_at,
                    }))
                    .send()
                    .await
                    .context("could not start remote scan run")?
                    .error_for_status()
                    .context("server rejected scan-run creation")?;
                let remote: ScanRunResponse = response.json().await?;
                connection.execute(
                    "UPDATE local_scan_runs SET server_scan_id = ?1 WHERE external_run_id = ?2",
                    params![remote.id.to_string(), run.external_run_id.to_string()],
                )?;
                remote.id
            }
        };

        let queued = pending_observations(connection, run.external_run_id)?;
        for batch in queued.chunks(SYNC_BATCH_SIZE) {
            let observations: Vec<ObservationInput> =
                batch.iter().map(|item| item.payload.clone()).collect();
            let url = endpoint(
                &config.server_url,
                &format!("/api/v1/agent/scans/{scan_id}/observations"),
            )?;
            let response = client
                .post(url)
                .bearer_auth(&config.agent_token)
                .json(&serde_json::json!({ "observations": observations }))
                .send()
                .await
                .context("could not submit observation batch; local queue is retained")?
                .error_for_status()
                .context("server rejected observation batch; local queue is retained")?;
            let result: BatchResponse = response.json().await?;
            let rejected: std::collections::HashMap<Uuid, String> = result
                .rejections
                .into_iter()
                .map(|item| (item.idempotency_key, item.reason))
                .collect();

            let transaction = connection.transaction()?;
            for item in batch {
                if let Some(reason) = rejected.get(&item.idempotency_key) {
                    transaction.execute(
                        "
                        UPDATE pending_observations
                        SET status = 'rejected', last_error = ?1
                        WHERE idempotency_key = ?2
                        ",
                        params![reason, item.idempotency_key.to_string()],
                    )?;
                } else {
                    transaction.execute(
                        "
                        UPDATE pending_observations
                        SET status = 'sent', last_error = NULL
                        WHERE idempotency_key = ?1
                        ",
                        [item.idempotency_key.to_string()],
                    )?;
                }
            }
            transaction.commit()?;

            println!(
                "Scan {}: accepted {}, duplicates {}, rejected {}",
                run.external_run_id, result.accepted, result.duplicates, result.rejected
            );
        }

        let pending_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM pending_observations WHERE external_run_id = ?1 AND status = 'pending'",
            [run.external_run_id.to_string()],
            |row| row.get(0),
        )?;

        if pending_count == 0 {
            let url = endpoint(
                &config.server_url,
                &format!("/api/v1/agent/scans/{scan_id}/complete"),
            )?;
            client
                .post(url)
                .bearer_auth(&config.agent_token)
                .send()
                .await
                .context("could not complete remote scan run")?
                .error_for_status()
                .context("server rejected scan completion")?;
            connection.execute(
                "UPDATE local_scan_runs SET completed_at = ?1 WHERE external_run_id = ?2",
                params![Utc::now().to_rfc3339(), run.external_run_id.to_string()],
            )?;
        }
    }

    Ok(())
}

async fn scan_once(config: &Config, connection: &mut Connection) -> Result<()> {
    let started_at = Utc::now();
    let external_run_id = Uuid::new_v4();
    let observation = collect_local_observation();
    enqueue_observation(connection, external_run_id, started_at, &observation)?;

    println!(
        "Queued local observation {} for {}",
        observation.idempotency_key, observation.hostname
    );

    if let Err(error) = sync_queue(config, connection).await {
        eprintln!("Network sync deferred; observation remains in the local outbox: {error:#}");
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let command = env::args().nth(1).unwrap_or_else(|| "scan".to_owned());
    if command == "provision" {
        return provision_token();
    }
    if command == "provision-stdin" {
        return provision_token_from_stdin();
    }

    let config = load_config()?;
    let mut connection = open_queue(&config.queue_path)?;

    match command.as_str() {
        "scan" => scan_once(&config, &mut connection).await?,
        "sync" => sync_queue(&config, &mut connection).await?,
        "run" => loop {
            if let Err(error) = scan_once(&config, &mut connection).await {
                eprintln!("Scan cycle failed: {error:#}");
            }
            tokio::time::sleep(SCAN_INTERVAL).await;
        },
        _ => bail!("unknown command; use scan, sync, or run"),
    }

    println!("Local queue: {}", config.queue_path.display());
    Ok(())
}
