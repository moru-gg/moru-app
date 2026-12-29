# Contributing to moru

[한국어](CONTRIBUTING.md) | **English**

Bug reports, support for more file formats and launchers, and improvements to the translation quality are welcome. Translations are published and corrected on [moru.gg](https://moru.gg), not in this repository. The mod that displays translations in the game is in the [Mangchi](https://github.com/moru-gg/mangchi) repository.

Questions are answered in Korean and English in [Issues](https://github.com/moru-gg/moru-app/issues) and on [Discord](https://discord.gg/UBkvjNgvYX).

## Bug Reports

Include the following in an [issue](https://github.com/moru-gg/moru-app/issues).

- moru version, operating system
- Name and version of the modpack or map
- Original error message, screenshot of the problem
- Log files. In 3.0 they are under Settings → General → moru logs, in 2.2.0 under Settings → Launchers & storage → Log files.

## Development Environment

```bash
git clone https://github.com/moru-gg/moru-app.git
cd moru-app
cargo test -p moru-core --lib
```

Building and testing do not require an AI account or the game. Rust is installed with [rustup](https://rustup.rs). The C compiler depends on the operating system.

| Operating system | Installation |
|---|---|
| Windows | "Desktop development with C++" in the [Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) |
| macOS | `xcode-select --install` |
| Linux | `sudo apt install build-essential` |

On Windows, the commands in this document are run in Git Bash.

### Running moru 3

```bash
cd desktop
MORU_SAMPLE=1 cargo run --features moru-window/sample    # Runs with sample data
MORU_ROOT=<folder> cargo run                             # Uses a different folder than the installed moru
```

Linux requires a graphics driver with Vulkan support and the following packages.

```bash
sudo apt install pkg-config cmake libfontconfig-dev libfreetype-dev libwayland-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev
```

## Code Structure

| Folder | Purpose |
|---|---|
| `crates/moru-core` | Text extraction, writing translations, resource pack generation, `moru.lock` |
| `crates/moru-translate` | Translation and review, resuming stopped jobs |
| `crates/moru-llm` | AI connections, model list, cost calculation |
| `crates/moru-launcher` | Installing and starting the game and mod loaders, finding modpacks of other launchers |
| `crates/moru-runtime` | Storage of translation jobs, applying them to the game |
| `crates/moru-picture`, `moru-recipe` | Translation of text in images |
| `crates/moru-agent` | Running AI models with tools |
| `crates/moru-login` | Browser sign-in, credential store |
| `crates/moru-web-client` | moru.gg API |
| `crates/moru-cli` | `moru` command |
| `crates/moru-wasm` | Map translation in the browser (moru.gg) |
| `desktop` | Screens of moru 3. A separate Cargo workspace |
| `app` | Screens of moru 2. The management of translation jobs in `app/src-tauri` is also used by moru 3 |

[desktop/README_EN.md](desktop/README_EN.md) describes how to build a screen for moru 3.

## Adding a File Format

The following command prints the files that moru reads and the number of texts in each. First check that the file is missing or that the number of texts is wrong.

```bash
cargo run -q -p moru-cli -- scan <modpack folder>
```

### Config Files of Mods

For a JSON file in `config` with texts at fixed places, only the file name and the paths of the texts are added to `CONFIGS` in `crates/moru-core/src/structured/datapack/names.rs`.

### New Formats

1. Create a file in `crates/moru-core/src/structured` and write the following functions. An example is `menu.rs`.
   - `accepts`: selects the files by path.
   - `extract`: extracts the texts and their keys.
   - `check`: refuses translations that cannot be saved in the file.
   - `apply`: saves the translations at their original places.
2. Register the format in the following places.
   - `handlers.rs`: `Handler`, `REGISTRY`
   - `structured.rs`: `extract`, `apply`
   - `structured/rules.rs`: `refusals`
   - `crates/moru-translate/src/scope.rs`: `TextKind::read_by`
3. Increase `SCHEMA` in `scanner/cache.rs` by 1.
4. Write tests with example files written by hand.

The implementation must meet the following conditions.

- Only text displayed on a screen is extracted. IDs, commands and file names are excluded.
- Parts that are not translated stay identical to the original, including spaces and line breaks. Without a translation, the file does not change.
- Keys are unique within a file. After a modpack update, the same text keeps the same key.
- A file that cannot be read returns an error that states the reason.

## Adding a Launcher

The code that finds modpacks of other launchers is in `crates/moru-launcher/src/elsewhere.rs` and `elsewhere/records.rs`. Folders of other launchers are only read.

1. Add the launcher to `Other` and its folders for each operating system to `Folders::roots`.
2. Add a condition to `read` in `records.rs` that identifies the files of this launcher.
3. Write a function that reads the name, game version, mod loader and game folder of a modpack. Modpacks without a known game version are not listed.
4. Add the names of launcher files that are excluded when a modpack is copied to `THEIRS`.
5. Add a test to `elsewhere/tests.rs`. An example is `packs_of_ftb_atlauncher_and_gdlauncher_are_told_apart`.

The file format is determined from the files that the launcher saves. Code of launchers under the GPL is not used.

## Adding an AI

OpenAI-compatible servers work without code changes. The list of models and prices (`crates/moru-llm/data`) comes from [oh-my-pi](https://github.com/can1357/oh-my-pi), so new models are added in that repository. [data/README.md](crates/moru-llm/data/README.md) (Korean) describes how to update the list.

Other protocols are added in `crates/moru-llm/src/wire`. Tests use recorded responses and do not connect to a server. They include a normal response, an interrupted response, an invalid key and an exceeded usage limit.

Subscription sign-ins are added only if the AI provider allows their use by other programs.

## Improving a Language

The translation guidelines for each language are in `crates/moru-translate/src/prompt/languages.rs`. There are guidelines for Korean, English, Japanese, Chinese, German, French, Spanish, Portuguese and Russian. All other languages use common guidelines.

- The guidelines state in English how the player is addressed, the style of buttons and descriptions, the form of names, and punctuation. Examples are in the target language.
- The official translation of the game is the reference.
- The pull request includes results from before and after the change, translated with the same model.

Guidelines can also be posted in an issue, without a code change.

## Pull Requests

- Open an issue before starting larger work.
- Pull requests go to the `main` branch and contain one change each.
- Run the following commands before submitting. CI runs the same checks.

  ```bash
  cargo fmt --all --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  cargo run -p moru-cli -- golden check
  ```

- After changes to `moru-core`, also run `cargo clippy -p moru-wasm --target wasm32-unknown-unknown -- -D warnings`. The target is installed with `rustup target add wasm32-unknown-unknown`.
- After changes to `desktop` or `app/src-tauri`, run `cargo test --workspace` in that folder. After changes to `app`, run `bun run check` and `bun run test`.
- `golden check` compares with the results of 1.4.0. If a different result is correct, change `golden` and state the reason in the pull request.
- Commit messages state the type and the change in one line, for example `fix: FancyMenu 버튼 번역 누락 수정` or `docs: 지원 형식 갱신`. English is also accepted.
- The review covers whether the change does what it says, the modpack it was checked in, and a test that fails without the change. Changes to screens include screenshots.
- A pull request is merged after CI passes and one maintainer approves it. Minor corrections are made by the maintainers.

The following is not accepted.

- GPL, LGPL or AGPL code, including code rewritten sentence by sentence.
- Files of mods, modpacks, maps or the game. Tests use examples written by hand.
- API keys, tokens, logs that contain personal information
