use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};
include!("files.rs");

fn main() {
    let bundle = env::var_os("CARGO_FEATURE_BUNDLE").is_some();
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .parent()
        .unwrap()
        .to_owned();
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("../assets/chimekey.ico")
        .set("ProductName", "ChimeKey")
        .set(
            "FileDescription",
            if bundle {
                "ChimeKey Setup"
            } else {
                "ChimeKey Uninstaller"
            },
        )
        .set(
            "OriginalFilename",
            if bundle {
                "ChimeKey-Setup.exe"
            } else {
                "Uninstall.exe"
            },
        );
    for input in [
        "build.rs",
        "files.rs",
        "../assets/chimekey.ico",
        "../scripts/models.json",
    ] {
        println!("cargo:rerun-if-changed={input}");
    }
    let mut output = String::from("pub const ASSETS:&[Asset]=&[\n");
    if bundle {
        let mut index = 100;
        let mut append = |name: &str, source: &str, label: &str, expected: Option<&str>| {
            let path = root.join(source);
            println!("cargo:rerun-if-changed={}", path.display());
            let bytes = fs::read(&path)
                .unwrap_or_else(|_| panic!("Missing {source}. Use scripts/Build.ps1 -Package."));
            let digest = Sha256::digest(&bytes)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>();
            if let Some(expected) = expected {
                assert_eq!(digest, expected, "Model digest mismatch for {name}");
            }
            let file = path
                .to_str()
                .expect("Unicode source path")
                .replace('\\', "/");
            resource.append_rc_content(&format!("\n{index} RCDATA \"{file}\"\n"));
            output += &format!(
                "Asset{{id:{index},name:{name:?},digest:{digest:?},size:{},label:{label:?}}},\n",
                bytes.len()
            );
            index += 1;
        };
        for &(name, source) in BASE {
            append(name, source, "", None);
        }
        println!("cargo:rerun-if-changed=../models");
        let catalogue: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(root.join("scripts/models.json")).unwrap()).unwrap();
        let mut count = 0;
        for pack in catalogue {
            let path = format!("models/{}", pack["file"].as_str().unwrap());
            if !root.join(&path).is_file() {
                assert!(pack["id"] != "silero_vad", "Voice detector missing");
                continue;
            }
            let names = if pack["id"] == "uz" {
                "Uzbek".to_owned()
            } else {
                pack["languages"]
                    .as_object()
                    .unwrap()
                    .values()
                    .map(|v| v.as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if !names.is_empty() {
                count += 1;
            }
            append(&path, &path, &names, Some(pack["sha256"].as_str().unwrap()));
        }
        assert!(
            count > 0,
            "Install at least one speech pack before building setup."
        );
    }
    output += "];\n";
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        output,
    )
    .unwrap();
    resource
        .compile()
        .expect("Windows SDK resource compiler required");
}
