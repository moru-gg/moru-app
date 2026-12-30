//! Which calls open a file or take a value out of what was in one, and which
//! files those are.
//!
//! A mod reads its files with a handful of libraries, and nearly all of them
//! have the same shape: something is made of a file's name, and what is in it
//! is asked for by a name. The classes say which it is; the names of the
//! methods are other ones in every version of the game.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::LazyLock;

use regex::Regex;

use super::flow::{Incoming, Node, Text};
use super::quick::{HashMap, HashSet};
use super::reads::ReadKey;

/// What a call does with files and with what was read out of them. The number
/// of a value counts what the method is called on as the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Gives what has the name `key` in the document `of`.
    Named {
        of: usize,
        key: usize,
        is_text: bool,
    },
    /// Gives the same document as something else, or one in a list of them.
    Same {
        of: usize,
        is_text: bool,
    },
    /// Gives everything in the document `of`, whatever it is called.
    Each {
        of: usize,
    },
    Made(Made),
    /// A folder every loader has a call for, below the game's.
    Folder(&'static str),
    /// Fills an object of the class `like` with the document `of`.
    Filled {
        of: usize,
        like: usize,
    },
    /// Fills what it is called on with the document `of`.
    Loaded {
        of: usize,
    },
    /// Declares a setting called `key`, and gives its value.
    Setting {
        key: usize,
    },
    /// Says that a value is called `key` in a file, for a codec.
    Entry {
        key: usize,
    },
    /// Says with which function the codec `of` gets that value of an object:
    /// what has the value once the file is read.
    Getter {
        of: usize,
        by: usize,
    },
}

/// What something is made of the values a call gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Made {
    /// A path: each below the one before.
    Path,
    /// The folder a file is in.
    Parent,
    /// All files in a folder.
    Files,
    /// A reader, of the value with this number.
    Of(usize),
    /// A document, out of the value with this number.
    Parsed(usize),
    /// The same, out of a text that says all that is in it.
    Content(usize),
    /// The name of a file in a resource or data pack.
    Id,
    /// Such a file.
    Resource,
    /// All such files in a folder.
    Resources,
    /// A text put together: `folder + name + ".json"`. What is written there is
    /// the text of the node, with `\1` for the values.
    Joined,
    /// The name of a file with another path: `id.withPath("a/b.json")`.
    WithPath,
    /// The same with something put before it.
    WithPrefix,
    /// The same with something put behind it.
    WithSuffix,
    /// The game's list of them: a folder, and the ending where it isn't
    /// `.json`.
    Listing,
    /// What such a list finds.
    Listed,
    /// A file in the mod's own jar.
    Inside,
    /// What is in all JSON files of a folder of the data packs.
    Data,
    /// The same for what the game keeps a list of: the name of the list.
    Registry,
}

/// Where the ID of the mod goes in a path; only the caller knows it.
pub const MOD_ID: char = '\u{2}';

/// Documents that values are asked of by a name.
fn has_names(class: &str) -> bool {
    matches!(
        class,
        "com/google/gson/JsonObject"
            | "net/minecraft/nbt/NBTTagCompound"
            | "net/minecraft/nbt/CompoundNBT"
            | "net/minecraft/nbt/CompoundTag"
            | "net/minecraft/class_2487"
            | "java/util/Properties"
            | "java/util/ResourceBundle"
            | "org/json/JSONObject"
            | "blue/endless/jankson/JsonObject"
            | "com/fasterxml/jackson/databind/JsonNode"
            | "com/moandjiezana/toml/Toml"
            | "net/minecraftforge/common/config/Configuration"
            | "net/minecraftforge/common/config/ConfigCategory"
            | "org/spongepowered/configurate/ConfigurationNode"
            | "com/typesafe/config/Config"
            | "org/w3c/dom/Document"
            | "org/w3c/dom/Element"
    ) || class.starts_with("com/electronwill/nightconfig/core/") && class.ends_with("Config")
}

/// Documents that the game keeps its worlds in: only few come out of a file
/// somebody writes.
pub fn is_of_worlds(class: &str) -> bool {
    class.starts_with("net/minecraft/nbt/")
        || matches!(
            class,
            "net/minecraft/class_2487" | "net/minecraft/class_2499"
        )
}

/// Parts of documents that have no names in them, or can be anything.
fn is_part(class: &str) -> bool {
    matches!(
        class,
        "com/google/gson/JsonElement"
            | "com/google/gson/JsonArray"
            | "com/google/gson/JsonPrimitive"
            | "net/minecraft/nbt/NBTBase"
            | "net/minecraft/nbt/INBT"
            | "net/minecraft/nbt/Tag"
            | "net/minecraft/class_2520"
            | "net/minecraft/nbt/NBTTagList"
            | "net/minecraft/nbt/ListNBT"
            | "net/minecraft/nbt/ListTag"
            | "net/minecraft/class_2499"
            | "net/minecraft/nbt/NBTTagString"
            | "org/json/JSONArray"
            | "blue/endless/jankson/JsonElement"
            | "blue/endless/jankson/JsonArray"
            | "blue/endless/jankson/JsonPrimitive"
            | "com/fasterxml/jackson/databind/node/ArrayNode"
            | "net/minecraftforge/common/config/Property"
            | "org/w3c/dom/Node"
            | "org/w3c/dom/NodeList"
            | "org/w3c/dom/Text"
    )
}

/// Whether the call gives all that is in a document.
fn gives_each(owner: &str, name: &str) -> bool {
    match name {
        "entrySet" | "asMap" | "valueMap" | "values" | "getValues" | "getOrderedValues" => {
            has_names(owner)
        }
        "getChildNodes" | "getFirstChild" | "getLastChild" | "getNextSibling" => {
            owner.starts_with("org/w3c/dom/")
        }
        _ => false,
    }
}

