<p align="center"><img src="assets/chimekey.svg" width="132" alt="ChimeKey"></p>

# ChimeKey

**Turn your voice into text on Windows.** Dictate a message, draft an email or take notes during a call. ChimeKey processes speech offline on your CPU with [TinyASR](https://github.com/dkaraush/tinyasr). The dark [GPUI](https://gpui.rs/) interface uses DirectX 11. You don't need an account or CUDA.

**Windows 11 x64** · [Download ChimeKey Setup](https://github.com/Shohruh04/ChimeKey/releases/latest/download/ChimeKey-Setup.exe) · [Portable ZIP](https://github.com/Shohruh04/ChimeKey/releases/latest/download/ChimeKey-Windows-x64.zip) · [Release notes and checksums](https://github.com/Shohruh04/ChimeKey/releases/latest)

![ChimeKey on Windows with the Dictation and Meeting tabs, language menu, keyboard shortcut, Start dictation button and transcript area](docs/chimekey.png)

**Try one sentence.** Open a blank text box, hold <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Space</kbd>, wait for the listening indicator and say “The meeting starts tomorrow at nine in the morning.” Release <kbd>Space</kbd> and review the draft.

## Install on Windows

1. Download **ChimeKey-Setup.exe** from [Releases](https://github.com/Shohruh04/ChimeKey/releases/latest). Check the download before opening it. Setup includes the app, voice detector and uninstaller.
2. Keep **Program Files\ChimeKey** for a new installation. Select **English + Russian** (one shared pack, 33.4 MB), **Uzbek** (34.2 MB) or **Both** (67.6 MB). Setup shows the additional download and the space needed on disk.
3. Choose your shortcuts and whether to **Start with Windows**. Select **Install** while connected to the internet. Setup downloads and verifies your chosen speech packs. Select **Open ChimeKey**. You can now dictate and transcribe meetings offline.

The v0.1.3 installer and apps have no Windows publisher signature. Windows may show an unknown publisher warning. To check a download, run `Get-FileHash .\ChimeKey-Setup.exe -Algorithm SHA256` in the download folder and compare the result with **ChimeKey-Setup.exe.sha256** on the same release. If the values differ, do not run it.

**Administrator approval** is requested when you open Setup, ChimeKey or the uninstaller, including when you start the portable app. Canceling the Windows prompt stops that launch. A process already running with administrator rights continues without a second prompt. Windows registers shortcuts and startup for the account running Setup. Use a protected installation folder. Administrator approval does not override microphone privacy settings or your organization's policies.

![ChimeKey Setup with a folder picker, offline languages and three optional Windows shortcuts and startup controls](docs/setup.png)

**Already using ChimeKey?** Save your draft and select **Quit ChimeKey** from the tray. Reopen Setup to update, restore missing files or change speech packs. Choose **Both** to keep English and Russian when adding Uzbek. Verified, unchanged packs are reused. If a download fails, check your connection and select **Try again**. Your existing installation stays in place. Setup recognizes the original 0.1.0 preview in its default folder. If your files differ, keep a copy and use an empty folder.

**To remove ChimeKey**, go to **Windows Settings → Apps → Installed apps → ChimeKey → Uninstall**. Review the [removal screen](docs/uninstall.png) and choose whether to clear your auto-update preference. Saved transcripts, edited files and unrelated files stay in place.

**Need an offline copy?** The [portable ZIP](https://github.com/Shohruh04/ChimeKey/releases/latest/download/ChimeKey-Windows-x64.zip) includes both speech packs. Extract the entire archive and open **ChimeKey.exe** next to the **models** folder. To remove that copy, turn off **Start with Windows**, quit from the tray and remove its extracted files.

## Keep ChimeKey a click away

- **× hides the window.** ChimeKey stays in the tray with your draft and keyboard shortcut. A live recording stops and the transcript finishes in the background. A WAV import keeps running.
- **Click the mint keyboard** near the clock to reopen ChimeKey. Look under **^** if the icon is hidden. Right-click it to start dictation, start a meeting, pause, change language, copy the last transcript or open settings.
- **Start with Windows** requests approval at sign-in before starting in the tray. Recording stays off. Use the tray menu or the gear to turn startup on or off. To exit, right-click the tray icon and choose **Quit ChimeKey**. If the icon is unavailable, the window minimizes to the taskbar and retries. Reopen it and choose **Menu → Quit ChimeKey**.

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

**Seeing 0x80070057 even with access turned on?** Windows rejected the request to open the audio stream. The code alone can't tell you which setting caused it. ChimeKey tries the device's own mix with a Windows-selected buffer and a compatible shared format before showing this message. An explicit access denial stops the attempt.

1. Select **Audio help → Test microphone** or **Test output**. This checks the affected device without recording or saving audio. If it opens, start dictation or your meeting when you're ready.
2. If the test fails, press **Win + I → System → Sound**. Choose your default input and run the Windows microphone test. For computer audio, test the default output. Reconnect the device if needed. Close other apps using it exclusively.
3. Check [Windows microphone access](https://support.microsoft.com/en-gb/windows/privacy/turn-on-app-permissions-for-your-microphone-in-windows) under **Privacy & security → Microphone**. If you're running a portable or development copy, save your draft and choose **Quit ChimeKey**. Install the official Setup in its suggested folder and open ChimeKey from **Start**. Windows can [restrict a program based on its file's integrity level](https://learn.microsoft.com/en-us/windows/win32/secauthz/mandatory-integrity-control).
4. If Windows works and ChimeKey still fails, choose **Audio help → Copy app path**. Ask IT to review the recording rights for that exact file. An installed copy, a portable copy and an update may be treated differently. Keep protection enabled.
5. After a permission change, save your draft, choose **Quit ChimeKey** from the tray menu and reopen the app. Select **Try again**. While live capture is unavailable, **Import WAV** can still transcribe a recording.

**Using Kaspersky Endpoint Security?** Its [audio rules](https://support.kaspersky.com/kes-for-windows/14.1/134861) can differ between apps. In Kaspersky's settings, check **Advanced Threat Protection → Host Intrusion Prevention → Manage applications**. Find the installed **ChimeKey.exe**, right-click it and choose **Details and rules → Rights**. Review the sound recording permission for that file with your administrator. Follow your organization's [application rights policy](https://support.kaspersky.com/kes-for-windows/14.1/39278). Menu names can vary by version.

If a Windows settings shortcut fails, the in-app guide shows the manual path and keeps your transcript visible behind it.

To check a specific copy of ChimeKey, open PowerShell in the folder containing that **ChimeKey.exe** and run this command. The diagnostic uses the current terminal's permissions. Different copies and privilege levels can have different permissions.

```powershell
.\ChimeKey.exe --check-audio 2>&1 | Out-String
```

The check opens the default microphone and computer audio separately. It never starts a stream, reads sound or saves a recording. **Ready** means Windows accepted the connection. An error tells you which source failed. The exit code is 0 for both ready, 1 for microphone failure, 2 for computer audio failure, 3 for both, or 4 if Windows audio initialization could not begin.

## Languages and vocabulary

Choose **English**, **Russian** or **Uzbek** from the globe menu before you start. Uzbek uses Latin by default. Choose **Cyrillic** or **Mixed** to change the writing system. The choices depend on your installed packs.

Open **Settings** (the gear) and enter names or technical terms in **Vocabulary**, separated by commas. The list lasts until you quit ChimeKey.

## Privacy and updates

- Setup retrieves selected speech packs from the [pinned TinyASR files](scripts/models.json) on GitHub over HTTPS. It checks their size and SHA-256 before changing an installation. The download contains model data. Your microphone stays off during setup.
- Audio stays on your computer. ChimeKey does not save audio recordings or send speech to a transcription service.
- Copy or save important text before a new session or before quitting the app. ChimeKey keeps no automatic transcript history.
- In **Settings**, **Check for updates** contacts GitHub. **Auto-update** is optional. It checks on launch and daily while the app is running. Installation waits for recording to finish. Choose **Quit ChimeKey** in the tray, then reopen it to use the new version.
- Updates require a signed release manifest and a matching download. Speech recognition works without update checks.

## Build for Windows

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
