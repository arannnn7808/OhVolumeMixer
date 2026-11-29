use serde::Deserialize;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

use super::http;

pub const ASSET_NAME: &str = "OhVolumeMixer-Setup.exe";
const API_ACCEPT: &str = "application/vnd.github+json";
const BINARY_ACCEPT: &str = "application/octet-stream";

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

pub struct Release {
    pub version: Version,
    url: String,
    size: u64,
    sha256: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u32, u32, u32);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let clean = text.trim().trim_start_matches(['v', 'V']);
        let core = clean.split(['-', '+']).next()?;
        let mut parts = core.split('.').map(|p| p.parse::<u32>());
        let major = parts.next()?.ok()?;
        let minor = parts.next().unwrap_or(Ok(0)).ok()?;
        let patch = parts.next().unwrap_or(Ok(0)).ok()?;
        Some(Self(major, minor, patch))
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

fn repository() -> Option<(&'static str, &'static str)> {
    let url = env!("CARGO_PKG_REPOSITORY");
    let path = url
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    path.split_once('/')
}

pub fn latest() -> Result<Option<Release>, String> {
    let (owner, repo) = repository().ok_or("repository not configured")?;
    let api = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    let body = http::get(&api, API_ACCEPT)?;
    let release: ApiRelease = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let Some(version) = Version::parse(&release.tag_name) else {
        return Ok(None);
    };
    let expected = format!("https://github.com/{owner}/{repo}/releases/download/");
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == ASSET_NAME && a.browser_download_url.starts_with(&expected));
    Ok(asset.map(|a| Release {
        version,
        url: a.browser_download_url,
        size: a.size,
        sha256: a
            .digest
            .and_then(|d| d.strip_prefix("sha256:").map(|h| h.to_ascii_lowercase())),
    }))
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut output = [0u8; 32];
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut output) };
    status
        .is_ok()
        .then(|| output.iter().map(|b| format!("{b:02x}")).collect())
}

impl Release {
    pub fn download(&self) -> Result<Vec<u8>, String> {
        let data = http::get(&self.url, BINARY_ACCEPT)?;
        if data.len() as u64 != self.size {
            return Err(format!("size {} != {}", data.len(), self.size));
        }
        if let Some(expected) = &self.sha256 {
            let actual = sha256(&data).ok_or("hash failed")?;
            if &actual != expected {
                return Err("checksum mismatch".into());
            }
        }
        Ok(data)
    }
}
