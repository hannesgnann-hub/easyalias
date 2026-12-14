//! Shared data types, constants and serde defaults.

use crate::*;

// Autostart passes this flag so the app can start hidden (window only in the
// menu-bar tray) instead of popping to the foreground at login.
pub(crate) const AUTOSTART_FLAG: &str = "--autostarted";

// Must match the frontend AliasEntry shape. serde's camelCase conversion keeps
// Rust idiomatic while still producing JSON fields like customCommand/createdAt.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AliasEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) action: String,
    pub(crate) custom_command: Option<String>,
    pub(crate) command_preview: String,
    #[serde(default)]
    pub(crate) favorite: bool,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    // Shared with the user's other devices through the sync server. Local
    // entries (the default, and what every older file contains) never leave
    // this computer.
    #[serde(default)]
    pub(crate) global: bool,
    // Shared with every operating system ("all my devices"), not only this
    // one. Only meaningful together with `global`.
    #[serde(default)]
    pub(crate) everywhere: bool,
}

// A conservative, single-line alias found in a shell startup file. The source
// path and line number let the backend verify the selection again on import.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShellAliasCandidate {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) command: String,
    pub(crate) line_number: usize,
    pub(crate) source_file: String,
}

// State returned to the frontend on load/save. Besides aliases, it contains
// display paths and setup status for the UI header.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppState {
    pub(crate) aliases: Vec<AliasEntry>,
    pub(crate) config_file: String,
    pub(crate) aliases_file: String,
    pub(crate) source_line: String,
    pub(crate) shell_name: String,
    pub(crate) shell_config_file: String,
    pub(crate) shell_source_present: bool,
    pub(crate) import_candidates: Vec<ShellAliasCandidate>,
}

// Import returns the updated state together with the backup locations so the UI
// can tell the user where every changed startup file was preserved.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportResult {
    pub(crate) state: AppState,
    pub(crate) imported_count: usize,
    pub(crate) backup_file: String,
}

