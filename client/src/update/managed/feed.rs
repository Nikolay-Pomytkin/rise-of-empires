//! A feed is one immutable release on one platform. Check the detached
//! signature over the response bytes before parsing any package names.
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Duration,
};

use ring::{digest, signature};
use serde::Deserialize;
use velopack::{bundle::Manifest, sources::UpdateSource, Error, VelopackAsset, VelopackAssetFeed};

use super::Version;

const RELEASES: &str = "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases";
// A development build can rehearse an entire update offline. Shipped
// binaries have no local source or runtime setting for the feed or key.
#[cfg(debug_assertions)]
const LOCAL: Option<&str> = option_env!("ROE_UPDATE_REHEARSAL_DIR");
const MAX_FEED: u64 = 128 * 1024;
const MAX_PACKAGE: u64 = 2 * 1024 * 1024 * 1024;
pub(super) const ID: &str = "RiseOfEmpires";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Release {
    channel: String,
    pub version: String,
    pub protocol: u16,
    pub delta_from: Option<String>,
    #[serde(rename = "ContentSHA256")]
    content_hash: Option<String>,
    assets: Vec<VelopackAsset>,
}

fn invalid() -> Error {
    Error::InvalidPackage("untrusted update metadata or package".into())
}

fn canonical(text: &str) -> Result<Version, Error> {
    Version::parse(text)
        .filter(|v| v.to_string() == text)
        .ok_or_else(invalid)
}