fn class_of(desc: &str) -> &str {
    match desc.strip_prefix('L') {
        Some(name) => name.trim_end_matches(';'),
        None => desc,
    }
}

const STRING: &str = "Ljava/lang/String;";

/// What a value that can be a text is given as.
fn can_be_text(desc: &str) -> bool {
    matches!(
        desc,
        STRING
            | "[Ljava/lang/String;"
            | "Ljava/lang/Object;"
            | "Ljava/util/Optional;"
            | "Ljava/lang/CharSequence;"
    )
}

/// What the call does, by the class and the types it has. `arguments` are the
/// descriptors of the method's.
pub fn source(
    owner: &str,
    name: &str,
    arguments: &[&str],
    gives: &str,
    is_static: bool,
) -> Option<Source> {
    let first = usize::from(!is_static);
    let at = |index: usize| index + first;
    let of = |index: usize| Some(Source::Made(Made::Of(at(index))));
    let parsed = |index: usize| {
        Some(Source::Made(match arguments.get(index) {
            Some(&STRING) => Made::Content(at(index)),
            _ => Made::Parsed(at(index)),
        }))
    };
    let is_new = name == "<init>";
    if arguments.is_empty() && matches!(gives, "Ljava/io/File;" | "Ljava/nio/file/Path;") {
        match name {
            "getModConfigurationDirectory"
            | "getConfigDir"
            | "getConfigDirectory"
            | "getConfigFolder"
            | "getConfigPath"
            | "configDir"
            | "getConfigRoot" => {
                return Some(Source::Folder("config"));
            }
            "getSuggestedConfigurationFile" => return Some(Source::Folder("config/\u{2}.cfg")),
            "getGameDir" | "getGameDirectory" | "getGameFolder" | "getGamePath" | "gameDir" => {
                return Some(Source::Folder(""));
            }
            _ => {}
        }
    }
    match owner {
        "java/io/File" => {
            return Some(Source::Made(match name {
                "<init>" => Made::Path,
                "getParentFile" | "getParent" => Made::Parent,
                "listFiles" | "list" => Made::Files,
                "toPath" | "getAbsoluteFile" | "getCanonicalFile" | "getPath"
                | "getAbsolutePath" | "getCanonicalPath" | "toString" => {
                    return Some(Source::Same {
                        of: 0,
                        is_text: false,
                    });
                }
                _ => return None,
            }));
        }
        "java/nio/file/Path" | "java/nio/file/Paths" => {
            return Some(Source::Made(match name {
                "of" | "get" | "resolve" => Made::Path,
                "getParent" => Made::Parent,
                "toFile" | "toAbsolutePath" | "normalize" | "toString" | "toRealPath" => {
                    return Some(Source::Same {
                        of: 0,
                        is_text: false,
                    });
                }
                _ => return None,
            }));
        }
        "java/nio/file/Files" => {
            return match name {
                "readString" | "readAllLines" | "lines" => Some(Source::Same {
                    of: 0,
                    is_text: true,
                }),
                "walk" | "list" | "newDirectoryStream" | "find" => Some(Source::Made(Made::Files)),
                "newBufferedReader" | "newInputStream" | "readAllBytes" => of(0),
                _ => None,
            };
        }
        "java/lang/Class" | "java/lang/ClassLoader" if name.starts_with("getResource") => {
            return Some(Source::Made(Made::Inside));
        }
        _ if (owner == "java/util/Scanner"
            || owner == "java/io/RandomAccessFile"
            || owner.starts_with("java/io/") && owner.ends_with("Reader"))
            && matches!(
                name,
                "nextLine" | "next" | "readLine" | "lines" | "readAllLines" | "readAllAsString"
            ) =>
        {
            return Some(Source::Same {
                of: 0,
                is_text: true,
            });
        }
        "com/google/gson/Gson" => {
            return match name {
                "fromJson" => Some(Source::Filled { of: 1, like: 2 }),
                _ => None,
            };
        }
        "com/google/gson/JsonParser" | "javax/xml/parsers/DocumentBuilder" => {
            return arguments
                .iter()
                .position(|argument| argument.starts_with('L'))
                .and_then(parsed);
        }
        "com/mojang/serialization/Codec"
        | "com/mojang/serialization/MapCodec"
        | "com/mojang/serialization/codecs/PrimitiveCodec" => {
            return match name {
                _ if name.ends_with("ieldOf") => Some(Source::Entry { key: 1 }),
                "forGetter" => Some(Source::Getter { of: 0, by: 1 }),
                _ if owner.ends_with("MapCodec")
                    && gives == "Lcom/mojang/serialization/MapCodec;" =>
                {
                    Some(Source::Same {
                        of: 0,
                        is_text: false,
                    })
                }
                _ => None,
            };
        }
        "java/io/InputStream" if matches!(name, "readAllBytes" | "readNBytes") => {
            return Some(Source::Same {
                of: 0,
                is_text: false,
            });
        }
        "java/lang/String" if is_new && arguments.first() == Some(&"[B") => {
            return Some(Source::Same {
                of: 1,
                is_text: true,
            });
        }
        "com/google/gson/JsonDeserializationContext" => {
            return Some(Source::Filled { of: 1, like: 2 });
        }
        "java/util/Properties" if name == "load" => return Some(Source::Loaded { of: 1 }),
        "org/yaml/snakeyaml/Yaml" if name.starts_with("load") => {
            return arguments
                .iter()
                .rposition(|argument| *argument != "Ljava/lang/Class;")
                .and_then(parsed);
        }
        "org/apache/commons/io/IOUtils"
        | "org/apache/commons/io/FileUtils"
        | "com/google/common/io/Files"
        | "com/google/common/io/Resources"
        | "com/google/common/io/CharStreams" => {
            return match gives {
                STRING | "Ljava/util/List;" => Some(Source::Same {
                    of: 0,
                    is_text: true,
                }),
                "V" => None,
                _ => of(0),
            };
        }
        _ => {}
    }
    // `ExtraCodecs.strictOptionalField(codec, "title")`, and what mods have.
    if gives == "Lcom/mojang/serialization/MapCodec;"
        && let Some(key) = arguments.iter().position(|argument| *argument == STRING)
    {
        return Some(Source::Entry { key: at(key) });
    }
    if owner.ends_with("/FMLPaths") && name == "get"
        || name == "getType" && gives == "Ljava/lang/reflect/Type;"
        || owner == "com/google/gson/reflect/TypeToken" && name == "get"
    {
        return Some(Source::Same {
            of: 0,
            is_text: false,
        });
    }
    if is_new && is_made(owner) && !arguments.is_empty() {
        return Some(Source::Made(match owner {
            "net/minecraftforge/common/config/Configuration" => Made::Parsed(1),
            "net/minecraft/resources/FileToIdConverter" | "net/minecraft/class_7654" => {
                Made::Listing
            }
            _ if owner.starts_with("net/minecraft/") => Made::Id,
            _ => Made::Of(1),
        }));
    }
    let class = owner.rsplit('/').next().unwrap_or(owner);
    let is_the_games = owner.starts_with("net/minecraft/");
    if is_the_games {
        match class {
            "ResourceLocation" | "Identifier" | "class_2960"
                if is_static && gives.ends_with(&format!("/{class};")) =>
            {
                return Some(Source::Made(Made::Id));
            }
            "ResourceLocation" | "Identifier" | "class_2960" if arguments == [STRING] => {
                return Some(Source::Made(match name {
                    "withPath" | "m_247449_" | "method_45136" => Made::WithPath,
                    "withPrefix" | "m_246208_" | "method_45138" => Made::WithPrefix,
                    "withSuffix" | "m_266382_" | "method_48331" => Made::WithSuffix,
                    _ => return None,
                }));
            }
            "ResourceKey" | "RegistryKey" | "class_5321"
                if is_static && arguments.len() == 1 && is_id(arguments[0]) =>
            {
                return Some(Source::Made(Made::Registry));
            }
            "ResourceManager"
            | "IResourceManager"
            | "ResourceProvider"
            | "class_3300"
            | "class_5912"
            | "SimpleReloadableResourceManager" => {
                return match arguments.first() {
                    Some(&STRING) => Some(Source::Made(Made::Resources)),
                    Some(id) if is_id(id) => Some(Source::Made(Made::Resource)),
                    _ => None,
                };
            }
            "FileToIdConverter" | "class_7654" => {
                return match arguments {
                    [STRING, ..] => Some(Source::Made(Made::Listing)),
                    [_] if gives == "Ljava/util/Map;" => Some(Source::Made(Made::Listed)),
                    _ => None,
                };
            }
            "Resource" | "IResource" | "class_3298" if gives.starts_with("Ljava/io/") => {
                return Some(Source::Same {
                    of: 0,
                    is_text: false,
                });
            }
            // What reads a document out of a stream or a text.
            "TagParser"
            | "JsonToNBT"
            | "NbtIo"
            | "CompressedStreamTools"
            | "class_2522"
            | "class_2507"
                if gives.starts_with("Lnet/minecraft/") && !arguments.is_empty() =>
            {
                return parsed(0);
            }
            "GsonHelper" | "JSONUtils" | "JsonUtils" | "class_3518" => {
                if arguments.first() == Some(&"Lcom/google/gson/Gson;") {
                    return Some(Source::Filled { of: 1, like: 2 });
                }
                if matches!(arguments.first(), Some(&(STRING | "Ljava/io/Reader;"))) {
                    return parsed(0);
                }
            }
            _ => {}
        }
    }
    if class.ends_with("ConfigSpec$Builder") && name.starts_with("define") {
        // The path to it can be a list of names.
        let key = arguments
            .iter()
            .position(|argument| matches!(*argument, STRING | "Ljava/util/List;"))?;
        return Some(Source::Setting { key: at(key) });
    }
    // What stands for something registered: `FORTUNE.get()`.
    if name == "get"
        && arguments.is_empty()
        && matches!(
            class,
            "DeferredHolder" | "RegistryObject" | "Holder" | "RegistrySupplier"
        )
    {
        return Some(Source::Same {
            of: 0,
            is_text: false,
        });
    }
    if class.ends_with("ConfigSpec$ConfigValue") && name == "get" {
        return Some(Source::Same {
            of: 0,
            is_text: true,
        });
    }
    if !gives.starts_with(['L', '[']) {
        return None;
    }
    if !is_static && gives_each(owner, name) {
        return Some(Source::Each { of: 0 });
    }
    if matches!(name, "getNodeName" | "getTagName" | "getLocalName") {
        return None;
    }
    // The document is what the method is called on, or what a static one gets
    // first: `json.get("title")`, `GsonHelper.getAsString(json, "title")`.
    let document = if is_static {
        class_of(arguments.first()?)
    } else {
        owner
    };
    let rest = &arguments[usize::from(is_static)..];
    let is_named = has_names(document);
    if !is_named && !is_part(document) {
        return None;
    }
    // Whoever gives a part of a document puts it in.
    if rest
        .iter()
        .any(|argument| is_part(class_of(argument)) || has_names(class_of(argument)))
    {
        return None;
    }
    let is_text = can_be_text(gives) && !(is_named && name == "toString");
    match rest.iter().position(|argument| *argument == STRING) {
        // The category comes first, unless it is the default that comes behind.
        Some(0)
            if owner == "net/minecraftforge/common/config/Configuration"
                && name == "get"
                && rest.get(1) == Some(&STRING) =>
        {
            Some(Source::Named {
                of: 0,
                key: 2,
                is_text,
            })
        }
        Some(key) if is_named => Some(Source::Named {
            of: 0,
            key: key + 1,
            is_text,
        }),
        _ => Some(Source::Same { of: 0, is_text }),
    }
}

