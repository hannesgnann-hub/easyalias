//! Profile files: everything EasyAlias knows in one portable JSON file -
//! aliases, automations (with their hotkeys), schedules, settings and the
//! sunrise/sunset region. Meant for moving to a new computer or keeping a
//! complete backup. The sync connection and the Trash are not included: the
//! device token belongs to this computer only.
//!
//! Importing merges: entries with the same id or name are replaced, everything
//! else stays. Ids are kept, so a restored profile is recognized by the sync
//! server instead of creating duplicates.

use crate::*;

pub(crate) const PROFILE_FORMAT: &str = "easyalias-profile";
pub(crate) const PROFILE_VERSION: u32 = 1;
const PROFILE_PLATFORM: &str = "linux";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileFile {
    pub(crate) format: String,
    pub(crate) version: u32,
    pub(crate) exported_at: String,
    // "macos", "linux" or "windows": aliases are shell-specific, so the import
    // dialog warns when the profile comes from another operating system.
    pub(crate) platform: String,
    #[serde(default)]
    pub(crate) aliases: Vec<AliasEntry>,
    #[serde(default)]
    pub(crate) automations: Vec<Automation>,
    #[serde(default)]
    pub(crate) timed_automations: Vec<TimedAutomation>,
    #[serde(default)]
    pub(crate) settings: Option<AppSettings>,
    #[serde(default)]
    pub(crate) sun_location: Option<SunLocationSetting>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileSummary {
    pub(crate) exported_at: String,
    pub(crate) platform: String,
    pub(crate) same_platform: bool,
    pub(crate) alias_count: usize,
    pub(crate) automation_count: usize,
    pub(crate) schedule_count: usize,
    pub(crate) has_settings: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileExportResult {
    pub(crate) file: String,
    pub(crate) summary: ProfileSummary,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProfileImportResult {
    pub(crate) aliases: usize,
    pub(crate) automations: usize,
    pub(crate) schedules: usize,
    pub(crate) replaced: usize,
    pub(crate) settings_applied: bool,
    // Hotkeys dropped because another automation here already uses them.
    pub(crate) hotkeys_cleared: Vec<String>,
}

fn summary_of(profile: &ProfileFile) -> ProfileSummary {
    ProfileSummary {
        exported_at: profile.exported_at.clone(),
        platform: profile.platform.clone(),
        same_platform: profile.platform == PROFILE_PLATFORM,
        alias_count: profile.aliases.len(),
        automation_count: profile.automations.len(),
        schedule_count: profile.timed_automations.len(),
        has_settings: profile.settings.is_some(),
    }
}

pub(crate) fn build_profile(exported_at: &str) -> Result<ProfileFile, String> {
    let timed_automations = load_timed_automation_entries()?
        .into_iter()
        .map(|mut entry| {
            // Run history belongs to this computer.
            entry.last_run_at = None;
            entry.last_run_status = None;
            entry.last_run_output = None;
            entry.last_triggered_date = None;
            entry
        })
        .collect();
    Ok(ProfileFile {
        format: PROFILE_FORMAT.to_string(),
        version: PROFILE_VERSION,
        exported_at: exported_at.to_string(),
        platform: PROFILE_PLATFORM.to_string(),
        aliases: load_config_aliases()?,
        automations: load_automation_entries()?,
        timed_automations,
        settings: Some(load_app_settings()?),
        sun_location: Some(load_sun_location()?),
    })
}

pub(crate) fn read_profile(path: &Path) -> Result<ProfileFile, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("{} could not be inspected: {}", path.display(), error))?;
    if !metadata.is_file() {
        return Err("Choose an EasyAlias profile file.".to_string());
    }
    if metadata.len() > MAX_BACKUP_BYTES {
        return Err("The profile is larger than 5 MB.".to_string());
    }
    let content = fs::read_to_string(path)
        .map_err(|error| format!("{} could not be read: {}", path.display(), error))?;
    let profile: ProfileFile = serde_json::from_str(&content)
        .map_err(|_| "This is not an EasyAlias profile. Alias and automation backups are imported from the main window.".to_string())?;
    if profile.format != PROFILE_FORMAT {
        return Err("This is not an EasyAlias profile.".to_string());
    }
    if profile.version != PROFILE_VERSION {
        return Err("This profile was made by a newer EasyAlias. Update EasyAlias and try again.".to_string());
    }
    validate_alias_collection(&profile.aliases)?;
    validate_automation_backup_collection(&profile.automations)?;
    for entry in &profile.timed_automations {
        validate_timed_automation(entry, &profile.automations)?;
    }
    if let Some(settings) = &profile.settings {
        validate_app_settings(settings)?;
    }
    Ok(profile)
}

#[tauri::command]
pub(crate) fn export_profile(destination: String, exported_at: String) -> Result<ProfileExportResult, String> {
    if destination.trim().is_empty() {
        return Err("Choose where to save the profile.".to_string());
    }
    if exported_at.trim().is_empty() {
        return Err("Export timestamp is missing.".to_string());
    }
    ensure_app_files()?;
    let profile = build_profile(&exported_at)?;
    let json = serde_json::to_string_pretty(&profile)
        .map_err(|error| format!("The profile could not be serialized: {}", error))?;
    let path = PathBuf::from(destination);
    fs::write(&path, format!("{}\n", json))
        .map_err(|error| format!("{} could not be written: {}", path.display(), error))?;
    Ok(ProfileExportResult {
        file: path.display().to_string(),
        summary: summary_of(&profile),
    })
}

// Reads and checks a profile before anything changes, so the dialog can show
// what is in it.
#[tauri::command]
pub(crate) fn inspect_profile(path: String) -> Result<ProfileSummary, String> {
    Ok(summary_of(&read_profile(Path::new(&path))?))
}

pub(crate) struct ProfileImportPlan {
    pub(crate) result: ProfileImportResult,
    // Schedules to (re)register with the OS, and ones whose automation is gone.
    pub(crate) scheduled: Vec<TimedAutomation>,
    pub(crate) removed_schedule_ids: Vec<String>,
    pub(crate) all_schedules: Vec<TimedAutomation>,
    pub(crate) autostart: Option<bool>,
}

// Merges the profile into the files on disk. OS registration (schedules,
// hotkeys, autostart) is left to the command, so this part is testable.
pub(crate) fn import_profile_inner(
    path: &Path,
    imported_at: &str,
    apply_settings: bool,
) -> Result<ProfileImportPlan, String> {
    if imported_at.trim().is_empty() {
        return Err("Import timestamp is missing.".to_string());
    }
    let profile = read_profile(path)?;
    ensure_app_files()?;

    // ----- aliases: same id or same name is replaced -----
    let incoming_ids: HashSet<String> = profile.aliases.iter().map(|alias| alias.id.clone()).collect();
    let incoming_names: HashSet<String> = profile.aliases.iter().map(|alias| alias.name.clone()).collect();
    let mut aliases = load_config_aliases()?;
    let before = aliases.len();
    aliases.retain(|alias| !incoming_ids.contains(&alias.id) && !incoming_names.contains(&alias.name));
    let mut replaced = before - aliases.len();
    let alias_count = profile.aliases.len();
    aliases.extend(profile.aliases.into_iter().map(|mut alias| {
        alias.updated_at = imported_at.to_string();
        alias
    }));
    aliases.sort_by(|left, right| left.name.cmp(&right.name));
    validate_alias_collection(&aliases)?;
    let setup = shell_setup()?;
    ensure_shell_source(&setup)?;
    write_alias_files(&aliases)?;

    // ----- automations -----
    let incoming_ids: HashSet<String> = profile.automations.iter().map(|automation| automation.id.clone()).collect();
    let incoming_names: HashSet<String> = profile.automations.iter().map(|automation| automation.name.clone()).collect();
    let mut automations = load_automation_entries()?;
    let before = automations.len();
    automations.retain(|automation| !incoming_ids.contains(&automation.id) && !incoming_names.contains(&automation.name));
    replaced += before - automations.len();
    let taken_hotkeys: HashSet<String> = automations
        .iter()
        .filter_map(|automation| automation.hotkey.clone())
        .collect();
    let mut hotkeys_cleared = Vec::new();
    let automation_count = profile.automations.len();
    for mut automation in profile.automations {
        if automation.hotkey.as_ref().is_some_and(|hotkey| taken_hotkeys.contains(hotkey)) {
            automation.hotkey = None;
            hotkeys_cleared.push(automation.name.clone());
        }
        automation.updated_at = imported_at.to_string();
        automations.push(automation);
    }
    automations.sort_by(|left, right| {
        right
            .favorite
            .cmp(&left.favorite)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    validate_automations(&automations)?;
    write_automation_entries(&automations)?;

    // ----- schedules: imported ones replace same ids; schedules of
    // automations that were just replaced by name would point nowhere -----
    let automation_ids: HashSet<&str> = automations.iter().map(|automation| automation.id.as_str()).collect();
    let incoming_ids: HashSet<String> = profile.timed_automations.iter().map(|entry| entry.id.clone()).collect();
    let mut removed_schedule_ids = Vec::new();
    let mut schedules: Vec<TimedAutomation> = Vec::new();
    for entry in load_timed_automation_entries()? {
        if incoming_ids.contains(&entry.id) {
            continue;
        }
        if automation_ids.contains(entry.automation_id.as_str()) {
            schedules.push(entry);
        } else {
            removed_schedule_ids.push(entry.id);
        }
    }
    let scheduled: Vec<TimedAutomation> = profile
        .timed_automations
        .into_iter()
        .map(|mut entry| {
            entry.updated_at = imported_at.to_string();
            entry
        })
        .collect();
    for entry in &scheduled {
        validate_timed_automation(entry, &automations)?;
    }
    schedules.extend(scheduled.iter().cloned());
    write_timed_automation_entries(&schedules)?;

    // ----- settings: device-specific ones (start at login, sync) stay -----
    let mut autostart = None;
    let mut settings_applied = false;
    if apply_settings {
        if let Some(mut settings) = profile.settings {
            let current = load_app_settings()?;
            settings.autostart = current.autostart;
            // Paths are per computer: keep where this one keeps its alias file.
            settings.alias_file = current.alias_file.clone();
            settings.alias_file_sourced_elsewhere = current.alias_file_sourced_elsewhere;
            settings.sync_enabled = current.sync_enabled;
            validate_app_settings(&settings)?;
            write_app_settings(&settings)?;
            autostart = Some(settings.autostart);
            settings_applied = true;
        }
        if let Some(sun_location) = profile.sun_location {
            write_sun_location(&sun_location)?;
        }
    }

    Ok(ProfileImportPlan {
        result: ProfileImportResult {
            aliases: alias_count,
            automations: automation_count,
            schedules: scheduled.len(),
            replaced,
            settings_applied,
            hotkeys_cleared,
        },
        scheduled,
        removed_schedule_ids,
        all_schedules: schedules,
        autostart,
    })
}

#[tauri::command]
pub(crate) fn import_profile(
    app: tauri::AppHandle,
    path: String,
    imported_at: String,
    apply_settings: bool,
) -> Result<ProfileImportResult, String> {
    let plan = import_profile_inner(Path::new(&path), &imported_at, apply_settings)?;
    for id in &plan.removed_schedule_ids {
        let _ = unschedule_timed_automation_linux(id);
    }
    let mut problems = Vec::new();
    for entry in &plan.scheduled {
        let outcome = if entry.trigger_kind == "clock" {
            schedule_timed_automation_linux(entry)
        } else {
            unschedule_timed_automation_linux(&entry.id)
        };
        if let Err(error) = outcome {
            problems.push(error);
        }
    }
    if let Err(error) = sync_sun_timed_automations_checker_linux(&plan.all_schedules) {
        problems.push(error);
    }
    register_all_automation_hotkeys(&app);
    if let Some(enabled) = plan.autostart {
        apply_autostart(&app, enabled);
    }
    if let Some(problem) = problems.first() {
        return Err(format!(
            "The profile was imported, but a schedule could not be registered: {}",
            problem
        ));
    }
    Ok(plan.result)
}
