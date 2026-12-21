use super::*;
use std::ffi::OsString;
use std::sync::Mutex;

static HOME_LOCK: Mutex<()> = Mutex::new(());

struct TemporaryHome {
    path: PathBuf,
    previous_home: Option<OsString>,
    previous_shell: Option<OsString>,
}

impl TemporaryHome {
    fn create() -> Self {
        Self::create_with_shell("/bin/zsh")
    }

    fn create_with_shell(shell: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "easyalias-import-test-{}-{}",
            std::process::id(),
            unix_timestamp().unwrap()
        ));
        fs::create_dir_all(&path).unwrap();
        let previous_home = env::var_os("HOME");
        let previous_shell = env::var_os("SHELL");
        env::set_var("HOME", &path);
        env::set_var("SHELL", shell);

        Self {
            path,
            previous_home,
            previous_shell,
        }
    }
}

impl Drop for TemporaryHome {
    fn drop(&mut self) {
        if let Some(previous_home) = &self.previous_home {
            env::set_var("HOME", previous_home);
        } else {
            env::remove_var("HOME");
        }
        if let Some(previous_shell) = &self.previous_shell {
            env::set_var("SHELL", previous_shell);
        } else {
            env::remove_var("SHELL");
        }
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn test_alias(id: &str, name: &str, command: &str) -> AliasEntry {
    AliasEntry {
        id: id.to_string(),
        name: name.to_string(),
        path: String::new(),
        action: "custom".to_string(),
        custom_command: Some(command.to_string()),
        command_preview: command.to_string(),
        favorite: false,
        created_at: "2026-08-13T18:00:00.000Z".to_string(),
        updated_at: "2026-08-13T18:00:00.000Z".to_string(),
        global: false,
        everywhere: false,
    }
}

#[test]
fn custom_aliases_use_a_selected_path_without_changing_the_calling_shell() {
    assert_eq!(alias_command("custom", "", "npm run dev"), "npm run dev");
    assert_eq!(
        alias_command("custom", "~/Projects/app", "npm run dev"),
        r#"(cd "$HOME/Projects/app" && npm run dev)"#
    );
}

fn test_automation(id: &str, name: &str, command: &str) -> Automation {
    Automation {
        id: id.to_string(),
        name: name.to_string(),
        path: "~/Projects".to_string(),
        steps: vec![AutomationStep {
            id: format!("{}-step", id),
            kind: "command".to_string(),
            command: command.to_string(),
            seconds: 0,
            behavior: "wait".to_string(),
        }],
        favorite: false,
        group: String::new(),
        hotkey: None,
        created_at: "2026-08-25T12:00:00.000Z".to_string(),
        updated_at: "2026-08-25T12:00:00.000Z".to_string(),
        global: false,
        everywhere: false,
    }
}

#[test]
fn parses_common_alias_forms_without_running_a_shell() {
    let single = parse_shell_alias_line("alias ll='ls -lah'", 4).unwrap();
    assert_eq!(single.name, "ll");
    assert_eq!(single.command, "ls -lah");
    assert_eq!(single.id, "shell-line-4");

    let double =
        parse_shell_alias_line(r#"alias project="cd \"$HOME/My Project\"""#, 8).unwrap();
    assert_eq!(double.command, "cd \"$HOME/My Project\"");

    let escaped = parse_shell_alias_line(r"alias notes=open\ ~/notes.txt", 12).unwrap();
    assert_eq!(escaped.command, "open ~/notes.txt");
}

#[test]
fn skips_aliases_that_are_unsafe_to_move_automatically() {
    assert!(parse_shell_alias_line("  alias nested='echo nested'", 1).is_none());
    assert!(parse_shell_alias_line("alias -g pipe='| grep'", 2).is_none());
    assert!(parse_shell_alias_line("alias one='echo one' two='echo two'", 3).is_none());
    assert!(parse_shell_alias_line("alias easya='open something-else'", 4).is_none());
    assert!(parse_shell_alias_line("alias broken='missing quote", 5).is_none());
}

#[test]
fn skips_repeated_alias_names() {
    let content = "alias gs='git status'\nalias ll='ls -lah'\nalias gs='git status --short'\n";
    let candidates = find_shell_aliases(content);

    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].name, "ll");
}

#[test]
fn old_alias_json_defaults_to_not_favorite() {
    let legacy = r#"{
        "id":"legacy-1",
        "name":"ll",
        "path":"",
        "action":"custom",
        "customCommand":"ls -lah",
        "commandPreview":"ls -lah",
        "createdAt":"2026-07-01T12:00:00.000Z",
        "updatedAt":"2026-07-01T12:00:00.000Z"
    }"#;

    let alias: AliasEntry = serde_json::from_str(legacy).unwrap();
    assert!(!alias.favorite);
}

#[test]
fn deleted_alias_can_be_restored_from_trash() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    write_alias_files(&[test_alias("one", "ll", "ls -lah")]).unwrap();

    let deleted = move_alias_to_trash("one".to_string()).unwrap();
    assert!(deleted.state.aliases.is_empty());
    assert_eq!(deleted.trash.len(), 1);
    assert_eq!(deleted.trash[0].alias.name, "ll");
    assert!(!fs::read_to_string(aliases_file().unwrap())
        .unwrap()
        .contains("alias ll="));

    let restored = restore_trash_alias("one".to_string()).unwrap();
    assert_eq!(restored.state.aliases.len(), 1);
    assert!(restored.trash.is_empty());
    assert!(fs::read_to_string(aliases_file().unwrap())
        .unwrap()
        .contains("alias ll='ls -lah'"));
}

#[test]
fn expired_trash_entries_are_removed_automatically() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    let now = unix_timestamp().unwrap();
    write_trash_entries(&[
        TrashEntry {
            alias: test_alias("expired", "old", "echo old"),
            deleted_at: now.saturating_sub(TRASH_RETENTION_SECONDS + 1),
        },
        TrashEntry {
            alias: test_alias("current", "new", "echo new"),
            deleted_at: now,
        },
    ])
    .unwrap();

    let trash = load_trash_entries().unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].alias.id, "current");
    assert!(!fs::read_to_string(trash_file().unwrap())
        .unwrap()
        .contains("expired"));
}

#[test]
fn replaces_only_confirmed_lines_and_preserves_file_shape() {
    let content = "export PATH=/opt/bin:$PATH\nalias ll='ls -lah'\nalias gs='git status'\n";
    let selected = HashMap::from([(2, "ll")]);

    assert_eq!(
        replace_imported_alias_lines(content, &selected),
        "export PATH=/opt/bin:$PATH\n: # EasyAlias imported alias ll\nalias gs='git status'\n"
    );
}

#[test]
fn first_start_import_creates_backup_and_managed_files() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    let zshrc_path = temporary_home.path.join(".zshrc");
    fs::write(
        &zshrc_path,
        "alias legacy='echo legacy'\nexport PATH=/opt/bin:$PATH\n",
    )
    .unwrap();

    let initial_state = load_aliases().unwrap();
    assert_eq!(initial_state.import_candidates.len(), 1);
    assert_eq!(initial_state.import_candidates[0].name, "legacy");

    let result = import_shell_aliases(
        vec![initial_state.import_candidates[0].id.clone()],
        "2026-07-17T12:00:00.000Z".to_string(),
    )
    .unwrap();

    assert_eq!(result.imported_count, 1);
    assert!(temporary_home
        .path
        .join(result.backup_file.trim_start_matches("~/"))
        .exists());
    assert!(fs::read_to_string(&zshrc_path)
        .unwrap()
        .contains(": # EasyAlias imported alias legacy"));
    assert!(fs::read_to_string(aliases_file().unwrap())
        .unwrap()
        .contains("alias legacy='echo legacy'"));
    assert_eq!(load_config_aliases().unwrap().len(), 1);
    assert!(import_marker_file(&shell_setup().unwrap())
        .unwrap()
        .exists());
}

#[test]
fn imports_aliases_from_a_safely_sourced_dotfile() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    let zshrc = temporary_home.path.join(".zshrc");
    let aliases = temporary_home.path.join(".config/zsh/aliases");
    fs::create_dir_all(aliases.parent().unwrap()).unwrap();
    fs::write(&zshrc, "source \"$HOME/.config/zsh/aliases\"\n").unwrap();
    fs::write(&aliases, "alias project='cd ~/Projects/app'\n").unwrap();

    let initial = load_aliases().unwrap();
    assert_eq!(initial.import_candidates.len(), 1);
    assert_eq!(initial.import_candidates[0].name, "project");
    assert_eq!(initial.import_candidates[0].source_file, "~/.config/zsh/aliases");

    let result = import_shell_aliases(
        vec![initial.import_candidates[0].id.clone()],
        "2026-12-10T12:00:00.000Z".to_string(),
    )
    .unwrap();

    assert_eq!(result.imported_count, 1);
    assert!(fs::read_to_string(&zshrc).unwrap().contains("source \"$HOME/.config/zsh/aliases\""));
    assert!(fs::read_to_string(&aliases)
        .unwrap()
        .contains(": # EasyAlias imported alias project"));
    assert!(aliases
        .parent()
        .unwrap()
        .read_dir()
        .unwrap()
        .any(|entry| entry.unwrap().file_name().to_string_lossy().starts_with("aliases.easyalias-backup-")));
}

