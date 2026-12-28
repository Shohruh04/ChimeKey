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
        // The setup is self-contained except for the optional language models.
        // Only a model's pinned source, byte count and digest enter the binary.
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        let mut index = 100;
        let mut append = |name: &str,
                          source: &str,
                          label: &str,
                          pack: Option<&serde_json::Value>| {
            let path = root.join(source);
            println!("cargo:rerun-if-changed={}", path.display());
            let bytes = fs::read(&path)
                .unwrap_or_else(|_| panic!("Missing {source}. Use scripts/Build.ps1 -Package."));
            let digest = Sha256::digest(&bytes)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>();
            if let Some(pack) = pack {
                assert_eq!(
                    digest,
                    pack["sha256"].as_str().unwrap(),
                    "Model digest mismatch for {name}"
                );
            }
            let (stored, url) = if label.is_empty() {
                use flate2::{Compression, write::ZlibEncoder};
                use std::io::Write;
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
                encoder.write_all(&bytes).unwrap();
                let compressed = encoder.finish().unwrap();
                let payload = out.join(format!("setup-{index}.zlib"));
                fs::write(&payload, &compressed).unwrap();
                let file = payload
                    .to_str()
                    .expect("Unicode source path")
                    .replace('\\', "/");
                resource.append_rc_content(&format!("\n{index} RCDATA \"{file}\"\n"));
                (compressed.len(), None)
            } else {
                let url = pack.unwrap()["url"].as_str().unwrap();
                assert!(
                    url.starts_with("https://raw.githubusercontent.com/dkaraush/tinyasr/")
                        || url.starts_with(
                            "https://huggingface.co/TelegramMessenger/TinyASR/resolve/"
                        )
                );
                assert!(
                    url.ends_with(name) && !bytes.is_empty() && bytes.len() <= 64 * 1024 * 1024
                );
                (0, Some(url.to_owned()))
            };
            output += &format!(
                "Asset{{id:{index},name:{name:?},digest:{digest:?},size:{},label:{label:?},stored:{stored},url:{url:?}}},\n",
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
            append(&path, &path, &names, Some(&pack));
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
