# Third-party components

ChimeKey's own source uses the MIT license in [LICENSE](LICENSE). This repository includes the Rust inference code and license from [TinyASR at 39021c5](https://github.com/dkaraush/tinyasr/tree/39021c5372df3d311c9968583c60331e03ab097b) under GPL-3.0-or-later. The local copy includes the crate sources, manifest, upstream README and license. Language packs are separate downloads. The upstream [model card](https://huggingface.co/TelegramMessenger/TinyASR#license) describes distribution terms and training data attribution.

A combined build with TinyASR must be distributed under compatible GPL terms, with the corresponding source and required notices. See the [TinyASR license](https://github.com/Shohruh04/ChimeKey/blob/main/vendor/tinyasr/LICENSE). The Windows preview ZIP includes this license in `licenses/TinyASR-GPL.txt`. No commercial exception is assumed.

[Silero VAD](https://github.com/snakers4/silero-vad) provides voice activity detection under the [MIT license](https://github.com/snakers4/silero-vad/blob/master/LICENSE). Versions of the remaining Rust libraries are pinned in [Cargo.lock](https://github.com/Shohruh04/ChimeKey/blob/main/Cargo.lock). Windows fonts and operating-system libraries are used from the local Windows installation.

ChimeKey is an independent project. It is not affiliated with Wispr Flow.
