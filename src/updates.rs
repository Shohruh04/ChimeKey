//! Stable Windows releases use a fixed GitHub source and a pinned publisher key.
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "https://github.com/Shohruh04/ChimeKey/releases";
const KEY: &str = include_str!("../scripts/release-key.hex");
const LIMIT: u64 = 24 * 1024 * 1024;

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: String,
    sha256: String,
    signature: String,
}

pub(crate) fn hex<const N: usize>(s: &str) -> Result<[u8; N], String> {
    if !s.is_ascii() || s.len() != N * 2 {
        return Err("Invalid release metadata.".into());
    }
    let mut out = [0; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)
            .map_err(|_| "Invalid release metadata.")?;
    }
    Ok(out)
}

impl Release {
    fn verify(&self, key: &str, current: &str) -> Result<bool, String> {
        let version = Version::parse(&self.version).map_err(|_| "Invalid version.")?;
        if !version.pre.is_empty()
            || !version.build.is_empty()
            || self.version != version.to_string()
        {
            return Err("Only stable releases can be installed.".into());
        }
        hex::<32>(&self.sha256)?;
        let payload = format!(
            "ChimeKey/windows-x64/stable\n{}\n{}\n",
            self.version, self.sha256
        );
        let key = VerifyingKey::from_sec1_bytes(&hex::<65>(key.trim())?)
            .map_err(|_| "Invalid publisher key.")?;
        let signature = Signature::from_slice(&hex::<64>(&self.signature)?)
            .map_err(|_| "Invalid release signature.")?;
        key.verify(payload.as_bytes(), &signature)
            .map_err(|_| "Update signature check failed. Nothing was installed.")?;
        Ok(version > Version::parse(current).map_err(|_| "Unknown application version.")?)
    }
    fn check_bytes(&self, bytes: &[u8]) -> Result<(), String> {
        let expected = hex::<32>(&self.sha256)?;
        if bytes.len() as u64 > LIMIT
            || !bytes.starts_with(b"MZ")
            || Sha256::digest(bytes)[..] != expected
        {
            return Err(
                "The download did not match the signed release. Nothing was installed.".into(),
            );
        }
        Ok(())
    }
}

pub enum Status {
    NoRelease,
    Current,
    Available(Release),
    Downloaded(Release, Vec<u8>),
}
pub type Task = Receiver<Result<Status, String>>;

fn fetch(url: &str, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(50)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    let agent: ureq::Agent = config.into();
    let mut result = match agent.get(url).call() {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(_) => {
            return Err("Could not reach GitHub. Check your connection and try again.".into());
        }
    };
    result
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map(Some)
        .map_err(|_| "The download failed or exceeded the size limit.".into())
}

fn request(release: Option<Release>) -> Result<Status, String> {
    if let Some(r) = release {
        if !r.verify(KEY, VERSION)? {
            return Ok(Status::Current);
        }
        let url = format!(
            "{REPO}/download/v{0}/ChimeKey-{0}-windows-x64.exe",
            r.version
        );
        let bytes = fetch(&url, LIMIT)?.ok_or("No Windows download was found for this version.")?;
        r.check_bytes(&bytes)?;
        return Ok(Status::Downloaded(r, bytes));
    }
    let Some(bytes) = fetch(&format!("{REPO}/latest/download/latest.json"), 8192)? else {
        return Ok(Status::NoRelease);
    };
    let r: Release = serde_json::from_slice(&bytes).map_err(|_| "Invalid update information.")?;
    if r.verify(KEY, VERSION)? {
        Ok(Status::Available(r))
    } else {
        Ok(Status::Current)
    }
}

pub fn start(release: Option<Release>) -> Task {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(request(release));
    });
    rx
}

fn setting() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("ChimeKey")
            .join("auto-update.enabled"),
    )
}

pub fn auto_enabled() -> bool {
    setting().is_some_and(|p| p.is_file())
}

pub fn set_auto(enabled: bool) -> std::io::Result<()> {
    let p = setting().ok_or_else(|| std::io::Error::other("Local data folder unavailable"))?;
    if enabled {
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, b"1")?;
    } else if p.is_file() {
        fs::remove_file(p)?;
    }
    Ok(())
}

impl crate::installation::Receipt {
    pub fn record_update(&mut self, previous: &str, next: &str, digest: &str) {
        if let Some(old) = self.files.insert("ChimeKey.exe".into(), digest.into()) {
            self.files.insert(format!("ChimeKey.{previous}.bak"), old);
        }
        self.version = next.into();
    }
}