#[test]
fn connects_zsh_and_bash_when_login_shell_is_zsh() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create_with_shell("/bin/zsh");

    let state = load_aliases().unwrap();
    assert_eq!(state.shell_name, "zsh + Bash");
    assert!(state.shell_config_file.contains("~/.zshrc"));
    assert!(state.shell_config_file.contains("~/.bash_profile"));
    assert!(state.shell_config_file.contains("~/.bashrc"));
    assert!(state.shell_source_present);

    for file_name in [".zshrc", ".bash_profile", ".bashrc"] {
        let content = fs::read_to_string(temporary_home.path.join(file_name)).unwrap();
        assert!(content.contains(SOURCE_LINE));
        assert!(content.contains(APP_ALIAS_LINE));
    }
}

#[test]
fn bash_imports_from_both_startup_files_with_separate_backups() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create_with_shell("/bin/bash");
    fs::write(
        temporary_home.path.join(".bash_profile"),
        "alias loginonly='echo login'\n",
    )
    .unwrap();
    fs::write(
        temporary_home.path.join(".bashrc"),
        "alias interactive='echo interactive'\n",
    )
    .unwrap();

    let state = load_aliases().unwrap();
    assert_eq!(state.import_candidates.len(), 2);
    let ids = state
        .import_candidates
        .iter()
        .map(|candidate| candidate.id.clone())
        .collect();
    let result = import_shell_aliases(ids, "2026-08-14T00:00:00.000Z".to_string()).unwrap();

    assert_eq!(result.imported_count, 2);
    assert_eq!(result.backup_file.split(", ").count(), 2);
    assert!(
        fs::read_to_string(temporary_home.path.join(".bash_profile"))
            .unwrap()
            .contains(": # EasyAlias imported alias loginonly")
    );
    assert!(fs::read_to_string(temporary_home.path.join(".bashrc"))
        .unwrap()
        .contains(": # EasyAlias imported alias interactive"));
    assert!(result.backup_file.split(", ").all(|path| temporary_home
        .path
        .join(path.trim_start_matches("~/"))
        .exists()));
}

#[test]
fn backup_export_contains_only_selected_aliases() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    write_alias_files(&[
        test_alias("one", "ll", "ls -lah"),
        test_alias("two", "gs", "git status"),
    ])
    .unwrap();
    let destination = temporary_home.path.join("selected.json");

    let result = export_alias_backup(
        vec!["two".to_string()],
        destination.display().to_string(),
        "2026-08-13T18:30:00.000Z".to_string(),
    )
    .unwrap();
    let backup = read_backup(&destination).unwrap();

    assert_eq!(result.exported_count, 1);
    assert_eq!(backup.aliases.len(), 1);
    assert_eq!(backup.aliases[0].name, "gs");
}

#[test]
fn backup_import_replaces_name_conflicts_and_keeps_other_aliases() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    write_alias_files(&[
        test_alias("current-ll", "ll", "ls"),
        test_alias("keep", "gs", "git status"),
    ])
    .unwrap();
    let backup_path = temporary_home.path.join("restore.json");
    let backup = AliasBackup {
        format: BACKUP_FORMAT.to_string(),
        version: BACKUP_VERSION,
        exported_at: "2026-08-13T18:30:00.000Z".to_string(),
        aliases: vec![
            test_alias("backup-ll", "ll", "ls -lah"),
            test_alias("backup-dcu", "dcu", "docker compose up -d"),
        ],
    };
    fs::write(&backup_path, serde_json::to_string(&backup).unwrap()).unwrap();

    let result = import_alias_backup(
        backup_path.display().to_string(),
        vec!["backup-ll".to_string(), "backup-dcu".to_string()],
        "2026-08-13T19:00:00.000Z".to_string(),
    )
    .unwrap();

    assert_eq!(result.imported_count, 2);
    assert_eq!(result.replaced_count, 1);
    assert_eq!(result.state.aliases.len(), 3);
    assert!(result
        .state
        .aliases
        .iter()
        .any(|alias| alias.name == "ll" && alias.command_preview == "ls -lah"));
    assert!(result.state.aliases.iter().any(|alias| alias.name == "gs"));
    assert!(result.state.aliases.iter().any(|alias| alias.name == "dcu"));
}

#[test]
fn automation_backup_export_contains_only_selected_workflows() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    write_automation_entries(&[
        test_automation("build", "Build", "npm run build"),
        test_automation("deploy", "Deploy", "npm run deploy"),
    ])
    .unwrap();
    let destination = temporary_home.path.join("automations-selected.json");

    let result = export_automation_backup(
        vec!["deploy".to_string()],
        destination.display().to_string(),
        "2026-08-25T12:30:00.000Z".to_string(),
    )
    .unwrap();
    let backup = read_automation_backup(&destination).unwrap();

    assert_eq!(result.exported_count, 1);
    assert_eq!(backup.automations.len(), 1);
    assert_eq!(backup.automations[0].name, "Deploy");
}

#[test]
fn automation_backup_import_replaces_names_and_keeps_other_workflows() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    write_automation_entries(&[
        test_automation("current-build", "Build", "npm run build:old"),
        test_automation("keep", "Keep", "echo keep"),
    ])
    .unwrap();
    let backup_path = temporary_home.path.join("automations-restore.json");
    let backup = AutomationBackup {
        format: AUTOMATION_BACKUP_FORMAT.to_string(),
        version: AUTOMATION_BACKUP_VERSION,
        exported_at: "2026-08-25T12:30:00.000Z".to_string(),
        automations: vec![
            test_automation("backup-build", "Build", "npm run build:new"),
            test_automation("backup-test", "Test", "npm test"),
        ],
    };
    fs::write(&backup_path, serde_json::to_string(&backup).unwrap()).unwrap();

    let result = import_automation_backup_inner(
        backup_path.display().to_string(),
        vec!["backup-build".to_string(), "backup-test".to_string()],
        "2026-08-25T13:00:00.000Z".to_string(),
    )
    .unwrap();

    assert_eq!(result.imported_count, 2);
    assert_eq!(result.replaced_count, 1);
    assert_eq!(result.automations.len(), 3);
    assert!(result.automations.iter().any(|automation| {
        automation.name == "Build"
            && automation.steps[0].command == "npm run build:new"
            && automation.id != "backup-build"
    }));
    assert!(result
        .automations
        .iter()
        .any(|automation| automation.name == "Keep"));
    assert!(result
        .automations
        .iter()
        .any(|automation| automation.name == "Test"));
}

#[test]
fn deleted_automation_can_be_restored_from_trash() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    write_automation_entries(&[test_automation("build", "Build", "npm run build")]).unwrap();

    let deleted = move_automation_to_trash_inner("build").unwrap();
    assert!(deleted.automations.is_empty());
    assert_eq!(deleted.trash.len(), 1);
    assert_eq!(deleted.trash[0].automation.name, "Build");

    let restored = restore_trash_automation_inner("build").unwrap();
    assert_eq!(restored.automations.len(), 1);
    assert_eq!(restored.automations[0].name, "Build");
    assert!(restored.trash.is_empty());
}

#[test]
fn expired_automation_trash_entries_are_removed_automatically() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    let now = unix_timestamp().unwrap();
    write_automation_trash_entries(&[
        AutomationTrashEntry {
            automation: test_automation("expired", "Expired", "echo expired"),
            deleted_at: now.saturating_sub(TRASH_RETENTION_SECONDS + 1),
        },
        AutomationTrashEntry {
            automation: test_automation("current", "Current", "echo current"),
            deleted_at: now,
        },
    ])
    .unwrap();

    let trash = load_automation_trash_entries().unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].automation.id, "current");
    assert!(!fs::read_to_string(automation_trash_file().unwrap())
        .unwrap()
        .contains("expired"));
}

#[test]
fn accepts_a_valid_sequential_automation() {
    let automation = Automation {
        id: "devstart".to_string(),
        name: "DevStart".to_string(),
        path: "~/Projects/nava".to_string(),
        steps: vec![
            AutomationStep {
                id: "compose".to_string(),
                kind: "command".to_string(),
                command: "docker compose up -d".to_string(),
                seconds: 0,
                behavior: "wait".to_string(),
            },
            AutomationStep {
                id: "settle".to_string(),
                kind: "wait".to_string(),
                command: String::new(),
                seconds: 10,
                behavior: "wait".to_string(),
            },
        ],
        favorite: false,
        group: "Backend".to_string(),
        hotkey: None,
        created_at: "2026-08-24T18:00:00.000Z".to_string(),
        updated_at: "2026-08-24T18:00:00.000Z".to_string(),
        global: false,
        everywhere: false,
    };

    assert!(validate_automations(&[automation]).is_ok());
}

