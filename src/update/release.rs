use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::str::FromStr;

const LATEST: &str = "https://api.github.com/repos/bartolomeooo/not-a-mic/releases/latest";
const DOWNLOADS: &str = "https://github.com/bartolomeooo/not-a-mic/releases/download/";

pub const ARCHIVE: &str = if cfg!(target_os = "macos") {
    "not-a-mic-macos-universal.zip"
} else if cfg!(target_os = "windows") {
    "not-a-mic-windows-x86_64.zip"
} else {
    "not-a-mic-linux-x86_64.tar.gz"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl FromStr for Version {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let parts: Vec<u32> =
            text.trim_start_matches('v').split('.').map(str::parse).collect::<Result<_, _>>()?;
        let [major, minor, patch] = parts[..] else { anyhow::bail!("bad version {text}") };
        Ok(Self(major, minor, patch))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    url: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

pub fn newer() -> Result<Option<Release>> {
    let answer = curl().args(["--max-time", "30", LATEST]).output()?;
    ensure!(answer.status.success(), "cannot reach GitHub");
    let release = parse(&answer.stdout, ARCHIVE)?;
    Ok((release.version > env!("CARGO_PKG_VERSION").parse()?).then_some(release))
}

impl Release {
    pub fn download(&self, file: &Path) -> Result<()> {
        let status = curl().arg("--output").arg(file).arg(&self.url).status()?;
        ensure!(status.success(), "the download failed");
        self.verify(&std::fs::read(file)?)
    }

    fn verify(&self, bytes: &[u8]) -> Result<()> {
        let actual: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        ensure!(actual == self.sha256, "the downloaded file is damaged");
        Ok(())
    }
}

fn parse(json: &[u8], archive: &str) -> Result<Release> {
    let answer: Answer = serde_json::from_slice(json)?;
    let asset = answer.assets.into_iter().find(|a| a.name == archive);
    let asset = asset.with_context(|| format!("the release has no {archive}"))?;
    let digest = asset.digest.context("the release has no checksum")?;
    let sha256 = digest.strip_prefix("sha256:").context("unknown checksum type")?;
    ensure!(asset.browser_download_url.starts_with(DOWNLOADS), "unexpected download address");
    Ok(Release {
        version: answer.tag_name.parse()?,
        url: asset.browser_download_url,
        sha256: sha256.to_owned(),
    })
}

fn curl() -> Command {
    let mut command = super::install::system_command("curl");
    command.args(["--fail", "--silent", "--location", "--proto", "=https", "--retry", "2"]);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"a.zip","browser_download_url":"{url}","digest":{digest}}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let version = |text: &str| text.parse::<Version>().unwrap();
        assert!(version("v0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(version("v1.2.3").to_string(), "1.2.3");
        for bad in ["", "1.2", "1.2.3.4", "1.2.x", "1.2.3-beta"] {
            assert!(bad.parse::<Version>().is_err(), "{bad}");
        }
    }

    #[test]
    fn only_complete_releases_are_accepted() {
        let url = format!("{DOWNLOADS}v1.0.0/a.zip");
        let good = answer("v1.0.0", &url, r#""sha256:ab""#);
        assert_eq!(parse(&good, "a.zip").unwrap().sha256, "ab");
        assert!(parse(&good, "b.zip").is_err());
        assert!(parse(&answer("v1.0.0", &url, "null"), "a.zip").is_err());
        assert!(parse(&answer("v1.0.0", &url, r#""md5:ab""#), "a.zip").is_err());
        let elsewhere = answer("v1.0.0", "https://example.com/a.zip", r#""sha256:ab""#);
        assert!(parse(&elsewhere, "a.zip").is_err());
    }

    #[test]
    fn a_changed_file_is_refused() {
        let release = Release {
            version: Version(1, 0, 0),
            url: String::new(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(release.verify(b"abc").is_ok());
        assert!(release.verify(b"abd").is_err());
    }
}
