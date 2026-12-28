//! Only move exact known files. The directory tree is never recursively removed.
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};
use tempfile::{Builder, NamedTempFile};
#[cfg(feature = "bundle")]
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::{
    Foundation::{ERROR_DIR_NOT_EMPTY, ERROR_SHARING_VIOLATION},
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
};

include!("../files.rs");

pub struct Asset {
    #[cfg_attr(not(feature = "bundle"), allow(dead_code))]
    pub id: u16,
    pub name: &'static str,
    pub digest: &'static str,
    pub size: usize,
    pub label: &'static str,
    #[cfg_attr(not(feature = "bundle"), allow(dead_code))]
    pub stored: usize,
    pub url: Option<&'static str>,
}
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

#[cfg(feature = "bundle")]
impl Asset {
    pub fn bytes(&self) -> Result<&'static [u8]> {
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let res = FindResourceW(
                module,
                std::ptr::without_provenance(self.id as usize),
                std::ptr::without_provenance(10),
            );
            ensure!(
                !res.is_null() && SizeofResource(module, res) as usize == self.stored,
                "Setup is incomplete. Get a fresh copy."
            );
            let handle = LoadResource(module, res);
            ensure!(!handle.is_null(), "Could not load the installer payload.");
            let data = LockResource(handle);
            ensure!(!data.is_null(), "Could not read the installer payload.");
            // Read-only RCDATA belongs to the current executable for its lifetime.
            Ok(std::slice::from_raw_parts(data.cast(), self.stored))
        }
    }
}

pub fn allowed(name: &str) -> bool {
    if BASE.iter().any(|(n, _)| *n == name) {
        return true;
    }
    if let Some(version) = name
        .strip_prefix("ChimeKey.")
        .and_then(|s| s.strip_suffix(".bak"))
    {
        return semver::Version::parse(version)
            .is_ok_and(|v| v.pre.is_empty() && v.build.is_empty() && v.to_string() == version);
    }
    static PACKS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    PACKS
        .get_or_init(|| {
            let entries: Vec<serde_json::Value> =
                serde_json::from_str(include_str!("../../scripts/models.json"))
                    .expect("build catalogue");
            entries
                .iter()
                .map(|v| format!("models/{}", v["file"].as_str().unwrap()))
                .collect()
        })
        .iter()
        .any(|n| n == name)
}

pub fn check_path(path: &Path) -> Result<()> {
    let mut components = path.components();
    ensure!(
        matches!(components.next(),Some(Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
            && matches!(components.next(), Some(Component::RootDir)),
        "Choose a local drive."
    );
    for part in components {
        let Component::Normal(name) = part else {
            bail!("The folder path is invalid.")
        };
        let name = name.to_str().context("The folder name is invalid.")?;
        ensure!(
            !name.contains([':', '"', '\0']) && !name.ends_with([' ', '.']),
            "Choose a standard Windows folder."
        );
    }
    for node in path.ancestors() {
        match fs::symlink_metadata(node) {
            Ok(meta) => ensure!(
                meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
                "Linked folders are not supported. Choose a regular folder."
            ),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("Could not inspect the installation folder"),
        }
    }
    Ok(())
}

// Windows can still enumerate a delete-pending file until the last handle
// closes. Only retry the empty-directory operation, never delete entries.
pub fn remove_empty(dir: &Path) -> bool {
    for delay_ms in [0, 10, 20, 40, 80, 160, 320, 640] {
        if delay_ms != 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        match fs::remove_dir(dir) {
            Ok(()) => return true,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return true,
            Err(err)
                if matches!(
                    err.raw_os_error().map(|e| e as u32),
                    Some(ERROR_DIR_NOT_EMPTY | ERROR_SHARING_VIOLATION)
                ) => {}
            Err(_) => return false,
        }
    }
    false
}

pub fn verify(path: &Path, expected: &str) -> Result<bool> {
    check_path(path)?;
    if !path.try_exists()? {
        return Ok(false);
    }
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut chunk = [0; 65536];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect::<String>()
        == expected)
}

pub type OpenPack = fn(&Asset) -> Result<Box<dyn Read>>;

#[cfg(feature = "bundle")]
pub fn open_pack(asset: &Asset) -> Result<Box<dyn Read>> {
    use std::time::Duration;
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    let url = asset.url.context("No download source for this pack.")?;
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(if url.starts_with("https://raw.githubusercontent.com/") {
            0
        } else {
            3
        })
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    let agent: ureq::Agent = config.into();
    let response = agent
        .get(url)
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|_| {
            anyhow::anyhow!("Check your internet connection and try again, or use the offline ZIP.")
        })?;
    ensure!(
        response.status().as_u16() == 200,
        "Speech pack unavailable. Retry or use the offline ZIP."
    );
    Ok(Box::new(response.into_body().into_reader()))
}

