# ChimeKey · Product and engineering plan

**Voice typing and meeting notes for a global audience.** ChimeKey starts on Windows 11 x64 with an English interface, selectable speech languages, and a local Rust engine. A user should be able to finish a first dictation or capture a call without an account. ChimeKey is a working name pending brand clearance.

This document describes the target product. [README](README.md) describes the runnable build. Items below stay open until they pass the stated checks. The reference is the public Wispr Flow feature set reviewed on 2026-12-28. The design, implementation, wording and branding are independent.

## Product decisions

- **Two equal entry points.** Hold a key to dictate into another app, or start a meeting with a visible capture indicator. Offer a local scratchpad for text that needs review. Never submit a message, send an invitation, or run a shell command as part of insertion.
- **Global by design.** Separate UI locale, speech language, writing system and formatting preferences. English is the fallback UI. Let users choose language packs, region, time and punctuation conventions. Use Unicode paths, native font fallback, RTL layout tests, IME tests and accessible names. Include Latin, Cyrillic, CJK, Arabic and Indic fixtures in release testing.
- **Keep the base install small.** Ship a native executable and one selected speech pack. Download or import other packs on demand. Larger local language, speaker and translation models live outside the base package. Sync, teams and provider connectors are optional. Local capture and recognition remain available offline.
- **Scope of parity.** Match user outcomes. The vendor's proprietary speech model, benchmarks, compliance status and service agreements do not transfer to this application. Validate each claim independently. Keep a dated inventory of public additions with every release.

## Two primary journeys

**Dictation.** Select a language, choose an editable target, hold a shortcut, speak, release. Indicate listening without stealing focus. Show interim words in the overlay. Flush final words exactly once. Verify target identity, modifiers and password state before inserting Unicode. If insertion is unsafe or unsupported, retain a reviewable draft. Allow hands-free toggling, cancellation and manual copy. Never silently retry a partial insert. Exercise elevated apps, focus changes inside the same window, IMEs, terminals, editors, browsers, remote desktops, email and chat separately.

**Meetings.** Select microphone, computer audio or both. Show exactly what is captured and request consent before starting. App-specific capture should be preferred when available. Device-wide loopback can include notifications and unrelated tabs. Muting in a meeting app does not mute a separate microphone capture. Offer an independent mute, pause, resume, elapsed time, bookmarks and a visible stop control. Order finalized segments by a shared clock. Keep overlapping turns. Label source tracks honestly until speaker attribution is verified. A meeting link bot is unnecessary for calls attended on the device.

## Feature inventory and delivery gates

Each row is part of the target. Letters describe dependencies, not paid tiers. A row is complete only when a user can repeat the scenario on a supported build.