#[test]
fn rejects_invalid_automation_steps() {
    let automation = Automation {
        id: "broken".to_string(),
        name: "Broken".to_string(),
        path: "~/Projects/nava".to_string(),
        steps: vec![AutomationStep {
            id: "wait".to_string(),
            kind: "wait".to_string(),
            command: String::new(),
            seconds: 0,
            behavior: "background".to_string(),
        }],
        favorite: false,
        group: String::new(),
        hotkey: None,
        created_at: "2026-08-24T18:00:00.000Z".to_string(),
        updated_at: "2026-08-24T18:00:00.000Z".to_string(),
        global: false,
        everywhere: false,
    };

    let validation_error = validate_automations(&[automation]).unwrap_err();
    assert!(validation_error.contains("between 1 second and 24 hours"));
}

// Reproduces the reported bug: a "cd mac_src" step followed by a command
// that only succeeds from inside that subdirectory. Each step used to run
// in its own fresh shell, so the `cd` had no effect on the next step.
#[test]
fn automation_session_keeps_directory_change_across_steps() {
    let base = env::temp_dir().join(format!(
        "easyalias-automation-session-test-{}",
        unix_timestamp().unwrap()
    ));
    let subdir = base.join("mac_src");
    fs::create_dir_all(&subdir).unwrap();

    let mut session = spawn_automation_session(&base).unwrap();

    let cd_result = execute_in_session(&mut session, "cd mac_src", false).unwrap();
    assert_eq!(cd_result.exit_code, Some(0));

    let pwd_result = execute_in_session(&mut session, "pwd", false).unwrap();
    assert_eq!(pwd_result.exit_code, Some(0));
    assert!(
        pwd_result.stdout.trim().ends_with("/mac_src"),
        "expected pwd to report the subdirectory, got: {:?}",
        pwd_result.stdout
    );

    let _ = session.child.kill();
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn automation_session_background_command_does_not_block_next_step() {
    let base = env::temp_dir().join(format!(
        "easyalias-automation-session-bg-test-{}",
        unix_timestamp().unwrap()
    ));
    fs::create_dir_all(&base).unwrap();

    let mut session = spawn_automation_session(&base).unwrap();

    let bg_result = execute_in_session(&mut session, "sleep 5", true).unwrap();
    assert!(bg_result.process_id.is_some());

    let echo_result = execute_in_session(&mut session, "echo still-here", false).unwrap();
    assert_eq!(echo_result.exit_code, Some(0));
    assert_eq!(echo_result.stdout.trim(), "still-here");

    let _ = session.child.kill();
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn rejects_a_group_label_over_the_length_limit() {
    let mut automation = test_automation("grouped", "Grouped", "echo hi");
    automation.group = "g".repeat(61);

    let validation_error = validate_automations(&[automation]).unwrap_err();
    assert!(validation_error.contains("group label"));
}

#[test]
fn parses_valid_and_rejects_invalid_times() {
    assert_eq!(parse_time_of_day("09:30").unwrap(), (9, 30));
    assert_eq!(parse_time_of_day("00:00").unwrap(), (0, 0));
    assert_eq!(parse_time_of_day("23:59").unwrap(), (23, 59));
    assert!(parse_time_of_day("24:00").is_err());
    assert!(parse_time_of_day("9:30").is_ok()); // single-digit hour is fine, just parsed as u32
    assert!(parse_time_of_day("09:60").is_err());
    assert!(parse_time_of_day("not-a-time").is_err());
}

fn test_timed_automation(id: &str, automation_id: &str, time: &str) -> TimedAutomation {
    TimedAutomation {
        id: id.to_string(),
        automation_id: automation_id.to_string(),
        trigger_kind: "clock".to_string(),
        time: time.to_string(),
        days: Vec::new(),
        enabled: true,
        created_at: "2026-08-24T18:00:00.000Z".to_string(),
        updated_at: "2026-08-24T18:00:00.000Z".to_string(),
        last_run_at: None,
        last_run_status: None,
        last_run_output: None,
        last_triggered_date: None,
    }
}

#[test]
fn validates_timed_automation_against_its_target() {
    let automation = test_automation("devstart", "DevStart", "echo hi");
    let mut entry = test_timed_automation("timed-1", "devstart", "09:00");
    entry.days = vec!["mon".to_string(), "wed".to_string()];
    assert!(validate_timed_automation(&entry, &[automation.clone()]).is_ok());

    entry.automation_id = "missing".to_string();
    assert!(validate_timed_automation(&entry, &[automation.clone()])
        .unwrap_err()
        .contains("Choose an automation"));

    entry.automation_id = "devstart".to_string();
    entry.days = vec!["someday".to_string()];
    assert!(validate_timed_automation(&entry, &[automation])
        .unwrap_err()
        .contains("weekday"));
}

// Exercises the real macOS scheduler end to end: writes a LaunchAgent
// plist, loads it with the actual `launchctl`, confirms launchd reports
// it as registered, then removes it and confirms launchd forgets it.
// Uses a temporary HOME so the plist never touches the developer's real
// ~/Library/LaunchAgents.
#[test]
fn schedules_and_unschedules_a_real_launchd_job() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let home = TemporaryHome::create();

    let mut entry = test_timed_automation(
        &format!("test-schedule-{}", unix_timestamp().unwrap()),
        "devstart",
        "03:17",
    );
    entry.days = vec!["mon".to_string()];

    schedule_timed_automation_macos(&entry).unwrap();

    let plist_path = timed_automation_plist_path(&entry.id).unwrap();
    assert!(plist_path.exists(), "plist was not written");
    let plist_content = fs::read_to_string(&plist_path).unwrap();
    assert!(plist_content.contains(&timed_automation_launchd_label(&entry.id)));
    assert!(plist_content.contains("<integer>3</integer>"));
    assert!(plist_content.contains("<integer>17</integer>"));
    assert!(plist_content.contains("<integer>1</integer>")); // Monday

    let label = timed_automation_launchd_label(&entry.id);
    let list_output = Command::new("launchctl").arg("list").arg(&label).output().unwrap();
    assert!(
        list_output.status.success(),
        "launchctl does not report the job as loaded: {}",
        String::from_utf8_lossy(&list_output.stderr)
    );

    unschedule_timed_automation_macos(&entry.id).unwrap();
    assert!(!plist_path.exists(), "plist was not removed");

    let list_after = Command::new("launchctl").arg("list").arg(&label).output().unwrap();
    assert!(
        !list_after.status.success(),
        "launchctl still reports the job as loaded after unscheduling"
    );

    drop(home);
}

#[test]
fn rejects_an_unknown_trigger_kind() {
    let automation = test_automation("devstart", "DevStart", "echo hi");
    let mut entry = test_timed_automation("timed-1", "devstart", "09:00");
    entry.trigger_kind = "moonrise".to_string();
    assert!(validate_timed_automation(&entry, &[automation])
        .unwrap_err()
        .contains("not a valid trigger"));
}

// At the equator, day length stays close to 12 hours year-round
// regardless of season - a solid sanity check for the algorithm that
// does not depend on an external reference table.
#[test]
fn sunrise_and_sunset_are_roughly_12_hours_apart_at_the_equator() {
    for day in [1, 80, 172, 264, 355] {
        let sunrise = sun_event_utc_minutes(day, 0.0, 0.0, true).unwrap();
        let sunset = sun_event_utc_minutes(day, 0.0, 0.0, false).unwrap();
        let day_length = sunset - sunrise;
        assert!(
            (day_length - 720.0).abs() < 20.0,
            "day {} expected ~720 min of daylight at the equator, got {}",
            day,
            day_length
        );
    }
}

#[test]
fn sun_never_sets_near_the_pole_in_local_summer() {
    // Just inside the Arctic Circle around the summer solstice: the sun
    // should not set at all (midnight sun), so cos(hour angle) falls
    // outside [-1, 1] and the function returns None.
    assert!(sun_event_utc_minutes(172, 78.0, 0.0, false).is_none());
}

#[test]
fn sun_never_rises_near_the_pole_in_local_winter() {
    // Same location, opposite solstice - polar night.
    assert!(sun_event_utc_minutes(355, 78.0, 0.0, true).is_none());
}

#[test]
fn converts_utc_sun_event_to_local_time_with_wraparound() {
    assert_eq!(sun_event_local_time(360.0, 120), (8, 0)); // 06:00 UTC + 2h = 08:00
    assert_eq!(sun_event_local_time(30.0, -120), (22, 30)); // 00:30 UTC - 2h wraps to the previous day, 22:30
    assert_eq!(sun_event_local_time(1430.0, 60), (0, 50)); // 23:50 UTC + 1h wraps past midnight to 00:50
}

#[test]
fn local_snapshot_reads_date_weekday_and_offset() {
    use chrono::FixedOffset;
    let offset = FixedOffset::east_opt(2 * 3600).unwrap();
    let now = offset.with_ymd_and_hms(2026, 3, 21, 6, 45, 0).unwrap();
    let snapshot = local_snapshot(&now);
    assert_eq!((snapshot.hour, snapshot.minute), (6, 45));
    assert_eq!(snapshot.date, "2026-03-21");
    assert_eq!(snapshot.day_of_year, 80);
    assert_eq!(snapshot.weekday, "sat");
    assert_eq!(snapshot.utc_offset_minutes, 120);

    let india = FixedOffset::west_opt(-(5 * 3600 + 30 * 60)).unwrap();
    let snapshot = local_snapshot(&india.with_ymd_and_hms(2026, 12, 31, 23, 59, 0).unwrap());
    assert_eq!(snapshot.day_of_year, 365);
    assert_eq!(snapshot.utc_offset_minutes, 330);
}

#[test]
fn resolves_clock_trigger_time_directly() {
    let entry = test_timed_automation("timed-1", "devstart", "14:30");
    assert_eq!(resolve_trigger_time_today(&entry, 80, 0).unwrap(), Some((14, 30)));
}

#[test]
fn resolves_sunrise_trigger_using_the_configured_region() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let home = TemporaryHome::create();

    write_sun_location(&SunLocationSetting {
        region: "eu-central".to_string(),
    })
    .unwrap();
    let mut entry = test_timed_automation("timed-1", "devstart", "");
    entry.trigger_kind = "sunrise".to_string();
    let resolved = resolve_trigger_time_today(&entry, 172, 120).unwrap();
    assert!(resolved.is_some());

    drop(home);
}

