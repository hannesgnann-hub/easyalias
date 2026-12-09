//! easyalias-tui: sync of "global" aliases and automations with a self-hosted EasyAlias Sync
//! Server (see `sync_server/` in the repository).
//!
//! - Only entries marked global leave this computer; local ones never do.
//! - Entries marked "all my devices" go to the server's shared space, which
//!   every operating system syncs too (git, docker, npm work everywhere).
//! - Each operating system also has its own space on the server, so this Linux app
//!   only exchanges entries with other Linux computers.
//! - Conflicts: the newer `updatedAt` wins, per entry.
//! - Deletions travel as tombstones and land in the Trash of the other
//!   devices, so nothing disappears for good because of a sync.
//! - Global hotkeys and schedules stay per device.

use crate::*;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;

const PLATFORM: &str = "linux";

// Bumped to stop the current live-update listener (disconnect, new connection).
static WATCH_GENERATION: AtomicU64 = AtomicU64::new(0);
const HTTP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

pub(crate) fn sync_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("sync.json"))
}

pub(crate) fn load_sync_connection() -> Result<SyncConnection, String> {
    let path = sync_file()?;
    if !path.exists() {
        return Ok(SyncConnection::default());
    }
    let content = fs::read_to_string(&path)
        .map_err(|error| format!("{} could not be read: {}", path.display(), error))?;
    serde_json::from_str(&content)
        .map_err(|error| format!("sync.json is not valid EasyAlias JSON: {}", error))
}

pub(crate) fn write_sync_connection(connection: &SyncConnection) -> Result<(), String> {
    ensure_app_files()?;
    let path = sync_file()?;
    let json = serde_json::to_string_pretty(connection)
        .map_err(|error| format!("Sync settings could not be serialized: {}", error))?;
    fs::write(&path, format!("{}\n", json))
        .map_err(|error| format!("{} could not be written: {}", path.display(), error))?;
    // The file holds the device token: readable by this user only.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn sync_status_of(connection: &SyncConnection) -> SyncStatus {
    SyncStatus {
        connected: !connection.token.is_empty(),
        server_url: connection.server_url.clone(),
        username: connection.username.clone(),
        last_sync_at: connection.last_sync_at.clone(),
    }
}

// "pi.local" + 8787 -> "http://pi.local:8787". A port already in the URL wins,
// and a path is kept for servers behind a reverse proxy.
pub(crate) fn normalize_server_url(url: &str, port: Option<u16>) -> Result<String, String> {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Enter the address of your sync server.".to_string());
    }
    let (scheme, rest) = match trimmed.split_once("://") {
        Some((scheme, rest)) => (scheme.to_lowercase(), rest),
        None => ("http".to_string(), trimmed),
    };
    if scheme != "http" && scheme != "https" {
        return Err("The server address must start with http:// or https://.".to_string());
    }
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if host.is_empty() || host.contains(char::is_whitespace) || host.contains('@') {
        return Err("The server address is not valid.".to_string());
    }
    let has_port = if host.starts_with('[') {
        host.contains("]:")
    } else {
        host.contains(':')
    };
    let host = match (has_port, port) {
        (false, Some(port)) => format!("{}:{}", host, port),
        _ => host.to_string(),
    };
    Ok(format!("{}://{}{}", scheme, host, path))
}

// Shown in the server's web dashboard, e.g. "thinkpad".
fn device_name() -> String {
    Command::new("hostnamectl")
        .arg("--pretty")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
        .or_else(|| {
            fs::read_to_string("/proc/sys/kernel/hostname")
                .ok()
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "Linux PC".to_string())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(HTTP_TIMEOUT).build()
}

fn http_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(status, response) => {
            let message = response
                .into_json::<serde_json::Value>()
                .ok()
                .and_then(|body| body.get("error").and_then(|value| value.as_str()).map(String::from));
            match message {
                Some(message) => message,
                None => format!("The sync server answered with HTTP {}.", status),
            }
        }
        ureq::Error::Transport(transport) => {
            format!("The sync server could not be reached: {}", transport)
        }
    }
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn item_key(kind: &str, id: &str) -> String {
    format!("{}:{}", kind, id)
}

