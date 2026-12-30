# wspr

Minimal dictation for Windows 10/11 and Linux (X11, and Wayland on GNOME and KDE).
Press a hotkey, speak, then press it again. wspr transcribes the audio and pastes the text at your cursor.

New installations start with **TinyASR (local)** selected. Pick a language and click **Download and save**.
Once the model is ready, dictation works offline without an account or API key.
Existing installations keep their provider. Switch in **Settings > Provider** at any time.

## Features

- Toggle hotkey (default `Ctrl+Shift+Space`): one press starts, the next one stops.
- Short beeps when recording starts and stops.
- A small on-screen pill shows the state: recording (with a timer), transcribing, done, error.
  It never takes focus, so the text lands in the window you were typing in.
- Your clipboard text is restored after pasting.
- History of recent transcriptions (10 to 500, or off), one click away in the tray menu. Useful
  when the text went to the wrong place.
- If a request fails, the recording is kept and can be retried from the tray menu.
- A log (tray menu > View log) records recordings, transcriptions, errors and updates.
- Updates itself: checks GitHub Releases at start and every hour, verifies the download's
  SHA-256 and installs it silently. It never interrupts a dictation.

## Setup on Windows

1. Download `wspr-setup-x.y.z.exe` from [Releases](https://github.com/TonisOrmisson/wspr/releases)
   and run it. It installs for your user only (no admin rights) into
   `%LOCALAPPDATA%\Programs\wspr`, adds wspr to the Start menu and, if the box stays checked,
   starts it with Windows. Uninstall from Settings > Apps.
   Starting with v0.12.5, Windows releases are digitally signed.
2. In Settings, choose a language for TinyASR or enter an API key for a cloud provider.
   To change the hotkey, click its field and press the new combination.

## Setup on Linux

Download `wspr-linux-x86_64` from [Releases](https://github.com/TonisOrmisson/wspr/releases), make
it executable and run it:

```bash
chmod +x wspr-linux-x86_64 && ./wspr-linux-x86_64
```

On first start it copies itself to `~/.local/bin/wspr`, adds itself to the app menu and to
autostart, and opens the settings. Updates replace `~/.local/bin/wspr`. API keys go to the desktop
keyring (GNOME Keyring or KWallet). Built on Ubuntu 24.04.

On Wayland, programs may not grab keys or type into other windows. On GNOME, wspr adds its hotkey
to GNOME's keyboard shortcuts (Settings > Keyboard > Custom Shortcuts) and pastes through GNOME's
remote control interface. On KDE, the hotkey is registered with KDE's shortcut service and pasting
goes through the remote desktop portal: KDE asks once to allow it (Plasma 5 asks again at each
start). Other Wayland desktops are not supported yet.

## Using it

The tray icon menu has Copy last transcription, Check for updates, History, View log, Settings and Quit, plus Retry after
a failed request.

## Providers

| Provider | Default model | Key from |
|---|---|---|
| TinyASR (local) | Selected by language | No key required |
| OpenAI | `gpt-transcribe` | [platform.openai.com](https://platform.openai.com/api-keys) |
| OpenRouter | none, type a model ID, e.g. `elevenlabs/scribe-v2` | [openrouter.ai](https://openrouter.ai/keys) |

TinyASR uses one language at a time. Saving downloads the selected [language pack](https://huggingface.co/TelegramMessenger/TinyASR)
and the shared voice activity detector from Hugging Face. The files are verified with SHA-256
and kept in the settings folder under `models/`. Languages that share a pack reuse the same download.
For example, Estonian, Finnish and Hungarian share a pack (39.7 MB including the detector).

OpenRouter's speech-to-text models are listed at
[openrouter.ai/models](https://openrouter.ai/models?output_modalities=transcription).
The OpenAI model field is editable too.
Each cloud provider keeps its own key and model. OpenAI shuts down `whisper-1`, `gpt-4o-transcribe`
and `gpt-4o-mini-transcribe` on 2027-02-26.

## Privacy

* TinyASR keeps audio on your device. There is no automatic switch to a cloud provider.
  Failed local recordings can only be retried in local mode.
* OpenAI and OpenRouter receive audio when you dictate or retry in cloud mode.
* Settings and history live in `%APPDATA%\wspr\` (Windows) or `~/.config/wspr/` (Linux). API keys
  are encrypted with Windows DPAPI (readable only by your Windows user) or kept in the Linux keyring. The history is plain text; set it to Off to keep none.
* The log (`wspr.log`, at most ~512 KB) never contains dictated text or API keys.
* wspr still checks GitHub Releases for updates in local mode.

## Build

```bash
cargo test                                             # platform-independent parts, any OS
cargo build --release                                  # on Windows or Linux (Linux needs libasound2-dev, libxkbcommon-dev)
cargo build --release --target x86_64-pc-windows-gnu   # from Linux, needs gcc-mingw-w64-x86-64
makensis -DVERSION=X.Y.Z -DEXE=path/to/wspr.exe installer/wspr.nsi   # installer, NSIS 3
```

## License

wspr is MIT licensed. See [TinyASR and Silero VAD licenses](res/tinyasr-licenses.txt).
