//! What it says of a map and its resource pack.

use moru_frame::Word;

pub const TRANSLATE_ANYWAY: Word = Word("직접 새로 번역하기", "Translate anew");
pub const SHARED_MAP: Word = Word(
    "moru.gg에 이 맵의 번역이 있어요",
    "Translation available on moru.gg",
);
pub const SHARED_MAP_PART: Word = Word(
    "moru.gg에 다른 버전의 번역이 있어요",
    "Another version is on moru.gg",
);
pub const SHARED_MAP_FIT: Word = Word("이 맵에 맞는 줄", "Matching lines");
pub const LINES_LEFT: Word = Word("남은 줄", "Remaining lines");
pub const DOWNLOADS: Word = Word("받은 횟수", "Downloads");
pub const TAKE_COPY: Word = Word("받아서 맵 사본 만들기", "Download & make copy");
pub const TAKE_PACK: Word = Word("받아서 리소스팩 만들기", "Download resource pack");
pub const TAKE_PART: Word = Word("있는 번역만 받기", "Download existing lines");
pub const TRANSLATE_REST: Word = Word(
    "남은 {n}줄만 번역",
    "Translate remaining {n} {n|line|lines}",
);
pub const MAKING_COPY: Word = Word("맵 사본을 만들고 있어요", "Creating translated copy");
pub const MAKING_PACK: Word = Word("리소스팩을 만들고 있어요", "Creating resource pack");

pub const PACK_PICK: Word = Word("맵 리소스팩 고르기", "Choose map resource pack");
pub const PACK_PICK_BUTTON: Word = Word("리소스팩 고르기", "Choose resource pack");
pub const PACK_FOLDER: Word = Word("폴더", "Folder");
pub const PACK_ZIP_IS: Word = Word("pack.mcmeta가 든 ZIP", "ZIP with pack.mcmeta");
pub const PACK_FOLDER_IS: Word = Word("pack.mcmeta가 든 폴더", "Folder with pack.mcmeta");
pub const DROP: Word = Word("여기에 놓으세요", "Drop it here");
pub const DROP_ON_MAP: Word = Word(
    "이 맵의 리소스팩이나 다른 맵",
    "A resource pack for this map, or another map",
);
pub const DROP_ON_PACK: Word = Word("모드팩이나 맵", "A modpack or a map");

// --- Before it begins ---

pub const ASK_WITH_PICTURES: Word = Word(
    "{n}줄과 그림 {images}장을 번역할까요?",
    "Translate {n} {n|line|lines} and {images} {images|image|images}?",
);
pub const ASK_MORE: Word = Word(
    "{n}줄만 더 번역할까요?",
    "Translate just {n} more {n|line|lines}?",
);
pub const TOGETHER: Word = Word(
    "맵 {map}줄과 리소스팩 {pack}줄을 함께 번역해요",
    "{map} {map|line|lines} in the map and {pack} in the resource pack",
);
pub const ONLY_MAP: Word = Word(
    "맵에 적힌 글만 번역해요",
    "Only text in the map will be translated",
);
pub const WORLD_FOLDER: Word = Word("월드 폴더 {size}", "{size} world folder");
pub const ZIP: Word = Word("ZIP {size}", "{size} ZIP");
pub const PICTURES_IN_ZIP: Word = Word(
    "{size} ZIP 안에 벽에 걸린 그림이 {n}장 있어요",
    "The {size} ZIP includes {n} {n|image|images} on the walls",
);
pub const PICTURES_IN_WORLD: Word = Word(
    "벽에 걸린 그림이 {n}장 있어요",
    "There {n|is|are} {n} {n|image|images} on the walls",
);
pub const MAP_UNTOUCHED: Word = Word(
    "맵 파일 {size}는 바꾸지 않아요",
    "The {size} map will stay untouched",
);
pub const MAP_STAYS: Word = Word("맵은 바꾸지 않아요", "The map will stay untouched");
pub const PACK_ALONE: Word = Word(
    "원본은 그대로 두고 {to} 리소스팩을 만들어요",
    "Create a resource pack in {to} and keep the original",
);
pub const REUSED: Word = Word(
    "번역한 {n}줄은 그대로 써요",
    "Reusing {n} translated {n|line|lines}",
);

