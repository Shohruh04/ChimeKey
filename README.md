<p align="center"><img src="assets/chimekey.svg" width="132" alt="ChimeKey"></p>

# ChimeKey

**Turn your voice into text on Windows.** Dictate a message, draft an email or take notes during a call. ChimeKey processes speech offline on your CPU with [TinyASR](https://github.com/dkaraush/tinyasr). The dark [GPUI](https://gpui.rs/) interface uses DirectX 11. You don't need an account or CUDA.

> **Windows preview** · Windows 11 x64 · The first public download hasn't been published yet. Check [Releases](https://github.com/Shohruh04/ChimeKey/releases) for future builds.

![ChimeKey on Windows with the Dictation and Meeting tabs, language menu, keyboard shortcut, Start dictation button and transcript area](docs/chimekey.png)

**Try one sentence.** Open a blank text box, hold <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Space</kbd>, wait for the listening indicator and say “The meeting starts tomorrow at nine in the morning.” Release <kbd>Space</kbd> and review the draft.

## Install on Windows

1. Open **ChimeKey-Setup.exe** from your local build. Setup installs for your Windows account and includes the offline speech packs. The default local build has no Windows publisher signature.
2. Pick a writable folder and select **Choose…** to change languages. Keep at least one speech pack selected.
3. Choose your shortcuts and whether to **Start with Windows**. Select **Install**, then **Open ChimeKey**.

![ChimeKey Setup with a folder picker, offline languages and three optional Windows shortcuts and startup controls](docs/setup.png)

**Already using ChimeKey?** Save your draft and select **Quit ChimeKey** from the tray. Reopen Setup to update, restore missing files or change speech packs. Setup recognizes the original 0.1.0 preview in its default folder. If your files differ, keep a copy and use an empty folder.

**To remove ChimeKey**, go to **Windows Settings → Apps → Installed apps → ChimeKey → Uninstall**. Review the [removal screen](docs/uninstall.png) and choose whether to clear your auto-update preference. Saved transcripts, edited files and unrelated files stay in place.

**Portable ZIP** users can extract the entire archive and open **ChimeKey.exe** next to the **models** folder. To remove that copy, turn off **Start with Windows**, quit from the tray and remove its extracted files.

## Keep ChimeKey a click away

- **Open the window** by clicking the mint keyboard icon near the clock. Windows may put it under the **^** arrow. Close the idle window with **×** to keep your shortcut available.
- **Right-click the icon** to start dictation, start a meeting, pause, change language, copy the last transcript or open settings. During recording, closing the window finishes the current transcript first.
- **Start with Windows** launches ChimeKey in the tray when you sign in. Recording stays off. Use the tray menu or the gear to turn startup on or off. Choose **Quit ChimeKey** to exit completely.

## Choose how you want to write

| | Dictation | Meeting |
|---|---|---|
| What it captures | Your microphone | Audio playing on your PC, with an optional microphone |
| What you get | Text you can insert, copy or save | A transcript with timestamps and source labels |
| Best for | Messages, documents and quick thoughts | Calls, interviews and lectures |

### Dictate into a text field

1. Open ChimeKey, choose **Dictation** and select the language you speak.
2. Click a text box in another app. Hold **Ctrl + Alt + Space** and wait for the listening indicator.
3. Speak, then release **Space**. Review the text before sending your message.

If ChimeKey can't verify the text box, your draft stays in the app. Use **Copy** to paste it yourself. You can also click **Start dictation** in ChimeKey and **Stop** when you finish. Press **Esc** during recording to cancel.

### Take notes during a call

1. Join the call as usual and ask everyone for permission to transcribe it.
2. Choose **Meeting**. Turn on **Include my mic** to capture your voice too. Click **Start meeting** and confirm.
3. Use **Pause** and **Resume** as needed. Click **Stop** to finish. **Copy** the transcript or **Save** it as a plain text file.

**System** includes everything playing through the default output, including other apps and notifications. **Mic** includes sound from your microphone, even if you mute yourself in the call app. These labels identify audio sources. They don't identify individual speakers. Headphones help prevent echoes.

### Transcribe a recording

Choose the spoken language, select **Import WAV** and open a mono or stereo WAV file (PCM or 32-bit float, up to four hours). The transcript appears in ChimeKey. Import keeps the microphone off and leaves the original file untouched.

### If the microphone won't open

ChimeKey checks microphone access when you start dictation or include your mic in a meeting. It requests permission when Windows offers a prompt. For desktop apps, Windows may require you to open **Mic privacy** and turn on **Microphone access** and **Let desktop apps access your microphone**. Start again when you're ready. ChimeKey never changes these settings for you.

If you see **0x80070057**, Windows couldn't open the audio stream. Select **Sound settings**, choose your input and test it in Windows. For a meeting, check your default output too. If the device works there, review [Windows microphone access](https://support.microsoft.com/en-gb/windows/privacy/turn-on-app-permissions-for-your-microphone-in-windows) and ask your administrator to check your security software's audio recording rules for **ChimeKey.exe**. Keep protection on. Return to ChimeKey and select **Try again**. **Import WAV** works independently of live audio.

To check a specific copy of ChimeKey, open PowerShell in the folder containing that **ChimeKey.exe** and run this command. Different copies can have different permissions.

```powershell
.\ChimeKey.exe --check-audio 2>&1 | Out-String
```

The check opens the default microphone and computer audio separately. It never starts a stream, reads sound or saves a recording. **Ready** means Windows accepted the connection. An error tells you which source failed. The exit code is 0 for both ready, 1 for microphone failure, 2 for computer audio failure, 3 for both, or 4 if Windows audio initialization could not begin.

## Languages and vocabulary

Choose one spoken language per session using the globe menu. Open **Settings** (the gear) and enter names or technical terms in **Vocabulary**, separated by commas. The list lasts until you quit ChimeKey. Available languages depend on the packs installed.

## Privacy and updates

- Audio stays on your computer. ChimeKey does not save audio recordings or send speech to a transcription service.
- Copy or save important text before a new session or before quitting the app. There is no automatic transcript history in this preview.
- In **Settings**, **Check for updates** contacts GitHub. **Auto-update** is optional. It checks on launch and daily while the app is running. Installation waits for recording to finish. Choose **Quit ChimeKey** in the tray, then reopen it to use the new version.
- Updates require a signed release manifest and a matching download. Speech recognition works without update checks.

## Build the Windows preview

Use Windows 11 x64 with PowerShell 7.2 or later, stable Rust for MSVC, the Visual Studio C++ build tools and the Windows SDK. Run these commands in the repository folder.

```powershell
.\scripts\Get-Models.ps1 -Packs en-ru-uk,uz
.\scripts\Build.ps1 -Test -Package
```

The **dist** folder contains **ChimeKey-Setup.exe**, **ChimeKey-Windows-x64.zip** and SHA-256 checksums. Use [the model list](https://github.com/Shohruh04/ChimeKey/blob/main/scripts/models.json) to choose different pack IDs before building. The download script checks each file before replacing an existing pack.

Add `-Preview` to regenerate screenshots with the Windows GPUI renderer. The installer tests use temporary folders and a private registry file. They never install a startup entry in your Windows account. Publishers can pass `-CertificateThumbprint` for a valid code-signing certificate in the current user's Windows certificate store. Windows signing is separate from the app's signed update manifest.

## What’s next?

Speaker names, automatic summaries, voice editing and cross-device sync are planned. See the [product and engineering plan](PLAN.md) for the full roadmap and release checks.

## License

The original ChimeKey code is covered by the [MIT license](LICENSE). TinyASR and its speech models have [separate GPL-3.0-or-later terms](https://huggingface.co/TelegramMessenger/TinyASR#license). Distribution of the combined application must follow those terms.