| ID | Capability and acceptance scenario | Delivery gate |
|---|---|---|
| D1 | Press-to-talk, hands-free, cancel, configurable keyboard and mouse shortcuts, conflict detection, microphone picker and level test. Recover from unplug, sleep or access denial. | A–B |
| D2 | Type in supported apps including Outlook, IDEs, chat, address bars, notification replies, terminals and remote sessions. Preserve focus and clipboard. Test a 20-minute dictation. | B |
| D3 | Dock, move, hide and snooze the listening bar. Tray commands, guided first run, accessibility, notifications and hotkey help work without a mouse. | B |
| D4 | Manual and learned dictionary, correction suggestions, personal and shared snippets, bulk import/export, shortcuts for emails and links. Undo an incorrect expansion. | B, E |
| D5 | Smart punctuation, casing, paragraphs, numbers, lists, filler cleanup, spoken corrections and backtracking. Provide literal and adjustable cleanup modes with original text recovery. | B–C |
| D6 | App-specific style and tone, code identifiers, optional context from the active field, voice profile and quiet speech. Test accents, low volume, background noise and app exclusions. | C |
| D7 | Voice commands over a selection, drafting, rewriting, translation, saved transforms and custom prompts. Preview edits and support undo. | C |
| D8 | Detect a language, switch across segments, test mixed-language sentences, support 100+ languages through a second backend if required. Publish language-specific quality and latency. | C–D |
| D9 | Searchable local history, retry and restore, editable scratchpad, folders, usage statistics, estimated time saved and private mode. Verify deletion and disabled persistence. | B–C |
| M1 | Calls, in-person meetings and voice memos. Live transcript, independent sources, pause, resume, local capture without network, manual bookmarks and export. | A–B |
| M2 | Per-app loopback, echo handling, speaker changes, attendee-name matching and manual correction. Retain transcript times through pauses and overlapping speech. | B–C |
| M3 | Meeting hub, full-text search, editable notes during a call, simultaneous dictation, summaries, decisions, owners, deadlines and follow-up drafts with evidence links. | B–C |
| M4 | Ask about a live call, past meetings or shared notes. Link answers to permitted source segments and say when evidence is missing. | C–E |
| M5 | Google and Outlook calendar sync, reminders, one-click join and capture, consecutive and unscheduled call detection, explicit auto-start preferences and disclosure controls. | D |
| M6 | Import Granola and Otter exports with source, date, transcript and notes. Prevent duplicates. Export TXT, Markdown, SRT, VTT and portable structured data. | B–D |
| M7 | Share and revoke notes, edit permissions, enforce transcript retention, organization policies and blocked meeting domains. Test access after revocation. | D–E |
| X1 | Connect Gmail, Slack and Notion. Support MCP for permitted meeting queries from Claude, ChatGPT and other clients. Offer a scoped meetings API. Confirm external sends separately. | D–E |
| X2 | Account recovery, opt-in device sync, offline conflict handling, data export, deletion, storage and training preferences. Never sync a local-only entry. | D |
| X3 | Shared workspace, dictionary and snippets, teams, departments, invitation policies, member roles, domain management, admin dashboards, usage and meeting insights. | E |
| X4 | Managed updates, MDM, SSO/SAML, SCIM, audit logs, app/domain blocks, organization retention, consent and data-sharing policies. Verify tenant isolation. | E |
| X5 | Plan limits, trials, subscriptions, seats, departmental billing, invoices, support and onboarding. Legal and audit work for enterprise contracts and certifications has separate owners. | E |
| X6 | Share the Rust core with macOS and Linux desktop adapters. Deliver mobile dictation, keyboard/shortcuts, meeting capture and background recovery within iOS and Android restrictions. | F |

## Implementation sequence

1. **A · Windows proof.** Pin the Rust and TinyASR builds, verify model blobs, load installed languages, recognize a known fixture, then run the native shell with microphone and system audio paths. Compare a dual-stream result against two isolated fixtures. Do not access live devices during automated tests.
2. **B · Daily-driver beta.** Finish safe insertion and the tray overlay, device choice, hotkey preferences, local encrypted history, personal vocabulary, snippets, basic formatting and export. Support independent meeting controls. Gate on a 60-minute call, 50 short dictations and device-failure recovery.
3. **C · Intelligence.** Add a replaceable inference provider for language ID, cleanup, style, voice commands, diarization, summaries and grounded Q&A. Compare a small local model with an optional remote provider using the same consented evaluation set. Keep every transformation reversible.
4. **D · Global integrations.** Add calendar permissions, call detection, cross-device sync, sharing, import, MCP and connectors. Ship locale packs independently. Qualify added languages per backend. Test disconnected operation, token revocation, deletion and conflict recovery.
5. **E · Teams and enterprise.** Build an isolated Rust service with tenant-scoped data and permissions, then organization controls, billing and deployment management. Gate on access reviews, retention tests and an external security assessment.
6. **F · More platforms.** Split reusable speech, text and session logic from the Windows adapter. Build native OS capture, accessibility, shortcut, insertion and distribution adapters. Publish a capability matrix per platform.

## Technical design

