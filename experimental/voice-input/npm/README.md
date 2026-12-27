# player-land-voice

Standalone optional voice dictation API helper module for **Player Land** (Windows x64).

> Note: Built-in **Windows offline voice dictation** is already bundled directly inside Player Land. Install this module only when you want to connect a custom cloud/local ASR API (Gemini / OpenAI / Groq / SiliconFlow / Whisper) or run the CLI standalone.

## Quick Start

```bash
# Install or update player-land-voice.exe directly into Player Land's module directory
npx player-land-voice

# Force re-download the latest binary patch
npx player-land-voice --update

# Verify the offline engine quickly
npx player-land-voice --test

# Forward raw CLI arguments to player-land-voice.exe
npx player-land-voice -- --version

# Uninstall the module completely
npx player-land-voice --uninstall
```

## Install Location

`%LOCALAPPDATA%\KTP-Island\experimental\voice-input\player-land-voice.exe`

Once installed, open **Player Land → Settings → Experimental** (unlock via 5 taps on the About version badge) and the custom API voice module will be detected automatically.

## Source & Releases

- Module source: https://github.com/zhangyuzhangyu233/Player-Land/tree/main/experimental/voice-input
- Releases: https://github.com/zhangyuzhangyu233/Player-Land/releases
