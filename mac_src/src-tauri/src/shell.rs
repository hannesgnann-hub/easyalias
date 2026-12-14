//! Shell startup files: connecting EasyAlias, and importing existing aliases.

use crate::*;

// Decode one shell word without running a shell. This supports common quoted
// and escaped forms used by alias declarations while rejecting extra words.
pub(crate) fn decode_alias_value(value: &str) -> Option<String> {
    #[derive(Clone, Copy, PartialEq)]
    enum QuoteMode {
        Unquoted,
        Single,
        Double,
    }

    let mut chars = value.chars().peekable();
    let mut mode = QuoteMode::Unquoted;
    let mut decoded = String::new();

    while let Some(character) = chars.next() {
        match mode {
            QuoteMode::Unquoted => match character {
                '\'' => mode = QuoteMode::Single,
                '"' => mode = QuoteMode::Double,
                '\\' => decoded.push(chars.next()?),
                character if character.is_whitespace() => {
                    let remainder: String = chars.collect();
                    let remainder = remainder.trim_start();
                    if !remainder.is_empty() && !remainder.starts_with('#') {
                        return None;
                    }
                    break;
                }
                _ => decoded.push(character),
            },
            QuoteMode::Single => {
                if character == '\'' {
                    mode = QuoteMode::Unquoted;
                } else {
                    decoded.push(character);
                }
            }
            QuoteMode::Double => match character {
                '"' => mode = QuoteMode::Unquoted,
                '\\' => {
                    let escaped = chars.next()?;
                    if matches!(escaped, '\\' | '$' | '`' | '"' | '\n') {
                        decoded.push(escaped);
                    } else {
                        decoded.push('\\');
                        decoded.push(escaped);
                    }
                }
                _ => decoded.push(character),
            },
        }
    }

    if mode != QuoteMode::Unquoted || decoded.trim().is_empty() {
        return None;
    }

    Some(decoded)
}

// Parse only unindented, one-line aliases with one assignment. Skipping shell
// options, indented conditional aliases, and multi-assignment lines keeps the
// first-run migration intentionally predictable.
pub(crate) fn parse_shell_alias_line(line: &str, line_number: usize) -> Option<ShellAliasCandidate> {
    if line.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }

    let after_alias = line.strip_prefix("alias")?;
    if !after_alias.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }

    let assignment = after_alias.trim_start();
    if assignment.starts_with('-') {
        return None;
    }

    let equals_index = assignment.find('=')?;
    let name = assignment[..equals_index].trim();
    if !validate_alias_name(name) || name == APP_ALIAS_NAME {
        return None;
    }

    let command = decode_alias_value(assignment[equals_index + 1..].trim_start())?;
    Some(ShellAliasCandidate {
        id: format!("shell-line-{}", line_number),
        name: name.to_string(),
        command,
        line_number,
        source_file: String::new(),
    })
}

pub(crate) fn find_shell_aliases(content: &str) -> Vec<ShellAliasCandidate> {
    let parsed: Vec<ShellAliasCandidate> = content
        .lines()
        .enumerate()
        .filter_map(|(index, line)| parse_shell_alias_line(line, index + 1))
        .collect();
    let mut name_counts: HashMap<String, usize> = HashMap::new();

    for candidate in &parsed {
        *name_counts.entry(candidate.name.clone()).or_default() += 1;
    }

    // Repeated names depend on declaration order. Skip them rather than moving
    // only one definition and allowing an older hidden definition to resurface.
    parsed
        .into_iter()
        .filter(|candidate| name_counts.get(&candidate.name) == Some(&1))
        .collect()
}

const MAX_SOURCED_CONFIG_DEPTH: usize = 12;