// ----- what this device sends ---------------------------------------------------

fn scope_of(everywhere: bool) -> String {
    if everywhere { "shared" } else { "platform" }.to_string()
}

// Paths in entries for all devices are written relative to the home folder
// with forward slashes ("~/Projects/app"), which every EasyAlias understands.
pub(crate) fn shareable_path(path: &str) -> String {
    let trimmed = path.trim();
    let mut result = trimmed.to_string();
    if let Ok(home) = home_dir() {
        let home = home.display().to_string();
        let home = home.trim_end_matches(['/', '\\']);
        if !home.is_empty() {
            let lower = trimmed.to_lowercase();
            let home_lower = home.to_lowercase();
            let matches = if PLATFORM == "windows" { lower.starts_with(&home_lower) } else { trimmed.starts_with(home) };
            let rest = &trimmed[home.len().min(trimmed.len())..];
            if matches && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\')) {
                result = format!("~{}", rest);
            }
        }
    }
    if PLATFORM == "windows" {
        result = result.replace('\\', "/");
    }
    result
}

pub(crate) fn local_sync_changes(
    connection: &SyncConnection,
    aliases: &[AliasEntry],
    automations: &[Automation],
    now: &str,
) -> Vec<SyncChange> {
    let mut changes = Vec::new();
    let mut current = HashSet::new();

    for alias in aliases.iter().filter(|alias| alias.global) {
        let key = item_key("alias", &alias.id);
        if connection.known.get(&key) != Some(&alias.updated_at) {
            let mut outgoing = alias.clone();
            if alias.everywhere {
                outgoing.path = shareable_path(&alias.path);
            }
            changes.push(SyncChange {
                kind: "alias".to_string(),
                id: alias.id.clone(),
                updated_at: alias.updated_at.clone(),
                deleted: false,
                data: serde_json::to_value(&outgoing).ok(),
                scope: scope_of(alias.everywhere),
            });
        }
        current.insert(key);
    }

    for automation in automations.iter().filter(|automation| automation.global) {
        let key = item_key("automation", &automation.id);
        if connection.known.get(&key) != Some(&automation.updated_at) {
            // Hotkeys are per device: an automation shared with three computers must
            // not grab the same shortcut everywhere.
            let mut shared = automation.clone();
            shared.hotkey = None;
            if automation.everywhere {
                shared.path = shareable_path(&automation.path);
            }
            changes.push(SyncChange {
                kind: "automation".to_string(),
                id: automation.id.clone(),
                updated_at: automation.updated_at.clone(),
                deleted: false,
                data: serde_json::to_value(&shared).ok(),
                scope: scope_of(automation.everywhere),
            });
        }
        current.insert(key);
    }

    // Known before but no longer a global entry here: deleted, or switched
    // back to "this device only".
    for key in connection.known.keys() {
        if current.contains(key) {
            continue;
        }
        if let Some((kind, id)) = key.split_once(':') {
            changes.push(SyncChange {
                kind: kind.to_string(),
                id: id.to_string(),
                updated_at: now.to_string(),
                deleted: true,
                data: None,
                scope: scope_of(connection.shared.contains(key)),
            });
        }
    }

    changes
}

// ----- what this device receives --------------------------------------------------

pub(crate) struct LocalData {
    pub(crate) aliases: Vec<AliasEntry>,
    pub(crate) automations: Vec<Automation>,
    pub(crate) trash: Vec<TrashEntry>,
    pub(crate) automation_trash: Vec<AutomationTrashEntry>,
}

pub(crate) struct ApplyOutcome {
    pub(crate) received: usize,
    pub(crate) conflicts: Vec<String>,
    pub(crate) aliases_changed: bool,
    pub(crate) automations_changed: bool,
}