fn is_id(desc: &str) -> bool {
    matches!(
        desc,
        "Lnet/minecraft/util/ResourceLocation;"
            | "Lnet/minecraft/resources/ResourceLocation;"
            | "Lnet/minecraft/resources/Identifier;"
            | "Lnet/minecraft/class_2960;"
    )
}

/// Whether the call keeps a value with an item, under what it gets first:
/// `stack.set(FORTUNE, text)`. `stack.get(FORTUNE)` gives it again.
pub fn keeps(owner: &str, name: &str) -> Option<bool> {
    let is_item = matches!(
        owner,
        "net/minecraft/world/item/ItemStack" | "net/minecraft/class_1799"
    );
    match name {
        "set" | "method_57379" if is_item => Some(true),
        "get" | "getOrDefault" | "method_57824" | "method_57825" if is_item => Some(false),
        _ => None,
    }
}

/// Whether the call puts what it is given into a document somebody else reads:
/// `json.addProperty("title", title)`. Nobody can say what becomes of that.
pub fn stores(owner: &str, name: &str) -> bool {
    (has_names(owner) || is_part(owner))
        && (matches!(name, "add" | "addProperty" | "<init>" | "set")
            || name.starts_with("put")
            || [
                "func_74778_a",
                "func_74782_a",
                "func_74742_a",
                "m_128359_",
                "m_128365_",
            ]
            .contains(&name)
            || ["method_10582", "method_10566"].contains(&name))
}

