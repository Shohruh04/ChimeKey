use crate::{
    files::{self, ASSETS, Changes},
    installation::{ARP, RECEIPT, Receipt},
    platform,
};
use anyhow::{Context, Result, ensure};
use semver::Version;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_CREATED_NEW_KEY},
    types::ToRegValue,
};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Clone)]
pub struct Locations {
    pub default: PathBuf,
    legacy: PathBuf,
    links: [PathBuf; 2],
    preference: PathBuf,
    #[cfg(test)]
    hive: Option<PathBuf>,
    arp: String,
    run: String,
}

fn optional<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn command(root: &Path) -> String {
    format!("\"{}\" --background", root.join("ChimeKey.exe").display())
}

impl Locations {
    pub fn current() -> Result<Self> {
        let [local, menu, desktop, program_files] = platform::folders()?;
        Ok(Self {
            default: program_files.join("ChimeKey"),
            legacy: local.join(r"Programs\ChimeKey"),
            links: [menu.join("ChimeKey.lnk"), desktop.join("ChimeKey.lnk")],
            preference: local.join(r"ChimeKey\auto-update.enabled"),
            #[cfg(test)]
            hive: None,
            arp: ARP.into(),
            run: RUN.into(),
        })
    }

    fn registry(&self) -> io::Result<RegKey> {
        #[cfg(test)]
        if let Some(path) = &self.hive {
            return RegKey::load_app_key(path, false);
        }
        Ok(RegKey::predef(HKEY_CURRENT_USER))
    }

    pub fn read(&self) -> Result<Option<Receipt>> {
        let Some(key) = optional(self.registry()?.open_subkey(&self.arp))? else {
            return Ok(None);
        };
        let data: String = key
            .get_value(RECEIPT)
            .context("The existing ChimeKey registration is incomplete.")?;
        let value: Receipt = serde_json::from_str(&data)?;
        let folder: String = key.get_value("InstallLocation")?;
        ensure!(
            Path::new(&folder) == value.location
                && value.location.file_name().is_some_and(|n| n == "ChimeKey")
                && value.files.contains_key("ChimeKey.exe")
                && value.files.contains_key("Uninstall.exe")
                && value.files.keys().all(|n| files::allowed(n)),
            "Unexpected installation record. No changes made."
        );
        files::check_path(&value.location)?;
        Ok(Some(value))
    }

    fn startup(&self) -> Result<Option<String>> {
        match optional(self.registry()?.open_subkey(&self.run))? {
            Some(key) => Ok(optional(key.get_value("ChimeKey"))?),
            None => Ok(None),
        }
    }
}

#[derive(Clone)]
pub struct Plan {
    pub paths: Locations,
    pub root: PathBuf,
    pub previous: Option<Receipt>,
    pub portable: bool,
    pub remove: bool,
    pub packs: BTreeSet<String>,
    pub links: [bool; 2],
    pub startup: bool,
    pub reset: bool,
}

