//! Browsing market.easyalias.org from inside the app.
//!
//! Only reads: the package list, a package with all its commands, and the
//! package file itself. The file is saved to a temporary folder and then goes
//! through the normal import dialog (see marketplace.rs), so nothing from the
//! marketplace is written or run without the user's review.
//!
//! Every field is typed on purpose, so only the data the UI shows ever reaches
//! the frontend.

use crate::*;

const MARKET_URL: &str = "https://market.easyalias.org";
const MAX_RESPONSE_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarketSafetyNote {
    #[serde(default)]
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) level: String,
    #[serde(default)]
    pub(crate) command: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarketStep {
    #[serde(default)]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) command: String,
    #[serde(default)]
    pub(crate) seconds: u64,
    #[serde(default)]
    pub(crate) behavior: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarketItem {
    #[serde(default)]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) command: Option<String>,
    #[serde(default)]
    pub(crate) steps: Option<Vec<MarketStep>>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarketPackage {
    pub(crate) slug: String,
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) summary: String,
    #[serde(default)]
    pub(crate) author: String,
    #[serde(default)]
    pub(crate) category: String,
    #[serde(default)]
    pub(crate) platforms: Vec<String>,
    #[serde(default)]
    pub(crate) risk: String,
    // "official" (made by EasyAlias) or "community".
    #[serde(default)]
    pub(crate) source: String,
    #[serde(default)]
    pub(crate) alias_count: u32,
    #[serde(default)]
    pub(crate) automation_count: u32,
    #[serde(default)]
    pub(crate) like_count: u32,
    #[serde(default)]
    pub(crate) download_count: u32,
    #[serde(default)]
    pub(crate) created_at: String,
    // Only in the single-package answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) items: Option<Vec<MarketItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) safety_notes: Option<Vec<MarketSafetyNote>>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarketPage {
    #[serde(default)]
    pub(crate) packages: Vec<MarketPackage>,
    #[serde(default)]
    pub(crate) total: u32,
    #[serde(default)]
    pub(crate) next_offset: Option<u32>,
}

pub(crate) fn valid_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 100 && slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(20))
        .build()
}

fn market_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(404, _) => "This package is no longer in the marketplace.".to_string(),
        ureq::Error::Status(429, _) => "The marketplace is limiting requests right now. Try again in a few minutes.".to_string(),
        ureq::Error::Status(status, _) => format!("The marketplace answered with HTTP {}.", status),
        ureq::Error::Transport(_) => "The marketplace could not be reached. Check your internet connection.".to_string(),
    }
}

fn read_limited(response: ureq::Response) -> Result<String, String> {
    use std::io::Read;
    let mut body = String::new();
    response
        .into_reader()
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_string(&mut body)
        .map_err(|_| "The marketplace sent an unexpected answer.".to_string())?;
    if body.len() as u64 > MAX_RESPONSE_BYTES {
        return Err("The marketplace answer is larger than 5 MB.".to_string());
    }
    Ok(body)
}

fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    let response = agent()
        .get(url)
        .set("Accept", "application/json")
        .set("User-Agent", "EasyAlias-app")
        .call()
        .map_err(market_error)?;
    serde_json::from_str(&read_limited(response)?).map_err(|_| "The marketplace sent an unexpected answer.".to_string())
}

fn encode_query(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            _ => format!("%{:02X}", byte),
        })
        .collect()
}

pub(crate) fn packages_url(offset: u32, query: &str, kind: &str) -> Result<String, String> {
    let kind = match kind {
        "all" | "alias" | "automation" => kind,
        _ => return Err("Unknown package type.".to_string()),
    };
    let query: String = query.trim().chars().take(200).collect();
    Ok(format!(
        "{}/api/packages?offset={}&q={}&platform={}&kind={}",
        MARKET_URL,
        offset,
        encode_query(&query),
        THIS_PLATFORM,
        kind
    ))
}

// Only packages for this system are listed, so everything shown can be imported.
#[tauri::command]
pub(crate) fn marketplace_packages(offset: u32, query: String, kind: String) -> Result<MarketPage, String> {
    get_json(&packages_url(offset, &query, &kind)?)
}

#[tauri::command]
pub(crate) fn marketplace_package(slug: String) -> Result<MarketPackage, String> {
    if !valid_slug(&slug) {
        return Err("Unknown package.".to_string());
    }
    get_json(&format!("{}/api/packages/{}", MARKET_URL, slug))
}

pub(crate) fn download_folder() -> PathBuf {
    env::temp_dir().join("easyalias-marketplace")
}

// Checks the downloaded file like a package chosen from disk, then saves it so
// the regular import dialog can open it.
pub(crate) fn save_downloaded_package(slug: &str, content: &str) -> Result<PathBuf, String> {
    parse_package(content)?;
    let folder = download_folder();
    fs::create_dir_all(&folder).map_err(|error| format!("{} could not be created: {}", folder.display(), error))?;
    let path = folder.join(format!("{}.easyaliaspack.json", slug));
    fs::write(&path, content).map_err(|error| format!("{} could not be written: {}", path.display(), error))?;
    Ok(path)
}

// Community packages are made by other users. The marketplace only hands them
// out after the user confirmed the risk, the same as on the website.
#[tauri::command]
pub(crate) fn marketplace_download(slug: String, accept_community_risk: bool) -> Result<String, String> {
    if !valid_slug(&slug) {
        return Err("Unknown package.".to_string());
    }
    let mut request = agent()
        .get(&format!("{}/api/packages/{}/download", MARKET_URL, slug))
        .set("User-Agent", "EasyAlias-app")
        .set("X-EasyAlias-Download", "1");
    if accept_community_risk {
        request = request.set("X-EasyAlias-Community-Risk", "accepted");
    }
    let response = request.call().map_err(|error| match error {
        ureq::Error::Status(428, _) => "Confirm that you have read the commands of this community package first.".to_string(),
        other => market_error(other),
    })?;
    let path = save_downloaded_package(&slug, &read_limited(response)?)?;
    Ok(path.display().to_string())
}