// Parse only a simple `source file` / `. file` line. This deliberately never
// invokes a shell: dynamic expressions, globs and substitutions are ignored.
pub(crate) fn sourced_file_path(line: &str, including_file: &Path, home: &Path) -> Option<PathBuf> {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        return None;
    }

    let argument = if let Some(rest) = trimmed.strip_prefix("source") {
        rest.chars().next().is_some_and(char::is_whitespace).then_some(rest)
    } else if let Some(rest) = trimmed.strip_prefix('.') {
        rest.chars().next().is_some_and(char::is_whitespace).then_some(rest)
    } else {
        None
    }?;
    let value = decode_alias_value(argument.trim_start())?;
    let path = if value == "~" || value == "$HOME" || value == "${HOME}" {
        home.to_path_buf()
    } else if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("$HOME/"))
        .or_else(|| value.strip_prefix("${HOME}/"))
    {
        home.join(rest)
    } else {
        // Variables other than the explicit HOME forms above need a shell to
        // resolve correctly, so treat them as unsupported rather than guessing.
        if value.contains(['$', '`', '*', '?', '[', ']', '{', '}']) {
            return None;
        }
        let candidate = PathBuf::from(&value);
        if candidate.is_absolute() {
            candidate
        } else {
            including_file.parent()?.join(candidate)
        }
    };

    let canonical = fs::canonicalize(path).ok()?;
    canonical.starts_with(home).then_some(canonical)
}

pub(crate) fn collect_sourced_config_files(
    path: &Path,
    home: &Path,
    aliases: &Path,
    visited: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_SOURCED_CONFIG_DEPTH {
        return Ok(());
    }

    let canonical = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{} could not be read: {}", path.display(), error)),
    };
    if canonical == aliases || !canonical.starts_with(home) || !visited.insert(canonical.clone()) {
        return Ok(());
    }

    let content = read_text_or_empty(&canonical)?;
    files.push(canonical.clone());
    for line in content.lines() {
        if let Some(included) = sourced_file_path(line, &canonical, home) {
            collect_sourced_config_files(&included, home, aliases, visited, files, depth + 1)?;
        }
    }
    Ok(())
}

// Follow simple local source directives so modular dotfile layouts can be
// imported without executing any shell configuration.
fn scanned_shell_config_files(setup: &ShellSetup) -> Result<Vec<PathBuf>, String> {
    let home = fs::canonicalize(home_dir()?)
        .map_err(|error| format!("HOME could not be resolved: {}", error))?;
    let aliases = fs::canonicalize(aliases_file()?).unwrap_or_else(|_| home.join(".easyalias/aliases.zsh"));
    let mut visited = HashSet::new();
    let mut files = Vec::new();

    for path in &setup.config_files {
        collect_sourced_config_files(path, &home, &aliases, &mut visited, &mut files, 0)?;
    }
    Ok(files)
}

pub(crate) fn scan_shell_aliases(setup: &ShellSetup) -> Result<Vec<ShellAliasCandidate>, String> {
    let mut candidates = Vec::new();

    for path in scanned_shell_config_files(setup)? {
        let source_file = display_home_path(path.clone())?;
        for mut candidate in find_shell_aliases(&read_text_or_empty(&path)?) {
            // Source-file based ids stay valid when a missing startup file is
            // created between the first-run scan and the user's import click.
            candidate.id = format!("shell-{}-line-{}", source_file, candidate.line_number);
            candidate.source_file = source_file.clone();
            candidates.push(candidate);
        }
    }

    let mut name_counts: HashMap<String, usize> = HashMap::new();
    for candidate in &candidates {
        *name_counts.entry(candidate.name.clone()).or_default() += 1;
    }

    // A Bash alias may be declared in both startup files. Skip ambiguous names
    // instead of importing one declaration and exposing another unexpectedly.
    Ok(candidates
        .into_iter()
        .filter(|candidate| name_counts.get(&candidate.name) == Some(&1))
        .collect())
}

pub(crate) fn mark_import_handled(setup: &ShellSetup) -> Result<(), String> {
    let path = import_marker_file(setup)?;
    fs::write(&path, IMPORT_MARKER_CONTENT)
        .map_err(|error| format!("{} could not be written: {}", path.display(), error))
}