pub(crate) fn apply_remote_changes(
    connection: &mut SyncConnection,
    remote: Vec<SyncChange>,
    local: &mut LocalData,
    deleted_at: u64,
) -> ApplyOutcome {
    let mut outcome = ApplyOutcome {
        received: 0,
        conflicts: Vec::new(),
        aliases_changed: false,
        automations_changed: false,
    };

    // An entry moved between "all my Macs" and "all my devices" arrives as a
    // removal in one space plus the entry in the other: not a deletion.
    let live: HashSet<(String, bool)> = remote
        .iter()
        .filter(|change| !change.deleted)
        .map(|change| (item_key(&change.kind, &change.id), change.scope == "shared"))
        .collect();

    for change in remote {
        let key = item_key(&change.kind, &change.id);
        let everywhere = change.scope == "shared";
        if change.deleted && live.contains(&(key.clone(), !everywhere)) {
            continue;
        }
        if !change.deleted {
            if everywhere {
                connection.shared.insert(key.clone());
            } else {
                connection.shared.remove(&key);
            }
        }
        match change.kind.as_str() {
            "alias" => {
                let position = local.aliases.iter().position(|alias| alias.id == change.id);
                if change.deleted {
                    connection.known.remove(&key);
                    connection.shared.remove(&key);
                    if let Some(index) = position
                        .filter(|index| local.aliases[*index].global && local.aliases[*index].everywhere == everywhere)
                    {
                        let alias = local.aliases.remove(index);
                        local.trash.retain(|entry| entry.alias.id != alias.id);
                        local.trash.push(TrashEntry { alias, deleted_at });
                        outcome.received += 1;
                        outcome.aliases_changed = true;
                    }
                    continue;
                }
                let Some(mut alias) = change
                    .data
                    .and_then(|data| serde_json::from_value::<AliasEntry>(data).ok())
                else {
                    continue;
                };
                alias.global = true;
                alias.everywhere = everywhere;
                if everywhere {
                    // Written on another operating system: build this one's command.
                    alias.command_preview = platform::preview_command(
                        &alias.action,
                        &alias.path,
                        alias.custom_command.as_deref().unwrap_or(""),
                    );
                }
                if alias.id != change.id || validate_alias_entry(&alias).is_err() {
                    continue;
                }
                match position {
                    Some(index) => {
                        let existing = &local.aliases[index];
                        if existing.updated_at == alias.updated_at {
                            connection.known.insert(key, alias.updated_at);
                            continue;
                        }
                        // The server already decided who wins (with clocks
                        // corrected). Only an edit made here that has not been
                        // sent yet, or an entry made local on purpose, stays.
                        if !existing.global || connection.known.get(&key) != Some(&existing.updated_at) {
                            continue;
                        }
                        if local
                            .aliases
                            .iter()
                            .any(|other| other.id != alias.id && other.name == alias.name)
                        {
                            outcome.conflicts.push(alias.name.clone());
                            continue;
                        }
                        connection.known.insert(key, alias.updated_at.clone());
                        local.aliases[index] = alias;
                    }
                    None => {
                        if local.aliases.iter().any(|other| other.name == alias.name) {
                            outcome.conflicts.push(alias.name.clone());
                            continue;
                        }
                        connection.known.insert(key, alias.updated_at.clone());
                        local.trash.retain(|entry| entry.alias.id != alias.id);
                        local.aliases.push(alias);
                    }
                }
                outcome.received += 1;
                outcome.aliases_changed = true;
            }
            "automation" => {
                let position = local
                    .automations
                    .iter()
                    .position(|automation| automation.id == change.id);
                if change.deleted {
                    connection.known.remove(&key);
                    connection.shared.remove(&key);
                    if let Some(index) = position.filter(|index| {
                        local.automations[*index].global && local.automations[*index].everywhere == everywhere
                    }) {
                        let automation = local.automations.remove(index);
                        local
                            .automation_trash
                            .retain(|entry| entry.automation.id != automation.id);
                        local.automation_trash.push(AutomationTrashEntry {
                            automation,
                            deleted_at,
                        });
                        outcome.received += 1;
                        outcome.automations_changed = true;
                    }
                    continue;
                }
                let Some(mut automation) = change
                    .data
                    .and_then(|data| serde_json::from_value::<Automation>(data).ok())
                else {
                    continue;
                };
                automation.global = true;
                automation.everywhere = everywhere;
                automation.hotkey = None;
                if automation.id != change.id
                    || validate_automations(std::slice::from_ref(&automation)).is_err()
                {
                    continue;
                }
                match position {
                    Some(index) => {
                        let existing = &local.automations[index];
                        if existing.updated_at == automation.updated_at {
                            connection.known.insert(key, automation.updated_at);
                            continue;
                        }
                        if !existing.global
                            || connection.known.get(&key) != Some(&existing.updated_at)
                        {
                            continue;
                        }
                        // Keep this device's own hotkey.
                        automation.hotkey = existing.hotkey.clone();
                        connection.known.insert(key, automation.updated_at.clone());
                        local.automations[index] = automation;
                    }
                    None => {
                        if local
                            .automations
                            .iter()
                            .any(|other| other.name == automation.name)
                        {
                            outcome.conflicts.push(automation.name.clone());
                            continue;
                        }
                        connection.known.insert(key, automation.updated_at.clone());
                        local
                            .automation_trash
                            .retain(|entry| entry.automation.id != automation.id);
                        local.automations.push(automation);
                    }
                }
                outcome.received += 1;
                outcome.automations_changed = true;
            }
            _ => {}
        }
    }

    outcome
}

