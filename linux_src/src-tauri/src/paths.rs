//! Locations of every file EasyAlias owns, plus shell detection.

use crate::*;

// Resolve the user's home directory without pulling in an extra dependency.
pub(crate) fn home_dir() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME could not be read.".to_string())
}

// Linux desktop sessions normally expose the login shell in SHELL. Bash and
// zsh are supported directly; unknown or missing values use bash as a practical
// default because it is the most common interactive Linux shell.
pub(crate) fn shell_setup() -> Result<ShellSetup, String> {
    let shell = env::var("SHELL").unwrap_or_default();
    let shell_path = PathBuf::from(&shell);
    let shell_name = shell_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();

    let (name, startup_file) = match shell_name {
        "zsh" => ("zsh", ".zshrc"),
        "bash" => ("bash", ".bashrc"),
        _ => ("bash", ".bashrc"),
    };

    Ok(ShellSetup {
        name: name.to_string(),
        config_file: home_dir()?.join(startup_file),
    })
}

// All app-managed files live below ~/.easyalias.
pub(crate) fn app_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".easyalias"))
}

pub(crate) fn config_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("config.json"))
}


pub(crate) fn trash_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("trash.json"))
}

pub(crate) fn automations_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("automations.json"))
}

pub(crate) fn automation_trash_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("automations-trash.json"))
}

pub(crate) fn timed_automations_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("timed-automations.json"))
}

pub(crate) fn systemd_user_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".config/systemd/user"))
}

pub(crate) fn sun_location_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("sun-location.json"))
}

pub(crate) fn settings_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("settings.json"))
}

pub(crate) fn import_marker_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join(".shell-import-v1"))
}

// A missing startup file is valid. Other read failures are surfaced so an
// unreadable shell configuration can never be overwritten as if it were empty.
pub(crate) fn read_text_or_empty(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("{} could not be read: {}", path.display(), error)),
    }
}

// Shorten paths below HOME for display, e.g. /home/name/.easyalias -> ~/.easyalias.
pub(crate) fn display_home_path(path: PathBuf) -> Result<String, String> {
    let home = home_dir()?;
    // Source-file discovery resolves symlinks to prevent duplicate visits.
    // Normalize HOME too so the displayed ~/ path remains stable for import.
    let canonical_home = fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let canonical_path = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    if let Ok(stripped) = canonical_path.strip_prefix(&canonical_home) {
        return Ok(format!("~/{}", stripped.display()));
    }

    Ok(path.display().to_string())
}

// ----- where the generated alias file lives ------------------------------------
// Dotfile users can move it (desktop app: Settings → Alias file), e.g. to
// ~/.config/zsh/aliases/easyalias.zsh. The choice is stored as "aliasFile" in
// ~/.easyalias/settings.json so the desktop app and the TUI use the same file.
// "aliasFileSourcedElsewhere" is true when the user's own dotfiles already
// source that file; EasyAlias then adds no source line of its own.

pub(crate) fn default_aliases_file() -> Result<PathBuf, String> {
    Ok(app_dir()?.join("aliases.sh"))
}

fn alias_location_settings() -> (String, bool) {
    let Ok(path) = app_dir().map(|directory| directory.join("settings.json")) else {
        return (String::new(), false);
    };
    let value = fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
        .unwrap_or(serde_json::Value::Null);
    (
        value.get("aliasFile").and_then(|value| value.as_str()).unwrap_or("").trim().to_string(),
        value.get("aliasFileSourcedElsewhere").and_then(|value| value.as_bool()).unwrap_or(false),
    )
}

// "~/x", "$HOME/x" and absolute paths. Anything else is relative to HOME.
pub(crate) fn expand_user_path(value: &str) -> Result<PathBuf, String> {
    let home = home_dir()?;
    let value = value.trim();
    if value == "~" || value == "$HOME" {
        return Ok(home);
    }
    if let Some(rest) = value.strip_prefix("~/").or_else(|| value.strip_prefix("$HOME/")) {
        return Ok(home.join(rest));
    }
    let path = PathBuf::from(value);
    Ok(if path.is_absolute() { path } else { home.join(path) })
}

pub(crate) fn aliases_file() -> Result<PathBuf, String> {
    let (custom, _) = alias_location_settings();
    if custom.is_empty() {
        default_aliases_file()
    } else {
        expand_user_path(&custom)
    }
}

pub(crate) fn alias_file_sourced_elsewhere() -> bool {
    let (custom, sourced) = alias_location_settings();
    !custom.is_empty() && sourced
}

// The line EasyAlias adds to the shell startup file for a given alias file.
pub(crate) fn source_line_for(path: &Path) -> Result<String, String> {
    let shown = display_home_path(path.to_path_buf())?;
    if shown.contains(|c: char| c.is_whitespace() || c == '\'' || c == '"') {
        let quoted = shown.replacen("~/", "$HOME/", 1).replace('"', "\\\"");
        Ok(format!("source \"{}\"", quoted))
    } else {
        Ok(format!("source {}", shown))
    }
}

pub(crate) fn source_line() -> Result<String, String> {
    source_line_for(&aliases_file()?)
}

// True when this startup file already loads the generated alias file, or the
// user's dotfiles do that themselves.
pub(crate) fn has_source_line(content: &str) -> bool {
    alias_file_sourced_elsewhere()
        || source_line()
            .map(|line| content.lines().any(|existing| existing.trim() == line))
            .unwrap_or(false)
}
