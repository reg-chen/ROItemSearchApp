//! Platform-independent bounded streaming and range validation. The native
//! transport performs HTTPS only; tests supply an in-memory response stream.
use super::manifest::{
    digest, valid_branch, valid_commit, valid_digest, valid_release, valid_repository, Asset,
    ReleaseManifest, MANIFEST_ASSET, MAX_MANIFEST,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub const CHUNK: u64 = 1024 * 1024;
pub struct Response {
    pub status: u32,
    pub content_range: Option<String>,
    pub body: Box<dyn Read>,
}

pub trait Transport {
    fn get(&mut self, url: &str, range: Option<(u64, u64)>) -> Result<Response, String>;
}

pub fn ensure_active(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("update cancelled".into())
    } else {
        Ok(())
    }
}

fn read_limited(mut r: Response, limit: u64, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    if r.status != 200 {
        return Err(format!("update HTTP {}", r.status));
    }
    let mut out = Vec::new();
    stream(&mut r.body, &mut out, limit, cancel, |_| {})?;
    Ok(out)
}

fn stream(
    reader: &mut dyn Read,
    writer: &mut dyn Write,
    limit: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<u64, String> {
    let mut bytes = [0u8; 64 * 1024];
    let mut count = 0u64;
    loop {
        ensure_active(cancel)?;
        // Read at most the allowed amount plus one byte to detect excess.
        let nmax = (limit.saturating_sub(count).saturating_add(1)).min(bytes.len() as u64) as usize;
        let n = reader.read(&mut bytes[..nmax]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        count = count
            .checked_add(n as u64)
            .filter(|n| *n <= limit)
            .ok_or("update response exceeds byte limit")?;
        writer.write_all(&bytes[..n]).map_err(|e| e.to_string())?;
        progress(count);
    }
    Ok(count)
}

/// Streaming verification never trusts only metadata or chunk success.
pub fn file_digest(path: &Path, limit: u64) -> Result<Option<(u64, String)>, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(m) if !m.file_type().is_file() || m.len() > limit => {
            return Err("update file not regular or exceeds bound".into())
        }
        _ => {}
    }
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        count = count
            .checked_add(n as u64)
            .filter(|n| *n <= limit)
            .ok_or("update file grew beyond bound")?;
        hash.update(&buf[..n]);
    }
    let sha = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Some((count, sha)))
}

pub fn verify_file(path: &Path, asset: &Asset) -> Result<(), String> {
    if file_digest(path, asset.size)? != Some((asset.size, asset.sha256.clone())) {
        return Err(format!("{}: update SHA256 or length mismatch", asset.path));
    }
    Ok(())
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubAsset>,
}
#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

/// The already-installed repository is the only bootstrap authority. GitHub
/// release metadata authenticates the exact standalone ruleset manifest digest;
/// arbitrary mirrors cannot replace the manifest or choose the expected hash.
pub fn latest_manifest(
    http: &mut impl Transport,
    repo: &str,
    cancel: &AtomicBool,
) -> Result<ReleaseManifest, String> {
    if !valid_repository(repo) {
        return Err("invalid trusted repository".into());
    }
    ensure_active(cancel)?;
    let response = http.get(
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
        None,
    )?;
    let bytes = read_limited(response, MAX_MANIFEST, cancel)?;
    let release: GithubRelease = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if release.draft || release.prerelease || !valid_release(&release.tag_name) {
        return Err("invalid latest stable release".into());
    }
    let mut candidates = release.assets.iter().filter(|a| a.name == MANIFEST_ASSET);
    let a = candidates.next().ok_or("release has no ruleset manifest")?;
    if candidates.next().is_some() || a.size == 0 || a.size > MAX_MANIFEST {
        return Err("invalid manifest asset identity".into());
    }
    let expected = a
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| valid_digest(s))
        .ok_or("release manifest missing SHA256")?;
    let url = format!(
        "https://github.com/{repo}/releases/download/{}/{MANIFEST_ASSET}",
        release.tag_name
    );
    if a.browser_download_url != url {
        return Err("unexpected release manifest URL".into());
    }
    let bytes = read_limited(http.get(&url, None)?, a.size, cancel)?;
    if bytes.len() as u64 != a.size || digest(&bytes) != expected {
        return Err("release manifest SHA256 mismatch".into());
    }
    let parsed = ReleaseManifest::parse(bytes)?.ok_or("release updater configuration absent")?;
    if parsed.repository != repo || parsed.release != release.tag_name || parsed.branch.is_some() {
        return Err("release manifest identity mismatch".into());
    }
    Ok(parsed)
}

