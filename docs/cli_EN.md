# Command Line

[한국어](cli.md) | **English**

The `moru` command translates, reviews and publishes without a window. It is built from source.

```bash
cargo build --release -p moru-cli    # Creates target/release/moru
```

## AI Setup

API keys are set in the environment variable of the AI provider or saved with `moru auth login`. Models are given as `provider/model`.

```bash
moru llm providers                       # Lists providers and environment variables
moru llm models --provider anthropic     # Lists models
moru auth login anthropic                # Saves an API key
moru auth login openai-codex             # Signs in to ChatGPT
```

## Translating

```bash
moru scan <modpack>                                                 # Lists files that contain text
moru translate <modpack> --target ko_kr --model <provider/model>    # Translates a modpack
moru translate <map> --target ko_kr --model <provider/model> --out <copy>
moru translate --resume <job ID>                                    # Resumes a stopped job
```

| Option | Description |
|---|---|
| `--target` | Target language. A Minecraft language code such as `ko_kr` or `ja_jp` |
| `--source` | Source language. Default `en_us` |
| `--review` | Scope of the review. `full`: all lines (default), `flagged`: lines marked by a check, `off`: no review |
| `--review-model` | Review model. Defaults to the translation model |
| `--out` | Where the result is saved. For a map, a path ending in `.zip` creates a ZIP |
| `--output` | Output for a map. `overwrite`: the whole map, `pack`: a resource pack only, `both`: both |
| `--pack` | Resource pack used with the map |

- The result for a modpack is saved in `export` in the job folder. It is not applied to the game.
- Without `--out`, the translation of a world folder is applied to the original world. `moru map undo <job ID>` reverts it. For a map that a resource pack can translate completely, only a resource pack is created.

## Reviewing

```bash
moru review <job ID> list --filter failed                     # Lists lines that cannot be applied
moru review <job ID> replace <word> <new word> > edit.json    # Previews a bulk replacement
moru review <job ID> apply edit.json                          # Applies the change
moru review <job ID> undo <number>                            # Reverts a change
moru review <job ID> --all                                    # Reviews all lines with AI
moru review <job ID> export <folder>                          # Creates the files for the game
```

## Publishing

```bash
moru publish <job ID> --name <modpack name> --web https://moru.gg
```

## Importing the 1.x Translation Memory

```bash
moru tm import-v1 [tm.sqlite3]
```

All options are listed by `moru <command> --help`.