/// The folder that a field of a loader or of the game is.
pub fn folder(owner: &str, name: &str) -> Option<&'static str> {
    match name {
        "CONFIGDIR" if owner.ends_with("/FMLPaths") => Some("config"),
        "GAMEDIR" if owner.ends_with("/FMLPaths") => Some(""),
        // Minecraft.gameDirectory
        "field_71412_D" | "f_91069_" | "field_1697" => Some(""),
        "gameDirectory" if owner == "net/minecraft/client/Minecraft" => Some(""),
        _ => None,
    }
}

/// Classes that stand for a file or for what is read out of it, which the
/// constructor of only gets what they are made of.
pub fn is_made(class: &str) -> bool {
    class == "java/io/File"
        || class == "java/util/Scanner"
        || class.starts_with("java/io/")
            && (class.ends_with("Reader") || class.ends_with("InputStream"))
        || matches!(
            class,
            "com/google/gson/stream/JsonReader"
                | "org/xml/sax/InputSource"
                | "net/minecraftforge/common/config/Configuration"
                | "net/minecraft/util/ResourceLocation"
                | "net/minecraft/resources/ResourceLocation"
                | "net/minecraft/class_2960"
                | "net/minecraft/resources/FileToIdConverter"
                | "net/minecraft/class_7654"
        )
}

/// Whether the game gives what the first half of such a loader has read to its
/// second half: `T prepare(manager, profiler)`, `apply(T, manager, profiler)`.
pub fn is_in_halves(ancestor: &str) -> bool {
    matches!(
        ancestor,
        "net/minecraft/server/packs/resources/SimplePreparableReloadListener"
            | "net/minecraft/client/resources/ReloadListener"
            | "net/minecraft/class_4080"
    )
}

/// The files the game reads for what is made from this class of its own.
pub fn read_for(ancestor: &str) -> Option<&'static [&'static str]> {
    match ancestor {
        "net/minecraft/world/item/crafting/RecipeSerializer"
        | "net/minecraft/item/crafting/IRecipeSerializer"
        | "net/minecraft/class_1865" => Some(&["data/*/recipe/**.json", "data/*/recipes/**.json"]),
        _ => None,
    }
}

/// Which folder of a data pack a loader of the game reads, by the class it is
/// made from: `super(GSON, "rewards")` in a mod's own.
pub fn is_data_loader(superclass: &str) -> bool {
    let class = superclass.rsplit('/').next().unwrap_or(superclass);
    matches!(
        class,
        "SimpleJsonResourceReloadListener" | "JsonReloadListener" | "class_4309"
    )
}

/// The method of such a loader that gets what was in the files, by name.
pub fn gets_data(name: &str) -> bool {
    matches!(
        name,
        "apply" | "func_212853_a_" | "m_5787_" | "method_18788"
    )
}

/// The names a script calls a method by, going by an annotation of it:
/// the method's own, with `=` behind for one that a script sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scripted {
    Called,
    Set,
}

/// Whether an annotation makes a method one that scripts call.
pub fn scripted(annotation: &str) -> Option<Scripted> {
    let class = class_of(annotation);
    let is_zen = class.starts_with("stanhebben/zenscript/annotations/")
        || class.starts_with("crafttweaker/annotations/")
        || class.starts_with("org/openzen/zencode/java/");
    let kind = class.rsplit(['/', '$']).next().unwrap_or(class);
    match kind {
        "ZenMethod"
        | "ZenMethodStatic"
        | "Method"
        | "ZenConstructor"
        | "Constructor"
        | "StaticExpansionMethod"
            if is_zen =>
        {
            Some(Scripted::Called)
        }
        "ZenSetter" | "Setter" if is_zen => Some(Scripted::Set),
        "ScriptMethodDocumentation" => Some(Scripted::Called),
        "MethodDescription" if class.contains("groovyscript") => Some(Scripted::Called),
        "Info" if class.contains("kubejs") => Some(Scripted::Called),
        _ => None,
    }
}

/// Whether the scripts that call such a method can call every public method of
/// what it gives them, too.
pub fn is_of_any_script(annotation: &str) -> bool {
    annotation.ends_with("/ScriptMethodDocumentation;")
}

