<p align="center">
  <img src="docs/images/icon.png" alt="moru logo" width="128" />
</p>

<h1 align="center">moru (모루)</h1>

<p align="center">
  <strong>Minecraft modpacks and maps in your language</strong><br/>
  <em>모드팩과 맵을 원하는 언어로</em>
</p>

<p align="center">
  <a href="https://github.com/moru-gg/moru-app/actions/workflows/ci.yml"><img src="https://github.com/moru-gg/moru-app/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/moru-gg/moru-app/releases/tag/v2.2.0"><img src="https://img.shields.io/github/v/release/moru-gg/moru-app?sort=semver&label=stable" alt="Stable" /></a>
  <a href="https://github.com/moru-gg/moru-app/releases/tag/v3.0.0-beta.1"><img src="https://img.shields.io/github/v/release/moru-gg/moru-app?include_prereleases&sort=semver&label=beta&color=orange" alt="Beta" /></a>
  <a href="https://github.com/moru-gg/moru-app/releases"><img src="https://img.shields.io/github/downloads/moru-gg/moru-app/total" alt="Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT" /></a>
  <a href="https://discord.gg/UBkvjNgvYX"><img src="https://img.shields.io/badge/Discord-5865F2?logo=discord&logoColor=white" alt="Discord" /></a>
</p>

<p align="center">
  <a href="README.md">한국어</a> | <strong>English</strong>
</p>

---