pub const RESOURCE_PACK: Word = Word("리소스팩", "Resource pack");
pub const FOUND_BESIDE: Word = Word("맵 옆에서 찾았어요", "Found beside the map");
pub const FOUND_INSIDE: Word = Word("맵 안에 있어요", "Inside the map");
pub const FOUND_IN_PACK: Word = Word("모드팩에서 찾았어요", "Found in the modpack");
pub const SIZE_AND_LINES: Word = Word("{size}, {lines}", "{size}, {lines}");
pub const INCLUDE: Word = Word("함께 넣기", "Include");
pub const LEAVE_PACK: Word = Word("리소스팩 빼기", "Remove resource pack");
pub const CHOOSE_PACK_FOLDER: Word = Word("리소스팩 폴더 고르기", "Choose a resource pack folder");
pub const MAP: Word = Word("맵", "Map");
pub const ADD_MAP: Word = Word("맵 함께 넣기", "Add a map");
pub const CHOOSE_WORLD: Word = Word("월드 폴더 고르기", "Choose a world folder");
pub const READING_IT: Word = Word("살펴보고 있어요", "Taking a look");
pub const WALL_PICTURES: Word = Word("벽에 걸린 그림", "Images on walls");
pub const WALL_PICTURES_TOO: Word = Word(
    "그림 속 글자도 {to}로 바꿔요",
    "Translate text in these images too",
);

pub const NAMES_STAY: Word = Word(
    "명령어가 쓰는 이름 {n}개는 {from}로 남아요",
    "{n} {n|name|names} used by commands {n|stays|stay} in {from}",
);
pub const LINES_STAY: Word = Word(
    "맵에 적힌 {n}줄은 {from}로 남아요",
    "{n} {n|line|lines} in the map {n|stays|stay} in {from}",
);
pub const DRAWN_STAY: Word = Word(
    "그림으로 쓴 글 {n}개는 그대로 둬요",
    "{n} {n|text|texts} drawn as pictures {n|stays|stay} as is",
);
pub const CHUNKS_STAY: Word = Word(
    "읽지 못한 청크 {n}개의 글은 {from}로 남아요",
    "Text in {n} unreadable {n|chunk|chunks} stays in {from}",
);
pub const EACH_ONCE: Word = Word(
    "같은 줄은 한 번만 번역해요",
    "Each line is translated only once",
);
pub const REUSED_FREE: Word = Word(
    "번역한 줄에는 요금이 다시 들지 않아요",
    "You won’t pay again for translated lines",
);
pub const NOT_IN_PACK: Word = Word(
    "이 맵에는 리소스팩으로 바꿀 수 있는 글이 없어요",
    "A resource pack can’t change any text in this map",
);
pub const FIRST_ADD_PACK: Word = Word(
    "리소스팩을 함께 넣으면 고를 수 있어요",
    "Add a resource pack to use this option",
);

// --- What comes out of it ---