/// Annotations of a class that say how scripts call it.
pub fn names_class(annotation: &str) -> bool {
    matches!(
        annotation,
        "Lstanhebben/zenscript/annotations/ZenClass;"
            | "Lstanhebben/zenscript/annotations/ZenExpansion;"
            | "Lorg/openzen/zencode/java/ZenCodeType$Name;"
            | "Lorg/openzen/zencode/java/ZenCodeType$Expansion;"
    )
}

/// Whether an annotation says that a library fills the fields of a class with
/// the settings of the mod.
pub fn is_config(annotation: &str) -> bool {
    let class = class_of(annotation);
    matches!(
        class,
        "net/minecraftforge/common/config/Config"
            | "me/shedaniel/autoconfig/annotation/Config"
            | "me/sargunvohra/mcmods/autoconfig1u/annotation/Config"
            | "io/wispforest/owo/config/annotation/Config"
    ) || class.starts_with("net/blay09/mods/balm/") && class.ends_with("/Config")
}

/// Whether a class answers commands, by its name.
pub fn is_command(class: &str) -> bool {
    let (package, name) = class.rsplit_once('/').unwrap_or(("", class));
    let name = name.split('$').next().unwrap_or(name);
    name.ends_with("Command")
        || name.ends_with("Commands")
        || package
            .split('/')
            .any(|part| matches!(part, "command" | "commands"))
}

/// Whether a class is a value of MoLang, the language of animations. All that
/// scripts can ask for goes through it, and nothing else is to be said of it.
pub fn is_script_value(class: &str) -> bool {
    class.contains("/molang/runtime/value/")
}

/// Whether the values in a file have names, so that nobody shows all of it.
pub fn is_structured(path: &str) -> bool {
    const ENDINGS: [&str; 11] = [
        "json",
        "json5",
        "jsonc",
        "toml",
        "cfg",
        "properties",
        "snbt",
        "nbt",
        "yml",
        "yaml",
        "xml",
    ];
    let ending = path.rsplit_once('.').map_or("", |(_, ending)| ending);
    ENDINGS.contains(&ending)
}

/// Whether a class of a mod or of a library looks after settings, by its name.
pub fn is_about_settings(class: &str) -> bool {
    const NAMES: [&str; 4] = ["Config", "Setting", "Option", "Propert"];
    let name = class.rsplit('/').next().unwrap_or(class);
    !class.starts_with("net/minecraft/") && NAMES.iter().any(|about| name.contains(about))
}

/// The same for a single field.
pub fn is_setting(annotation: &str) -> bool {
    let class = class_of(annotation);
    class.ends_with("creativecore/common/config/api/CreativeConfig")
        || class.ends_with("/MidnightConfig$Entry")
}

/// Whether an annotation says that a script gives a text where this is asked
/// for: `@ZenCaster static IFormattedText asFormattedText(String text)`.
pub fn is_caster(annotation: &str) -> bool {
    matches!(
        class_of(annotation),
        "stanhebben/zenscript/annotations/ZenCaster"
            | "org/openzen/zencode/java/ZenCodeType$Caster"
    )
}

/// The annotation with a field's name in a file, where that is another one.
pub const SERIALIZED_NAME: &str = "Lcom/google/gson/annotations/SerializedName;";
pub const SETTING_NAME: &str = "Lnet/minecraftforge/common/config/Config$Name;";

/// The ways of each value, as far as they were gone.
type Ways = HashMap<Node, (Looked, Rc<[Origin]>)>;

/// What the nodes of a program are when it comes to files.
#[derive(Default)]
pub struct Sources<'a> {
    /// Values out of documents: the document, and the name where it has one.
    pub named: HashMap<Node, (Node, Option<&'a str>)>,
    /// Those of a method that asks for whatever name it is given. Whoever
    /// calls it says more.
    pub general: HashSet<Node>,
    /// The names it is given, where nobody who calls it says more.
    pub asked: HashMap<Node, Vec<&'a str>>,
    /// The fields that a library fills with what a document says.
    pub filled: HashSet<Node>,
    /// The parts of documents that a library hands to a class of the mod to
    /// read, by what that class gets.
    pub handed: HashMap<Node, Vec<Origin>>,
    pub made: HashMap<Node, (Made, &'a [Node])>,
    pub folders: HashMap<Node, &'a str>,
    /// Every text the code has, by its node.
    pub texts: &'a [(Node, Text<'a>)],
    /// What only another mod gives, `<citadel/GuiBasicBook.getFolder>` for the
    /// result of a method that this one only declares.
    pub open: HashMap<Node, String>,
    /// The ways found so far; none yet for a value that is looked at.
    pub known: RefCell<Ways>,
    /// Whether something was left out of the ways looked at last.
    pub is_cut: Cell<bool>,
    /// For which class made from the one that reads the ways are.
    pub heir: Option<Heir>,
    /// What is known for no class in particular while there is one.
    pub others: Ways,
}

/// A class made from the one that reads files, whose own methods say which:
/// `getName()` of each settings class.
pub struct Heir {
    /// What each method gives, for what the one it has instead gives.
    pub gives: HashMap<Node, Node>,
    /// The methods that stand for each other, by what they give.
    pub same: Rc<HashMap<Node, u32>>,
}

impl Heir {
    /// Adds the values that `node` is one of, as far as it is this class's.
    pub fn before(&self, into: &Incoming, node: Node, next: &mut Vec<Node>) {
        match self.gives.get(&node) {
            Some(&own) if own != node => next.push(own),
            Some(_) => {
                let of = self.same.get(&node);
                next.extend(into.plain(node).filter(|n| self.same.get(n) != of));
            }
            None => next.extend(into.plain(node)),
        }
    }
}

/// How far the ways of a value were gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    ToTheEnd,
    /// Only this deep, or round in a circle.
    ThisDeep(usize),
    /// Somebody is at it.
    Now,
}

