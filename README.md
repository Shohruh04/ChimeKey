# ChimeKey

**Turn your voice into text on Windows.** Dictate a message, draft an email or take notes during a call. ChimeKey processes speech on your PC with [TinyASR](https://github.com/dkaraush/tinyasr). You can use it offline once your language pack is installed.

> **Windows preview** · Windows 11 x64 · The first public download hasn't been published yet. Check [Releases](https://github.com/Shohruh04/ChimeKey/releases) for future builds.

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

If ChimeKey can't verify the text box, your draft stays in the app. Use **Copy** to paste it yourself. You can also click **Start** in ChimeKey and **Stop** when you finish. Press **Esc** during recording to cancel.

### Take notes during a call

1. Join the call as usual and ask everyone for permission to transcribe it.
2. Choose **Meeting**. Decide whether to include your microphone, then confirm that you want to start.
3. Use **Pause** and **Resume** as needed. Click **Stop** to finish. **Copy** the transcript or **Save** it as a plain text file.

**System** includes everything playing through the default output, including other apps and notifications. **Mic** includes sound from your microphone, even if you mute yourself in the call app. These labels identify audio sources. They don't identify individual speakers. Headphones help prevent echoes.

## Languages and vocabulary

Choose one spoken language per session. Add names and technical terms to **Vocabulary**, separated by commas, to help the recognizer. Available languages depend on the packs installed. Interface language and speech language are separate.

## Privacy and updates

- Audio stays on your computer. ChimeKey does not save audio recordings or send speech to a transcription service.
- Copy or save important text before a new session or before closing the app. There is no automatic transcript history in this preview.
- **Check for updates** contacts GitHub. **Auto-update** is optional. It checks on launch and daily while the app is running. Installation waits for recording to finish. Reopen ChimeKey to use the new version.
- Updates require a signed release manifest and a matching download. Speech recognition works without update checks.

## What’s next?

Speaker names, automatic summaries, voice editing and cross-device sync are planned. See the [product and engineering plan](PLAN.md) for the full roadmap and release checks.

## License

The original ChimeKey code is covered by the [MIT license](LICENSE). TinyASR and its speech models have [separate GPL-3.0-or-later terms](https://huggingface.co/TelegramMessenger/TinyASR#license). Distribution of the combined application must follow those terms.
