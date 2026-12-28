# Third-party components

ChimeKey's own source uses the MIT license in [LICENSE](LICENSE). This repository includes the Rust inference code and license from [TinyASR at 39021c5](https://github.com/dkaraush/tinyasr/tree/39021c5372df3d311c9968583c60331e03ab097b) under GPL-3.0-or-later. The local copy includes the crate sources, manifest, upstream README and license. Language packs are separate downloads. The upstream [model card](https://huggingface.co/TelegramMessenger/TinyASR#license) describes distribution terms and training data attribution.

ChimeKey binaries that include TinyASR are distributed under GPL-3.0-or-later. The installer and ZIP include the license in `licenses/TinyASR-GPL.txt`. Each [release](https://github.com/Shohruh04/ChimeKey/releases) links to the corresponding tagged source, including the vendored engine, build scripts and model checksums. The original compressed speech packs are in the portable ZIP's `models` folder.

TinyASR credits [ESPnet's YODAS v3](https://huggingface.co/datasets/espnet/yodas3) ([CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)) as its main training dataset. The dataset card lists individual sources. [kotib.ai](https://kotib.ai/) contributed data collection and benchmarking to the Uzbek model.

[Silero VAD](https://github.com/snakers4/silero-vad) provides voice activity detection under the [MIT license](https://github.com/snakers4/silero-vad/blob/master/LICENSE). Versions of the remaining Rust libraries are pinned in [Cargo.lock](https://github.com/Shohruh04/ChimeKey/blob/main/Cargo.lock). Windows fonts and operating-system libraries are used from the local Windows installation.

[GPUI](https://github.com/zed-industries/gpui) and its Windows renderer power the desktop interface. Copyright 2022–2025 Zed Industries, Inc. The uninstaller uses [self-replace](https://crates.io/crates/self-replace) by Armin Ronacher. These components use the [Apache License 2.0](licenses/Apache-2.0.txt).

ChimeKey is an independent project. It is not affiliated with Wispr Flow.