// ----- connection -----------------------------------------------------------------

pub(crate) fn sync_status() -> Result<SyncStatus, String> {
    Ok(sync_status_of(&load_sync_connection()?))
}

pub(crate) fn sync_connect(url: &str, port: Option<u16>, username: &str, password: &str) -> Result<SyncStatus, String> {
    let server_url = normalize_server_url(url, port)?;
    if username.trim().is_empty() || password.is_empty() {
        return Err("Enter the username and password of your sync server.".to_string());
    }
    let agent = agent();
    let health: serde_json::Value = agent
        .get(&format!("{}/api/health", server_url))
        .call()
        .map_err(http_error)?
        .into_json()
        .map_err(|_| "This address does not answer like an EasyAlias Sync Server.".to_string())?;
    if health.get("name").and_then(|value| value.as_str()) != Some("easyalias-sync") {
        return Err("This address does not answer like an EasyAlias Sync Server.".to_string());
    }
    let login: serde_json::Value = agent
        .post(&format!("{}/api/login", server_url))
        .send_json(serde_json::json!({
            "username": username.trim(),
            "password": password,
            "device": device_name(),
        }))
        .map_err(http_error)?
        .into_json()
        .map_err(|error| format!("The sync server sent an invalid answer: {}", error))?;
    let token = login
        .get("token")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "The sync server did not hand out a device token.".to_string())?;
    // A fresh connection starts from scratch: every global entry is offered
    // to the server once and everything already there is pulled.
    let connection = SyncConnection {
        server_url,
        username: username.trim().to_string(),
        token: token.to_string(),
        last_revision: 0,
        last_sync_at: None,
        known: Default::default(),
        shared: Default::default(),
    };
    write_sync_connection(&connection)?;
    WATCH_GENERATION.fetch_add(1, Ordering::SeqCst);
    Ok(sync_status_of(&connection))
}

