//! 手动检查 GitHub Release 更新（无自动提醒）。
//! 配合 `.github/workflows/release.yml` 打 `v*` 标签发布。

use serde::Serialize;
use serde_json::Value;

pub const GITHUB_OWNER: &str = "KyleBing";
pub const GITHUB_REPO: &str = "wubi-dict-editor-tauri";

fn releases_latest_url() -> String {
    format!("https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest")
}

fn releases_page_url() -> String {
    format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/releases")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_url: String,
    pub published_at: String,
    pub notes: String,
    pub download_url: Option<String>,
    pub download_name: Option<String>,
}

/// 解析 `1.2.3` / `v1.2.3` / `1.2.3-beta` 为可比较元组。
pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let s = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = s.split(['-', '+']).next().unwrap_or(s);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().unwrap_or(0);
    let patch = parts.next().unwrap_or("0").parse().unwrap_or(0);
    Some((major, minor, patch))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => latest.trim_start_matches(['v', 'V']) != current.trim_start_matches(['v', 'V']),
    }
}

fn platform_asset_needles() -> Vec<&'static str> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return vec!["macos-arm64.dmg", "macos-arm64"];
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        return vec!["macos-x64.dmg", "macos-x64"];
    }
    #[cfg(target_os = "windows")]
    {
        return vec!["windows-x64-setup.exe", "windows-x64.msi", "windows-x64"];
    }
    #[cfg(target_os = "linux")]
    {
        return vec![
            "linux-x64.AppImage",
            "linux-x64.deb",
            "linux-x64.rpm",
            "linux-x64",
        ];
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        vec![]
    }
}

fn pick_download(assets: &[Value]) -> (Option<String>, Option<String>) {
    let needles = platform_asset_needles();
    for needle in &needles {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !name.is_empty() && !url.is_empty() && name.contains(needle) {
                return (Some(url.to_string()), Some(name.to_string()));
            }
        }
    }
    (None, None)
}

fn truncate_notes(body: &str, max_chars: usize) -> String {
    let trimmed = body.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out = String::new();
    for (i, ch) in trimmed.chars().enumerate() {
        if i >= max_chars {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

pub async fn check_latest_release(
    http: &reqwest::Client,
    current_version: &str,
) -> Result<UpdateCheckResult, String> {
    let res = http
        .get(releases_latest_url())
        .header("User-Agent", format!("{GITHUB_REPO}-update-check"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("请求 GitHub 失败: {e}"))?;

    let status = res.status();
    if status.as_u16() == 404 {
        return Err("尚未发布任何正式版，请稍后再试".to_string());
    }
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        return Err(format!("GitHub 返回 {status}: {body}"));
    }

    let data: Value = res
        .json()
        .await
        .map_err(|e| format!("解析 GitHub 响应失败: {e}"))?;

    let tag = data
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if tag.is_empty() {
        return Err("GitHub Release 缺少版本号".to_string());
    }

    let latest_version = tag.trim_start_matches(['v', 'V']).to_string();
    let current = current_version.trim().trim_start_matches(['v', 'V']).to_string();
    let assets = data
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let (download_url, download_name) = pick_download(&assets);
    let notes = data
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Ok(UpdateCheckResult {
        current_version: current.clone(),
        latest_version: latest_version.clone(),
        has_update: is_newer(&latest_version, &current),
        release_name: data
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(&tag)
            .to_string(),
        release_url: data
            .get("html_url")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(releases_page_url),
        published_at: data
            .get("published_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        notes: truncate_notes(&notes, 600),
        download_url,
        download_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("2.0.1", "2.0.0"));
        assert!(is_newer("v2.1.0", "2.0.9"));
        assert!(!is_newer("2.0.0", "2.0.0"));
        assert!(!is_newer("1.9.9", "2.0.0"));
        assert_eq!(parse_version("v2.0.0-beta"), Some((2, 0, 0)));
    }
}