pub const SAVE_AS: Word = Word("저장 방법", "Save as");
pub const HOW_TITLE: Word = Word("어떻게 저장할까요?", "How do you want to save it?");
pub const OVERWRITE: Word = Word("맵에 덮어쓰기", "Overwrite map text");
pub const COPY_MAP: Word = Word("맵 사본 만들기", "Create a copy of the map");
pub const PACK_ONLY: Word = Word("리소스팩만 만들기", "Resource pack only");
pub const BOTH: Word = Word("둘 다 만들기", "Create both");
pub const ORIGINAL_KEPT: Word = Word(
    "원본을 따로 보관해 나중에 되돌릴 수 있어요",
    "The original is backed up so you can undo this",
);
pub const NEW_ZIP: Word = Word(
    "원본은 그대로 두고 새 ZIP에 넣어요",
    "Save a new ZIP and keep the original",
);
pub const NEW_COPY: Word = Word(
    "원본은 그대로 두고 사본에 넣어요",
    "Save a copy without changing the original",
);
pub const ONE_PACK: Word = Word(
    "맵은 그대로 두고 리소스팩 하나만 만들어요",
    "Create one resource pack and leave the map untouched",
);
pub const WHERE: Word = Word("덮어쓸 곳", "Where to write");
pub const WHERE_TO: Word = Word("번역을 넣을 곳", "Add the translation");
pub const IN_WORLD: Word = Word("이 월드에", "In this world");
pub const IN_COPY: Word = Word("사본에", "In a copy");
pub const CHANGES_BOTH: Word = Word(
    "맵과 리소스팩의 글을 바꿔요",
    "Update the text in the map and its resource pack",
);
pub const CHANGES_MAP: Word = Word("맵에 적힌 글을 바꿔요", "Replace the text in the map");
pub const MAKES_BOTH: Word = Word(
    "맵에 덮어쓰고 리소스팩도 따로 만들어요",
    "Overwrite the map text and save a separate resource pack",
);
pub const COPIES_BOTH: Word = Word(
    "맵 사본과 리소스팩을 따로 만들어요",
    "Create a copy of the map and a separate resource pack",
);
pub const NO_PACK_TO_MAKE: Word = Word(
    "따로 만들 리소스팩이 없어요",
    "There’s no separate resource pack to create",
);
pub const NO_ROOM: Word = Word(
    "디스크에 {needs}가 필요한데 {free}만 남았어요",
    "This needs {needs}, but the disk has only {free} free",
);
pub const LINES_AND_PICTURES: Word =
    Word("{lines}과 그림 {n}장", "{lines} and {n} {n|image|images}");
/// Commands in the world and in its functions, which are lists of their own.
pub const COMMANDS: Word = Word("명령", "Commands");
pub const OTHERS: Word = Word("그 밖의 글", "Other text");

// --- While the game has it open ---

pub const WORLD_IS_OPEN: Word = Word(
    "월드를 닫으면 바로 넣어요",
    "Close the world to add the translation",
);
pub const WORLD_IS_OPEN_SAYS: Word = Word(
    "게임에서 이 월드를 열어 두어서 원본은 아직 바꾸지 않았어요",
    "This world is open in Minecraft. The original hasn’t changed.",
);
pub const GAME_IS_ON_SAYS: Word = Word(
    "게임을 끄면 번역을 월드에 넣어요",
    "moru will add the translation to your world when you quit the game",
);
pub const GOES_INTO_WORLD: Word = Word(
    "번역을 월드에 넣고 있어요",
    "Adding the translation to your world",
);
pub const WRITES_WORLD: Word = Word(
    "원본을 따로 보관하고 월드에 쓰고 있어요",
    "Backing up the originals and writing to the world",
);
pub const WRITES_COPY: Word = Word(
    "원본은 그대로 두고 새로 쓰고 있어요",
    "Writing a new one and leaving the original untouched",
);
pub const SAVE_COPY: Word = Word("사본으로 저장하기", "Save a copy");
pub const COPY_MEANWHILE: Word = Word(
    "지금 사본에 넣으면 플레이 중인 월드는 그대로예요",
    "Save a copy now to leave the world you’re playing untouched",
);
pub const TRANSLATED_TEXT: Word = Word("번역을 마친 글", "Translated text");
pub const MAP_TEXT: Word = Word("맵에 적힌 글", "Map text");
pub const PACK_TEXT: Word = Word("리소스팩의 글", "Resource pack text");
pub const INTO_WORLD: Word = Word("월드에 넣기", "Add to world");

// --- What came of it ---

