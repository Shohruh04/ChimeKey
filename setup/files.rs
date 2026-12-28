// The uninstaller never reads a path from a remote package.
pub const BASE: &[(&str, &str)] = &[
    ("ChimeKey.exe", "target/setup/ChimeKey.exe"),
    ("Uninstall.exe", "target/setup/Uninstall.exe"),
    ("assets/chimekey.svg", "assets/chimekey.svg"),
    ("docs/chimekey.png", "docs/chimekey.png"),
    ("docs/setup.png", "docs/setup.png"),
    ("docs/uninstall.png", "docs/uninstall.png"),
    ("README.md", "README.md"),
    ("PLAN.md", "PLAN.md"),
    ("THIRD_PARTY.md", "THIRD_PARTY.md"),
    ("LICENSE", "LICENSE"),
    ("licenses/TinyASR-GPL.txt", "vendor/tinyasr/LICENSE"),
    ("licenses/Silero-VAD-MIT.txt", "licenses/Silero-VAD-MIT.txt"),
    ("licenses/Apache-2.0.txt", "licenses/Apache-2.0.txt"),
];