/// A way from a value back to the file it is out of.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Origin {
    /// A pattern, `None` when the code doesn't say which file.
    pub path: Option<String>,
    /// The names the value is under, as far as the code says them.
    pub keys: Vec<String>,
    /// Whether it is out of a document. The others are the whole file.
    pub is_inside: bool,
    /// Whether it is a text in the code and nothing read yet.
    is_written: bool,
    /// Whether something was read there, and not given by somebody else.
    pub is_read: bool,
}

impl Origin {
    /// What has these names in there.
    pub fn with(&self, names: &[String]) -> Origin {
        let mut inside = self.clone();
        inside.keys.extend_from_slice(names);
        inside.is_inside = true;
        inside.is_written = false;
        inside
    }

    /// The same names in the files at `path`.
    pub fn out_of(&self, path: &str) -> Origin {
        let mut there = self.clone();
        there.path = Some(path.to_owned());
        there
    }

    /// The name of a file it is, as far as the code says it. What a value out
    /// of a document says nobody knows, only that it says one.
    fn name(self) -> Option<String> {
        match self.is_inside {
            true => Some("**".to_owned()),
            false => self.path,
        }
    }

    pub fn key(&self) -> ReadKey {
        match self.is_inside {
            true => ReadKey::Field(self.keys.clone()),
            false => ReadKey::Text,
        }
    }
}

/// Ways looked at for one value; code that reads any file for anybody has
/// more, and says nothing about one of them.
const MAX_WAYS: usize = 32;
const MAX_STEPS: usize = 200;
const MAX_DEPTH: usize = 10;
const MAX_PATH: usize = 200;

impl<'a> Sources<'a> {
    /// Looks at the ways as they are for one class, or for all.
    /// Says what the classes get that read parts of documents.
    pub fn hand(&mut self, parts: HashMap<Node, Vec<Origin>>) {
        self.handed = parts;
        self.known.get_mut().clear();
        self.others.clear();
    }

    pub fn look_for(&mut self, heir: Option<Heir>) {
        let known = self.known.get_mut();
        match (&self.heir, &heir) {
            (None, Some(_)) => self.others = std::mem::take(known),
            (Some(_), None) => *known = std::mem::take(&mut self.others),
            (Some(_), Some(_)) => known.clear(),
            (None, None) => {}
        }
        self.heir = heir;
    }

    /// Whether one of `nodes` comes from a value that `is_one`, or from so many
    /// that nobody can say.
    pub fn leads_to(
        &self,
        into: &Incoming,
        nodes: [Node; 2],
        is_one: impl Fn(Node) -> bool,
    ) -> bool {
        const STEPS: usize = 2_000;
        let mut seen = HashSet::default();
        let mut next = nodes.to_vec();
        while let Some(node) = next.pop() {
            if is_one(node) || seen.len() > STEPS {
                return true;
            }
            if seen.insert(node) {
                next.extend(into.plain(node));
                next.extend(self.named.get(&node).map(|(of, _)| *of));
                let parts = self.made.get(&node).map(|(_, parts)| *parts);
                next.extend(parts.into_iter().flatten());
            }
        }
        false
    }

    /// Where the value of `node` comes from; one empty way when nobody knows.
    pub fn origins(&self, into: &Incoming, node: Node) -> Vec<Origin> {
        let mut found = self.ways(into, node, MAX_DEPTH).to_vec();
        found.retain(|way| !way.is_written);
        for way in &mut found {
            way.path = way.path.take().map(folded);
        }
        // A way that says which file says more than one that doesn't.
        let says = |way: &Origin| way.path.as_deref().is_some_and(says_which);
        if found.iter().any(says) {
            found.retain(|way| way.path.is_some() || way.is_read);
        }
        // A name put together of nothing but values is still another file.
        for way in &mut found {
            way.path = way.path.take().filter(|path| says_which(path));
        }
        found.sort();
        found.dedup();
        if found.is_empty() || found.len() > MAX_WAYS {
            // All of them have the names nearest to the value.
            let keys = found.first().map_or(Vec::new(), |first| first.keys.clone());
            let common = found.iter().fold(keys, |keys, way| {
                let same = keys.iter().rev().zip(way.keys.iter().rev());
                let same = same.take_while(|(one, other)| one == other).count();
                keys[keys.len() - same..].to_vec()
            });
            return vec![Origin {
                keys: common,
                is_inside: true,
                is_read: found.iter().any(|way| way.is_read),
                ..Origin::default()
            }];
        }
        found
    }

    /// The folders in the packs the mod opens for all that is in them.
    pub fn folders(&self, into: &Incoming) -> Vec<Origin> {
        const MANY: usize = 24;
        let mut found = Vec::new();
        for (&node, (made, _)) in &self.made {
            let ways = match made {
                Made::Data | Made::Listed | Made::Resources | Made::Registry => {
                    self.origins(into, node)
                }
                // The game lists these for the loader itself.
                Made::Listing => in_packs(self.origins(into, node), ""),
                _ => continue,
            };
            let known = ways.into_iter().filter_map(|way| way.path);
            found.extend(
                known
                    .filter(|path| path.ends_with(".json"))
                    .map(|path| at(&path)),
            );
        }
        found.sort();
        found.dedup();
        found.retain(|way| !way.path.as_deref().is_some_and(|path| path.contains('<')));
        if found.len() > MANY {
            Vec::new()
        } else {
            found
        }
    }

    fn text(&self, node: Node) -> Option<&str> {
        let at = self.texts.binary_search_by_key(&node, |(node, _)| *node);
        Some(self.texts[at.ok()?].1.text.as_ref())
    }

