# moru.lock

[한국어](moru-lock.md) | **English**

A JSON file that records the translation, the origin and a hash of the original text for each translated line. It is used to find the lines to translate again after a modpack update and to continue the translation of another person.

## Location

- Folder of the translation job and the export folder
- Translations published on moru.gg: `https://moru.gg/api/packs/<ID>/lock`
- Inside the resource packs for single mods published on moru.gg. These contain only the lines of that mod and do not name the modpack or the AI.

It is not saved in the modpack folder, or in the resource pack and override files of a modpack.

## Purpose

- Modpack updates: Lines with the same original text keep their translation. Only added and changed lines are translated. For changed lines, the previous translation is used as a reference. The previous version of the modpack is not required.
- Continuing a translation: The `moru.lock` of a translation published on moru.gg is used to continue the translation of the same modpack.
- Merging translations: If both files contain the same line, the order is `review`, `hand`, `tm`, `model`. If the versions of the original file differ, the translation of the first file is kept and reported as a conflict.

## Format

```json
{
  "lockfileVersion": 1,
  "moru": "3.0.0",
  "source": "en_us",
  "target": "ko_kr",
  "modpack": {"curseforge":123456,"version":"1.2.0","name":"Example Pack"},
  "glossary": "7",
  "files": {
    "resourcepack/assets/create/lang/ko_kr.json": {
      "source": "3f2a9c1e5b7d0a84",
      "entries": {
        "block.create.cogwheel": ["9b1d4e7a2c3f6058","톱니바퀴","review"],
        "block.create.shaft": ["5e0c8a1f3b2d7946","축","model","anthropic/claude-sonnet-4-6"]
      }
    }
  }
}
```

| Item | Description |
|---|---|
| `lockfileVersion` | Format version. Unsupported versions are not read |
| `moru` | Version of moru that saved the file |
| `source`, `target` | Source language, target language |
| `modpack` | CurseForge ID, version and name of the modpack (optional) |
| `glossary` | Version of the glossary (optional) |
| `files` | Translated files. `resourcepack/` contains files of the resource pack, `overrides/` contains files copied into the modpack folder |
| `source` of `files` | Hash of the original file |
| `entries` | Hash of the original text, translation and origin for each key. AI translations include the model name |

| Origin | Description |
|---|---|
| `model` | AI translation |
| `tm` | Reused from the translation memory |
| `hand` | Entered by hand |
| `review` | Reviewed |

- Hashes are hexadecimal 64-bit xxHash3 values. The original text is not stored.
- Files and keys are sorted, and each translation takes one line. The same translation is always saved as the same file.

## Commands

```bash
moru lock show moru.lock                                 # Summary
moru lock plan --lock moru.lock --entries scan.json      # Number of reused, changed, added and removed lines
moru lock merge mine.lock theirs.lock -o moru.lock       # Merges two files
```

The input of `plan` is JSON in the form `{"file": {"key": "original text"}}`. `merge` saves the result even if there are conflicts and returns exit code 1.
