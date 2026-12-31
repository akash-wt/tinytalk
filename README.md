# TinyTalk

<img src="design/icon.svg" width="128" alt="A smiling keyboard key">

Talk, and your Mac types it. Press a shortcut, speak, and the words appear where your cursor is, while you are still speaking.

- **Private:** audio is processed on your Mac and never uploaded or saved. The app only goes online to download a language you choose.
- **Ready for English:** English, Russian and Ukrainian are included. Download more in Settings, about 30-40 MB each.
- **Small and fast:** a 43 MB download, written in Rust.

## Install

Needs an Apple Silicon Mac (M1 or newer) with macOS 13 or later.

1. Download the `.dmg` from [Releases](https://github.com/akash-wt/tinytalk/releases), open it, and drag TinyTalk to Applications.
2. Open TinyTalk. macOS will warn you, because the app isn't notarized by Apple. Close the warning.
3. Go to **System Settings > Privacy & Security**, scroll down, and click **Open Anyway**.
4. Allow **Microphone** and **Accessibility** when TinyTalk asks. Accessibility lets it type for you; without it, text is copied to the clipboard.

After an update, macOS may ask for these permissions again. If typing stops working, remove TinyTalk from the Accessibility list and add it back.

## Use

Press **Control + Option + Space**, speak, and press it again. Or hold it while you speak. **Escape** cancels and takes the words back.

While you speak, the newest words may still change as the sentence becomes clear. If you click somewhere else in the meantime, the text already typed is left alone.

Speak more than one language? Choose **Auto** under "I'm speaking" and tick the languages you use. The app works out which one you are speaking, on your Mac. Use one language per dictation.

## Build from source

Needs Rust and Xcode (or its Command Line Tools).

```sh
cargo install tauri-cli --version "^2" --locked
./scripts/fetch-models.sh
cd src-tauri && cargo tauri build
```

macOS ties the Accessibility permission to each build, so grant it again after rebuilding. The DMG is written to `target/release/bundle/dmg/`. Run tests with `cargo test --release`.

## Credits

MIT License. Speech recognition by [TinyASR](https://github.com/dkaraush/tinyasr). See [THIRD_PARTY.md](THIRD_PARTY.md). Not affiliated with Telegram.