moru is a desktop app that translates Minecraft modpacks and maps. It finds the text in a modpack or map, translates it with AI and applies the result to the game. Translations published on [moru.gg](https://moru.gg) are applied for free. The 3.0 beta adds a launcher that downloads and starts modpacks.

> **[Download](https://moru.gg/en/download-app)** | **[moru.gg](https://moru.gg)** | **[Mangchi mod](https://github.com/moru-gg/mangchi)** | **[Discord](https://discord.gg/UBkvjNgvYX)**

<p align="center">
  <img src="docs/images/home-en.webp" alt="My modpacks (3.0 beta)" width="800" />
</p>

## Versions

| | [2.2.0](https://github.com/moru-gg/moru-app/releases/tag/v2.2.0) | [3.0.0-beta.1](https://github.com/moru-gg/moru-app/releases/tag/v3.0.0-beta.1) |
|---|---|---|
| Status | Stable | Beta |
| Operating systems | Windows, macOS | Windows |
| App languages | Korean, English, Japanese, Chinese | Korean, English |
| Translation of modpacks, maps and images | Yes | Yes |
| Translation of hardcoded text | - | Yes (requires the [Mangchi mod](https://github.com/moru-gg/mangchi)) |
| Downloading, starting and managing modpacks | - | Yes |

## Features

### Translation
- Modpacks: language files, quests, guide books, menus, scripts, data packs
- Maps: signs, books, items, mob names, command blocks, functions, data packs, resource packs
- Images: text on maps hung on walls, in menu buttons and in guide book pictures
- Selectable source and target language: Korean, English, Japanese, Chinese, German, Spanish, French, Portuguese, Russian
- Full list: [Supported Formats](docs/formats_EN.md)

### Quality
- Reads the setting and tone of the modpack first and translates lines that are displayed together as a group
- Consistent names in items, quests and guide books. The user glossary has the highest priority
- A second model compares the translation with the original and corrects it. The scope of the review is selectable
- Codes such as `%s`, `§a` and `$(item)` are kept. Lines with broken codes are displayed in the original language
- Translations included in mods are kept. After a modpack update, only new and changed lines are translated
- Editing and retranslating single lines, replacing terms in all lines. Signs, books and chat are previewed as displayed in the game

<p align="center">
  <img src="docs/images/review-en.webp" alt="Reviewing the translation of a map (3.0 beta)" width="800" />
</p>

### Launcher (3.0 beta)
- Search and download of Modrinth modpacks
- Finds modpacks of CurseForge, Modrinth App, Prism Launcher, FTB App, ATLauncher and GDLauncher and starts them from their original folder. For MultiMC, the folder is selected once
- Starts the game directly after signing in with a Microsoft account. Without signing in, the game starts through the official launcher
- Installs Forge, NeoForge, Fabric, Quilt and Java
- Adding, updating and turning off mods
- Changing the version of modpacks downloaded with moru, and reverting it. Worlds are backed up first
- Creating, importing and exporting modpacks (`.mrpack`, ZIPs of Prism Launcher and MultiMC)

## Installation

| Operating system | File |
|---|---|
| Windows | `moru_2.2.0_x64-setup.exe` |
| macOS (Apple Silicon) | `moru_2.2.0_aarch64.dmg` |
| macOS (Intel) | `moru_2.2.0_x64.dmg` |
| Windows (beta) | `moru_3.0.0-beta.1_x64-setup.exe` |

Available on the [download page](https://moru.gg/en/download-app) and in [Releases](https://github.com/moru-gg/moru-app/releases). On Linux, moru is built from source.

- The installers are not code-signed. In the Windows SmartScreen window, select "More info" → "Run anyway". On macOS, select "Open Anyway" in System Settings under Privacy & Security.
- Updates are downloaded automatically and installed when the app is restarted. 2.2.0 does not offer betas.
- The beta is installed in place of 2.2.0 and keeps translation jobs, settings and sign-ins. The steps for returning to 2.2.0 are in the [release notes](https://github.com/moru-gg/moru-app/releases/tag/v3.0.0-beta.1).

### moru 1.x

1.6.0 is the last version. 2.x is installed as a separate app and does not take over jobs, settings and API keys from 1.x. Translations of modpacks made with 1.x are kept.

The translation memory is imported in 2.2.0 with Settings → Toolbox → "Import memory from moru v1" by selecting `tm.sqlite3`. The file is in `%LOCALAPPDATA%\moru\moru` on Windows and in `~/Library/Application Support/moru` on macOS.

## Usage

1. Select a modpack or map. Modpacks of other launchers are listed automatically. Folders and ZIPs are dropped onto the window.
2. If moru.gg has a translation for the same version, apply it for free.
3. If not, check the number of lines, the estimated time and the cost, and start the translation.
4. The finished translation is applied to the game. Reverting it restores the changed files.

Translations interrupted by a usage limit, a lost connection or closing the app are continued. The `moru` command, which works without a window, is described in [Command Line](docs/cli_EN.md).

## AI Connections

Creating a translation requires one of the following.

| Connection | Supported | Cost |
|---|---|---|
| Subscription | ChatGPT (including the free plan) | No additional cost |
| API key | OpenAI, Anthropic, Google Gemini, DeepSeek, OpenRouter | Paid to the AI provider by usage |
| Models on the same computer | Ollama, LM Studio, vLLM, llama.cpp, LiteLLM | Free |
| Custom server | OpenAI-compatible servers | Depends on the server |

2.2.0 also supports API keys of xAI, Mistral, Groq, Qwen, Kimi, GLM, MiniMax and others. API keys are stored in the credential store of the operating system.

## Cost

- The maximum cost is displayed before a translation starts. Requests that would exceed it are not sent, and the translation stops.
- Charges for failed requests are included. If the app is terminated during a request, the charge may not be recorded.
- When a subscription limit is used up, the translation waits for the reset or continues with another AI.
- Models with an unknown price are marked "Price unknown". A maximum cost cannot be applied to them.
- "No rush" uses the batch APIs of Anthropic and OpenAI. It costs about half and takes up to one day.

## Sharing

Translations published on moru.gg can be downloaded by anyone for free. An account is not required. After signing in with Discord, the name is displayed on published translations and they can be deleted later.

| Type | Published content |
|---|---|
| Modpack | Resource pack, override files, translations per mod, [`moru.lock`](docs/moru-lock_EN.md), name and version of the modpack, name of the AI |
| Map | Translated lines and images, name and version of the map, name of the AI |

- Images of modpacks, map files and the original text of maps are not published.
- 2.2.0 publishes automatically when a translation is finished. This can be turned off in the settings. The 3.0 beta asks before publishing.

## Known Issues

- The 3.0 beta cannot download modpacks directly from CurseForge. Modpacks downloaded with the CurseForge app can be started.
- Text that scripts assemble at run time is not translated. It is shown in the list.
- Text in structures that have already been generated is not translated.
- Bedrock Edition worlds and worlds saved with versions before Minecraft 1.2 are not supported.

## Building

### Requirements
- Rust (version in `rust-toolchain.toml`), C compiler
- moru 2: [Bun](https://bun.sh)

```bash
cargo test                                    # Tests the translation engine
cargo build --release -p moru-cli             # Creates target/release/moru
(cd desktop && cargo run)                     # Runs moru 3
(cd app && bun install && bun x tauri dev)    # Runs moru 2
```

Apps built from source do not publish translations on moru.gg.

## Project Structure

```
moru-app/
├── crates/      # Translation engine, launcher, AI connections, command line (Rust)
├── desktop/     # Screens of moru 3 (GPUI)
├── app/         # moru 2 (Tauri, Svelte)
├── design/      # Color and font tokens
├── golden/      # Results of 1.4.0 (test reference)
├── contracts/   # moru.gg API specification
├── scripts/     # Build and release scripts
└── docs/        # Documentation
```

The extraction and rendering engine shared with the Mangchi mod is in the [`mangchi`](https://github.com/moru-gg/moru-app/tree/mangchi) branch. The source of moru 1.x is in the [`v1.4.0`](https://github.com/moru-gg/moru-app/tree/v1.4.0) tag.

## Contributing

Contributions are welcome. Bug reports include the original error message and the name and version of the modpack. See [CONTRIBUTING_EN.md](CONTRIBUTING_EN.md) for the development environment and the code structure. Translations are accepted on moru.gg, not in this repository.

## Special Thanks

- [TheOnlyMann](https://github.com/TheOnlyMann) (map translation)
- [StrawberrySushi_](https://github.com/Strawberry-Sushi) (modpack translation)
- Contributors who published translations on moru.gg

## Third Party

Code and data of other projects included in moru are listed in [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES).

## Notice

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

## License

[MIT License](LICENSE) — Copyright (c) 2026 Moru contributors
