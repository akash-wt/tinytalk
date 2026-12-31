<div align="center">

<img src="design/icon.svg" width="112" alt="TinyTalk icon: a smiling keyboard key">

# TinyTalk

**Talk, and your Mac types it.**<br>
Free, open source, and fully offline.

[**Download for Mac**](https://github.com/akash-wt/tinytalk/releases/latest/download/TinyTalk.dmg) · [All releases](https://github.com/akash-wt/tinytalk/releases) · [Report a problem](https://github.com/akash-wt/tinytalk/issues)

<img src="docs/demo.gif" width="720" alt="Animation: spoken words appear in an email as they are said">

</div>

- **Types as you speak.** Words appear at your cursor, not in a separate window.
- **Private.** Your voice never leaves your Mac. TinyTalk only goes online to download a language you pick.
- **More languages.** English, Russian and Ukrainian are included. Others are 30-40 MB each.
- **Small.** A 43 MB download, written in Rust.

## Install

You need an Apple Silicon Mac (M1 or newer) with macOS 13 or later.

**With Terminal:** paste this and press Return. Run it again to update.

```sh
curl -fsSL https://raw.githubusercontent.com/akash-wt/tinytalk/main/install.sh | sh
```

**Or by hand:**

1. Download [TinyTalk.dmg](https://github.com/akash-wt/tinytalk/releases/latest/download/TinyTalk.dmg), open it, and drag **TinyTalk** into **Applications**.
2. Open TinyTalk. macOS says **"Not Opened"** because the app isn't notarized by Apple. Click **Done**.
3. Go to **System Settings > Privacy & Security**, scroll down, click **Open Anyway**, and confirm.

<div align="center">
<img src="docs/open.gif" width="560" alt="Animation: click Done, open System Settings, Privacy and Security, click Open Anyway, then confirm with Touch ID or password">
</div>

## Allow typing

Allow the **microphone** when macOS asks. Then let TinyTalk type:

- **macOS 27.3 or later:** open **System Settings > Privacy & Security > System & App Protection Override**. Click **+**, choose **TinyTalk**, click **Choose Apps**, and pick the apps you want to type in.
- **Older macOS:** switch on TinyTalk in **System Settings > Privacy & Security > Accessibility**.

## Use

Click into a text field, hold **Control + Option + Space**, and talk. Let go when you're done.

| To do this | Do this |
|---|---|
| Talk hands-free | Press the shortcut once to start and once to stop |
| Cancel and remove the words | Press **Escape** |
| Speak several languages | Choose **Auto** in Settings and tick your languages. Use one per dictation |
| Change the shortcut or add a language | Open Settings from the menu bar icon |

## Help

| Problem | Fix |
|---|---|
| It listens but doesn't type | Check that the app you're typing in is [allowed](#allow-typing). |
| It says "Copied" | That app didn't accept the text. Press **⌘V** to paste it. |
| You can't find TinyTalk | It has no Dock icon. Look in the menu bar at the top of the screen. |
| It is "in use" when you update | Quit TinyTalk from its menu bar icon first. |

Still stuck? [Open an issue](https://github.com/akash-wt/tinytalk/issues) and attach `~/Library/Logs/TinyTalk.log`.

<details>
<summary><b>Privacy details</b></summary>

- Audio is processed on your Mac. It is never uploaded or saved.
- While you dictate, TinyTalk reads a few characters before your cursor, to add a missing space and correct its own words. They are not saved or sent.
- The log notes which apps you dictated into and whether typing worked, never your words. It stays on your Mac and starts over each time TinyTalk opens.
- macOS may show "TinyTalk accessed Notes" in the menu bar when you dictate into Notes.

</details>

<details>
<summary><b>Build from source</b></summary>

You need Rust and Xcode or its Command Line Tools.

```sh
cargo install tauri-cli --version "^2" --locked
./scripts/fetch-models.sh
cd src-tauri && cargo tauri build
```

The DMG is written to `target/release/bundle/dmg/`. The released one is packed with [`scripts/make-dmg.sh`](scripts/make-dmg.sh), which adds the steps above. Run the tests with `cargo test --release`. After a rebuild, macOS may ask you to allow typing again.

</details>

## Credits

[MIT License](LICENSE). Speech recognition by [TinyASR](https://github.com/dkaraush/tinyasr), with other parts listed in [THIRD_PARTY.md](THIRD_PARTY.md). Not affiliated with Telegram.
