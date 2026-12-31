# TinyTalk

<img src="design/icon.svg" width="128" alt="A smiling keyboard key">

Talk, and your Mac types it. Press a shortcut, speak, and the words appear where your cursor is, while you are still speaking.

- **Private:** audio is processed on your Mac and never uploaded or saved. The app only goes online to download a language you choose.
- **Ready for English:** English, Russian and Ukrainian are included. Download more in Settings, about 30-40 MB each.
- **Small and fast:** a 43 MB download, written in Rust.

## Install

You need a Mac with Apple Silicon (M1 or newer) and macOS 13 or later.

> The first download isn't up yet. Until it is, [build it yourself](#build-from-source).

### Easiest: one command

Open **Terminal**, paste this, and press Return:

```sh
curl -fsSL https://raw.githubusercontent.com/akash-wt/tinytalk/main/install.sh | sh
```

It downloads the latest version, puts it in Applications, and opens it. Run it again to update. ([See what it does](install.sh).)

### Or download it yourself

1. Download **TinyTalk.dmg** from [Releases](https://github.com/akash-wt/tinytalk/releases/latest).
2. Open it and drag **TinyTalk** into **Applications**.
3. Open TinyTalk. macOS warns you the first time, because the app isn't notarized by Apple. Close the warning.
4. Go to **System Settings > Privacy & Security**, scroll down, and click **Open Anyway**.

### First start

Allow two things when TinyTalk asks:

- **Microphone**, so it can hear you.
- **Typing.** On macOS 27.3 or later you choose the apps yourself. The first time you talk into an app, TinyTalk shows you how: open **System Settings > Privacy & Security > System & App Protection Override**, click **+**, choose **TinyTalk**, click **Choose Apps**, and pick the app. On older versions, switch TinyTalk on in **Privacy & Security > Accessibility**. If you don't allow it, your text is copied to the clipboard instead.

Then click into any text field, hold **Control + Option + Space**, and talk.

### If something doesn't work

| Problem | Fix |
|---|---|
| It listens but doesn't type | Add the app you want to type in, as described under [First start](#first-start). Still nothing? Open an issue with the file `~/Library/Logs/TinyTalk.log`. It says which app refused and why, never what you said. |
| "TinyTalk.app is in use" when updating | Quit TinyTalk from its icon in the menu bar first. |
| I can't find the app | It has no Dock icon. Look in the menu bar, at the top right of the screen. |

## Use

Press **Control + Option + Space**, speak, and press it again. Or hold it while you speak. **Escape** cancels and takes the words back.

While you speak, the newest words may still change as the sentence becomes clear. If you click somewhere else in the meantime, the text already typed is left alone.

Speak more than one language? Choose **Auto** under "I'm speaking" and tick the languages you use. The app works out which one you are speaking, on your Mac. Use one language per dictation.

## Privacy

- Your voice is processed on your Mac. It is never uploaded or saved.
- While you dictate, TinyTalk reads the few characters just before your cursor, where the app allows it. It uses them to add a missing space and to correct only its own words. They are not saved or sent anywhere.
- A small log, `~/Library/Logs/TinyTalk.log`, notes which app you dictated into and whether typing worked, never your words. It stays on your Mac and starts over each time TinyTalk opens.
- macOS shows this in the menu bar, for example "TinyTalk accessed Notes". It should only appear for apps you dictate into.

## Build from source

Needs Rust and Xcode (or its Command Line Tools).

```sh
cargo install tauri-cli --version "^2" --locked
./scripts/fetch-models.sh
cd src-tauri && cargo tauri build
```

macOS may tie the permission to type to one build, so you may have to allow it again after rebuilding. The DMG is written to `target/release/bundle/dmg/`. Run tests with `cargo test --release`.

## Credits

MIT License. Speech recognition by [TinyASR](https://github.com/dkaraush/tinyasr). See [THIRD_PARTY.md](THIRD_PARTY.md). Not affiliated with Telegram.