    /// The texts written somewhere in the code that a value can be.
    pub fn written(&self, into: &Incoming, node: Node) -> Vec<&'a str> {
        let texts: &'a [(Node, Text<'a>)] = self.texts;
        let mut found = Vec::new();
        let mut seen = HashSet::default();
        let mut next = vec![node];
        while let Some(node) = next.pop() {
            if let Ok(at) = texts.binary_search_by_key(&node, |(node, _)| *node) {
                found.push(texts[at].1.text.as_ref());
            } else if seen.len() < MAX_STEPS && seen.insert(node) {
                next.extend(into.plain(node));
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    fn ways(&self, into: &Incoming, node: Node, depth: usize) -> Rc<[Origin]> {
        let Some(depth) = depth.checked_sub(1) else {
            self.is_cut.set(true);
            return Rc::default();
        };
        if let Some((looked, known)) = self.known.borrow().get(&node)
            && !matches!(looked, Looked::ThisDeep(before) if *before < depth)
        {
            self.is_cut
                .set(self.is_cut.get() || *looked != Looked::ToTheEnd);
            return Rc::clone(known);
        }
        let was_cut = self.is_cut.replace(false);
        let know = |looked, found: &Rc<[Origin]>| {
            let found = (looked, Rc::clone(found));
            self.known.borrow_mut().insert(node, found);
        };
        know(Looked::Now, &Rc::default());
        let found: Rc<[Origin]> = self.look(into, node, depth).into();
        match self.is_cut.get() {
            true => know(Looked::ThisDeep(depth), &found),
            false => know(Looked::ToTheEnd, &found),
        }
        self.is_cut.set(was_cut || self.is_cut.get());
        found
    }

    fn look(&self, into: &Incoming, node: Node, depth: usize) -> Vec<Origin> {
        let mut found = Vec::new();
        let mut seen = HashSet::default();
        let mut next = vec![node];
        while let Some(node) = next.pop() {
            if seen.len() > MAX_STEPS || found.len() > MAX_WAYS * 2 {
                break;
            }
            if !seen.insert(node) {
                continue;
            }
            if self.general.contains(&node) {
                continue;
            }
            if self.filled.contains(&node) {
                found.push(Origin {
                    is_inside: true,
                    ..Origin::default()
                });
            }
            if let Some((of, name)) = self.named.get(&node) {
                let mut ways = self.ways(into, *of, depth).to_vec();
                if ways.is_empty() {
                    ways.push(Origin::default());
                }
                // Names of names of names are too many to say.
                let asked = self.asked.get(&node);
                let asked = asked.filter(|names| names.len() * ways.len() <= MAX_WAYS);
                let names = asked.map_or(name.as_slice(), Vec::as_slice);
                match names {
                    [] => found.extend(ways),
                    names => found.extend(names.iter().flat_map(|name| {
                        ways.iter().map(|way| {
                            let mut way = way.clone();
                            way.keys.push((*name).to_owned());
                            way.is_inside = true;
                            way
                        })
                    })),
                }
            } else if let Some((Made::Joined, parts)) = self.made.get(&node) {
                found.extend(self.joined(into, self.text(node), parts, depth));
            } else if let Some((made, parts)) = self.made.get(&node) {
                found.extend(self.made_of(into, *made, parts, depth));
            } else if let Some(folder) = self.folders.get(&node) {
                found.push(at(folder));
            } else if let Some(text) = self.text(node) {
                let mut way = at(&PLACES.replace_all(text, "*"));
                way.is_written = true;
                found.push(way);
            } else {
                let before = next.len();
                let open = self.open.get(&node).filter(|_| self.heir.is_none());
                found.extend(open.map(|open| at(open)));
                let handed = self.handed.get(&node);
                found.extend(handed.into_iter().flatten().cloned());
                match &self.heir {
                    Some(heir) => heir.before(into, node, &mut next),
                    None => next.extend(into.plain(node)),
                }
                // The game gives it, or nobody in the jar.
                if next.len() == before && open.is_none() && handed.is_none() {
                    found.push(Origin::default());
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// The names that `frame` stands for with one of the ways of each value in
    /// its place; without a frame the values are all there is.
    fn joined(
        &self,
        into: &Incoming,
        frame: Option<&str>,
        values: &[Node],
        depth: usize,
    ) -> Vec<Origin> {
        let mut paths = vec![String::new()];
        let mut written = frame.unwrap_or_default().split('\u{1}');
        if let Some(start) = written.next() {
            paths[0].push_str(start);
        }
        for &value in values {
            let mut pieces: Vec<String> = match value {
                0 => Vec::new(),
                value => {
                    let ways = self.ways(into, value, depth);
                    ways.iter().filter_map(|way| way.clone().name()).collect()
                }
            };
            pieces.sort_unstable();
            pieces.dedup();
            if pieces.is_empty() || pieces.len() * paths.len() > MAX_WAYS {
                pieces = vec!["**".to_owned()];
            }
            let behind = written.next().unwrap_or_default();
            paths = paths
                .iter()
                .flat_map(|path| {
                    pieces
                        .iter()
                        .map(move |piece| format!("{path}{piece}{behind}"))
                })
                .filter(|path| path.len() <= MAX_PATH)
                .collect();
        }
        paths.iter().map(|path| at(path)).collect()
    }

    fn made_of(&self, into: &Incoming, made: Made, parts: &[Node], depth: usize) -> Vec<Origin> {
        let ways = |index: usize| -> Vec<Origin> {
            parts
                .get(index)
                .map_or(Vec::new(), |&part| self.ways(into, part, depth).to_vec())
        };
        let read = |ways: Vec<Origin>| -> Vec<Origin> {
            // Somebody reads it, even where nobody can say what.
            let ways = if ways.is_empty() {
                vec![Origin::default()]
            } else {
                ways
            };
            let ways = ways.iter().map(|way| way.with(&[]));
            ways.map(|way| Origin {
                is_read: true,
                ..way
            })
            .collect()
        };
        let each = |ways: Vec<Origin>, change: &dyn Fn(&str) -> String| -> Vec<Origin> {
            let ways = ways.into_iter().filter_map(Origin::name);
            ways.map(|path| at(&change(&path))).collect()
        };
        match made {
            Made::Of(index) => ways(index),
            Made::Parsed(index) => read(ways(index)),
            Made::Content(index) => {
                let ways = ways(index).into_iter().filter(|way| !way.is_written);
                read(ways.collect())
            }
            // The game has the same loader for both kinds of packs.
            Made::Data => read(in_packs(ways(0), "/**.json")),
            Made::Registry => each(ways(0), &|name| {
                let (of, name) = name.split_once(':').unwrap_or(("*", name));
                format!("data/*/{of}/{name}/**.json")
            }),
            Made::Path => {
                let mut paths: Vec<Option<String>> = vec![Some(String::new())];
                for (index, _) in parts.iter().enumerate() {
                    let known = ways(index).into_iter().filter_map(Origin::name);
                    let mut below: Vec<Option<String>> = known.map(Some).collect();
                    // `**` stands for a folder that nobody knows.
                    if below.is_empty() {
                        below.push(None);
                    }
                    paths = paths
                        .iter()
                        .flat_map(|path| below.iter().map(move |below| (path, below)))
                        .take(MAX_WAYS * 2)
                        .map(|(path, below)| join(path.as_deref(), below.as_deref()))
                        .collect();
                }
                let known = paths.into_iter().flatten();
                known
                    .filter(|path| path != "**")
                    .map(|path| at(&path))
                    .collect()
            }
            Made::Parent => each(ways(0), &|path| match path.rsplit_once('/') {
                Some((folder, _)) => folder.to_owned(),
                None => String::new(),
            }),
            Made::Files => each(ways(0), &|path| join_all(path, "**")),
            Made::Id => match parts.len() {
                0 | 1 => ways(0),
                _ => {
                    let below = ways(1);
                    let namespaces: Vec<String> =
                        ways(0).into_iter().filter_map(Origin::name).collect();
                    let namespace = match namespaces.as_slice() {
                        [one] => one.clone(),
                        _ => "*".to_owned(),
                    };
                    each(below, &|path| format!("{namespace}:{path}"))
                }
            },
            Made::Joined => self.joined(into, None, parts, depth),
            Made::WithPath => each(ways(1), &|path| format!("*:{path}")),
            Made::WithPrefix => each(ways(1), &|before| format!("*:{before}**")),
            Made::WithSuffix => {
                let ending = ways(1).into_iter().find_map(Origin::name);
                let ending = ending.as_deref().unwrap_or("*");
                each(ways(0), &|path| format!("{path}{ending}"))
            }
            Made::Listing => {
                let ending = ways(1).into_iter().find_map(Origin::name);
                let ending = ending.as_deref().unwrap_or(".json");
                each(ways(0), &|folder| format!("{folder}/**{ending}"))
            }
            Made::Listed => in_packs(ways(0), ""),
            Made::Resource => in_packs(ways(1), ""),
            Made::Resources => in_packs(ways(1), "/**"),
            Made::Inside => each(ways(1), &|path| path.trim_start_matches('/').to_owned()),
        }
    }
}

/// What stands for something else in the name of a file: `%LANGUAGE%/a.md`.
static PLACES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x01|%s|%[A-Za-z_]+%|\{\w*\}").expect("place pattern compiles"));

/// Whether a pattern has the name of a folder or a file in it: `**/*.json` is
/// any file of any mod.
fn says_which(path: &str) -> bool {
    path.split('/').any(|name| {
        let name = name.rsplit_once('*').map_or(name, |(before, _)| before);
        name.contains(|c: char| c.is_alphanumeric() || c == MOD_ID)
            && !matches!(name, "assets" | "data" | "config")
    })
}

/// `path` without the `..` in it. What is above a folder nobody knows is one
/// that nobody knows either.
fn folded(path: String) -> String {
    if !path.contains("..") {
        return path;
    }
    let mut names: Vec<&str> = Vec::new();
    for name in path.split('/') {
        if name != ".." {
            names.push(name);
        } else if names.pop().is_none_or(|above| above.contains("**")) {
            names.push("**");
        }
    }
    names.join("/")
}

fn at(path: &str) -> Origin {
    Origin {
        path: Some(path.to_owned()),
        ..Origin::default()
    }
}

/// The paths of resources in packs of both kinds, by their names.
fn in_packs(names: Vec<Origin>, behind: &str) -> Vec<Origin> {
    let names = names.into_iter().filter_map(Origin::name);
    names
        .flat_map(|name| {
            let (mut namespace, mut path) = name.split_once(':').unwrap_or(("*", &name));
            // The name of one that was found has the folders in front already.
            let mut folders = path.splitn(3, '/');
            if let (Some("assets" | "data"), Some(of), Some(rest)) =
                (folders.next(), folders.next(), folders.next())
            {
                (namespace, path) = (of, rest);
            }
            let path = path.trim_matches('/');
            // A name without a folder or an ending is none of a file.
            let is_file = !behind.is_empty() || path.contains(['/', '.']);
            let packs = ["assets", "data"].into_iter().filter(move |_| is_file);
            packs
                .map(|top| at(&format!("{top}/{namespace}/{path}{behind}")))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn join(path: Option<&str>, below: Option<&str>) -> Option<String> {
    let joined = join_all(path?, below.unwrap_or("**"));
    (joined.len() <= MAX_PATH).then_some(joined)
}

fn join_all(path: &str, below: &str) -> String {
    let below = below.trim_start_matches("./").trim_matches('/');
    let path = path.trim_start_matches("./").trim_end_matches('/');
    match (path, below) {
        ("", below) => below.to_owned(),
        (path, "") => path.to_owned(),
        (path, "**") if path.ends_with("**") => path.to_owned(),
        (path, below) => format!("{path}/{below}"),
    }
}