pub enum Progress {
    Step(u32, &'static str),
    Download(u32, &'static str, u64, usize),
    Done(Result<bool, String>),
}

impl Plan {
    pub fn new(paths: Locations, remove: bool) -> Result<Self> {
        let mut previous = paths.read()?;
        let mut portable = false;
        if !remove && previous.is_none() && paths.legacy.join("ChimeKey.exe").is_file() {
            let files: BTreeMap<String, String> =
                serde_json::from_str(include_str!("../preview-0.1.0.json"))?;
            if files::verify(&paths.legacy.join("ChimeKey.exe"), &files["ChimeKey.exe"])? {
                previous = Some(Receipt {
                    location: paths.legacy.clone(),
                    version: "0.1.0".into(),
                    files,
                    shortcuts: [true, false],
                });
                portable = true;
            }
        }
        let root = previous
            .as_ref()
            .map_or_else(|| paths.default.clone(), |p| p.location.clone());
        if remove {
            let receipt = previous
                .as_ref()
                .context("No installation is registered for this Windows account.")?;
            if !cfg!(test) {
                let exe = std::env::current_exe()?;
                ensure!(
                    exe == root.join("Uninstall.exe")
                        && files::verify(&exe, &receipt.files["Uninstall.exe"])?,
                    "Open the registered uninstaller from Windows Settings."
                );
            }
        } else if let Some(existing) = &previous {
            ensure!(
                Version::parse(&existing.version)? <= Version::parse(VERSION)?,
                "A newer version is already installed. Use a newer setup file."
            );
        }
        let links = previous.as_ref().map_or([true, false], |p| p.shortcuts);
        let startup = paths.startup()?.as_deref() == Some(&command(&root));
        let mut packs = BTreeSet::new();
        for asset in ASSETS.iter().filter(|a| !a.label.is_empty()) {
            if previous
                .as_ref()
                .is_some_and(|p| p.files.contains_key(asset.name))
            {
                packs.insert(asset.name.into());
            }
        }
        if packs.is_empty() {
            // Start with one shared English/Russian pack. A repair keeps the user's selection.
            if let Some(asset) = ASSETS
                .iter()
                .find(|a| a.name == "models/en-ru-uk.tzf.gz")
                .or_else(|| ASSETS.iter().find(|a| !a.label.is_empty()))
            {
                packs.insert(asset.name.to_owned());
            }
        }
        Ok(Self {
            paths,
            root,
            previous,
            portable,
            remove,
            packs,
            links,
            startup,
            reset: false,
        })
    }

    pub fn size(&self) -> u64 {
        ASSETS
            .iter()
            .filter(|a| a.label.is_empty() || self.packs.contains(a.name))
            .map(|a| a.size as u64)
            .sum()
    }

    fn installed_pack(&self, asset: &files::Asset) -> bool {
        asset.url.is_some()
            && self
                .previous
                .as_ref()
                .and_then(|old| old.files.get(asset.name))
                .is_some_and(|digest| digest == asset.digest)
    }

    // The estimate is for the selection screen. A repair rechecks the actual bytes.
    pub fn download_size(&self) -> u64 {
        ASSETS
            .iter()
            .filter(|a| a.url.is_some() && self.packs.contains(a.name))
            .filter(|a| !(self.installed_pack(a) && self.root.join(a.name).is_file()))
            .map(|a| a.size as u64)
            .sum()
    }

    fn validate(&self) -> Result<()> {
        let root = &self.root;
        files::check_path(root)?;
        ensure!(
            root.file_name().is_some_and(|n| n == "ChimeKey")
                && command(root).encode_utf16().count() < 260
                && root.as_os_str().len() < 212,
            "Choose a shorter location for the ChimeKey folder."
        );
        if !self.remove {
            ensure!(
                ASSETS
                    .iter()
                    .any(|a| !a.label.is_empty() && self.packs.contains(a.name)),
                "Choose a speech pack."
            );
            if self.previous.is_none() && root.try_exists()? {
                ensure!(
                    root.is_dir() && fs::read_dir(root)?.next().is_none(),
                    "The ChimeKey folder is in use. Choose an empty folder."
                );
            }
            let parent = root
                .ancestors()
                .find(|p| p.is_dir())
                .context("Select an available drive.")?;
            platform::free_space(parent, self.size())?;
        }
        let current = self.paths.read()?;
        if let Some(prev) = &self.previous {
            ensure!(root == &prev.location, "Installation folder changed.");
        }
        ensure!(
            if self.portable {
                current.is_none()
            } else {
                current == self.previous
            },
            "Installation changed. Close and reopen setup."
        );
        Ok(())
    }

    // Only touch the startup value owned by this installation. Publish Installed
    // apps last, and restore previous values if a Windows write fails.
    fn publish(&self, receipt: &Receipt) -> Result<()> {
        let registry = self.paths.registry()?;
        let cmd = command(&self.root);
        let saved = self.paths.startup()?;
        let enable = !self.remove && self.startup;
        ensure!(
            !enable || saved.as_ref().is_none_or(|s| s == &cmd),
            "Another installation owns Start with Windows. Turn it off there first."
        );
        let toggle = if enable && saved.is_none() {
            let (key, _) = registry.create_subkey_with_flags(&self.paths.run, KEY_SET_VALUE)?;
            key.set_value("ChimeKey", &cmd)?;
            Some(key)
        } else if !enable && saved.as_ref() == Some(&cmd) {
            let key = registry.open_subkey_with_flags(&self.paths.run, KEY_SET_VALUE)?;
            key.delete_value("ChimeKey")?;
            Some(key)
        } else {
            None
        };
        if let Err(err) = self.register(&registry, receipt) {
            if let Some(key) = toggle {
                if enable {
                    key.delete_value("ChimeKey")?;
                } else {
                    key.set_value("ChimeKey", &cmd)?;
                }
            }
            return Err(err);
        }
        Ok(())
    }

    fn register(&self, registry: &RegKey, receipt: &Receipt) -> Result<()> {
        let expected = self.previous.as_ref().filter(|_| !self.portable);
        ensure!(
            self.paths.read()?.as_ref() == expected,
            "Installation changed. Reopen setup."
        );
        if self.remove {
            registry.delete_subkey(&self.paths.arp)?;
            return Ok(());
        }
        let exe = self.root.join("ChimeKey.exe");
        let uninstall = self.root.join("Uninstall.exe");
        let icon = format!("\"{}\",0", exe.display());
        let uninstall_cmd = format!("\"{}\"", uninstall.display());
        let location = self.root.to_string_lossy().into_owned();
        let size = self.size().div_ceil(1024) as u32;
        let data = serde_json::to_string(receipt)?;
        let values = [
            ("DisplayName", "ChimeKey".to_reg_value()),
            ("DisplayVersion", VERSION.to_reg_value()),
            ("Publisher", "ChimeKey".to_reg_value()),
            (
                "URLInfoAbout",
                "https://github.com/Shohruh04/ChimeKey".to_reg_value(),
            ),
            ("DisplayIcon", icon.to_reg_value()),
            ("InstallLocation", location.to_reg_value()),
            ("UninstallString", uninstall_cmd.to_reg_value()),
            ("NoModify", 1u32.to_reg_value()),
            ("NoRepair", 1u32.to_reg_value()),
            ("EstimatedSize", size.to_reg_value()),
            (RECEIPT, data.to_reg_value()),
        ];
        let flags = KEY_QUERY_VALUE | KEY_SET_VALUE;
        let fresh = expected.is_none();
        let key = if fresh {
            let (key, created) = registry.create_subkey_with_flags(&self.paths.arp, flags)?;
            ensure!(
                created == REG_CREATED_NEW_KEY,
                "An installation already exists."
            );
            key
        } else {
            registry.open_subkey_with_flags(&self.paths.arp, flags)?
        };
        let mut old = Vec::new();
        for (name, value) in values {
            let write = optional(key.get_raw_value(name)).and_then(|before| {
                key.set_raw_value(name, &value)?;
                old.push((name, before));
                Ok(())
            });
            if let Err(error) = write {
                if fresh {
                    drop(key);
                    registry.delete_subkey(&self.paths.arp)?;
                } else {
                    for (name, before) in old.into_iter().rev() {
                        match before {
                            Some(value) => key.set_raw_value(name, &value)?,
                            None => key.delete_value(name)?,
                        }
                    }
                }
                return Err(error.into());
            }
        }
        Ok(())
    }

    fn links(&self, changes: &mut Changes) -> Result<()> {
        let exe = self.root.join("ChimeKey.exe");
        for (i, dest) in self.paths.links.iter().enumerate() {
            let wanted = !self.remove && self.links[i];
            if !wanted && !self.previous.as_ref().is_some_and(|p| p.shortcuts[i]) {
                continue;
            }
            files::check_path(dest)?;
            let present = dest.try_exists()?;
            let ours = present && platform::points_to(dest, &exe).unwrap_or(false);
            if wanted {
                ensure!(
                    !present || ours,
                    "An unrelated ChimeKey shortcut exists. Uncheck that shortcut to continue."
                );
                if !ours {
                    let file = tempfile::Builder::new()
                        .prefix(".chimekey-")
                        .suffix(".lnk")
                        .tempfile_in(dest.parent().unwrap())?
                        .into_temp_path();
                    platform::shortcut(&file, &exe).context("Windows could not save the link")?;
                    let link = fs::File::open(&file)?;
                    changes.place(
                        dest,
                        Some(tempfile::NamedTempFile::from_parts(link, file)),
                        false,
                    )?;
                }
            } else if ours {
                changes.place(dest, None, true)?;
            }
        }
        Ok(())
    }

    pub fn run(&self, tx: &Sender<Progress>, cancel: &Arc<AtomicBool>) -> Result<bool> {
        self.run_with(tx, cancel, files::open_pack)
    }

    fn run_with(
        &self,
        tx: &Sender<Progress>,
        cancel: &Arc<AtomicBool>,
        open: files::OpenPack,
    ) -> Result<bool> {
        let _com = platform::Apartment::new()?;
        let progress = |value, label| {
            let _ = tx.send(Progress::Step(value, label));
        };
        let check = || -> Result<()> {
            ensure!(
                !cancel.load(Ordering::Acquire),
                "Cancelled. Your files have not changed."
            );
            Ok(())
        };
        progress(4, "Checking the installation");
        self.validate()?;
        check()?;
        let root = &self.root;
        let exe = root.join("ChimeKey.exe");
        let mut changes = Changes::default();
        let mut staged = Vec::new();
        let mut receipt = Receipt {
            location: root.clone(),
            version: VERSION.into(),
            files: BTreeMap::new(),
            shortcuts: self.links,
        };
        let mut clean = true;
        if !self.remove {
            for asset in ASSETS
                .iter()
                .filter(|a| a.label.is_empty() || self.packs.contains(a.name))
            {
                receipt.files.insert(asset.name.into(), asset.digest.into());
            }
        }
        let mut owned = BTreeSet::new();
        let mut remove = Vec::new();
        if let Some(old) = &self.previous {
            for (i, (name, digest)) in old.files.iter().enumerate() {
                check()?;
                let end = if self.remove { 76 } else { 18 };
                progress(
                    8 + ((end - 8) * i as u32 / old.files.len() as u32),
                    "Checking installed files",
                );
                ensure!(files::allowed(name), "Unexpected file entry.");
                let path = root.join(name);
                if files::verify(&path, digest)? {
                    owned.insert(name.as_str());
                    if !self.remove
                        && !ASSETS.iter().any(|a| a.name == name)
                        && name.starts_with("models/")
                    {
                        // Keep extra packs from a previous, larger offline installer.
                        receipt.files.insert(name.clone(), digest.clone());
                    }
                    if !receipt.files.contains_key(name)
                        && !(self.remove && name == "Uninstall.exe" && !cfg!(test))
                    {
                        remove.push(path);
                    }
                } else if path.try_exists()? {
                    ensure!(
                        !receipt.files.contains_key(name),
                        "An installed file was changed. Move it to a safe location before repairing."
                    );
                    clean = false;
                }
            }
        }
        if !self.remove {
            changes.directory(root.parent().unwrap())?;
            changes.directory(root)?;
            let total = self.size();
            let mut bytes = 0;
            for asset in ASSETS
                .iter()
                .filter(|a| a.label.is_empty() || self.packs.contains(a.name))
            {
                check()?;
                if self.installed_pack(asset) && owned.contains(asset.name) {
                    // Already verified against both the receipt and the pinned digest.
                    bytes += asset.size as u64;
                    continue;
                }
                let mut last = (0, 0);
                let mut update = |done: u64| {
                    let value = 18 + ((bytes + done) * 57 / total) as u32;
                    let marker = (value, done / (512 * 1024));
                    if marker != last || done == asset.size as u64 {
                        if asset.url.is_some() {
                            let _ =
                                tx.send(Progress::Download(value, asset.label, done, asset.size));
                        } else {
                            progress(value, "Unpacking application files");
                        }
                        last = marker;
                    }
                };
                update(0);
                let new = files::stage(root, asset, open, &check, update).with_context(|| {
                    format!(
                        "Could not prepare {}",
                        if asset.label.is_empty() {
                            asset.name
                        } else {
                            asset.label
                        }
                    )
                })?;
                staged.push((asset.name, new));
                bytes += asset.size as u64;
            }
        }
        for (name, _) in &staged {
            let dest = root.join(name);
            files::check_path(&dest)?;
            ensure!(
                !dest.try_exists()? || owned.contains(name),
                "A file with this name already exists. Your files were left in place."
            );
        }
        check()?;
        progress(77, "Closing the idle tray app");
        if !cfg!(test) {
            platform::quit_idle(&exe)?;
        }
        // From here on, finish or undo the staged changes even if Cancel is requested.
        progress(81, "Updating application files");
        for (name, file) in staged {
            let path = root.join(name);
            changes.directory(path.parent().unwrap())?;
            changes.place(&path, Some(file), owned.contains(name))?;
        }
        for dest in remove {
            changes.place(&dest, None, true)?;
        }
        progress(90, "Updating Windows shortcuts");
        self.links(&mut changes)
            .context("Could not update shortcuts")?;
        if self.remove && self.reset {
            let preference = &self.paths.preference;
            files::check_path(preference)?;
            if preference.is_file()
                && fs::metadata(preference)?.len() == 1
                && fs::read(preference)? == b"1"
            {
                changes.place(preference, None, true)?;
            }
        }
        progress(97, "Registering Windows preferences");
        self.publish(&receipt)
            .context("Could not update Windows settings for this account.")?;
        clean &= changes.commit();
        if self.remove {
            if !cfg!(test) {
                let temp = std::env::temp_dir();
                let result = if temp.components().next() == root.components().next() {
                    self_replace::self_delete_outside_path(root)
                } else {
                    self_replace::self_delete()
                };
                result.context("Windows could not remove Uninstall.exe. Close this window and remove the remaining file manually.")?;
            }
            for name in ["models", "assets", "docs", "licenses", ""] {
                clean &= files::remove_empty(&root.join(name));
            }
            if self.reset
                && let Some(dir) = self.paths.preference.parent()
            {
                // Empty only. In particular, never recurse into the publisher's Signing folder.
                files::remove_empty(dir);
            }
        }
        progress(100, "Complete");
        Ok(clean)
    }
}

#[cfg(test)]
mod tests;