#[cfg(not(feature = "bundle"))]
pub fn open_pack(_: &Asset) -> Result<Box<dyn Read>> {
    bail!("The uninstaller cannot download packs.")
}

pub fn stage(
    dir: &Path,
    asset: &Asset,
    open: OpenPack,
    cancel: &impl Fn() -> Result<()>,
    mut progress: impl FnMut(u64),
) -> Result<NamedTempFile> {
    cancel()?;
    let mut src: Box<dyn Read> = if asset.url.is_some() {
        open(asset)?
    } else {
        #[cfg(feature = "bundle")]
        {
            Box::new(flate2::read::ZlibDecoder::new(asset.bytes()?))
        }
        #[cfg(not(feature = "bundle"))]
        {
            bail!("The uninstaller has no application payload.")
        }
    };
    let mut file = Builder::new().prefix(".chimekey-new-").tempfile_in(dir)?;
    let mut written = 0;
    let mut chunk = [0; 64 * 1024];
    loop {
        cancel()?;
        let n = src
            .read(&mut chunk)
            .context("Transfer interrupted. Try again.")?;
        if n == 0 {
            break;
        }
        ensure!(
            n <= asset.size - written,
            "Unexpected file size. Nothing was installed."
        );
        file.write_all(&chunk[..n])?;
        written += n;
        progress(written as u64);
    }
    cancel()?;
    ensure!(written == asset.size, "Incomplete file. Try again.");
    file.as_file().sync_all()?;
    ensure!(
        verify(file.path(), asset.digest)?,
        "File verification failed. Nothing was installed."
    );
    Ok(file)
}

struct Change {
    path: PathBuf,
    backup: Option<PathBuf>,
    placed: bool,
}

#[derive(Default)]
pub struct Changes {
    edits: Vec<Change>,
    dirs: Vec<PathBuf>,
    committed: bool,
}
impl Changes {
    pub fn directory(&mut self, dir: &Path) -> Result<()> {
        check_path(dir)?;
        if !dir.try_exists()? {
            fs::create_dir(dir)
                .context("Cannot create the selected folder. Choose a writable location.")?;
            self.dirs.push(dir.to_owned());
        }
        ensure!(dir.is_dir(), "The selected location is not a folder.");
        Ok(())
    }

    pub fn place(&mut self, path: &Path, staged: Option<NamedTempFile>, owned: bool) -> Result<()> {
        check_path(path)?;
        let backup = if path.try_exists()? {
            ensure!(
                owned && path.is_file(),
                "An unrelated file already exists. Choose a different folder."
            );
            let placeholder = Builder::new()
                .prefix(".chimekey-previous-")
                .tempfile_in(path.parent().unwrap())?;
            let (f, backup) = placeholder.keep()?;
            drop(f);
            if let Err(e) = fs::rename(path, &backup) {
                let _ = fs::remove_file(&backup);
                return Err(e).context("A file is in use. Close ChimeKey and try again.");
            }
            Some(backup)
        } else {
            None
        };
        self.edits.push(Change {
            path: path.to_owned(),
            backup,
            placed: false,
        });
        if let Some(file) = staged {
            file.persist_noclobber(path)
                .context("Cannot install the selected file")?;
            self.edits.last_mut().unwrap().placed = true;
        }
        Ok(())
    }

    pub fn commit(mut self) -> bool {
        self.committed = true;
        let mut clean = true;
        for edit in &self.edits {
            if let Some(backup) = &edit.backup {
                clean &= fs::remove_file(backup).is_ok();
            }
        }
        clean
    }
}
impl Drop for Changes {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for change in self.edits.iter().rev() {
            if change.placed {
                let _ = fs::remove_file(&change.path);
            }
            if let Some(backup) = &change.backup
                && !change.path.exists()
            {
                let _ = fs::rename(backup, &change.path);
            }
        }
        for dir in self.dirs.iter().rev() {
            remove_empty(dir);
        }
    }
}