/// Development branch data only. Resolve one immutable commit through the
/// trusted repository, then retrieve its manifest through GitHub's contents
/// API. All mirrors use the resolved commit and the manifest's SHA256.
pub fn branch_manifest(
    http: &mut impl Transport,
    repo: &str,
    branch: &str,
    cancel: &AtomicBool,
) -> Result<ReleaseManifest, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    #[derive(Deserialize)]
    struct Commit {
        sha: String,
        #[serde(rename = "type")]
        kind: String,
    }
    #[derive(Deserialize)]
    struct BranchRef {
        #[serde(rename = "ref")]
        reference: String,
        object: Commit,
    }
    #[derive(Deserialize)]
    struct Content {
        path: String,
        encoding: String,
        size: u64,
        content: String,
    }
    if !valid_repository(repo) || !valid_branch(branch) {
        return Err("invalid trusted branch".into());
    }
    ensure_active(cancel)?;
    let branch = branch.replace('/', "%2F");
    let bytes = read_limited(
        http.get(
            &format!("https://api.github.com/repos/{repo}/git/ref/heads/{branch}"),
            None,
        )?,
        MAX_MANIFEST,
        cancel,
    )?;
    let resolved: BranchRef = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let expected = branch.replace("%2F", "/");
    let commit = resolved.object;
    if resolved.reference != format!("refs/heads/{expected}")
        || commit.kind != "commit"
        || !valid_commit(&commit.sha)
    {
        return Err("invalid branch commit".into());
    }
    let path = "rust/data/json/rulesets.json";
    let bytes = read_limited(
        http.get(
            &format!(
                "https://api.github.com/repos/{repo}/contents/{path}?ref={}",
                commit.sha
            ),
            None,
        )?,
        MAX_MANIFEST * 2,
        cancel,
    )?;
    let metadata: Content = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if metadata.path != path
        || metadata.encoding != "base64"
        || metadata.size == 0
        || metadata.size > MAX_MANIFEST
    {
        return Err("invalid branch ruleset response".into());
    }
    let encoded: String = metadata
        .content
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let bytes = STANDARD.decode(encoded).map_err(|e| e.to_string())?;
    if bytes.len() as u64 != metadata.size {
        return Err("branch ruleset size mismatch".into());
    }
    let mut manifest =
        ReleaseManifest::parse(bytes)?.ok_or("branch updater configuration absent")?;
    if manifest.repository != repo || manifest.branch.as_deref() != Some(expected.as_str()) {
        return Err("branch ruleset identity mismatch".into());
    }
    manifest.revision = Some(commit.sha);
    Ok(manifest)
}

fn range_matches(value: Option<&str>, start: u64, end: u64, size: u64) -> bool {
    value == Some(format!("bytes {start}-{end}/{size}").as_str())
}

