//! Trust GitHub HTTPS, not filenames, release notes or arbitrary URLs from a
//! release. The protected publish job independently records the digest it
//! verified. A release-only edit cannot replace both a package and its sums.
use color_eyre::eyre::{Result, WrapErr, ensure, eyre};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

const API: &str = "https://api.github.com/repos/misty-step/cantrip";
const REPO: &str = "https://github.com/misty-step/cantrip";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: String,
}

#[derive(Deserialize)]
struct Provenance {
    version: String,
    commit: String,
    source: String,
    build: String,
}

#[derive(Deserialize)]
struct Run {
    path: String,
    head_branch: String,
    head_sha: String,
    event: String,
    conclusion: Option<String>,
}

#[derive(Deserialize)]
struct Jobs {
    jobs: Vec<Job>,
}
#[derive(Deserialize)]
struct Job {
    name: String,
    conclusion: Option<String>,
}

pub(super) struct Package {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

fn version(text: &str) -> Result<(u32, u32)> {
    let bad = || eyre!("Expected a stable Cantrip 0.Y.Z version");
    let (minor, patch) = text
        .strip_prefix("0.")
        .and_then(|s| s.split_once('.'))
        .ok_or_else(bad)?;
    let v = (minor.parse::<u32>()?, patch.parse::<u32>()?);
    ensure!(v.0 >= 2 && text == format!("0.{}.{}", v.0, v.1), bad());
    Ok(v)
}

fn get(url: &str) -> Result<Vec<u8>> {
    let mut response = crate::net::agent(url, |c| {
        c.https_only(true)
            .timeout_global(Some(Duration::from_secs(30)))
    })
    .get(url)
    .header("User-Agent", "Cantrip-Updater")
    .call()
    .map_err(|error| eyre!("{}", crate::net::unreachable(url, &error)))?;
    ensure!(response.status() == 200, "Unexpected release response");
    Ok(response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()?)
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Release {
    fn asset(&self, name: &str) -> Result<(&Asset, &str)> {
        let mut matches = self.assets.iter().filter(|a| a.name == name);
        let asset = matches
            .next()
            .ok_or_else(|| eyre!("Missing release asset: {name}"))?;
        ensure!(
            matches.next().is_none() && (1..=512 << 20).contains(&asset.size),
            "Invalid or duplicate release asset: {name}"
        );
        let digest = asset
            .digest
            .strip_prefix("sha256:")
            .filter(|h| {
                h.len() == 64
                    && h.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .ok_or_else(|| eyre!("Invalid release SHA-256: {name}"))?;
        Ok((asset, digest))
    }

    fn url(&self, name: &str) -> String {
        format!("{REPO}/releases/download/{}/{name}", self.tag_name)
    }

    fn manifest(&self, sums: &[u8]) -> Result<Package> {
        let tag = &self.tag_name;
        let v = tag
            .strip_prefix('v')
            .ok_or_else(|| eyre!("Expected a version tag"))?;
        version(v)?;
        let mac = format!("cantrip-{tag}-aarch64-apple-darwin.zip");
        let linux = format!("cantrip-{tag}-x86_64-unknown-linux-gnu.tar.gz");
        let digest = self.asset("SHA256SUMS")?.1;
        ensure!(hash(sums) == digest, "SHA256SUMS digest mismatch");
        let mut expected = String::new();
        for name in ["INSTALL.md", &mac, &linux, "provenance.json"] {
            let sha = self.asset(name)?.1;
            expected.push_str(&format!("{sha}  {name}\n"));
        }
        ensure!(
            sums == expected.as_bytes(),
            "SHA256SUMS does not match the complete release"
        );
        let name = if cfg!(target_os = "macos") {
            mac
        } else {
            linux
        };
        let (asset, sha) = self.asset(&name)?;
        Ok(Package {
            version: v.to_owned(),
            url: self.url(&name),
            size: asset.size,
            sha256: sha.to_owned(),
        })
    }
}

fn verify_run(run: Run, jobs: Jobs, commit: &str, digest: &str) -> Result<()> {
    ensure!(
        run.path == ".github/workflows/release.yml"
            && run.head_branch == "master"
            && run.head_sha == commit
            && matches!(run.event.as_str(), "push" | "workflow_dispatch")
            && run.conclusion.as_deref() == Some("success"),
        "Not a successful Cantrip master release"
    );
    let receipt = format!("Publish verified SHA256SUMS {digest}");
    ensure!(
        jobs.jobs
            .iter()
            .any(|j| j.name == receipt && j.conclusion.as_deref() == Some("success")),
        "Missing protected publication receipt for SHA256SUMS"
    );
    Ok(())
}

pub(super) fn latest() -> Result<Option<Package>> {
    let release: Release = serde_json::from_slice(&get(&format!("{API}/releases/latest"))?)?;
    ensure!(
        !release.draft && !release.prerelease,
        "Unpublished or prerelease update"
    );
    let v = release
        .tag_name
        .strip_prefix('v')
        .ok_or_else(|| eyre!("Expected Cantrip release tag"))?;
    if version(v)? <= version(crate::VERSION)? {
        return Ok(None);
    }
    let package = release.manifest(&get(&release.url("SHA256SUMS"))?)?;
    let proof = get(&release.url("provenance.json"))?;
    ensure!(
        hash(&proof) == release.asset("provenance.json")?.1,
        "Provenance SHA-256 mismatch"
    );
    let proof: Provenance = serde_json::from_slice(&proof)?;
    ensure!(
        proof.version == v
            && proof.source == REPO
            && proof.commit.len() == 40
            && proof.commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid Cantrip release provenance"
    );
    let id = proof
        .build
        .strip_prefix(&format!("{REPO}/actions/runs/"))
        .ok_or_else(|| eyre!("Invalid release workflow"))?
        .parse::<u64>()?;
    let run_url = format!("{API}/actions/runs/{id}");
    verify_run(
        serde_json::from_slice(&get(&run_url)?)?,
        serde_json::from_slice(&get(&format!("{run_url}/jobs"))?)?,
        &proof.commit,
        release.asset("SHA256SUMS")?.1,
    )
    .wrap_err("Cantrip release verification failed")?;
    Ok(Some(package))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_numeric_versions_only() {
        assert!(version("0.3.10").unwrap() > version("0.3.9").unwrap());
        for v in [
            "0.3.0-beta",
            "3.9.4",
            "0.2.01",
            "0.1.15",
            "0.+2.1",
            "0.3.2/other",
        ] {
            assert!(version(v).is_err());
        }
    }
    #[test]
    fn strict_manifest_and_independent_receipt() {
        let mut r = Release {
            tag_name: "v0.3.1".into(),
            draft: false,
            prerelease: false,
            assets: Vec::new(),
        };
        let mut sums = String::new();
        for name in [
            "INSTALL.md",
            "cantrip-v0.3.1-aarch64-apple-darwin.zip",
            "cantrip-v0.3.1-x86_64-unknown-linux-gnu.tar.gz",
            "provenance.json",
        ] {
            let sha = hash(name.as_bytes());
            sums.push_str(&format!("{sha}  {name}\n"));
            r.assets.push(Asset {
                name: name.into(),
                digest: format!("sha256:{sha}"),
                size: 1,
            });
        }
        let digest = hash(sums.as_bytes());
        r.assets.push(Asset {
            name: "SHA256SUMS".into(),
            digest: format!("sha256:{digest}"),
            size: sums.len() as u64,
        });
        assert!(r.manifest(sums.as_bytes()).is_ok());
        assert!(r.manifest(b"tampered").is_err());
        for invalid in [
            sums.repeat(2),
            sums.replace("INSTALL.md", "../evil"),
            sums.lines().next().unwrap().to_string(),
        ] {
            r.assets.last_mut().unwrap().digest = format!("sha256:{}", hash(invalid.as_bytes()));
            assert!(r.manifest(invalid.as_bytes()).is_err());
        }
        let check = |branch: &str, receipt: &str| {
            verify_run(
                Run {
                    path: ".github/workflows/release.yml".into(),
                    head_branch: branch.into(),
                    head_sha: "head".into(),
                    event: "push".into(),
                    conclusion: Some("success".into()),
                },
                Jobs {
                    jobs: vec![Job {
                        name: format!("Publish verified SHA256SUMS {receipt}"),
                        conclusion: Some("success".into()),
                    }],
                },
                "head",
                &digest,
            )
        };
        assert!(check("master", "different").is_err());
        assert!(check("other", &digest).is_err());
        check("master", &digest).unwrap();
    }
}