fn hash_valid(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn http(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .user_agent(concat!("RiseOfEmpires/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

impl Release {
    pub fn fetch(channel: &str, public_key: &str) -> Result<Self, Error> {
        #[cfg(debug_assertions)]
        if let Some(directory) = LOCAL {
            let path = Path::new(directory).join(format!("releases.{channel}.json"));
            let read = |file: &Path, max: u64| -> Result<Vec<u8>, Error> {
                let mut bytes = Vec::new();
                File::open(file)?.take(max + 1).read_to_end(&mut bytes)?;
                if bytes.len() as u64 > max {
                    return Err(invalid());
                }
                Ok(bytes)
            };
            return Self::verify(
                &read(&path, MAX_FEED)?,
                &read(&path.with_extension("json.sig"), 64)?,
                public_key,
                channel,
            );
        }
        let url = format!("{RELEASES}/latest/download/releases.{channel}.json");
        let agent = http(15);
        let read = |url: &str, limit| {
            agent
                .get(url)
                .call()?
                .body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
        };
        let bytes = read(&url, MAX_FEED)?;
        let sig = read(&format!("{url}.sig"), 64)?;
        Self::verify(&bytes, &sig, public_key, channel)
    }

    fn verify(bytes: &[u8], sig: &[u8], public_key: &str, channel: &str) -> Result<Self, Error> {
        let key = hex::decode(public_key).map_err(|_| invalid())?;
        signature::UnparsedPublicKey::new(&signature::ED25519, key)
            .verify(bytes, sig)
            .map_err(|_| invalid())?;
        let feed: Self = serde_json::from_slice(bytes)?;
        feed.validate(channel)?;
        Ok(feed)
    }

    fn validate(&self, channel: &str) -> Result<(), Error> {
        let version = canonical(&self.version)?;
        if self.channel != channel
            || self.protocol == 0
            || self
                .delta_from
                .as_deref()
                .map(canonical)
                .transpose()?
                .is_some_and(|v| v >= version)
            || self.content_hash.as_ref().is_some_and(|h| !hash_valid(h))
        {
            return Err(invalid());
        }
        let mut full = 0;
        let mut delta = 0;
        for asset in &self.assets {
            let kind = match asset.Type.as_str() {
                "Full" => {
                    full += 1;
                    "full"
                }
                "Delta" => {
                    delta += 1;
                    "delta"
                }
                _ => return Err(invalid()),
            };
            if asset.PackageId != ID
                || asset.Version != self.version
                || asset.FileName != format!("{ID}-{version}-{channel}-{kind}.nupkg")
                || !(1..MAX_PACKAGE).contains(&asset.Size)
                || !hash_valid(&asset.SHA256)
            {
                return Err(invalid());
            }
        }
        if full != 1 || delta != usize::from(self.delta_from.is_some()) {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn usable(&self, installed: Version, required: Option<u16>) -> bool {
        canonical(&self.version).is_ok_and(|v| v > installed)
            && required.is_none_or(|protocol| self.protocol == protocol)
    }

    pub fn can_patch(&self, base: &str) -> bool {
        self.content_hash.is_some() && self.delta_from.as_deref() == Some(base)
    }

    /// Velopack can reuse a local file without checking it. A patch may also
    /// repack the exact same files with different ZIP compression and dates.
    pub fn matches(&self, path: &Path, target: &VelopackAsset) -> Result<bool, Error> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size >= MAX_PACKAGE {
            return Ok(false);
        }
        if size == target.Size && hex::encode(hash(&mut file)?).eq_ignore_ascii_case(&target.SHA256)
        {
            return Ok(true);
        }
        if let Some(expected) = &self.content_hash {
            return Ok(content_hash(file)?.eq_ignore_ascii_case(expected));
        }
        Ok(false)
    }
}

fn hash(mut reader: impl Read) -> io::Result<digest::Digest> {
    let mut hasher = digest::Context::new(&digest::SHA256);
    let mut buf = [0; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish())
}

/// Same file ordering and framing as the release signer. Reject duplicate
/// or non-UTF8 names and bound the total expanded data read from disk.
fn content_hash(file: impl Read + io::Seek) -> Result<String, Error> {
    let mut archive = zip::ZipArchive::new(file)?;
    let mut files = std::collections::BTreeMap::new();
    let mut remaining = 2 * MAX_PACKAGE;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| invalid())?
            .to_owned();
        remaining = remaining.checked_sub(entry.size()).ok_or_else(invalid)?;
        if name.contains('\0') || files.contains_key(&name) {
            return Err(invalid());
        }
        let limit = entry.size() + 1;
        let mut limited = (&mut entry).take(limit);
        let value = hash(&mut limited)?;
        if limited.limit() != 1 {
            return Err(invalid());
        }
        files.insert(name, value);
    }
    let mut hasher = digest::Context::new(&digest::SHA256);
    for (name, value) in files {
        hasher.update(name.as_bytes());
        hasher.update(&[0]);
        hasher.update(value.as_ref());
    }
    Ok(hex::encode(hasher.finish()))
}

pub(super) struct Source {
    pub release: Release,
    pub progress: Arc<AtomicU8>,
}

impl UpdateSource for Source {
    fn get_release_feed(
        &self,
        channel: &str,
        _: &Manifest,
        _: &str,
    ) -> Result<VelopackAssetFeed, Error> {
        self.release.validate(channel)?;
        Ok(VelopackAssetFeed {
            Assets: self.release.assets.clone(),
        })
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        path: &Path,
        _: Option<Sender<i16>>,
    ) -> Result<(), Error> {
        let trusted = self
            .release
            .assets
            .iter()
            .find(|a| a.FileName == asset.FileName)
            .ok_or_else(invalid)?;
        #[cfg(debug_assertions)]
        if let Some(directory) = LOCAL {
            let reader = File::open(Path::new(directory).join(&trusted.FileName))?;
            return transfer(reader, File::create(path)?, trusted, &self.progress);
        }
        let url = format!(
            "{RELEASES}/download/v{}/{}",
            self.release.version, trusted.FileName
        );
        let mut response = http(30 * 60).get(url).call()?;
        let reader = response
            .body_mut()
            .with_config()
            .limit(trusted.Size + 1)
            .reader();
        self.progress.store(0, Ordering::Relaxed);
        transfer(reader, File::create(path)?, trusted, &self.progress)
    }
}

fn transfer(
    mut reader: impl Read,
    mut writer: impl Write,
    asset: &VelopackAsset,
    progress: &AtomicU8,
) -> Result<(), Error> {
    let mut buf = [0; 64 * 1024];
    let mut total = 0;
    let mut digest = digest::Context::new(&digest::SHA256);
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > asset.Size {
            return Err(invalid());
        }
        digest.update(&buf[..n]);
        writer.write_all(&buf[..n])?;
        progress.store((100 * total / asset.Size) as u8, Ordering::Relaxed);
    }
    if total != asset.Size || !hex::encode(digest.finish()).eq_ignore_ascii_case(&asset.SHA256) {
        return Err(invalid());
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const FEED: &[u8] =
        include_bytes!("../../../../scripts/fixtures/velopack/releases.win-x64.json");
    const SIG: &[u8] =
        include_bytes!("../../../../scripts/fixtures/velopack/releases.win-x64.json.sig");
    const KEY: &str = include_str!("../../../../scripts/fixtures/velopack/public-key.hex");
    const CHANNEL: &str = "win-x64";

    fn fixture() -> Release {
        Release::verify(FEED, SIG, KEY.trim(), CHANNEL).unwrap()
    }

    #[test]
    fn opens_the_publishers_fixture_only_with_the_correct_key_signature_and_channel() {
        let mut modified = FEED.to_vec();
        modified.push(b'\n');
        assert!(Release::verify(&modified, SIG, KEY.trim(), CHANNEL).is_err());
        assert!(Release::verify(FEED, &SIG[1..], KEY.trim(), CHANNEL).is_err());
        assert!(Release::verify(FEED, SIG, &"00".repeat(32), CHANNEL).is_err());
        assert!(Release::verify(FEED, SIG, KEY.trim(), "linux-x64").is_err());
        assert_eq!(fixture().protocol, 59);
    }

    #[test]
    fn require_a_newer_version_and_the_servers_exact_protocol() {
        let release = fixture();
        let old = Version::parse("1.0.0").unwrap();
        assert!(release.usable(old, None));
        assert!(release.usable(old, Some(59)));
        assert!(!release.usable(old, Some(58)));
        assert!(!release.usable(old, Some(60)));
        assert!(!release.usable(Version::parse("1.1.0").unwrap(), Some(59)));
        assert!(!release.usable(Version::parse("1.2.0").unwrap(), None));
    }

    #[test]
    fn reject_ambiguous_packages_and_noncanonical_paths() {
        let mut release = fixture();
        release.assets.push(release.assets[0].clone());
        assert!(release.validate(CHANNEL).is_err());
        for name in [
            "../sibling",
            "https://example.org",
            "RiseOfEmpires-1.1.0-linux-x64-full.nupkg",
        ] {
            let mut release = fixture();
            release.assets[0].FileName = name.into();
            assert!(release.validate(CHANNEL).is_err());
        }
        let mut release = fixture();
        release.assets[0].Size = MAX_PACKAGE;
        assert!(release.validate(CHANNEL).is_err());
        let mut release = fixture();
        release.delta_from = Some("1.2.0".into());
        assert!(release.validate(CHANNEL).is_err());
    }

    #[test]
    fn verify_package_bytes_and_length_while_streaming() {
        let release = fixture();
        let asset = &release.assets[0];
        let progress = AtomicU8::new(0);
        let mut output = Vec::new();
        transfer(&b"full"[..], &mut output, asset, &progress).unwrap();
        assert_eq!(&output, b"full");
        assert_eq!(progress.load(Ordering::Relaxed), 100);
        for bytes in ["ful", "fill", "full!"] {
            assert!(transfer(bytes.as_bytes(), io::sink(), asset, &progress).is_err());
        }
    }

    #[test]
    fn patches_need_an_exact_base_and_the_publishers_content_digest() {
        let mut feed = fixture();
        assert!(!feed.can_patch("1.0.0"));
        // Expected digest computed with the Python signing format. Write the
        // files in reverse order, with an explicit directory.
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        archive.add_directory("lib/", options).unwrap();
        archive.start_file("lib/asset", options).unwrap();
        archive.write_all(b"changed").unwrap();
        archive.start_file("game", options).unwrap();
        archive.write_all(b"game bytes").unwrap();
        let digest = content_hash(archive.finish().unwrap()).unwrap();
        assert_eq!(
            digest,
            "d8c6dcf44187418125ff809ebc54649ddea8efa48b996c7642213ec08040c411"
        );
        feed.content_hash = Some(digest);
        assert!(feed.can_patch("1.0.0"));
        assert!(!feed.can_patch("0.9.0"));
    }

    #[test]
    fn velopack_stages_recovers_and_revalidates_before_restart() {
        use super::super::{Offer, Stage};
        use std::fs;
        use velopack::{locator::VelopackLocatorConfig, sources::FileSource, UpdateManager};
        // A fake install exercises the real SDK's cache and check_for_updates
        // without a socket, a running game, or a real installer.
        let mut suffix = [0; 16];
        getrandom::fill(&mut suffix).unwrap();
        let dir = std::env::temp_dir().join(format!("Rise update {}", hex::encode(suffix)));
        fs::create_dir(&dir).unwrap();
        let cache = dir.join("packages");
        fs::create_dir(&cache).unwrap();
        let config = VelopackLocatorConfig {
            RootAppDir: dir.clone(),
            UpdateExePath: dir.join("stub"),
            PackagesDir: cache.clone(),
            ManifestPath: dir.join("sq.version"),
            CurrentBinaryDir: dir.clone(),
            IsPortable: true,
        };
        fs::write(&config.UpdateExePath, b"").unwrap();
        fs::write(&config.ManifestPath,
            "<package><metadata><id>RiseOfEmpires</id><version>1.0.0</version><mainExe>game.exe</mainExe><channel>win-x64</channel></metadata></package>").unwrap();
        fs::write(dir.join("releases.win-x64.json"), FEED).unwrap();
        let name = &fixture().assets[0].FileName;
        fs::write(dir.join(name), b"full").unwrap();
        fs::write(cache.join(name), b"stale").unwrap();
        let inspect = || {
            let manager =
                UpdateManager::new(FileSource::new(&dir), None, Some(config.clone())).unwrap();
            Offer::inspect(manager, cache.clone(), fixture()).unwrap()
        };
        let Stage::Available(offer) = inspect() else {
            panic!("accepted corrupt cache")
        };
        assert!(offer.info.DeltasToTarget.is_empty());
        assert!(matches!(offer.download().unwrap(), Stage::Ready(_)));
        let Stage::Ready(offer) = inspect() else {
            panic!("lost staged package on relaunch")
        };
        #[cfg(unix)]
        {
            offer.verify().unwrap();
            assert_restart_handoff(&config, &offer);
        }
        fs::write(cache.join(name), b"evil").unwrap();
        assert!(offer.verify().is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    // Capture the SDK's actual command line, including paths with spaces. Never
    // launch the game or install a package in this test.
    #[cfg(unix)]
    fn assert_restart_handoff(
        config: &velopack::locator::VelopackLocatorConfig,
        offer: &super::super::Offer,
    ) {
        use std::{
            fs,
            os::unix::fs::PermissionsExt,
            time::{Duration, Instant},
        };

        fs::write(
            &config.UpdateExePath,
            br#"#!/bin/sh
printf '%s\n' "$@" > "$0.part" && mv "$0.part" "$0.args"
"#,
        )
        .unwrap();
        fs::set_permissions(&config.UpdateExePath, fs::Permissions::from_mode(0o700)).unwrap();
        offer.restart().unwrap();
        let args = config.UpdateExePath.with_extension("args");
        let start = Instant::now();
        while !args.exists() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let args = fs::read_to_string(args).unwrap();
        let args: Vec<_> = args.lines().collect();
        assert_eq!(args.first(), Some(&"apply"));
        assert!(!args.contains(&"--norestart"));
        for (key, value) in [
            ("--package", offer.path.to_str().unwrap()),
            ("--waitPid", &std::process::id().to_string()),
            ("--root", config.RootAppDir.to_str().unwrap()),
            ("--packageDir", config.PackagesDir.to_str().unwrap()),
        ] {
            assert!(args.windows(2).any(|pair| pair == [key, value]), "{key}");
        }
    }
}