pub fn install(r: &Release, bytes: &[u8]) -> Result<(), String> {
    if !r.verify(KEY, VERSION)? {
        return Err("Already up to date.".into());
    }
    r.check_bytes(bytes)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    use crate::installation::{ARP, RECEIPT, Receipt};
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
    };
    let installed = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(ARP, KEY_READ | KEY_SET_VALUE)
        .ok()
        .and_then(|key| {
            let data: String = key.get_value(RECEIPT).ok()?;
            let receipt: Receipt = serde_json::from_str(&data).ok()?;
            (receipt.location.join("ChimeKey.exe") == exe).then_some((key, receipt))
        });
    replace(&exe, bytes).map_err(|e| format!("Update failed. Keep the previous copy. {e}"))?;
    if let Some((key, mut receipt)) = installed {
        receipt.record_update(VERSION, &r.version, &r.sha256);
        let json = serde_json::to_string(&receipt).map_err(|e| e.to_string())?;
        key.set_value(RECEIPT, &json)
            .and_then(|_| key.set_value("DisplayVersion", &r.version))
            .map_err(|_| "Update installed. Run Setup to refresh Windows app details.")?;
    }
    Ok(())
}

// The running image can be renamed on Windows. Keep that image as a rollback
// copy until the user has checked the new version. Never launch the download.
fn replace(exe: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let backup = exe.with_extension(format!("{VERSION}.bak"));
    let pending = exe.with_extension(format!("{}.pending", std::process::id()));
    if backup.exists() {
        return Err(std::io::Error::other("Previous backup exists."));
    }
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pending)?;
    let result = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if let Err(err) = result.and_then(|_| fs::rename(exe, &backup)) {
        let _ = fs::remove_file(&pending);
        return Err(err);
    }
    if let Err(err) = fs::rename(&pending, exe) {
        fs::rename(&backup, exe)?;
        let _ = fs::remove_file(&pending);
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{SigningKey, signature::Signer};
    #[test]
    fn reject_modified_or_older_updates() {
        let signer = SigningKey::from_slice(&[42u8; 32]).unwrap();
        let encode = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let key = encode(signer.verifying_key().to_sec1_point(false).as_bytes());
        let data = b"MZtest image";
        let hash = encode(&Sha256::digest(data));
        let msg = format!("ChimeKey/windows-x64/stable\n1.0.0\n{hash}\n");
        let sig: Signature = signer.sign(msg.as_bytes());
        let mut r = Release {
            version: "1.0.0".into(),
            sha256: hash,
            signature: encode(&sig.to_bytes()),
        };
        assert!(r.verify(&key, "0.9.0").unwrap());
        assert!(!r.verify(&key, "1.0.0").unwrap());
        assert!(!r.verify(&key, "2.0.0").unwrap());
        assert!(r.check_bytes(data).is_ok());
        assert!(r.check_bytes(b"MZchanged").is_err());
        r.version = "3.0.0".into();
        assert!(r.verify(&key, "0.9.0").is_err());
    }

    #[test]
    #[ignore = "checks a locally signed release bundle in dist"]
    fn local_bundle() {
        let meta = fs::read("dist/latest.json").unwrap();
        let release: Release = serde_json::from_slice(&meta).unwrap();
        assert!(release.verify(KEY, "0.0.0").unwrap());
        assert!(!release.verify(KEY, VERSION).unwrap());
        let path = format!("dist/ChimeKey-{VERSION}-windows-x64.exe");
        let bytes = fs::read(path).unwrap();
        release.check_bytes(&bytes).unwrap();
        let folder = PathBuf::from(format!("target/mock-update-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let exe = folder.join("chimekey.exe");
        fs::write(&exe, b"previous").unwrap();
        replace(&exe, &bytes).unwrap();
        let backup = exe.with_extension(format!("{VERSION}.bak"));
        assert_eq!(fs::read(&backup).unwrap(), b"previous");
        assert_eq!(fs::read(&exe).unwrap(), bytes);
        fs::remove_file(exe).unwrap();
        fs::remove_file(backup).unwrap();
        // Windows can still report a deleted executable in the directory
        // until the last reader releases its handle.
        for delay in [10, 20, 40, 80, 160, 320, 640] {
            match fs::remove_dir(&folder) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => {
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                }
                Err(e) => panic!("Could not clean up the update test: {e}"),
            }
        }
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    #[ignore = "contacts the public GitHub release endpoint"]
    fn github_check() {
        match request(None).unwrap() {
            Status::Current => println!("Current"),
            Status::Available(r) => println!("New release {}", r.version),
            Status::NoRelease => println!("No published release manifest yet"),
            _ => panic!("unexpected state"),
        }
    }
}
