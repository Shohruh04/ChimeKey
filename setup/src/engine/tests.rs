use super::*;

#[test]
fn allow_only_product_filenames() {
    assert!(files::allowed("models/en-ru-uk.tzf.gz"));
    assert!(files::allowed("ChimeKey.0.1.0.bak"));
    for name in [
        "../account.txt",
        "ChimeKey.1.0.0.bak:stream",
        "models/../../secrets",
        "ChimeKey.x.bak",
        "Uninstall.exe/../draft",
        "C:\\private.txt",
        "Signing/publisher.dpapi",
    ] {
        assert!(!files::allowed(name), "{name}");
    }
    assert!(files::check_path(Path::new(r"\\server\share\ChimeKey")).is_err());
    assert!(files::check_path(Path::new(r"C:\Temp\..\ChimeKey")).is_err());
}

#[test]
fn rollback_file_edits() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("ChimeKey.exe");
    fs::write(&path, b"prior").unwrap();
    {
        let mut edits = Changes::default();
        let file = tempfile::NamedTempFile::new_in(folder.path()).unwrap();
        fs::write(file.path(), b"replacement").unwrap();
        edits.place(&path, Some(file), true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
    }
    assert_eq!(fs::read(&path).unwrap(), b"prior");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[cfg(feature = "bundle")]
mod lifecycle {
    use super::*;
    use std::{io::Read, os::windows::fs::OpenOptionsExt, sync::mpsc::channel};
    fn isolated() -> Result<(tempfile::TempDir, RegKey, Locations)> {
        let dir = tempfile::Builder::new().prefix("CK setup Å-").tempdir()?;
        let base = dir.path();
        // An application hive keeps all registry writes in the temporary folder.
        let hive = base.join("registry.dat");
        let keys = RegKey::load_app_key(&hive, false).context("Create temporary registry")?;
        let paths = Locations {
            default: base.join("ChimeKey"),
            legacy: base.join("legacy/ChimeKey"),
            links: [base.join("Start.lnk"), base.join("Desktop.lnk")],
            preference: base.join("prefs/auto-update.enabled"),
            hive: Some(hive),
            arp: ARP.into(),
            run: RUN.into(),
        };
        Ok((dir, keys, paths))
    }
    fn fixture(asset: &files::Asset) -> Result<Box<dyn io::Read>> {
        Ok(Box::new(fs::File::open(Path::new("..").join(asset.name))?))
    }

    fn run(plan: &Plan) -> Result<bool> {
        let (tx, _rx) = channel();
        plan.run_with(&tx, &Arc::new(AtomicBool::new(false)), fixture)
    }

    #[test]
    fn interrupted_or_corrupt_download_does_not_commit() -> Result<()> {
        let (_dir, _keys, paths) = isolated()?;
        let plan = Plan::new(paths.clone(), false)?;
        let (tx, _rx) = channel();
        let flag = Arc::new(AtomicBool::new(false));
        for open in [
            (|_| anyhow::bail!("offline")) as files::OpenPack,
            |_| Ok(Box::new(io::empty())),
            |a| Ok(Box::new(io::repeat(0).take(a.size as u64 + 1))),
            |a| Ok(Box::new(io::repeat(0).take(a.size as u64))),
        ] {
            assert!(plan.run_with(&tx, &flag, open).is_err());
            assert!(!plan.root.exists());
            assert!(paths.read()?.is_none() && paths.startup()?.is_none());
        }
        Ok(())
    }

    #[test]
    fn only_selected_packs_download_and_verified_packs_are_reused() -> Result<()> {
        let (_dir, _keys, paths) = isolated()?;
        let mut plan = Plan::new(paths.clone(), false)?;
        let available: Vec<_> = ASSETS.iter().filter(|a| a.url.is_some()).collect();
        assert!(!available.is_empty());
        assert_eq!(plan.packs.len(), 1);
        for a in &available {
            assert_eq!(a.stored, 0);
            assert!(a.bytes().is_err());
        }
        let chosen = available.last().unwrap();
        plan.packs = [chosen.name.to_owned()].into_iter().collect();
        assert_eq!(plan.download_size(), chosen.size as u64);
        run(&plan)?;
        for asset in &available {
            assert_eq!(
                plan.root.join(asset.name).exists(),
                asset.name == chosen.name
            );
        }
        let repair = Plan::new(paths.clone(), false)?;
        assert_eq!(repair.download_size(), 0);
        assert_eq!(repair.packs, plan.packs);
        let (tx, _rx) = channel();
        let flag = Arc::new(AtomicBool::new(false));
        repair.run_with(&tx, &flag, |_| panic!("repair must work offline"))?;
        if available.len() > 1 {
            let mut change = Plan::new(paths.clone(), false)?;
            change.packs.insert(available[0].name.to_owned());
            assert_eq!(change.download_size(), available[0].size as u64);
            assert!(
                change
                    .run_with(&tx, &flag, |_| anyhow::bail!("offline"))
                    .is_err()
            );
            assert_eq!(paths.read()?, change.previous);
            assert!(files::verify(&plan.root.join(chosen.name), chosen.digest)?);
            assert!(!plan.root.join(available[0].name).exists());
        }
        fs::remove_file(plan.root.join(chosen.name))?;
        assert_eq!(repair.download_size(), chosen.size as u64);
        run(&repair)?;
        assert!(files::verify(&plan.root.join(chosen.name), chosen.digest)?);
        run(&Plan::new(paths, true)?)?;
        Ok(())
    }

    #[test]
    #[ignore = "downloads real speech packs and verifies each in a temporary directory"]
    fn live_pack_downloads() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut count = 0;
        for asset in ASSETS.iter().filter(|a| a.url.is_some()) {
            let file = files::stage(dir.path(), asset, files::open_pack, &|| Ok(()), |_| {})?;
            assert_eq!(file.as_file().metadata()?.len(), asset.size as u64);
            println!("Verified {} ({} bytes)", asset.label, asset.size);
            count += 1;
        }
        assert!(count > 0);
        Ok(())
    }

    #[test]
    fn install_repair_change_and_uninstall() -> Result<()> {
        let _apartment = platform::Apartment::new()?;
        let (_dir, _keys, paths) = isolated()?;
        let mut plan = Plan::new(paths.clone(), false)?;
        assert_eq!(plan.packs.len(), 1);
        plan.startup = true;
        plan.links = [true, true];
        let exe = plan.root.join("ChimeKey.exe");
        assert!(run(&plan)?);
        let receipt = paths.read()?.unwrap();
        assert!(files::verify(&exe, &receipt.files["ChimeKey.exe"])?);
        for link in &paths.links {
            assert!(platform::points_to(link, &exe)?);
        }
        let key = paths.registry()?.open_subkey(&paths.arp)?;
        assert_eq!(
            key.get_value::<String, _>("UninstallString")?,
            format!("\"{}\"", plan.root.join("Uninstall.exe").display())
        );
        assert_eq!(key.get_value::<String, _>("DisplayVersion")?, VERSION);
        drop(key);
        assert_eq!(paths.startup()?, Some(command(&plan.root)));
        let mut repair = Plan::new(paths.clone(), false)?;
        repair.links[1] = false;
        repair.startup = false;
        for a in ASSETS.iter().filter(|a| !a.label.is_empty()) {
            repair.packs.insert(a.name.to_owned());
        }
        fs::remove_file(plan.root.join("README.md"))?;
        assert!(run(&repair)?);
        assert!(plan.root.join("README.md").is_file());
        assert!(!paths.links[1].exists());
        assert!(paths.startup()?.is_none());
        for a in ASSETS {
            assert!(plan.root.join(a.name).is_file());
        }
        let remove = Plan::new(paths.clone(), true)?;
        let locked = fs::OpenOptions::new().read(true).share_mode(1).open(&exe)?;
        assert!(run(&remove).is_err());
        assert_eq!(paths.read()?, remove.previous);
        drop(locked);
        assert!(run(&remove)?);
        assert!(!plan.root.exists());
        assert!(paths.read()?.is_none());
        assert!(paths.links.iter().all(|path| !path.exists()));
        Ok(())
    }
    #[test]
    fn failure_and_foreign_data_are_safe() -> Result<()> {
        let (_dir, _keys, paths) = isolated()?;
        let mut plan = Plan::new(paths.clone(), false)?;
        let (tx, _rx) = channel();
        assert!(plan.run(&tx, &Arc::new(AtomicBool::new(true))).is_err());
        assert!(!plan.root.exists());
        fs::write(&paths.links[1], b"unrelated file")?;
        plan.links = [true, true];
        plan.startup = true;
        assert!(run(&plan).is_err());
        assert!(!plan.root.exists());
        assert!(!paths.links[0].exists());
        assert!(paths.read()?.is_none() && paths.startup()?.is_none());
        plan.links[1] = false;
        run(&plan)?;
        let custom = plan.root.join("Notes.txt");
        fs::write(&custom, b"my notes")?;
        let settings = paths.preference.parent().unwrap();
        fs::create_dir_all(settings.join("Signing"))?;
        let guard = settings.join("Signing/guard");
        fs::write(&guard, b"keep")?;
        fs::write(&paths.preference, b"1")?;
        let run_key = paths
            .registry()?
            .open_subkey_with_flags(&paths.run, KEY_SET_VALUE)?;
        run_key.set_value("ChimeKey", &"unrelated")?;
        let mut remove = Plan::new(paths.clone(), true)?;
        remove.reset = true;
        assert!(!run(&remove)?);
        assert_eq!(fs::read(custom)?, b"my notes");
        assert_eq!(fs::read(&paths.links[1])?, b"unrelated file");
        assert_eq!(fs::read(guard)?, b"keep");
        assert!(!paths.preference.exists());
        assert_eq!(paths.startup()?.as_deref(), Some("unrelated"));
        assert!(paths.read()?.is_none());
        Ok(())
    }
}
