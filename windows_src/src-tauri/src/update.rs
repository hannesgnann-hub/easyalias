//! "New update available": looks up the latest GitHub release and picks the
//! download for this computer, the same files easyalias.org links to. The app
//! does not replace itself; the user downloads and installs the new version.

use crate::*;

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/hannesgnann-hub/easyalias/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/hannesgnann-hub/easyalias/releases/latest";
const UPDATE_PLATFORM: &str = "windows";

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GithubAsset {
    pub(crate) name: String,
    pub(crate) browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GithubRelease {
    pub(crate) tag_name: String,
    pub(crate) html_url: String,
    #[serde(default)]
    pub(crate) published_at: Option<String>,
    #[serde(default)]
    pub(crate) draft: bool,
    #[serde(default)]
    pub(crate) prerelease: bool,
    #[serde(default)]
    pub(crate) assets: Vec<GithubAsset>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateInfo {
    pub(crate) current_version: String,
    pub(crate) latest_version: String,
    pub(crate) available: bool,
    pub(crate) release_url: String,
    // Direct download for this computer, or the release page if no file fits.
    pub(crate) download_url: String,
    pub(crate) asset_name: Option<String>,
    pub(crate) published_at: Option<String>,
}

// "v1.2.0" -> [1, 2, 0]. Anything after a "-" (like "-beta.1") is ignored.
pub(crate) fn parse_version(value: &str) -> Option<Vec<u64>> {
    let core = value.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = core.split('.').map(|part| part.parse().ok()).collect();
    parts.filter(|parts| !parts.is_empty() && parts.len() <= 4)
}

pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut latest), Some(mut current)) => {
            let length = latest.len().max(current.len());
            latest.resize(length, 0);
            current.resize(length, 0);
            latest > current
        }
        _ => false,
    }
}

// Linux: .deb on Debian/Ubuntu, .rpm on Fedora/openSUSE, AppImage otherwise,
// always matching the processor.
#[allow(dead_code)]
fn linux_package_kind() -> &'static str {
    if Path::new("/usr/bin/dpkg").exists() {
        "deb"
    } else if Path::new("/usr/bin/rpm").exists() {
        "rpm"
    } else {
        "appimage"
    }
}

pub(crate) fn pick_asset<'a>(assets: &'a [GithubAsset], platform: &str, arch: &str, linux_kind: &str) -> Option<&'a GithubAsset> {
    let arch_names: &[&str] = match arch {
        "aarch64" => &["aarch64", "arm64"],
        _ => &["x86_64", "amd64", "x64"],
    };
    let matches_arch = |name: &str| arch_names.iter().any(|candidate| name.contains(candidate));
    let lower = |asset: &GithubAsset| asset.name.to_lowercase();
    match platform {
        "macos" => assets
            .iter()
            .filter(|asset| lower(asset).ends_with(".app.zip") || lower(asset).ends_with(".dmg"))
            // A build for this processor if there is one, otherwise any (universal).
            .max_by_key(|asset| (matches_arch(&lower(asset)), lower(asset).ends_with(".dmg"))),
        "windows" => assets
            .iter()
            .filter(|asset| lower(asset).ends_with(".exe") || lower(asset).ends_with(".msi"))
            .max_by_key(|asset| (matches_arch(&lower(asset)), lower(asset).ends_with("-setup.exe"))),
        _ => {
            let wanted = match linux_kind {
                "deb" => ".deb",
                "rpm" => ".rpm",
                _ => ".appimage",
            };
            let for_arch = |suffix: &str| {
                assets
                    .iter()
                    .find(|asset| lower(asset).ends_with(suffix) && matches_arch(&lower(asset)))
            };
            for_arch(wanted).or_else(|| for_arch(".appimage"))
        }
    }
}

// The release workflow attaches the files a few minutes after a release is
// published. Until a file for this system is there, there is nothing to
// update to yet.
pub(crate) fn has_files_for(assets: &[GithubAsset], platform: &str, arch: &str) -> bool {
    match platform {
        "linux" => ["deb", "rpm", "appimage"]
            .iter()
            .any(|kind| pick_asset(assets, platform, arch, kind).is_some()),
        _ => pick_asset(assets, platform, arch, "").is_some(),
    }
}

pub(crate) fn update_info_from(release: &GithubRelease, current: &str, platform: &str, arch: &str, linux_kind: &str) -> UpdateInfo {
    let asset = pick_asset(&release.assets, platform, arch, linux_kind);
    UpdateInfo {
        current_version: current.to_string(),
        latest_version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        available: !release.draft
            && !release.prerelease
            && is_newer(&release.tag_name, current)
            && has_files_for(&release.assets, platform, arch),
        release_url: release.html_url.clone(),
        download_url: asset
            .map(|asset| asset.browser_download_url.clone())
            .unwrap_or_else(|| release.html_url.clone()),
        asset_name: asset.map(|asset| asset.name.clone()),
        published_at: release.published_at.clone(),
    }
}

#[tauri::command]
pub(crate) fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

// Asks GitHub for the latest release. Only the version, release page and
// file names are read; nothing about this computer is sent.
#[tauri::command]
pub(crate) fn check_for_update() -> Result<UpdateInfo, String> {
    let release: GithubRelease = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .get(LATEST_RELEASE_URL)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", "EasyAlias-update-check")
        .call()
        .map_err(|error| match error {
            ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => {
                "GitHub is limiting requests right now. Try again in an hour.".to_string()
            }
            ureq::Error::Status(status, _) => format!("GitHub answered with HTTP {}.", status),
            ureq::Error::Transport(_) => "GitHub could not be reached. Check your internet connection.".to_string(),
        })?
        .into_json()
        .map_err(|_| "GitHub sent an unexpected answer.".to_string())?;
    let linux_kind = if UPDATE_PLATFORM == "linux" { linux_package_kind() } else { "" };
    let mut info = update_info_from(&release, env!("CARGO_PKG_VERSION"), UPDATE_PLATFORM, std::env::consts::ARCH, linux_kind);
    if info.release_url.is_empty() {
        info.release_url = RELEASES_PAGE.to_string();
    }
    Ok(info)
}