- **Native shell.** The main window, dictation indicator, installer and uninstaller use Rust and GPUI with DirectX 11. Windows owns the notification icon, system menus, global shortcut and vocabulary input method. Keep platform-specific resource management out of the speech engine. Validate frame pacing, reduced motion, DPI transitions and graphics compatibility on Windows hardware.
- **Tray and startup.** Use one native notification icon with a per-user Start with Windows preference. A background launch must leave capture off. Test Explorer restart, opt-out, shortcut conflicts, cancellation, sign-in and clean exit separately.
- **Compute.** The current Rust TinyASR implementation uses CPU SIMD and two inference threads. Keep the default functional on PCs without a dedicated GPU. Before offering optional GPU acceleration, compare a compatible GPU implementation against this baseline on the same recordings. Measure cold launch, time to first partial, release-to-text latency, accuracy, memory, power and two simultaneous audio streams. Require offline CPU fallback on unsupported hardware and on driver errors.
- **Capture.** WASAPI shared mode with a streaming Rust resampler to 16 kHz mono float. Keep microphone and output independent. Use bounded queues, report discontinuities and track device clocks. Avoid full-meeting audio buffers. Use [process loopback](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/) for app scoping. [Endpoint loopback](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording) requires its own clear disclosure.
- **Recognition.** Share one loaded model across sessions in the same language. Keep one decoder per source. Replace partial text, append committed words, drain both sources and finalize once. Preserve punctuation, join flags and word times. Handle stale completion events by session identity. [TinyASR](https://github.com/dkaraush/tinyasr/blob/39021c5372df3d311c9968583c60331e03ab097b/src/lib.rs) expects a single language per session. Detect before starting or restart at segment boundaries. Language identification alone does not provide mixed-language recognition.
- **Language coverage.** The [model catalogue](https://huggingface.co/TelegramMessenger/TinyASR) advertises 75 languages and script variants in 38 packs. Do not count dialects as new languages to reach 100+. Evaluate another engine for uncovered languages. Pinned packs are about 30–38 MiB compressed plus about 1.85 MiB for shared VAD. Track download size, installed size and peak memory separately.
- **Safety.** No recording on launch. No raw media retention by default. No transcript, audio or window text in diagnostics. Make recording and microphone state visible. Locking the desktop stops capture. For saved history use OS-protected local data and explicit plaintext export. Define deletion and key recovery before cloud sync.
- **Licensing.** The [upstream licence](https://huggingface.co/TelegramMessenger/TinyASR#license) covers library and model distribution under GPL-3.0-or-later. Resolve source delivery, attribution and compatible distribution before publishing. Obtain alternative rights or change dependencies before a closed-source release.

## Release scorecard

| Measure | Target to validate | Evidence |
|---|---|---|
| Native executable and one-pack ZIP | ≤ 8 MiB executable, ≤ 50 MiB ZIP | Release build size and archive listing |
| Idle | < 1% CPU, microphone closed, < 30 MiB private memory after unload | Five-minute trace |
| Active | < 150 MiB dictation, < 220 MiB dual-source, one pack | Peak private bytes with a named test machine |
| Warm dictation | p95 ≤ 700 ms from release to inserted text | 50 trials. Report cold load separately. |
| Live meeting | p95 ≤ 2 seconds to first partial, zero dropped chunks, ≤ 250 ms clock drift | 60-minute two-source fixture and real headset call |
| Accuracy | WER or CER per language, vocabulary recall, correction and overlap errors | Same consented clips per build, with and without custom phrases |
| Reliability | No unexpected insert, duplicate final text, capture after stop or accidental network transfer | Focus changes, lock, denied permission, silence, crash and offline QA |

### Small features worth testing first

- **Mark this moment.** Save a timestamped decision or question with one keystroke. Works without a language model.
- **Technical spelling.** Let users add project words, acronyms and identifiers to a local phrase list. Measure recognition before and after.
- **Travel kit.** Export a verified language pack for installation on a disconnected PC without moving any recordings.

### Public references

[Dictation](https://wisprflow.ai/) · [Workflow and command documentation](https://docs.wisprflow.ai/collections/7303194563-using_wispr_flow) · [Notetaker](https://wisprflow.ai/notetaker) · [Meeting documentation](https://docs.wisprflow.ai/collections/8559995472-wispr_notetaker) · [Plan comparison](https://wisprflow.ai/pricing) · [Privacy features](https://docs.wisprflow.ai/collections/8370538680-privacy_security_data) · [Rust for Windows](https://github.com/microsoft/windows-rs)