pub(crate) fn sync_disconnect() -> Result<SyncStatus, String> {
    WATCH_GENERATION.fetch_add(1, Ordering::SeqCst);
    let mut connection = load_sync_connection()?;
    if !connection.token.is_empty() {
        // Best effort: an unreachable server must not keep the device signed in.
        let _ = agent()
            .post(&format!("{}/api/logout", connection.server_url))
            .set("Authorization", &format!("Bearer {}", connection.token))
            .send_json(serde_json::json!({}));
    }
    connection.token.clear();
    connection.last_revision = 0;
    connection.known.clear();
    connection.shared.clear();
    write_sync_connection(&connection)?;
    Ok(sync_status_of(&connection))
}

// ----- one sync, in three steps -----------------------------------------------------
// The TUI reads and writes files only on its own thread; just the network
// request runs in the background. `prepare` and `finish` touch the files,
// `send` only talks to the server.

pub(crate) struct PreparedSync {
    connection: SyncConnection,
    changes: Vec<SyncChange>,
    now: String,
}

#[derive(Debug, Clone)]
pub(crate) struct SyncSummary {
    pub(crate) sent: usize,
    pub(crate) received: usize,
    pub(crate) conflicts: Vec<String>,
}

pub(crate) fn prepare_sync() -> Result<Option<PreparedSync>, String> {
    let connection = load_sync_connection()?;
    if connection.token.is_empty() {
        return Ok(None);
    }
    ensure_app_files()?;
    let now = now_rfc3339();
    let changes = local_sync_changes(&connection, &load_config_aliases()?, &load_automation_entries()?, &now);
    Ok(Some(PreparedSync { connection, changes, now }))
}

pub(crate) fn send_sync(prepared: &PreparedSync) -> Result<SyncResponse, String> {
    agent()
        .post(&format!("{}/api/sync", prepared.connection.server_url))
        .set("Authorization", &format!("Bearer {}", prepared.connection.token))
        .send_json(serde_json::json!({
            "platform": PLATFORM,
            "since": prepared.connection.last_revision,
            // Lets the server correct for a wrong clock on this computer.
            "clientTime": prepared.now,
            "changes": &prepared.changes,
        }))
        .map_err(http_error)?
        .into_json()
        .map_err(|error| format!("The sync server sent an invalid answer: {}", error))
}

pub(crate) fn finish_sync(prepared: PreparedSync, response: SyncResponse) -> Result<SyncSummary, String> {
    // Re-read everything: the user may have changed something meanwhile.
    let mut connection = load_sync_connection()?;
    if connection.token != prepared.connection.token {
        return Err("Sync was disconnected.".to_string());
    }
    let mut local = LocalData {
        aliases: load_config_aliases()?,
        automations: load_automation_entries()?,
        trash: load_trash_entries()?,
        automation_trash: load_automation_trash_entries()?,
    };
    for change in &prepared.changes {
        let key = item_key(&change.kind, &change.id);
        if change.deleted {
            connection.known.remove(&key);
            connection.shared.remove(&key);
        } else {
            if change.scope == "shared" {
                connection.shared.insert(key.clone());
            } else {
                connection.shared.remove(&key);
            }
            connection.known.insert(key, change.updated_at.clone());
        }
    }

    let mut remote = response.changes;
    if response.full_resync {
        // Everything the server still has is in `remote`; entries this
        // computer knows but the server no longer lists were deleted meanwhile.
        let present: HashSet<String> = remote
            .iter()
            .filter(|change| !change.deleted)
            .map(|change| item_key(&change.kind, &change.id))
            .collect();
        let missing: Vec<String> = connection
            .known
            .keys()
            .filter(|key| !present.contains(*key))
            .cloned()
            .collect();
        for key in missing {
            if let Some((kind, id)) = key.split_once(':') {
                remote.push(SyncChange {
                    kind: kind.to_string(),
                    id: id.to_string(),
                    updated_at: prepared.now.clone(),
                    deleted: true,
                    data: None,
                    scope: scope_of(connection.shared.contains(&key)),
                });
            }
        }
    }

    let outcome = apply_remote_changes(&mut connection, remote, &mut local, unix_timestamp()?);
    if outcome.aliases_changed {
        local.aliases.sort_by(|left, right| left.name.cmp(&right.name));
        validate_alias_collection(&local.aliases)?;
        local.trash.sort_by(|left, right| right.deleted_at.cmp(&left.deleted_at));
        write_trash_entries(&local.trash)?;
        write_alias_files(&local.aliases)?;
    }
    if outcome.automations_changed {
        validate_automations(&local.automations)?;
        local
            .automation_trash
            .sort_by(|left, right| right.deleted_at.cmp(&left.deleted_at));
        write_automation_trash_entries(&local.automation_trash)?;
        write_automation_entries(&local.automations)?;
    }
    connection.last_revision = response.revision;
    connection.last_sync_at = Some(prepared.now);
    write_sync_connection(&connection)?;
    Ok(SyncSummary {
        sent: prepared.changes.len(),
        received: outcome.received,
        conflicts: outcome.conflicts,
    })
}