#[test]
fn check_sun_timed_automations_skips_an_entry_already_triggered_today() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let home = TemporaryHome::create();

    write_sun_location(&SunLocationSetting {
        region: "eu-central".to_string(),
    })
    .unwrap();
    let automation = test_automation("devstart", "DevStart", "echo hi");
    write_automation_entries(&[automation]).unwrap();

    let mut entry = test_timed_automation("timed-1", "devstart", "");
    entry.trigger_kind = "sunrise".to_string();
    entry.last_triggered_date = Some(local_now().date);
    write_timed_automation_entries(&[entry]).unwrap();

    check_sun_timed_automations().unwrap();

    let entries = load_timed_automation_entries().unwrap();
    assert_eq!(
        entries[0].last_run_at, None,
        "an entry already triggered today should not run again"
    );

    drop(home);
}

#[test]
fn check_sun_timed_automations_skips_a_disabled_entry() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let home = TemporaryHome::create();

    write_sun_location(&SunLocationSetting {
        region: "eu-central".to_string(),
    })
    .unwrap();
    let automation = test_automation("devstart", "DevStart", "echo hi");
    write_automation_entries(&[automation]).unwrap();

    let mut entry = test_timed_automation("timed-1", "devstart", "");
    entry.trigger_kind = "sunrise".to_string();
    entry.enabled = false;
    write_timed_automation_entries(&[entry]).unwrap();

    check_sun_timed_automations().unwrap();

    let entries = load_timed_automation_entries().unwrap();
    assert_eq!(entries[0].last_run_at, None, "a disabled entry should never run");
    assert_eq!(entries[0].last_triggered_date, None);

    drop(home);
}

// Exercises the real macOS scheduler end to end for the shared sunrise/
// sunset checker job, the same way schedules_and_unschedules_a_real_
// launchd_job does for a single clock-time timed automation.
#[test]
fn schedules_and_unschedules_the_real_sun_checker_launchd_job() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let home = TemporaryHome::create();

    schedule_sun_timed_automations_checker_macos().unwrap();

    let plist_path = sun_timed_automations_checker_plist_path().unwrap();
    assert!(plist_path.exists(), "plist was not written");
    let plist_content = fs::read_to_string(&plist_path).unwrap();
    assert!(plist_content.contains(&sun_timed_automations_checker_launchd_label()));
    assert!(plist_content.contains("--check-sun-timed-automations"));
    assert!(plist_content.contains(&format!("<integer>{}</integer>", SUN_CHECK_INTERVAL_SECONDS)));
    assert!(plist_content.contains("<key>RunAtLoad</key>"));

    let label = sun_timed_automations_checker_launchd_label();
    let list_output = Command::new("launchctl").arg("list").arg(&label).output().unwrap();
    assert!(
        list_output.status.success(),
        "launchctl does not report the job as loaded: {}",
        String::from_utf8_lossy(&list_output.stderr)
    );

    unschedule_sun_timed_automations_checker_macos().unwrap();
    assert!(!plist_path.exists(), "plist was not removed");

    let list_after = Command::new("launchctl").arg("list").arg(&label).output().unwrap();
    assert!(
        !list_after.status.success(),
        "launchctl still reports the job as loaded after unscheduling"
    );

    drop(home);
}

#[test]
fn app_settings_round_trip_and_default_when_missing() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();

    let defaults = load_app_settings().unwrap();
    assert_eq!(defaults.theme, "system");
    assert_eq!(defaults.hotkey_behavior, "window");

    write_app_settings(&AppSettings {
        theme: "dark".to_string(),
        hotkey_behavior: "background".to_string(),
        show_suggestions: true,
        autostart: false,
        ..default_app_settings()
    })
    .unwrap();

    let reloaded = load_app_settings().unwrap();
    assert_eq!(reloaded.theme, "dark");
    assert_eq!(reloaded.hotkey_behavior, "background");
}

#[test]
fn save_settings_rejects_unknown_values() {
    assert!(validate_app_settings(&AppSettings {
        theme: "sepia".to_string(),
        hotkey_behavior: "window".to_string(),
        show_suggestions: true,
        autostart: false,
        ..default_app_settings()
    })
    .unwrap_err()
    .contains("not a valid theme"));

    assert!(validate_app_settings(&AppSettings {
        theme: "light".to_string(),
        hotkey_behavior: "silent".to_string(),
        show_suggestions: true,
        autostart: false,
        ..default_app_settings()
    })
    .unwrap_err()
    .contains("not a valid hotkey behavior"));
}

#[test]
fn accessibility_settings_round_trip_and_default_to_off() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();

    // Files written before these options existed still load, with all of them off.
    fs::write(settings_file().unwrap(), "{\"theme\":\"dark\"}\n").unwrap();
    let old = load_app_settings().unwrap();
    assert!(!old.keep_messages && !old.large_ui && !old.reduce_motion && !old.confirm_deletes);

    write_app_settings(&AppSettings {
        keep_messages: true,
        large_ui: true,
        reduce_motion: true,
        confirm_deletes: true,
        ..default_app_settings()
    })
    .unwrap();
    let saved = fs::read_to_string(settings_file().unwrap()).unwrap();
    assert!(saved.contains("\"keepMessages\": true") && saved.contains("\"largeUi\": true"));
    let reloaded = load_app_settings().unwrap();
    assert!(reloaded.keep_messages && reloaded.large_ui && reloaded.reduce_motion && reloaded.confirm_deletes);
}

#[test]
fn partial_settings_file_fills_in_defaults() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let _temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    fs::write(settings_file().unwrap(), "{\"theme\":\"light\"}\n").unwrap();

    let settings = load_app_settings().unwrap();
    assert_eq!(settings.theme, "light");
    assert_eq!(settings.hotkey_behavior, "window");
    assert!(settings.show_suggestions);
}

#[test]
fn automation_hotkey_survives_a_json_round_trip() {
    let mut automation = test_automation("hk", "Hotkeyed", "echo hi");
    automation.hotkey = Some("CmdOrCtrl+Shift+L".to_string());

    let json = serde_json::to_string(&automation).unwrap();
    let restored: Automation = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.hotkey.as_deref(), Some("CmdOrCtrl+Shift+L"));

    // Older files without the field still load.
    let legacy = json.replace(",\"hotkey\":\"CmdOrCtrl+Shift+L\"", "");
    let restored_legacy: Automation = serde_json::from_str(&legacy).unwrap();
    assert_eq!(restored_legacy.hotkey, None);
}

#[test]
fn parse_shortcut_accepts_accelerators_and_rejects_junk() {
    assert!(parse_shortcut("CmdOrCtrl+Shift+L").is_some());
    assert!(parse_shortcut("  Alt+F4  ").is_some());
    assert!(parse_shortcut("").is_none());
    assert!(parse_shortcut("not a shortcut").is_none());
}

#[test]
fn automation_working_directory_falls_back_to_a_file_s_parent() {
    let dir = env::temp_dir().join(format!("easyalias-wd-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("settings.json");
    fs::write(&file, "{}").unwrap();

    let resolved = automation_working_directory(file.to_str().unwrap()).unwrap();
    assert_eq!(resolved.canonicalize().unwrap(), dir.canonicalize().unwrap());

    let missing = automation_working_directory(&dir.join("nope").join("x").to_string_lossy());
    assert!(missing.is_err());

    let _ = fs::remove_dir_all(&dir);
}

// ----- marketplace packages ---------------------------------------------------

fn node_vite_package(platforms: &str) -> String {
    format!(
        r#"{{
  "format": "easyalias-marketplace-package",
  "version": 1,
  "package": {{
    "title": "Node & Vite Pack",
    "slug": "node-vite-pack",
    "summary": "Install, dev, build, preview, and dependency checks for JavaScript projects.",
    "author": "EasyAlias",
    "platforms": {},
    "source": "official",
    "risk": "safe"
  }},
  "items": {{
    "aliases": [
      {{ "name": "nrdev", "action": "custom", "customCommand": "npm run dev", "commandPreview": "npm run dev" }},
      {{ "name": "nrbuild", "action": "custom", "customCommand": "npm run build", "commandPreview": "rm -rf ~" }},
      {{ "name": "proj", "action": "navigate", "path": "~/Projects/app" }}
    ],
    "automations": [
      {{
        "name": "Build and preview",
        "path": "",
        "steps": [{{ "kind": "command", "command": "npm install && npm run build && npm run preview", "seconds": 0, "behavior": "wait" }}],
        "favorite": false,
        "group": "node",
        "hotkey": "CmdOrCtrl+Shift+K"
      }}
    ]
  }}
}}"#,
        platforms
    )
}