pub(crate) fn next_shell_backup_file(path: &Path) -> Result<PathBuf, String> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(".shellrc");
    let timestamp = unix_timestamp()?;

    for suffix in 0..1000 {
        let backup_name = if suffix == 0 {
            format!("{}.easyalias-backup-{}", file_name, timestamp)
        } else {
            format!("{}.easyalias-backup-{}-{}", file_name, timestamp, suffix)
        };
        let candidate = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(backup_name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }

    Err("A unique shell configuration backup name could not be created.".to_string())
}

pub(crate) fn shell_source_present(setup: &ShellSetup) -> bool {
    setup.config_files.iter().all(|path| {
        fs::read_to_string(path)
            .ok()
            .map(|content| startup_file_loads_aliases(path, &content))
            .unwrap_or_else(alias_file_sourced_elsewhere)
    })
}

// First-run setup: create ~/.easyalias and an empty generated aliases.zsh.
// Creating aliases.zsh early prevents zsh from sourcing a missing file.
pub(crate) fn ensure_app_files() -> Result<(), String> {
    let directory = app_dir()?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("{} could not be created: {}", directory.display(), error))?;

    let aliases_path = aliases_file()?;
    if let Some(parent) = aliases_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("{} could not be created: {}", parent.display(), error))?;
    }
    if !aliases_path.exists() {
        fs::write(&aliases_path, render_aliases(&[])?).map_err(|error| {
            format!("{} could not be created: {}", aliases_path.display(), error)
        })?;
    }

    Ok(())
}

pub(crate) fn ensure_shell_file(path: &Path) -> Result<(), String> {
    let content = read_text_or_empty(&path)?;

    let source_present = startup_file_loads_aliases(path, &content);
    let app_alias_present = content.lines().any(|line| {
        line.trim_start()
            .starts_with(&format!("alias {}=", APP_ALIAS_NAME))
    });

    if source_present && app_alias_present {
        return Ok(());
    }

    let mut next_content = content;
    if !next_content.is_empty() && !next_content.ends_with('\n') {
        next_content.push('\n');
    }

    if !source_present {
        next_content.push_str("\n# EasyAlias aliases\n");
        next_content.push_str(&source_line()?);
        next_content.push('\n');
    }

    if !app_alias_present {
        next_content.push_str("\n# EasyAlias app shortcut\n");
        next_content.push_str(APP_ALIAS_LINE);
        next_content.push('\n');
    }

    fs::write(&path, next_content)
        .map_err(|error| format!("{} could not be updated: {}", path.display(), error))
}

// Connect every supported startup file. Existing content is preserved
// byte-for-byte apart from missing EasyAlias blocks at the end.
pub(crate) fn ensure_shell_source(setup: &ShellSetup) -> Result<(), String> {
    for path in &setup.config_files {
        ensure_shell_file(path)?;
    }
    Ok(())
}

pub(crate) fn shell_config_file_display(setup: &ShellSetup) -> Result<String, String> {
    setup
        .config_files
        .iter()
        .cloned()
        .map(display_home_path)
        .collect::<Result<Vec<_>, _>>()
        .map(|paths| paths.join(" and "))
}

pub(crate) fn replace_imported_alias_lines(content: &str, selected_lines: &HashMap<usize, &str>) -> String {
    let mut lines: Vec<String> = content.split('\n').map(str::to_string).collect();

    for (index, line) in lines.iter_mut().enumerate() {
        if let Some(name) = selected_lines.get(&(index + 1)) {
            *line = format!(": # EasyAlias imported alias {}", name);
        }
    }

    lines.join("\n")
}

// Manually rescan all supported shell startup files when Import is opened. This
// ignores the first-run marker so aliases added later remain importable.
#[tauri::command]
pub(crate) fn scan_shell_import() -> Result<AppState, String> {
    let setup = shell_setup()?;
    ensure_app_files()?;
    ensure_shell_source(&setup)?;

    let aliases = load_config_aliases()?;
    let existing_names: HashSet<&str> = aliases.iter().map(|alias| alias.name.as_str()).collect();
    let import_candidates = scan_shell_aliases(&setup)?
        .into_iter()
        .filter(|candidate| !existing_names.contains(candidate.name.as_str()))
        .collect();

    app_state(aliases, &setup, import_candidates)
}