pub const IS_IN_WORLD: Word = Word(
    "{n}줄을 {to}로 바꿔 월드에 넣었어요",
    "Added {n} translated {n|line|lines} to your world",
);
pub const IS_IN_ZIP: Word = Word(
    "{n}줄을 번역해 새 ZIP에 넣었어요",
    "Saved {n} translated {n|line|lines} in a new ZIP",
);
pub const IS_IN_COPY: Word = Word(
    "{n}줄을 번역해 사본에 넣었어요",
    "Saved {n} translated {n|line|lines} in a copy",
);
pub const IS_PACK: Word = Word(
    "{n}줄을 번역해 리소스팩을 만들었어요",
    "Saved {n} {n|line|lines} in a {to} resource pack",
);
pub const PICTURES_TOO: Word = Word(
    "벽에 걸린 그림 {n}장도 번역했어요",
    "Also translated {n} {n|image|images} on the walls",
);
pub const ORIGINALS_KEPT: Word = Word("원본은 따로 보관했어요", "The originals are backed up");
pub const ORIGINAL_SAME: Word = Word("원본은 그대로 있어요", "The original is unchanged");
pub const PACK_ON_TOP: Word = Word(
    "게임의 리소스팩 설정에서 이 ZIP을 다른 리소스팩보다 위에 놓아 주세요",
    "Move this ZIP to the top of Minecraft’s Resource Packs list",
);
pub const ITS_PACK_ON_TOP: Word = Word(
    "함께 만든 리소스팩을 게임의 리소스팩 설정에서 맨 위에 놓아 주세요",
    "Move its new resource pack to the top of Minecraft’s Resource Packs list",
);
pub const PACK_TOO: Word = Word(
    "리소스팩도 따로 저장했어요",
    "A separate resource pack is ready too",
);
pub const SAVE_PACK_TOO: Word = Word("리소스팩만 따로 저장하기", "Save a separate resource pack");
pub const MAP_TOO: Word = Word("맵까지 번역하기", "Translate the map too");
pub const MORE_FOR_MAP: Word = Word(
    "맵까지 바꾸려면 {n}줄만 더 번역하면 돼요",
    "Just {n} more {n|line|lines} to translate the map too",
);
pub const MAKE_IT: Word = Word("파일로 저장하기", "Save the files");
pub const NOT_IN_WORLD: Word = Word(
    "번역은 끝났지만 월드에 넣지 못했어요",
    "Translated, but we couldn’t add it to the world",
);
pub const GAME_IS_CLOSED_TOO: Word = Word("꺼져 있어요. 월드에 넣기", "It’s closed. Add to world");

// --- Taking it out again ---

pub const UNDO: Word = Word("되돌리기", "Undo");
pub const UNDO_WHAT: Word = Word("어디까지 되돌릴까요?", "What do you want to undo?");
pub const CHANGED_SINCE: Word = Word(
    "번역을 넣은 뒤 게임에서 파일 {n}개를 바꿨어요",
    "Minecraft changed {n} {n|file|files} after you added the translation",
);
pub const MORE_FILES: Word = Word("그 밖의 파일 {n}개", "{n} other {n|file|files}");
pub const KEEPS_PROGRESS: Word = Word(
    "플레이한 기록과 바뀐 파일은 그대로 둬요",
    "Keep your progress and all files changed by the game",
);
pub const ONLY_TRANSLATION: Word = Word("번역만 빼기", "Remove the translation only");
pub const LOSES_PROGRESS: Word = Word(
    "이 파일들에 담긴 플레이 기록은 사라져요. 지금 월드는 먼저 백업해요.",
    "Progress saved in these files will be lost. Your current world will be backed up first.",
);
pub const PROGRESS_TOO: Word = Word("플레이한 것까지 되돌리기", "Undo game progress too");
pub const EARLIER_FILES: Word = Word("번역 전 파일로 되돌리기", "Restore the earlier files");
pub const BACKS_UP: Word = Word(
    "지금 월드를 백업하고 있어요",
    "Backing up your current world",
);
pub const CLOSE_WORLD: Word = Word(
    "게임에서 이 월드를 닫은 뒤 다시 눌러 주세요",
    "Close this world in Minecraft, then try again",
);
pub const QUIT_GAME: Word = Word(
    "게임을 끈 뒤 다시 눌러 주세요",
    "Quit the game, then try again",
);
pub const PROGRESS_KEPT: Word = Word(
    "플레이한 내용은 그대로 두고 번역을 뺐어요",
    "Removed the translation and kept your progress",
);
pub const OUT_OF_WORLD: Word = Word(
    "월드에서 번역을 뺐어요",
    "Removed the translation from your world",
);
pub const FILES_AS_BEFORE: Word = Word(
    "번역하기 전의 파일로 되돌렸어요",
    "Restored the files from before translation",
);
pub const INTO_WORLD_AGAIN: Word = Word("다시 월드에 넣기", "Add to the world again");
pub const FROM_BACKUP: Word = Word("백업으로 되돌리기", "Restore from a backup");