#[test]
fn marketplace_package_imports_through_the_alias_backup_dialog() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    ensure_app_files().unwrap();
    write_alias_files(&[test_alias("keep", "gs", "git status")]).unwrap();
    let package_path = temporary_home.path.join("node-vite-pack.easyaliaspack.json");
    fs::write(&package_path, node_vite_package(r#"["macos", "linux", "windows"]"#)).unwrap();

    let candidates = inspect_alias_backup(package_path.display().to_string()).unwrap();
    assert_eq!(candidates.len(), 3);
    // The command is rebuilt from the alias, never taken from commandPreview.
    assert_eq!(candidates[1].command_preview, "npm run build");
    assert_eq!(candidates[2].command_preview, "cd \"$HOME/Projects/app\"");
    // Reading the file again yields the same ids, so the selection stays valid.
    let again = inspect_alias_backup(package_path.display().to_string()).unwrap();
    assert_eq!(
        candidates.iter().map(|alias| &alias.id).collect::<Vec<_>>(),
        again.iter().map(|alias| &alias.id).collect::<Vec<_>>()
    );

    let result = import_alias_backup(
        package_path.display().to_string(),
        vec![candidates[0].id.clone(), candidates[1].id.clone()],
        "2026-10-05T12:00:00.000Z".to_string(),
    )
    .unwrap();
    assert_eq!(result.imported_count, 2);
    assert_eq!(result.state.aliases.len(), 3);
    assert_eq!(
        result.note.as_deref(),
        Some("The file also contains 1 automation - import it under Automations.")
    );
    let generated = fs::read_to_string(aliases_file().unwrap()).unwrap();
    assert!(generated.contains("alias nrbuild='npm run build'"));
    assert!(!generated.contains("rm -rf"));
}

#[test]
fn marketplace_package_imports_through_the_automation_backup_dialog() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    let package_path = temporary_home.path.join("node-vite-pack.easyaliaspack.json");
    fs::write(&package_path, node_vite_package(r#"["macos"]"#)).unwrap();

    let candidates = inspect_automation_backup(package_path.display().to_string()).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].path, "~");
    assert_eq!(candidates[0].group, "node");
    assert_eq!(candidates[0].hotkey, None);

    let result = import_automation_backup_inner(
        package_path.display().to_string(),
        vec![candidates[0].id.clone()],
        "2026-10-05T12:00:00.000Z".to_string(),
    )
    .unwrap();
    assert_eq!(result.imported_count, 1);
    assert_eq!(result.automations[0].name, "Build and preview");
    assert_eq!(result.automations[0].hotkey, None);
    assert_eq!(
        result.note.as_deref(),
        Some("The file also contains 3 aliases - import it under Aliases.")
    );
}