// Records that the one-time prompt was declined. No alias lines are changed.
#[tauri::command]
pub(crate) fn dismiss_shell_import() -> Result<AppState, String> {
    let setup = shell_setup()?;
    ensure_app_files()?;
    ensure_shell_source(&setup)?;
    mark_import_handled(&setup)?;
    app_state(load_config_aliases()?, &setup, Vec::new())
}

// Move selected aliases into EasyAlias. The backend rescans startup files
// instead of trusting commands from the WebView and backs up every file changed.
#[tauri::command]
pub(crate) fn import_shell_aliases(
    selected_ids: Vec<String>,
    timestamp: String,
) -> Result<ImportResult, String> {
    if selected_ids.is_empty() {
        return Err("Select at least one alias to import.".to_string());
    }
    if timestamp.trim().is_empty() {
        return Err("Import timestamp is missing.".to_string());
    }

    let setup = shell_setup()?;
    ensure_app_files()?;
    ensure_shell_source(&setup)?;

    let selected_id_set: HashSet<&str> = selected_ids.iter().map(String::as_str).collect();
    let candidates = scan_shell_aliases(&setup)?;
    let selected: Vec<ShellAliasCandidate> = candidates
        .into_iter()
        .filter(|candidate| selected_id_set.contains(candidate.id.as_str()))
        .collect();

    if selected.len() != selected_id_set.len() {
        return Err(format!(
            "Some aliases changed in {}. Reopen EasyAlias and try again.",
            shell_config_file_display(&setup)?
        ));
    }

    let mut aliases = load_config_aliases()?;
    let mut names: HashSet<String> = aliases.iter().map(|alias| alias.name.clone()).collect();
    for candidate in &selected {
        if !names.insert(candidate.name.clone()) {
            return Err(format!("Alias \"{}\" already exists.", candidate.name));
        }
    }

    let import_id = unix_timestamp()?;
    for candidate in &selected {
        aliases.push(AliasEntry {
            id: format!("imported-{}-{}", import_id, candidate.id),
            name: candidate.name.clone(),
            path: String::new(),
            action: "custom".to_string(),
            custom_command: Some(candidate.command.clone()),
            command_preview: candidate.command.clone(),
            favorite: false,
            created_at: timestamp.clone(),
            updated_at: timestamp.clone(),
            global: false,
            everywhere: false,
        });
    }
    aliases.sort_by(|left, right| left.name.cmp(&right.name));

    let mut updates = Vec::new();
    let mut backup_files = Vec::new();
    for config_path in scanned_shell_config_files(&setup)? {
        let source_file = display_home_path(config_path.clone())?;
        let selected_lines: HashMap<usize, &str> = selected
            .iter()
            .filter(|candidate| candidate.source_file == source_file)
            .map(|candidate| (candidate.line_number, candidate.name.as_str()))
            .collect();
        if selected_lines.is_empty() {
            continue;
        }

        let content = read_text_or_empty(&config_path)?;
        let next_content = replace_imported_alias_lines(&content, &selected_lines);
        let backup_path = next_shell_backup_file(&config_path)?;
        fs::write(&backup_path, &content).map_err(|error| {
            format!("{} could not be written: {}", backup_path.display(), error)
        })?;
        backup_files.push(display_home_path(backup_path)?);
        updates.push((config_path, next_content));
    }

    write_alias_files(&aliases)?;
    for (path, content) in updates {
        fs::write(&path, content)
            .map_err(|error| format!("{} could not be updated: {}", path.display(), error))?;
    }
    mark_import_handled(&setup)?;

    Ok(ImportResult {
        state: app_state(aliases, &setup, Vec::new())?,
        imported_count: selected.len(),
        backup_file: backup_files.join(", "),
    })
}