// Portable backups are deliberately wrapped in a versioned envelope instead
// of exposing config.json directly. This gives future releases room to evolve
// the format while rejecting unrelated or malformed JSON files today.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AliasBackup {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) exported_at: String,
    pub(crate) aliases: Vec<AliasEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupExportResult {
    pub(crate) file: String,
    pub(crate) exported_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupImportResult {
    pub(crate) state: AppState,
    pub(crate) imported_count: usize,
    pub(crate) replaced_count: usize,
    // Set when the file was a marketplace package that also has automations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationBackup {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) exported_at: String,
    pub(crate) automations: Vec<Automation>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationBackupImportResult {
    pub(crate) automations: Vec<Automation>,
    pub(crate) imported_count: usize,
    pub(crate) replaced_count: usize,
    // Set when the file was a marketplace package that also has aliases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) note: Option<String>,
}

// Deleted aliases live in a separate file so config.json remains fully
// backwards-compatible. deleted_at is Unix time, which makes the 30-day
// retention rule independent from locale and frontend date parsing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrashEntry {
    pub(crate) alias: AliasEntry,
    pub(crate) deleted_at: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrashMutationResult {
    pub(crate) state: AppState,
    pub(crate) trash: Vec<TrashEntry>,
}

// Automations are intentionally stored separately from aliases. Each workflow
// has one working directory and an ordered list of commands or timed pauses.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationStep {
    pub(crate) id: String,
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) command: String,
    #[serde(default)]
    pub(crate) seconds: u64,
    #[serde(default = "default_command_behavior")]
    pub(crate) behavior: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Automation {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) steps: Vec<AutomationStep>,
    #[serde(default)]
    pub(crate) favorite: bool,
    // A free-text label the UI groups and filters automations by. Empty
    // means "ungrouped"; older automations.json files without this field
    // default to that.
    #[serde(default)]
    pub(crate) group: String,
    // An optional global keyboard shortcut that runs this automation from
    // anywhere while EasyAlias is running, e.g. "CmdOrCtrl+Shift+L". Stored
    // here so it travels with the automation through backups and exports.
    // Older automations.json files without this field default to None.
    #[serde(default)]
    pub(crate) hotkey: Option<String>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    // Shared with the user's other devices through the sync server. Local
    // entries (the default, and what every older file contains) never leave
    // this computer.
    #[serde(default)]
    pub(crate) global: bool,
    // Shared with every operating system ("all my devices"), not only this
    // one. Only meaningful together with `global`.
    #[serde(default)]
    pub(crate) everywhere: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationTrashEntry {
    pub(crate) automation: Automation,
    pub(crate) deleted_at: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationTrashMutationResult {
    pub(crate) automations: Vec<Automation>,
    pub(crate) trash: Vec<AutomationTrashEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationCommandResult {
    pub(crate) exit_code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) process_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TerminalApp {
    pub(crate) id: String,
    pub(crate) name: String,
}

// One automation run gets one persistent /bin/zsh process, so `cd` and
// exported environment variables carry over between steps exactly as they
// would in a real terminal. A background thread streams its merged
// stdout/stderr line by line into `output_rx`; commands are matched to their
// output by writing a unique sentinel after each one.
pub(crate) struct AutomationSessionHandle {
    pub(crate) child: Child,
    pub(crate) stdin: ChildStdin,
    pub(crate) output_rx: mpsc::Receiver<String>,
}

#[derive(Default)]
pub(crate) struct AutomationSessions(pub(crate) Mutex<HashMap<String, AutomationSessionHandle>>);

pub(crate) const AUTOMATION_DONE_MARKER: &str = "__EASYALIAS_AUTOMATION_DONE__";
pub(crate) const AUTOMATION_BG_MARKER: &str = "__EASYALIAS_AUTOMATION_BG__";

// A timed automation schedules an existing Automation to run at a wall-clock
// time, or at that day's actual sunrise/sunset, optionally on specific
// weekdays, through the OS's own scheduler (launchd on macOS) so it fires
// even while EasyAlias is not running. `days` uses lowercase three-letter
// abbreviations ("mon".."sun"); empty means every day. Run history is
// intentionally just the most recent attempt - there is no UI for a full
// log, only "did the last run work".
//
// Clock-time entries each get their own exact-fire launchd job (unchanged
// from before). Sunrise/sunset entries instead ride along on one shared
// periodic "sun checker" job, since their fire time shifts by roughly a
// minute a day and so can't be baked into a fixed OS calendar trigger;
// `last_triggered_date` stops that periodic check from firing an entry more
// than once on the same calendar day.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TimedAutomation {
    pub(crate) id: String,
    pub(crate) automation_id: String,
    #[serde(default = "default_trigger_kind")]
    pub(crate) trigger_kind: String,
    #[serde(default)]
    pub(crate) time: String,
    #[serde(default)]
    pub(crate) days: Vec<String>,
    #[serde(default = "default_true")]
    pub(crate) enabled: bool,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
    #[serde(default)]
    pub(crate) last_run_at: Option<u64>,
    #[serde(default)]
    pub(crate) last_run_status: Option<String>,
    #[serde(default)]
    pub(crate) last_run_output: Option<String>,
    #[serde(default)]
    pub(crate) last_triggered_date: Option<String>,
}

pub(crate) fn default_trigger_kind() -> String {
    "clock".to_string()
}

pub(crate) fn default_true() -> bool {
    true
}

pub(crate) const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

// Sunrise/sunset triggers only need an approximate location - close enough
// that "sunrise" fires within a few minutes of the real one - not a precise
// street address, so this is a small fixed table of region keys mapped to a
// representative city's coordinates, picked from a dropdown instead of
// typing exact latitude/longitude.
pub(crate) const SUN_REGIONS: &[(&str, &str, f64, f64)] = &[
    ("us-pacific", "US Pacific (Los Angeles)", 34.05, -118.24),
    ("us-mountain", "US Mountain (Denver)", 39.74, -104.99),
    ("us-central", "US Central (Chicago)", 41.88, -87.63),
    ("us-eastern", "US Eastern (New York)", 40.71, -74.01),
    ("uk-ireland", "UK & Ireland (London)", 51.51, -0.13),
    ("eu-west", "EU West (Paris)", 48.86, 2.35),
    ("eu-central", "EU Central (Berlin)", 52.52, 13.40),
    ("eu-east", "EU East (Kyiv)", 50.45, 30.52),
    ("asia-east", "East Asia (Tokyo)", 35.68, 139.69),
    ("asia-south", "South Asia (Delhi)", 28.61, 77.21),
    ("australia", "Australia (Sydney)", -33.87, 151.21),
];

pub(crate) fn sun_region_coordinates(region: &str) -> Option<(f64, f64)> {
    SUN_REGIONS
        .iter()
        .find(|(key, _, _, _)| *key == region)
        .map(|(_, _, latitude, longitude)| (*latitude, *longitude))
}

// A single global setting (not per-automation - the user has one physical
// location) that all sunrise/sunset timed automations share.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SunLocationSetting {
    pub(crate) region: String,
}

pub(crate) fn default_sun_location() -> SunLocationSetting {
    SunLocationSetting {
        region: "eu-central".to_string(),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SunRegionOption {
    pub(crate) value: String,
    pub(crate) label: String,
}

// App-wide preferences, stored in ~/.easyalias/settings.json. Every field has
// a default so an older or partial file still loads, and new fields can be
// added later without a migration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppSettings {
    // "system" follows the OS light/dark setting; "light"/"dark" force one.
    #[serde(default = "default_theme")]
    pub(crate) theme: String,
    // What happens when an automation's global hotkey is pressed:
    // "window" brings EasyAlias forward and shows the run view with live
    // output; "background" runs it headlessly with only a short toast.
    #[serde(default = "default_hotkey_behavior")]
    pub(crate) hotkey_behavior: String,
    // Whether the alias view offers its built-in alias suggestions.
    #[serde(default = "default_true")]
    pub(crate) show_suggestions: bool,
    // Whether EasyAlias launches (hidden) at login so global hotkeys are
    // always available. The plugin's OS-level registration is the source of
    // truth; this field mirrors it for the UI.
    #[serde(default)]
    pub(crate) autostart: bool,
    // Accessibility preferences. All default to off so existing users see no
    // change; the OS-level "reduce motion" setting is honored regardless.
    // Status messages stay until dismissed instead of disappearing after 3 s.
    #[serde(default)]
    pub(crate) keep_messages: bool,
    // Larger text and controls throughout the window.
    #[serde(default)]
    pub(crate) large_ui: bool,
    // No animations or transitions, even if the OS setting is off.
    #[serde(default)]
    pub(crate) reduce_motion: bool,
    // Ask before moving an alias to the Trash.
    #[serde(default)]
    pub(crate) confirm_deletes: bool,
    // Sync with a self-hosted EasyAlias Sync Server. Off: every sync control
    // is hidden. The connection itself lives in ~/.easyalias/sync.json.
    #[serde(default)]
    pub(crate) sync_enabled: bool,
    // Look for a new GitHub release at startup and twice a day.
    #[serde(default = "default_true")]
    pub(crate) check_updates: bool,
    // Where the generated alias file lives ("" = ~/.easyalias). Changed only
    // through Settings → Alias file, which also rewires the shell.
    #[serde(default)]
    pub(crate) alias_file: String,
    // The user's dotfiles already source that file; EasyAlias adds no line.
    #[serde(default)]
    pub(crate) alias_file_sourced_elsewhere: bool,
}

pub(crate) fn default_theme() -> String {
    "system".to_string()
}

pub(crate) fn default_hotkey_behavior() -> String {
    "window".to_string()
}

pub(crate) fn default_app_settings() -> AppSettings {
    AppSettings {
        theme: default_theme(),
        hotkey_behavior: default_hotkey_behavior(),
        show_suggestions: true,
        autostart: false,
        keep_messages: false,
        large_ui: false,
        reduce_motion: false,
        confirm_deletes: false,
        sync_enabled: false,
        check_updates: true,
        alias_file: String::new(),
        alias_file_sourced_elsewhere: false,
    }
}

pub(crate) const THEME_VALUES: [&str; 3] = ["system", "light", "dark"];
pub(crate) const HOTKEY_BEHAVIOR_VALUES: [&str; 2] = ["window", "background"];

// Keep the established aliases.zsh path for backwards compatibility. The file
// contains syntax understood by both zsh and Bash, regardless of its extension.
// The source line for the default location; kept for tests and reference.
#[allow(dead_code)]
pub(crate) const SOURCE_LINE: &str = "source ~/.easyalias/aliases.zsh";
pub(crate) const APP_ALIAS_NAME: &str = "easya";
pub(crate) const APP_ALIAS_LINE: &str = "alias easya='open /Applications/EasyAlias.app'";
pub(crate) const IMPORT_MARKER_CONTENT: &str = "shell alias import prompt handled\n";
pub(crate) const BACKUP_FORMAT: &str = "easyalias-backup";
pub(crate) const BACKUP_VERSION: u32 = 1;
pub(crate) const AUTOMATION_BACKUP_FORMAT: &str = "easyalias-automation-backup";
pub(crate) const AUTOMATION_BACKUP_VERSION: u32 = 1;
pub(crate) const MAX_BACKUP_BYTES: u64 = 5 * 1024 * 1024;
pub(crate) const MAX_BACKUP_ALIASES: usize = 5000;
pub(crate) const TRASH_RETENTION_SECONDS: u64 = 30 * 24 * 60 * 60;
pub(crate) const MAX_AUTOMATIONS: usize = 200;
pub(crate) const MAX_AUTOMATION_STEPS: usize = 100;
pub(crate) const MAX_AUTOMATION_COMMAND_BYTES: usize = 16 * 1024;
pub(crate) const MAX_AUTOMATION_OUTPUT_CHARS: usize = 20_000;
pub(crate) const MAX_WAIT_SECONDS: u64 = 24 * 60 * 60;
// How often the shared sunrise/sunset checker job re-evaluates every
// sun-triggered timed automation. Tighter than a cosmetic theme check would
// need, since this actually drives real automation runs.
pub(crate) const SUN_CHECK_INTERVAL_SECONDS: u64 = 300;

pub(crate) fn default_command_behavior() -> String {
    "wait".to_string()
}

#[derive(Debug)]
pub(crate) struct ShellSetup {
    pub(crate) name: String,
    pub(crate) config_files: Vec<PathBuf>,
}

// ----- sync ---------------------------------------------------------------------

// ~/.easyalias/sync.json: the connection to the sync server. The password is
// never stored, only the device token the server handed out at login.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncConnection {
    #[serde(default)]
    pub(crate) server_url: String,
    #[serde(default)]
    pub(crate) username: String,
    #[serde(default)]
    pub(crate) token: String,
    // Highest server revision this device has seen.
    #[serde(default)]
    pub(crate) last_revision: u64,
    #[serde(default)]
    pub(crate) last_sync_at: Option<String>,
    // "alias:<id>" / "automation:<id>" -> updatedAt of the last synced copy.
    // Tells which global items changed locally and which ones were deleted.
    #[serde(default)]
    pub(crate) known: std::collections::BTreeMap<String, String>,
    // Keys of the known entries that live in the shared space.
    #[serde(default)]
    pub(crate) shared: std::collections::BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncStatus {
    pub(crate) connected: bool,
    pub(crate) server_url: String,
    pub(crate) username: String,
    pub(crate) last_sync_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncResult {
    pub(crate) state: AppState,
    pub(crate) automations: Vec<Automation>,
    pub(crate) trash: Vec<TrashEntry>,
    pub(crate) automation_trash: Vec<AutomationTrashEntry>,
    pub(crate) status: SyncStatus,
    pub(crate) sent: usize,
    pub(crate) received: usize,
    // Remote aliases not applied because a local alias already uses the name.
    pub(crate) conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncChange {
    pub(crate) kind: String,
    pub(crate) id: String,
    pub(crate) updated_at: String,
    pub(crate) deleted: bool,
    #[serde(default)]
    pub(crate) data: Option<serde_json::Value>,
    // "platform" (this operating system) or "shared" (all devices).
    #[serde(default)]
    pub(crate) scope: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncResponse {
    pub(crate) revision: u64,
    pub(crate) changes: Vec<SyncChange>,
    // The device was offline longer than the server keeps deletion markers:
    // `changes` is the complete list, anything missing from it was deleted.
    #[serde(default)]
    pub(crate) full_resync: bool,
}