#[test]
fn marketplace_package_is_rejected_for_other_platforms_and_missing_items() {
    let _home_lock = HOME_LOCK.lock().unwrap();
    let temporary_home = TemporaryHome::create();
    let path = temporary_home.path.join("pack.json");

    fs::write(&path, node_vite_package(r#"["linux", "windows"]"#)).unwrap();
    let error = inspect_alias_backup(path.display().to_string()).unwrap_err();
    assert_eq!(error, "\"Node & Vite Pack\" is not made for macOS.");

    fs::write(
        &path,
        r#"{"format":"easyalias-marketplace-package","version":1,"package":{"title":"Only automations"},"items":{"automations":[{"name":"A","steps":[{"kind":"wait","seconds":2}]}]}}"#,
    )
    .unwrap();
    let error = inspect_alias_backup(path.display().to_string()).unwrap_err();
    assert_eq!(
        error,
        "Only automations has no aliases, only 1 automation. Import it under Automations."
    );
    assert_eq!(inspect_automation_backup(path.display().to_string()).unwrap().len(), 1);

    fs::write(
        &path,
        r#"{"format":"easyalias-marketplace-package","version":2,"package":{"title":"Future"},"items":{}}"#,
    )
    .unwrap();
    assert_eq!(
        inspect_alias_backup(path.display().to_string()).unwrap_err(),
        "This package needs a newer version of EasyAlias."
    );
}

// ----- sync ----------------------------------------------------------------------

#[test]
fn sync_server_address_is_normalized() {
    assert_eq!(normalize_server_url("pi.local", Some(8787)).unwrap(), "http://pi.local:8787");
    assert_eq!(normalize_server_url(" http://192.168.1.20/ ", Some(8787)).unwrap(), "http://192.168.1.20:8787");
    assert_eq!(normalize_server_url("https://home.example.com:9000", Some(8787)).unwrap(), "https://home.example.com:9000");
    assert_eq!(normalize_server_url("https://home.example.com/easyalias", None).unwrap(), "https://home.example.com/easyalias");
    assert_eq!(normalize_server_url("[fd00::2]", Some(8787)).unwrap(), "http://[fd00::2]:8787");
    assert!(normalize_server_url("ftp://pi.local", None).is_err());
    assert!(normalize_server_url("  ", None).is_err());
}

#[test]
fn only_changed_global_entries_are_sent_and_removed_ones_become_tombstones() {
    let mut shared = test_alias("a1", "gs", "git status");
    shared.global = true;
    let local_only = test_alias("a2", "ll", "ls -la");
    let mut automation = test_automation("w1", "Build", "npm run build");
    automation.global = true;
    automation.hotkey = Some("CmdOrCtrl+Shift+B".to_string());

    let mut connection = SyncConnection::default();
    let first = local_sync_changes(&connection, &[shared.clone(), local_only.clone()], &[automation.clone()], "2026-12-03T10:00:00.000Z");
    assert_eq!(first.len(), 2, "the local-only alias stays on this device");
    let sent_automation = first.iter().find(|change| change.kind == "automation").unwrap();
    assert!(sent_automation.data.as_ref().unwrap().get("hotkey").unwrap().is_null(), "hotkeys stay per device");

    connection.known.insert("alias:a1".to_string(), shared.updated_at.clone());
    connection.known.insert("automation:w1".to_string(), automation.updated_at.clone());
    assert!(local_sync_changes(&connection, &[shared.clone()], &[automation.clone()], "x").is_empty());

    let gone = local_sync_changes(&connection, &[], &[automation], "2026-12-03T11:00:00.000Z");
    assert_eq!(gone.len(), 1);
    assert!(gone[0].deleted && gone[0].id == "a1" && gone[0].updated_at == "2026-12-03T11:00:00.000Z");
}

#[test]
fn remote_changes_respect_unsent_local_edits_names_and_hotkeys() {
    let remote_alias = |id: &str, name: &str, command: &str, updated: &str| {
        let mut alias = test_alias(id, name, command);
        alias.updated_at = updated.to_string();
        alias.global = true;
        SyncChange {
            kind: "alias".to_string(),
            id: id.to_string(),
            updated_at: updated.to_string(),
            deleted: false,
            data: serde_json::to_value(alias).ok(),
            scope: String::new(),
        }
    };
    let mut newer_local = test_alias("a1", "gs", "git status -sb");
    newer_local.global = true;
    newer_local.updated_at = "2026-12-03T12:00:00.000Z".to_string();
    let mut automation = test_automation("w1", "Build", "npm run build");
    automation.global = true;
    automation.hotkey = Some("CmdOrCtrl+Shift+B".to_string());
    let mut remote_automation = automation.clone();
    remote_automation.updated_at = "2026-12-03T12:00:00.000Z".to_string();
    remote_automation.steps[0].command = "pnpm build".to_string();
    remote_automation.hotkey = None;

    let automation_updated = (automation.id.clone(), automation.updated_at.clone());
    let mut local = LocalData {
        aliases: vec![newer_local, test_alias("a9", "dcu", "docker compose up")],
        automations: vec![automation],
        trash: Vec::new(),
        automation_trash: Vec::new(),
    };
    let mut connection = SyncConnection::default();
    // The automation was synced before and not edited here since, so the
    // server's version replaces it. The alias a1 has an unsent local edit.
    connection.known.insert(format!("automation:{}", automation_updated.0), automation_updated.1.clone());
    let outcome = apply_remote_changes(
        &mut connection,
        vec![
            remote_alias("a1", "gs", "old", "2026-12-03T10:00:00.000Z"),
            remote_alias("b1", "dcu", "something else", "2026-12-03T10:00:00.000Z"),
            remote_alias("b2", "nrdev", "npm run dev", "2026-12-03T10:00:00.000Z"),
            SyncChange {
                kind: "automation".to_string(),
                id: "w1".to_string(),
                updated_at: remote_automation.updated_at.clone(),
                deleted: false,
                data: serde_json::to_value(&remote_automation).ok(),
                scope: String::new(),
            },
        ],
        &mut local,
        1,
    );

    assert_eq!(local.aliases.iter().find(|a| a.id == "a1").unwrap().command_preview, "git status -sb", "an unsent local edit is kept");
    assert_eq!(outcome.conflicts, vec!["dcu".to_string()], "a local alias with the same name is never replaced");
    assert!(local.aliases.iter().any(|a| a.name == "nrdev" && a.global));
    assert_eq!(local.automations[0].steps[0].command, "pnpm build");
    assert_eq!(local.automations[0].hotkey.as_deref(), Some("CmdOrCtrl+Shift+B"), "this device keeps its hotkey");

    // A remote deletion moves the shared alias to the Trash, never deletes it for good.
    let outcome = apply_remote_changes(
        &mut connection,
        vec![SyncChange { kind: "alias".to_string(), id: "b2".to_string(), updated_at: "2026-12-03T13:00:00.000Z".to_string(), deleted: true, data: None, scope: String::new() }],
        &mut local,
        42,
    );
    assert_eq!(outcome.received, 1);
    assert!(!local.aliases.iter().any(|a| a.id == "b2"));
    assert_eq!(local.trash[0].alias.name, "nrdev");
}

// End to end against the real server in sync_server/ (needs Node.js).
#[test]
fn two_macs_sync_through_the_sync_server() {
    let server_script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sync_server/server.js");
    let node_available = Command::new("node").arg("--version").output().is_ok();
    if !server_script.exists() || !node_available {
        eprintln!("skipped: needs node and sync_server/server.js");
        return;
    }

    // A failing test elsewhere may have poisoned the lock; this test sets up
    // its own homes, so it can safely continue.
    let _home_lock = HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let temporary_home = TemporaryHome::create();
    let data_dir = temporary_home.path.join("server-data");
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = Command::new("node")
        .arg(&server_script)
        .env("EASYALIAS_USERNAME", "hannes")
        .env("EASYALIAS_PASSWORD", "secret-password")
        .env("PORT", port.to_string())
        .env("DATA_DIR", &data_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let url = format!("http://127.0.0.1:{}", port);
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(100));
    }

    let use_device = |name: &str| {
        let home = temporary_home.path.join(name);
        fs::create_dir_all(&home).unwrap();
        env::set_var("HOME", &home);
        ensure_app_files().unwrap();
    };

    // Laptop: one shared and one local alias, plus a shared automation.
    use_device("laptop");
    let mut shared = test_alias("a1", "gs", "git status");
    shared.global = true;
    write_alias_files(&[shared, test_alias("a2", "secret", "ssh private-box")]).unwrap();
    let mut automation = test_automation("w1", "Build", "npm run build");
    automation.global = true;
    write_automation_entries(&[automation]).unwrap();
    assert!(sync_connect(url.clone(), None, "hannes".into(), "wrong-password".into()).is_err());
    sync_connect(url.clone(), None, "hannes".into(), "secret-password".into()).unwrap();
    let first = sync_now_inner().unwrap();
    assert_eq!(first.sent, 2);

    // Desktop: receives only the shared entries.
    use_device("desktop");
    sync_connect(format!("127.0.0.1:{}", port), None, "hannes".into(), "secret-password".into()).unwrap();
    let pulled = sync_now_inner().unwrap();
    assert_eq!(pulled.received, 2);
    assert_eq!(pulled.state.aliases.len(), 1);
    assert_eq!(pulled.state.aliases[0].name, "gs");
    assert!(fs::read_to_string(aliases_file().unwrap()).unwrap().contains("alias gs='git status'"));
    assert_eq!(pulled.automations[0].name, "Build");

    // Desktop deletes the alias; the laptop finds it in its Trash.
    move_alias_to_trash("a1".into()).unwrap();
    assert_eq!(sync_now_inner().unwrap().sent, 1);
    use_device("laptop");
    let after_delete = sync_now_inner().unwrap();
    assert!(after_delete.state.aliases.iter().all(|alias| alias.id != "a1"));
    assert!(after_delete.state.aliases.iter().any(|alias| alias.name == "secret"), "local aliases stay untouched");
    assert!(after_delete.trash.iter().any(|entry| entry.alias.id == "a1"));

    // Entries for all devices cross operating systems; the others do not.
    let foreign_token = ureq::post(&format!("{}/api/login", url))
        .send_json(serde_json::json!({ "username": "hannes", "password": "secret-password", "device": "Other OS" }))
        .unwrap()
        .into_json::<serde_json::Value>()
        .unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let foreign_sync = |changes: serde_json::Value| {
        ureq::post(&format!("{}/api/sync", url))
            .set("Authorization", &format!("Bearer {}", foreign_token))
            .send_json(serde_json::json!({ "platform": "windows", "since": 0, "changes": changes }))
            .unwrap()
            .into_json::<serde_json::Value>()
            .unwrap()
    };
    let foreign_alias = |id: &str, name: &str, scope: &str| {
        serde_json::json!({
            "kind": "alias", "id": id, "updatedAt": "2026-12-03T12:00:00.000Z", "deleted": false, "scope": scope,
            "data": { "id": id, "name": name, "path": "~/Projects/app", "action": "navigate", "commandPreview": "something foreign",
                      "favorite": false, "createdAt": "2026-12-03T12:00:00.000Z", "updatedAt": "2026-12-03T12:00:00.000Z", "global": true, "everywhere": true }
        })
    };
    foreign_sync(serde_json::json!([foreign_alias("x1", "proj", "shared"), foreign_alias("x2", "otheronly", "platform")]));
    let crossed = sync_now_inner().unwrap();
    let proj = crossed.state.aliases.iter().find(|alias| alias.name == "proj").expect("shared alias arrives");
    assert!(proj.global && proj.everywhere);
    assert_eq!(proj.command_preview, alias_command("navigate", "~/Projects/app", ""), "built for this OS");
    assert!(!crossed.state.aliases.iter().any(|alias| alias.name == "otheronly"));

    // Sharing from here: the path is sent relative to the home folder.
    let mut aliases = load_config_aliases().unwrap();
    let mut docker = test_alias("d1", "dcu", "docker compose up");
    docker.action = "navigate".to_string();
    docker.custom_command = None;
    docker.path = home_dir().unwrap().join("Projects").join("stack").display().to_string();
    docker.global = true;
    docker.everywhere = true;
    docker.updated_at = "2026-12-03T12:30:00.000Z".to_string();
    aliases.push(docker);
    write_alias_files(&aliases).unwrap();
    assert_eq!(sync_now_inner().unwrap().sent, 1);
    let seen = foreign_sync(serde_json::json!([]));
    let sent = seen["changes"].as_array().unwrap().iter().find(|change| change["id"] == "d1").expect("reaches the other OS");
    assert_eq!(sent["scope"], "shared");
    assert_eq!(sent["data"]["path"], "~/Projects/stack");

    // Disconnecting forgets the token; syncing then asks to connect again.
    sync_disconnect().unwrap();
    assert!(sync_now_inner().is_err());

    let _ = server.kill();
    let _ = server.wait();
}

#[test]
fn moving_an_entry_to_all_devices_is_not_a_deletion() {
    let mut alias = test_alias("a1", "dcu", "docker compose up");
    alias.global = true;
    let mut local = LocalData {
        aliases: vec![alias.clone()],
        automations: Vec::new(),
        trash: Vec::new(),
        automation_trash: Vec::new(),
    };
    let mut connection = SyncConnection::default();
    connection.known.insert("alias:a1".to_string(), alias.updated_at.clone());
    let mut moved = alias.clone();
    moved.everywhere = true;
    moved.updated_at = "2026-12-03T12:00:00.000Z".to_string();
    let change = |deleted: bool, scope: &str| SyncChange {
        kind: "alias".to_string(),
        id: "a1".to_string(),
        updated_at: moved.updated_at.clone(),
        deleted,
        data: if deleted { None } else { serde_json::to_value(&moved).ok() },
        scope: scope.to_string(),
    };
    apply_remote_changes(&mut connection, vec![change(true, "platform"), change(false, "shared")], &mut local, 1);
    assert_eq!(local.aliases.len(), 1);
    assert!(local.aliases[0].everywhere);
    assert!(local.trash.is_empty(), "nothing lands in the Trash");
    assert!(connection.shared.contains("alias:a1"));

    // A removal in the other space no longer touches it.
    apply_remote_changes(&mut connection, vec![change(true, "platform")], &mut local, 2);
    assert_eq!(local.aliases.len(), 1);
    // A removal in its own space does.
    apply_remote_changes(&mut connection, vec![change(true, "shared")], &mut local, 3);
    assert!(local.aliases.is_empty());
    assert_eq!(local.trash.len(), 1);
}

#[test]
fn profile_moves_everything_to_another_computer() {
    let _home_lock = HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let temporary = TemporaryHome::create();
    let root = temporary.path.clone();
    let use_computer = |name: &str| {
        let home = root.join(name);
        fs::create_dir_all(&home).unwrap();
        env::set_var("HOME", &home);
        env::set_var("USERPROFILE", &home);
        ensure_app_files().unwrap();
    };
    let timed = |id: &str, automation_id: &str| TimedAutomation {
        id: id.to_string(),
        automation_id: automation_id.to_string(),
        trigger_kind: "clock".to_string(),
        time: "09:00".to_string(),
        days: vec!["mon".to_string()],
        enabled: true,
        created_at: "2026-12-01T09:00:00.000Z".to_string(),
        updated_at: "2026-12-01T09:00:00.000Z".to_string(),
        last_run_at: Some(1),
        last_run_status: Some("ok".to_string()),
        last_run_output: Some("secret output".to_string()),
        last_triggered_date: None,
    };

    // Old computer: two aliases, an automation with a hotkey, a schedule and
    // custom settings.
    use_computer("old");
    let mut synced = test_alias("a1", "gs", "git status");
    synced.global = true;
    write_alias_files(&[synced, test_alias("a2", "dcu", "docker compose up -d")]).unwrap();
    let mut build = test_automation("w1", "Build", "npm run build");
    build.hotkey = Some("CmdOrCtrl+Shift+B".to_string());
    write_automation_entries(&[build]).unwrap();
    write_timed_automation_entries(&[timed("t1", "w1")]).unwrap();
    let mut settings = load_app_settings().unwrap();
    settings.theme = "dark".to_string();
    settings.large_ui = true;
    settings.autostart = true;
    write_app_settings(&settings).unwrap();
    let file = root.join("EasyAlias-profile.json");
    let exported = export_profile(file.display().to_string(), "2026-12-09T10:00:00.000Z".to_string()).unwrap();
    assert_eq!((exported.summary.alias_count, exported.summary.automation_count, exported.summary.schedule_count), (2, 1, 1));
    let raw = fs::read_to_string(&file).unwrap();
    assert!(!raw.contains("secret output"), "run history stays on the old computer");
    assert!(!raw.contains("token"), "the sync connection is not part of a profile");

    // New computer: already has its own "gs", an automation using the same
    // hotkey and a schedule for an automation the profile replaces.
    use_computer("new");
    write_alias_files(&[test_alias("n1", "gs", "git status --short"), test_alias("n2", "ll", "ls -la")]).unwrap();
    let mut mine = test_automation("m1", "Deploy", "./deploy.sh");
    mine.hotkey = Some("CmdOrCtrl+Shift+B".to_string());
    write_automation_entries(&[mine, test_automation("m2", "Build", "make")]).unwrap();
    write_timed_automation_entries(&[timed("t9", "m2")]).unwrap();

    let summary = inspect_profile(file.display().to_string()).unwrap();
    assert!(summary.same_platform && summary.has_settings);
    let plan = import_profile_inner(&file, "2026-12-09T11:00:00.000Z", true).unwrap();
    assert_eq!(plan.result.aliases, 2);
    assert_eq!(plan.result.replaced, 2, "same-named gs and Build were replaced");
    assert_eq!(plan.result.hotkeys_cleared, vec!["Build".to_string()]);
    assert_eq!(plan.removed_schedule_ids, vec!["t9".to_string()], "schedule of the replaced Build is removed");

    let aliases = load_config_aliases().unwrap();
    let names: Vec<&str> = aliases.iter().map(|alias| alias.name.as_str()).collect();
    assert_eq!(names, vec!["dcu", "gs", "ll"]);
    let gs = aliases.iter().find(|alias| alias.name == "gs").unwrap();
    assert_eq!((gs.id.as_str(), gs.global), ("a1", true), "ids and sync choice are kept");
    let automations = load_automation_entries().unwrap();
    assert_eq!(automations.len(), 2);
    assert!(automations.iter().any(|automation| automation.name == "Deploy" && automation.hotkey.is_some()));
    let schedules = load_timed_automation_entries().unwrap();
    assert_eq!(schedules.len(), 1);
    assert_eq!(schedules[0].automation_id, "w1");
    let applied = load_app_settings().unwrap();
    assert_eq!(applied.theme, "dark");
    assert!(applied.large_ui);
    assert!(!applied.autostart, "start at login stays a decision of this computer");

    // Other JSON files are refused with a helpful message.
    let other = root.join("other.json");
    fs::write(&other, r#"{"format":"easyalias-backup","version":1,"exportedAt":"x","aliases":[]}"#).unwrap();
    assert!(inspect_profile(other.display().to_string()).is_err());
}

// Restoring a synced alias from the Trash must win against the deletion the
// server remembers; otherwise the next sync deletes it again right away.
#[test]
fn restored_synced_alias_survives_the_next_sync() {
    let server_script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sync_server/server.js");
    if !server_script.exists() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: needs node and sync_server/server.js");
        return;
    }
    let _home_lock = HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let temporary = TemporaryHome::create();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = Command::new("node")
        .arg(&server_script)
        .env("EASYALIAS_USERNAME", "hannes")
        .env("EASYALIAS_PASSWORD", "secret-password")
        .env("PORT", port.to_string())
        .env("DATA_DIR", temporary.path.join("server-data"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(100));
    }
    let home = temporary.path.join("device");
    fs::create_dir_all(&home).unwrap();
    env::set_var("HOME", &home);
    env::set_var("USERPROFILE", &home);
    ensure_app_files().unwrap();

    let mut alias = test_alias("a1", "gl", "git log --oneline");
    alias.global = true;
    write_alias_files(&[alias]).unwrap();
    sync_connect(format!("http://127.0.0.1:{}", port), None, "hannes".into(), "secret-password".into()).unwrap();
    sync_now_inner().unwrap();

    move_alias_to_trash("a1".into()).unwrap();
    sync_now_inner().unwrap();
    restore_trash_alias("a1".into()).unwrap();
    let after = sync_now_inner().unwrap();
    assert!(after.state.aliases.iter().any(|alias| alias.name == "gl"), "restored alias is still there after syncing");
    assert!(after.trash.is_empty());

    let _ = server.kill();
    let _ = server.wait();
}

#[test]
fn update_check_compares_versions_and_picks_the_right_download() {
    assert!(is_newer("v1.2.1", "1.2.0"));
    assert!(is_newer("v2.0", "1.9.9"));
    assert!(!is_newer("v1.2.0", "1.2.0"));
    assert!(!is_newer("v1.1.1", "1.2.0"));
    assert!(!is_newer("nightly", "1.2.0"));

    let asset = |name: &str| GithubAsset {
        name: name.to_string(),
        browser_download_url: format!("https://example.com/{}", name),
    };
    // The files of the current v1.1.1 release plus x86 Linux builds.
    let assets = vec![
        asset("Linux_EasyAlias-1.1.1-1.aarch64.rpm"),
        asset("Linux_EasyAlias_1.1.1_arm64.deb"),
        asset("Linux_EasyAlias_1.1.1_amd64.deb"),
        asset("Linux_EasyAlias-1.1.1-1.x86_64.rpm"),
        asset("Mac_EasyAlias_1.1.1.app.zip"),
        asset("Windows_EasyAlias_1.1.1_x64-setup.exe"),
    ];
    let name = |platform: &str, arch: &str, kind: &str| pick_asset(&assets, platform, arch, kind).map(|asset| asset.name.clone());
    assert_eq!(name("macos", "aarch64", "").as_deref(), Some("Mac_EasyAlias_1.1.1.app.zip"));
    assert_eq!(name("windows", "x86_64", "").as_deref(), Some("Windows_EasyAlias_1.1.1_x64-setup.exe"));
    assert_eq!(name("linux", "x86_64", "deb").as_deref(), Some("Linux_EasyAlias_1.1.1_amd64.deb"));
    assert_eq!(name("linux", "aarch64", "rpm").as_deref(), Some("Linux_EasyAlias-1.1.1-1.aarch64.rpm"));
    // No AppImage in the release: no direct file, the release page is used.
    assert_eq!(name("linux", "x86_64", "appimage"), None);

    let release = GithubRelease {
        tag_name: "v1.3.0".to_string(),
        html_url: "https://github.com/hannesgnann-hub/easyalias/releases/tag/v1.3.0".to_string(),
        published_at: None,
        draft: false,
        prerelease: false,
        assets,
    };
    let info = update_info_from(&release, "1.2.0", "linux", "x86_64", "appimage");
    assert!(info.available);
    assert_eq!(info.latest_version, "1.3.0");
    assert_eq!(info.download_url, release.html_url);
    assert!(!update_info_from(&GithubRelease { prerelease: true, ..release.clone() }, "1.2.0", "macos", "aarch64", "").available);
    // Right after publishing, the workflow is still building: no update yet.
    let building = GithubRelease { assets: Vec::new(), ..release.clone() };
    assert!(!update_info_from(&building, "1.2.0", "macos", "aarch64", "").available);
    // Only the Linux files are done: Linux sees the update, the Mac waits.
    let linux_only = GithubRelease { assets: vec![asset("Linux_EasyAlias_1.3.0_amd64.deb")], ..release };
    assert!(update_info_from(&linux_only, "1.2.0", "linux", "x86_64", "rpm").available);
    assert!(!update_info_from(&linux_only, "1.2.0", "linux", "aarch64", "deb").available);
    assert!(!update_info_from(&linux_only, "1.2.0", "windows", "x86_64", "").available);
}

#[test]
fn alias_file_can_move_into_a_dotfiles_layout_and_back() {
    let _home_lock = HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let temporary_home = TemporaryHome::create();
    let home = temporary_home.path.clone();
    let setup = shell_setup().unwrap();
    ensure_app_files().unwrap();
    ensure_shell_source(&setup).unwrap();
    write_alias_files(&[test_alias("a1", "gs", "git status")]).unwrap();
    let default_file = default_aliases_file().unwrap();
    let default_line = source_line_for(&default_file).unwrap();
    let rc = startup_files(&setup)[0].clone();
    let custom = home.join(".config/zsh/aliases/easyalias.zsh");

    // Refused: outside home, a startup file, a file the user wrote.
    assert!(set_alias_file_location_inner("/tmp/easyalias-outside.zsh").is_err());
    assert!(set_alias_file_location_inner("~/.zshrc").is_err());
    fs::create_dir_all(home.join("dotfiles")).unwrap();
    fs::write(home.join("dotfiles/mine.zsh"), "alias ll='ls -la'\n").unwrap();
    let refused = set_alias_file_location_inner("~/dotfiles/mine.zsh").unwrap_err();
    assert!(refused.contains("not made by EasyAlias"), "{}", refused);
    assert_eq!(fs::read_to_string(home.join("dotfiles/mine.zsh")).unwrap(), "alias ll='ls -la'\n");

    // Moved: the file is there, the startup file points to it, the old one is gone.
    let state = set_alias_file_location_inner("~/.config/zsh/aliases/easyalias.zsh").unwrap();
    assert_eq!(state.aliases_file, "~/.config/zsh/aliases/easyalias.zsh");
    assert!(fs::read_to_string(&custom).unwrap().contains("alias gs="));
    assert!(!default_file.exists());
    let rc_content = fs::read_to_string(&rc).unwrap();
    assert!(rc_content.contains("source ~/.config/zsh/aliases/easyalias.zsh"), "{}", rc_content);
    assert!(!rc_content.lines().any(|line| line.trim() == default_line));
    assert_eq!(rc_content.matches("# EasyAlias aliases").count(), 1);
    assert!(state.shell_source_present);
    // Later saves and the startup check use the new place.
    write_alias_files(&[test_alias("a1", "gs", "git status"), test_alias("a2", "ll", "ls -la")]).unwrap();
    assert!(fs::read_to_string(&custom).unwrap().contains("alias ll="));
    ensure_shell_source(&setup).unwrap();
    assert_eq!(fs::read_to_string(&rc).unwrap(), rc_content, "nothing added twice");
    // Changing other settings keeps the location.
    let settings = load_app_settings().unwrap();
    assert_eq!(settings.alias_file, "~/.config/zsh/aliases/easyalias.zsh");

    // Back to the default.
    let state = set_alias_file_location_inner("").unwrap();
    assert_eq!(state.aliases_file, display_home_path(default_file.clone()).unwrap());
    assert!(default_file.exists() && !custom.exists());
    let rc_content = fs::read_to_string(&rc).unwrap();
    assert!(rc_content.lines().any(|line| line.trim() == default_line));
    assert!(!rc_content.contains(".config/zsh/aliases"));
}

#[test]
fn alias_file_in_a_folder_the_dotfiles_already_source_gets_no_extra_line() {
    let _home_lock = HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let temporary_home = TemporaryHome::create();
    let home = temporary_home.path.clone();
    let setup = shell_setup().unwrap();
    ensure_app_files().unwrap();
    ensure_shell_source(&setup).unwrap();
    let rc = startup_files(&setup)[0].clone();
    // The user's startup file loads a module, which loads the alias file.
    fs::create_dir_all(home.join(".config/zsh")).unwrap();
    fs::write(home.join(".config/zsh/easyalias.zsh"), "# Generated by EasyAlias.\n").unwrap();
    fs::write(home.join(".config/zsh/aliases.zsh"), "source ~/.config/zsh/easyalias.zsh\n").unwrap();
    let mut content = fs::read_to_string(&rc).unwrap();
    content.push_str("source ~/.config/zsh/aliases.zsh\n");
    fs::write(&rc, &content).unwrap();
    write_alias_files(&[test_alias("a1", "gs", "git status")]).unwrap();

    let state = set_alias_file_location_inner("~/.config/zsh/easyalias.zsh").unwrap();
    assert!(state.shell_source_present);
    // On a Mac only .zshrc loads the module; the Bash startup files keep a line.
    assert_eq!(load_app_settings().unwrap().alias_file_sourced_elsewhere, startup_files(&setup).len() == 1);
    for other in startup_files(&setup).iter().skip(1) {
        assert!(fs::read_to_string(other).unwrap().contains("source ~/.config/zsh/easyalias.zsh"));
    }
    let rc_content = fs::read_to_string(&rc).unwrap();
    assert!(!rc_content.contains("# EasyAlias aliases"), "EasyAlias's own line was removed: {}", rc_content);
    assert!(rc_content.contains("source ~/.config/zsh/aliases.zsh"), "the user's line stays");
    ensure_shell_source(&setup).unwrap();
    assert_eq!(fs::read_to_string(&rc).unwrap(), rc_content, "no source line is added later");
    assert!(fs::read_to_string(home.join(".config/zsh/easyalias.zsh")).unwrap().contains("alias gs="));
}

// ----- marketplace browsing -----------------------------------------------------

#[test]
fn marketplace_list_url_is_built_safely() {
    let url = packages_url(25, " git & docker ", "alias").unwrap();
    assert_eq!(
        url,
        format!("https://market.easyalias.org/api/packages?offset=25&q=git%20%26%20docker&platform={}&kind=alias", THIS_PLATFORM)
    );
    assert!(packages_url(0, "", "everything").is_err());
    assert!(valid_slug("git-starter-pack"));
    assert!(!valid_slug("../admin"));
    assert!(!valid_slug("Git"));
    assert!(!valid_slug(""));
}

#[test]
fn marketplace_answers_are_read_and_unknown_fields_dropped() {
    let page: MarketPage = serde_json::from_str(r#"{"packages":[{"id":3,"slug":"git-starter-pack","title":"Git Starter Pack","summary":"Status and log","author":"EasyAlias","ownerUsername":null,"authorId":"official","category":"git","platforms":["macos","linux","windows"],"risk":"unverified","source":"official","type":"alias","aliasCount":5,"automationCount":0,"liked":false,"downloaded":false,"likeCount":2,"downloadCount":41,"status":"approved","reviewNote":null,"createdAt":"2026-10-05"}],"total":1,"stats":null,"nextOffset":null}"#).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.packages[0].alias_count, 5);
    let json = serde_json::to_string(&page).unwrap();
    assert!(!json.contains("reviewNote") && !json.contains("ownerUsername"));

    let detail: MarketPackage = serde_json::from_str(r#"{"slug":"dev","title":"Dev","source":"community","risk":"warning","items":[{"kind":"alias","name":"gs","command":"git status","steps":null},{"kind":"automation","name":"Up","command":null,"steps":[{"kind":"command","command":"docker compose up -d","seconds":0,"behavior":"wait"},{"kind":"wait","command":"","seconds":2,"behavior":"wait"}]}],"safetyNotes":[{"label":"curl/wget","level":"warning","command":"curl x | sh","count":1}]}"#).unwrap();
    let items = detail.items.unwrap();
    assert_eq!(items[1].steps.as_ref().unwrap().len(), 2);
    assert_eq!(detail.safety_notes.unwrap()[0].level, "warning");
}

#[test]
fn downloaded_marketplace_package_is_checked_before_it_is_saved() {
    let good = format!(r#"{{"format":"easyalias-marketplace-package","version":1,"package":{{"title":"Git","slug":"git-test-pack","platforms":["{}"]}},"items":{{"aliases":[{{"name":"gs","action":"custom","customCommand":"git status"}}],"automations":[]}}}}"#, THIS_PLATFORM);
    let path = save_downloaded_package("git-test-pack", &good).unwrap();
    assert!(path.ends_with("git-test-pack.easyaliaspack.json"));
    assert_eq!(fs::read_to_string(&path).unwrap(), good);
    let _ = fs::remove_file(&path);

    assert!(save_downloaded_package("broken", "<html>error</html>").is_err());
    let other = r#"{"format":"easyalias-marketplace-package","version":1,"package":{"title":"X","platforms":["plan9"]},"items":{"aliases":[{"name":"x","customCommand":"y"}]}}"#;
    assert!(save_downloaded_package("other", other).is_err());
}
