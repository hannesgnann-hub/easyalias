//! EasyAlias TUI for Linux: the EasyAlias alias and automation manager as a terminal app.
//!
//! The data layer (everything except `tui/`, `preview` and `suggestions`) is the
//! same logic the desktop app uses, minus Tauri. Both read and write
//! ~/.easyalias, so the TUI and the desktop app can be used side by side.

use chrono::{DateTime, Datelike, Local, Offset, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{BufRead, BufReader, ErrorKind, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

mod models;
mod paths;
mod clock;
mod shell;
mod aliases;
mod automations;
mod session;
mod timed;
mod sun;
mod systemd;
mod settings;
mod sync;
mod help;
mod platform;
mod preview;
mod suggestions;
mod tui;

use models::*;
use paths::*;
use clock::*;
use shell::*;
use aliases::*;
use automations::*;
use session::*;
use timed::*;
use sun::*;
use systemd::*;
use settings::*;
use sync::*;
use preview::*;

const HELP: &str = "\
EasyAlias TUI - manage shell aliases and automations in the terminal

USAGE:
    easyalias-tui              Open the interactive interface
    easyalias-tui --help       Show this help
    easyalias-tui --version    Show the version

SYNC (optional, with the EasyAlias Sync Server from sync_server/):
    easyalias-tui sync connect <server> [--port 8787] [--user NAME]
                               Sign this PC in (asks for the password)
    easyalias-tui sync         Sync now
    easyalias-tui sync status  Show the connection
    easyalias-tui sync disconnect
                               Sign this PC out

Data lives in ~/.easyalias and is shared with the EasyAlias desktop app.
";

fn main() {
    let args: Vec<String> = env::args().collect();

    // launchd invokes this same executable to fire a timed automation - handle
    // that before touching the terminal, then exit.
    if args.len() >= 3 && args[1] == "--run-timed-automation" {
        let exit_code = match run_timed_automation_headless(&args[2]) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("Timed automation {} failed: {}", args[2], error);
                1
            }
        };
        std::process::exit(exit_code);
    }
    if args.len() >= 2 && args[1] == "--check-sun-timed-automations" {
        let exit_code = match check_sun_timed_automations() {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("Sunrise/sunset timed automations check failed: {}", error);
                1
            }
        };
        std::process::exit(exit_code);
    }
    if args.get(1).map(String::as_str) == Some("sync") {
        let exit_code = match sync_command(&args[2..]) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("easyalias-tui sync: {}", error);
                1
            }
        };
        std::process::exit(exit_code);
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", HELP);
        return;
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("easyalias-tui {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(unknown) = args.get(1) {
        eprintln!("Unknown argument: {}\n\n{}", unknown, HELP);
        std::process::exit(2);
    }

    if let Err(error) = tui::run() {
        eprintln!("easyalias-tui: {}", error);
        std::process::exit(1);
    }
}

// ----- easyalias-tui sync ... --------------------------------------------------

fn prompt(label: &str) -> Result<String, String> {
    print!("{}", label);
    std::io::stdout().flush().map_err(|error| error.to_string())?;
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|error| error.to_string())?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

// Reads the password without echoing it. EASYALIAS_SYNC_PASSWORD can be set
// instead, for scripts.
fn prompt_password() -> Result<String, String> {
    if let Ok(password) = env::var("EASYALIAS_SYNC_PASSWORD") {
        return Ok(password);
    }
    let stty = |arg: &str| {
        Command::new("stty")
            .arg(arg)
            .stdin(Stdio::inherit())
            .status()
            .is_ok_and(|status| status.success())
    };
    let hidden = stty("-echo");
    let result = prompt("Password: ");
    if hidden {
        stty("echo");
    }
    println!();
    result
}

fn print_status(status: &SyncStatus) {
    if status.connected {
        println!("Connected to {} as {}.", status.server_url, status.username);
        match &status.last_sync_at {
            Some(at) => println!("Last sync: {}", at),
            None => println!("Not synced yet."),
        }
    } else {
        println!("Not connected. Run: easyalias-tui sync connect <server>");
    }
}

pub(crate) fn sync_command(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None => {
            let summary = sync_now_inner()?;
            println!("Synced: {} sent, {} received.", summary.sent, summary.received);
            if !summary.conflicts.is_empty() {
                println!(
                    "Skipped because an alias or automation with the same name exists here: {}",
                    summary.conflicts.join(", ")
                );
            }
            Ok(())
        }
        Some("status") => {
            print_status(&sync_status()?);
            Ok(())
        }
        Some("disconnect") => {
            sync_disconnect()?;
            println!("This PC is no longer synced. Your aliases and automations stay here.");
            Ok(())
        }
        Some("connect") => {
            let mut server = None;
            let mut port = None;
            let mut user = None;
            let mut rest = args[1..].iter();
            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--port" | "-p" => {
                        let value = rest.next().ok_or("--port needs a number")?;
                        port = Some(value.parse::<u16>().map_err(|_| "The port must be a number between 1 and 65535.")?);
                    }
                    "--user" | "-u" => user = Some(rest.next().ok_or("--user needs a name")?.clone()),
                    value if server.is_none() && !value.starts_with('-') => server = Some(value.to_string()),
                    other => return Err(format!("Unknown option: {}", other)),
                }
            }
            let server = match server {
                Some(server) => server,
                None => prompt("Server address (e.g. raspberrypi.local): ")?,
            };
            let user = match user {
                Some(user) => user,
                None => prompt("Username: ")?,
            };
            let password = prompt_password()?;
            let status = sync_connect(&server, port.or(Some(8787)), &user, &password)?;
            println!("Connected to {}.", status.server_url);
            let summary = sync_now_inner()?;
            println!("Synced: {} sent, {} received.", summary.sent, summary.received);
            println!("Choose where each alias or automation syncs with y in easyalias-tui.");
            Ok(())
        }
        Some(other) => Err(format!("Unknown sync command: {}. See easyalias-tui --help.", other)),
    }
}

#[cfg(test)]
pub(crate) mod tests;