/// Exactly one bounded streaming transfer per chunk; if Range is unsupported
/// a 200 response must be the whole expected file. A failed mirror restarts
/// only this file and the next mirror uses the same manifest digest.
pub fn download_asset(
    http: &mut impl Transport,
    urls: &[String],
    asset: &Asset,
    destination: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    if urls.is_empty() {
        return Err(format!("{}: no compatible update source", asset.path));
    }
    if destination.exists() {
        if verify_file(destination, asset).is_ok() {
            progress(asset.size, asset.size);
            return Ok(());
        }
        return Err("existing staging file does not match verified asset".into());
    }
    let mut last = "no update source".to_string();
    for url in urls {
        ensure_active(cancel)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|e| e.to_string())?;
        let attempt = (|| {
            let mut offset = 0;
            while offset < asset.size {
                ensure_active(cancel)?;
                let end = (offset + CHUNK - 1).min(asset.size - 1);
                let response = http.get(url, Some((offset, end)))?;
                let mut body = response.body;
                match response.status {
                    206 if range_matches(
                        response.content_range.as_deref(),
                        offset,
                        end,
                        asset.size,
                    ) =>
                    {
                        let expected = end - offset + 1;
                        let count = stream(&mut body, &mut file, expected, cancel, |n| {
                            progress(offset + n, asset.size)
                        })?;
                        if count != expected {
                            return Err("truncated update chunk".into());
                        }
                        offset += count;
                    }
                    200 => {
                        file.set_len(0).map_err(|e| e.to_string())?;
                        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
                        let n = stream(&mut body, &mut file, asset.size, cancel, |n| {
                            progress(n, asset.size)
                        })?;
                        if n != asset.size {
                            return Err("truncated update file".into());
                        }
                        offset = n;
                    }
                    status => return Err(format!("unexpected update Range response {status}")),
                }
            }
            file.sync_all().map_err(|e| e.to_string())?;
            verify_file(destination, asset)
        })();
        drop(file);
        match attempt {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e;
                fs::remove_file(destination).map_err(|e| e.to_string())?;
                ensure_active(cancel)?;
            }
        }
    }
    Err(format!("{}: {last}", asset.path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::manifest::AssetGroup;
    use std::io::Cursor;
    struct Fake {
        bytes: Vec<u8>,
        calls: Vec<(String, Option<(u64, u64)>)>,
    }
    impl Transport for Fake {
        fn get(&mut self, url: &str, range: Option<(u64, u64)>) -> Result<Response, String> {
            self.calls.push((url.into(), range));
            let (from, to) = range.unwrap();
            let data = self.bytes[from as usize..=to as usize].to_vec();
            let content_range = if url == "bad" {
                Some("bytes 0-0/1".into())
            } else {
                Some(format!("bytes {from}-{to}/{}", self.bytes.len()))
            };
            Ok(Response {
                status: 206,
                content_range,
                body: Box::new(Cursor::new(data)),
            })
        }
    }
    #[test]
    fn updater_streams_chunks_and_retries_ordered_source_with_same_digest() {
        let root = crate::files::test_dir("updater-download");
        let bytes = vec![42; CHUNK as usize + 27];
        let asset = Asset {
            path: "data/monsters.json".into(),
            size: bytes.len() as u64,
            sha256: digest(&bytes),
            group: AssetGroup::Data,
            repository_path: None,
        };
        let mut http = Fake {
            bytes: bytes.clone(),
            calls: vec![],
        };
        let path = root.join("candidate");
        download_asset(
            &mut http,
            &["bad".into(), "good".into()],
            &asset,
            &path,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            http.calls,
            vec![
                ("bad".into(), Some((0, CHUNK - 1))),
                ("good".into(), Some((0, CHUNK - 1))),
                ("good".into(), Some((CHUNK, CHUNK + 26)))
            ]
        );
        fs::remove_file(&path).unwrap();
        http.bytes[0] = 0;
        assert!(download_asset(
            &mut http,
            &["good".into()],
            &asset,
            &path,
            &AtomicBool::new(false),
            |_, _| {}
        )
        .is_err());
        assert!(!path.exists());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod branch_tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::io::Cursor;
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    struct BranchTransport {
        manifest: Vec<u8>,
        calls: Vec<String>,
    }
    impl Transport for BranchTransport {
        fn get(&mut self, url: &str, _: Option<(u64, u64)>) -> Result<Response, String> {
            self.calls.push(url.into());
            let bytes = if url.ends_with("/git/ref/heads/refactor%2Frust-baseline") {
                serde_json::to_vec(&serde_json::json!({"ref":"refs/heads/refactor/rust-baseline","object":{"sha":SHA,"type":"commit"}})).unwrap()
            } else if url.ends_with(&format!("rulesets.json?ref={SHA}")) {
                serde_json::to_vec(&serde_json::json!({"path":"rust/data/json/rulesets.json","encoding":"base64","size":self.manifest.len(),"content":STANDARD.encode(&self.manifest)})).unwrap()
            } else {
                return Err("unexpected endpoint".into());
            };
            Ok(Response {
                status: 200,
                content_range: None,
                body: Box::new(Cursor::new(bytes)),
            })
        }
    }
    #[test]
    fn updater_branch_manifest_resolves_exact_commit_and_has_no_executable() {
        let mut http = BranchTransport {
            manifest: include_bytes!("../../../../data/json/rulesets.json").to_vec(),
            calls: vec![],
        };
        let manifest = branch_manifest(
            &mut http,
            "reg-chen/ROItemSearchApp",
            "refactor/rust-baseline",
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(manifest.revision.as_deref(), Some(SHA));
        assert_eq!(http.calls.len(), 2);
        assert!(!manifest
            .assets
            .contains_key(super::super::manifest::APP_EXE));
        for asset in manifest
            .assets
            .values()
            .filter(|a| a.path != super::super::manifest::MANIFEST_PATH)
        {
            let urls = manifest.urls(asset);
            assert_eq!(urls.len(), 1);
            assert!(urls[0].contains(SHA));
        }
    }
}