// Everything at once, for `easyalias-tui sync` and tests.
pub(crate) fn sync_now_inner() -> Result<SyncSummary, String> {
    let prepared = prepare_sync()?
        .ok_or_else(|| "Sync is not connected. Run: easyalias-tui sync connect <server>".to_string())?;
    let response = send_sync(&prepared)?;
    finish_sync(prepared, response)
}

// ----- live updates ---------------------------------------------------------------

fn watch_is_current(generation: u64) -> bool {
    WATCH_GENERATION.load(Ordering::SeqCst) == generation
}

// Keeps a connection to the server's event stream open and sends a message
// whenever another device changed something, so the TUI syncs right away.
pub(crate) fn start_sync_watch(notify: Sender<()>) {
    let generation = WATCH_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    thread::spawn(move || {
        let mut pause_seconds = 5;
        while watch_is_current(generation) {
            let Ok(connection) = load_sync_connection() else {
                return;
            };
            if connection.token.is_empty() {
                // Not connected (yet): look again later, a connect may follow.
                for _ in 0..5 {
                    if !watch_is_current(generation) {
                        return;
                    }
                    thread::sleep(std::time::Duration::from_secs(1));
                }
                continue;
            }
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(std::time::Duration::from_secs(10))
                // The server sends a heartbeat every 25 seconds.
                .timeout_read(std::time::Duration::from_secs(70))
                .build();
            let request = agent
                .get(&format!("{}/api/events?platform={}", connection.server_url, PLATFORM))
                .set("Authorization", &format!("Bearer {}", connection.token));
            match request.call() {
                Ok(response) => {
                    pause_seconds = 5;
                    let mut event = String::new();
                    for line in BufReader::new(response.into_reader()).lines() {
                        if !watch_is_current(generation) {
                            return;
                        }
                        let Ok(line) = line else {
                            break;
                        };
                        if let Some(name) = line.strip_prefix("event:") {
                            event = name.trim().to_string();
                        } else if let Some(data) = line.strip_prefix("data:") {
                            if event == "change" || event == "ready" {
                                let revision = serde_json::from_str::<serde_json::Value>(data.trim())
                                    .ok()
                                    .and_then(|value| value.get("revision").and_then(|revision| revision.as_u64()))
                                    .unwrap_or(u64::MAX);
                                let seen = load_sync_connection()
                                    .map(|connection| connection.last_revision)
                                    .unwrap_or(0);
                                if revision > seen && notify.send(()).is_err() {
                                    return;
                                }
                            }
                        } else if line.is_empty() {
                            event.clear();
                        }
                    }
                }
                Err(ureq::Error::Status(401, _)) => {
                    pause_seconds = 60;
                }
                Err(_) => {}
            }
            for _ in 0..pause_seconds {
                if !watch_is_current(generation) {
                    return;
                }
                thread::sleep(std::time::Duration::from_secs(1));
            }
            pause_seconds = (pause_seconds * 2).min(60);
        }
    });
}
