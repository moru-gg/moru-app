# Supported Formats

[한국어](formats.md) | **English**

Text that moru translates and how it is handled. Items marked "3.0" are supported from the 3.0 beta.

## Modpacks

| Type | Supported formats |
|---|---|
| Language files | `.json`, `.lang` of mods, resource packs and KubeJS |
| Quests | FTB Quests (older SNBT and NBT, 1.20, 1.21.1), Better Questing, Heracles, Vault Hunters |
| Guide books | Patchouli, Lavender, Tinkers' Construct, GuideME (AE2 and its addons), Oracle Index (Oritech) |
| Guide books with a folder per language (3.0) | Immersive Engineering, Ice and Fire, Alex's Mobs, OpenComputers |
| Menus | FancyMenu, Tips, the yellow text on the title screen (3.0) |
| Scripts | Display text in KubeJS |
| Data packs | Advancements, `tellraw`, titles, boss bars, loot tables, items, books, signs, lecterns and mob names in structures |
| Other mods | Origins, Puffish Skills |
| Text files (3.0) | `.txt` and `.md` that a mod or a FancyMenu screen displays line by line, such as task lists and loading tips |
| Files of a single mod (3.0) | Text in JSON, SNBT, TOML and scripts that a mod displays. Displayed when the [Mangchi mod](https://github.com/moru-gg/mangchi) is installed. |
| Images | Text in menu buttons, mod screens and guide book pictures |
| Hardcoded text (3.0) | Text inside the code of mods. Displayed when the [Mangchi mod](https://github.com/moru-gg/mangchi) is installed. |

- Mod jars are read in memory. No files are written to the modpack folder while text is being searched.
- Files that a translation changes are backed up first. Nothing is applied while the game is running.
- Text displayed by the server goes into a data pack. It is saved in the folder of OpenLoader, Paxi or Global Packs if present, otherwise in the `datapacks` folder of each world.
- IDs, commands and the behavior of mods are not changed.

## Maps

World folders and ZIPs saved with Java Edition 1.2 or later are supported.

| Type | Supported formats |
|---|---|
| Blocks | Signs, names and contents of chests and shulker boxes |
| Items | Names, descriptions, text and authors of books. Includes items in bundles, item frames, mobs, villager trades and player inventories |
| Entities | Mob names, text displays |
| Commands | `tellraw`, `title`, `bossbar`, `scoreboard`, `team`, `say`, `give`, `summon`, `setblock`, `data`, `dialog` and others in command blocks, command block minecarts and functions |
| World data | Map name, scoreboards, boss bars, command storage |
| Data packs | Advancements, loot tables, dialogs, structures and others |
| Resource packs | Language files, end poem, credits, the yellow text on the title screen, pack description |
| Images | Text on maps hung on walls |

The world must be closed in the game. The output is selected when a translation is started.

| Output | Result |
|---|---|
| Map copy | Saves the translated map as a new world or ZIP. The original is not changed. |
| Resource pack only | Translates only text that a resource pack can change. Also works for maps played on a server. |
| Original world (3.0) | Applies the translation to an existing world. Can be reverted. |

- Dialogue is grouped in the order in which command blocks and functions run. Sentences with several colors and dialogue displayed letter by letter are translated as one line. Colors, timing and sounds are kept.
- Translations that do not fit on a sign or a book page are shortened. Text that is cut off is shown in the review.
- Names that commands use to find a target are changed together with the commands. If that is not possible, the original text is kept.
- Selectors, scores, coordinates and IDs are not changed.

## Images

- A model that can read images is required. Images can be excluded before the start.
- The original text is removed and the translation is drawn in a similar font, color and angle. Logos and numbers are not changed.
- Fonts for the target language are downloaded on first use.

## Unsupported Text

- Text that scripts assemble at run time. It is shown in the list.
- Text in structures that have already been generated
- Hardcoded text (2.2.0). The mods that contain it are listed.
- Bedrock Edition worlds
