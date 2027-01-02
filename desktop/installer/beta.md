# v3.0.0-beta.1 — 모드팩 다운로드와 실행

모루 3의 첫 베타 버전입니다. 모드팩을 찾아 받고 실행하는 런처가 추가되었습니다. Windows만 지원합니다.

## 설치

- `moru_3.0.0-beta.1_x64-setup.exe`를 실행합니다. Windows의 PC 보호 창이 표시되면 "추가 정보" → "실행"을 선택합니다.
- 모루 2가 설치된 위치에 설치됩니다. 번역 작업, 설정, 로그인은 유지됩니다.
- 다음 베타는 앱에서 알립니다. 2.2.0은 베타를 알리지 않습니다.

## 2.2.0에서 달라진 점

### 모드팩
- CurseForge 앱, Modrinth App, Prism Launcher, FTB App, ATLauncher, GDLauncher의 모드팩을 자동으로 표시합니다. MultiMC는 폴더를 한 번 지정합니다. 모드팩의 파일은 원래 폴더에 유지됩니다.
- CurseForge와 Modrinth의 모드팩을 검색하고 받습니다. moru.gg에 버전이 맞는 번역이 있으면 버튼을 한 번 눌러 무료로 적용합니다.
- CurseForge의 파일은 CurseForge에서 직접 받으며 CurseForge가 제공하는 해시로 확인합니다.
- 모드팩을 만들고 가져오고 내보냅니다. 형식은 `.mrpack`과 Prism Launcher, MultiMC의 ZIP입니다. CurseForge ZIP도 가져옵니다.

### 실행
- Microsoft 계정으로 로그인하면 모루에서 게임을 바로 실행합니다. 비밀번호는 브라우저의 Microsoft 페이지에서 입력합니다. 모루는 Microsoft 로그인 토큰을 Windows 자격 증명 관리자에만 저장합니다.
- 로그인하지 않으면 공식 런처가 열립니다. 공식 런처에서 "플레이"를 한 번 더 누릅니다. 공식 런처가 설치되어 있지 않으면 로그인을 안내합니다.
- Forge, NeoForge, Fabric, Quilt와 Java를 자동으로 설치합니다. 공식 런처로 실행할 때는 공식 런처의 Java를 사용합니다.

### 관리
- CurseForge와 Modrinth의 모드를 추가하고 업데이트합니다. 모드를 끄거나 뺄 수 있습니다.
- 모루에서 받은 모드팩의 버전을 변경하고 되돌립니다.
- 모드팩의 버전을 변경하거나 블록, 아이템이 있는 모드를 빼기 전에 월드를 백업합니다.

### 번역
- 모드 코드에 하드코딩된 텍스트를 번역합니다. [망치 모드](https://github.com/moru-gg/mangchi)를 추가한 모드팩에 표시됩니다.
- 망치 모드가 포함되어 있습니다. 모드팩을 처음 실행할 때 추가할지 선택합니다. 기본 동작은 설정 → 게임 → "망치 모드"에서 변경합니다.
- 모드가 화면에 표시하는 텍스트 파일(할 일 목록, 로딩 팁)과 모드 전용 데이터 파일을 번역합니다.
- moru.gg에 번역이 있으면 원문이 같은 줄은 그대로 사용하고 나머지만 번역합니다. 모루 2.0 이상에서 등록한 번역만 사용합니다.
- 맵의 번역은 사본에 저장됩니다. 원본 월드를 선택하면 월드에 직접 적용하며 되돌릴 수 있습니다.
- moru.gg에 번역을 등록하기 전에 확인합니다. 모드팩의 90% 미만을 번역한 경우 번역한 줄 수와 빠지는 줄 수를 표시하고, 50% 미만인 번역은 "보충"으로 등록합니다.

## 지원하지 않는 기능

- macOS, Linux
- 앱 언어: 일본어, 중국어
- 대화로 번역 실행, 1.x 번역 메모리 가져오기
- xAI, Mistral, Groq 등의 API 키 추가. 2.2.0에 저장한 키는 계속 사용합니다.
- 모드팩을 CurseForge ZIP으로 내보내기
- 번역을 넣은 모드팩에서 모드 하나만 골라 번역하기. 남은 줄은 한 번에 번역합니다.

## 알려진 문제

### 실행
- 자녀 계정과 나이를 확인하지 않은 계정은 모루에서 로그인하지 못할 수 있습니다. 이 경우 공식 런처로 실행합니다.
- 게임 이름이 없는 계정은 공식 런처에서 이름을 먼저 정합니다.
- Windows 사용자 이름에 Windows 언어에 없는 글자가 있으면(예: 영어 Windows의 한글 이름) 게임을 실행할 수 없습니다. 설정 → 파일과 받기 → "모드팩 폴더"에서 "옮기기"를 누르고 `C:\`를 선택합니다.

### 번역
- Minecraft 1.21보다 낮은 버전의 모드팩에서는 망치 모드가 이미 번역해 표시하는 FTB Quests의 퀘스트를 번역할 줄로 셀 수 있습니다. 그대로 번역하면 이 줄에도 AI 사용량이 듭니다. 확인한 두 모드팩에서는 번역할 줄의 12%와 39%였습니다. 직접 번역하지 않은 모드팩인데 게임에서 퀘스트가 이미 한국어이면 "번역하기" → "번역할 내용"에서 "퀘스트"를 해제하고 시작합니다. 아직 번역되지 않은 퀘스트도 함께 제외됩니다.
- 검수에서 고친 줄은 저장만으로 게임에 들어가지 않습니다. 번역 → 작업 → "결과 보기"에서 "고친 줄 넣기"를 누릅니다.
- moru.gg에 공유한 번역에서 "고친 줄 넣기"를 누르면 "moru.gg에 번역을 올렸어요"라고 표시되지만 고친 줄은 올라가지 않습니다. 같은 화면에서 "고친 줄도 올리기"를 누릅니다.
- 모드팩에는 직접 번역한 것이 하나만 들어갑니다. 번역 → 작업에서 이전 번역의 "게임에 넣기"를 누르면 지금 들어 있는 번역이 빠집니다. 빠진 번역은 작업에 남습니다.
- 직접 번역한 모드팩에 망치 모드 없이 무료 번역을 넣으면 무료 번역에 있는 줄은 무료 번역으로 바뀝니다. "되돌리기"를 누르면 직접 번역한 줄로 돌아옵니다.
- 망치 모드 없이 무료 번역을 넣으면 KubeJS 스크립트와 FancyMenu 메뉴는 모드팩의 파일과 글만 다를 때 적용되고, CraftTweaker 스크립트는 적용되지 않습니다.
- 무료 번역을 넣은 뒤 남은 줄이 망치 모드만 표시할 수 있는 줄이면 번역이 "게임에 넣지 못했어요"로 끝납니다. 이미 넣은 무료 번역은 유지됩니다.
- 게임을 실행하는 동안 "되돌리기"를 누르면 "게임에서 바로 되돌렸어요"라고 표시하지만, 망치 모드가 표시하는 번역은 게임을 다시 시작해야 빠집니다.
- 2.2.0에서 Modrinth App, ATLauncher, GDLauncher, FTB App의 모드팩에 넣은 번역은 게임 버전이 1.20이나 1.20.1이 아니면 표시되지 않을 수 있습니다. "플레이"를 누르고 망치 모드를 추가하면 표시됩니다.
- 사용 한도를 기다리는 번역은 API 키로 연결한 다른 AI로 바로 바꿀 수 없습니다. 설정 → AI 연결에서 한도에 걸린 AI의 "연결 끊기"를 누르고, 번역 → 작업 → "진행 상황 보기"에서 "그만두기"를 누른 다음, 같은 작업에서 "이어서 번역하기" → "다른 AI 고르기"를 누릅니다. 이미 번역한 줄은 그대로 사용합니다.
- AI에 충전한 금액을 다 써서 멈춘 번역은 충전한 뒤 모루를 켜 두면 15분에서 1시간 안에 이어집니다. 바로 이어서 하려면 설정 → AI 연결에서 API 키 연결을 끊고 다시 연결합니다.

### 모드팩
- 한 번도 실행하지 않은 모드팩에서 모루로 리소스팩을 켜면 모드팩에 포함된 설정이 적용되지 않고 게임이 영어로 시작할 수 있습니다. 모드팩 폴더의 `options.txt`를 지우고 다시 실행한 다음 리소스팩을 다시 켭니다.
- 번역할 줄을 세는 동안 지운 모드팩은 "되돌리기"가 실패할 수 있습니다. 이 경우 설정 → 파일과 받기 → "모드팩 폴더"에서 "열기"를 누르고 `i` 폴더에서 알림에 표시된 이름의 폴더를 바탕 화면으로 옮긴 다음, "최근 지운 항목"에서 "되돌리기"를 누릅니다.

## 2.2.0으로 되돌리기

1. [2.2.0 설치 파일](https://github.com/moru-gg/moru-app/releases/download/v2.2.0/moru_2.2.0_x64-setup.exe)을 실행하고 "다음"을 두 번 누릅니다.
2. 모루 3 제거 창에서 "번역 작업과 설정도 지우기"를 선택하지 않고 "제거"를 누른 다음 "닫음"을 누릅니다.
3. 나머지 단계에서 "다음"을 누릅니다.

번역 작업, 설정, AI와 Discord 로그인은 유지됩니다. Microsoft 계정에서는 로그아웃됩니다. 모루 3에서 받은 모드팩은 `C:\Users\<사용자 이름>\moru`에 남으며 모루 2에는 표시되지 않습니다.

## 문제 신고

[Discord](https://discord.gg/UBkvjNgvYX)나 [Issues](https://github.com/moru-gg/moru-app/issues)에 신고합니다. 설정 → 일반 → "모루 기록"의 파일을 첨부합니다.

기록에는 모드팩 이름이 있고, 파일 오류가 있었으면 Windows 사용자 이름이 포함된 폴더 경로도 있습니다. 공개하고 싶지 않으면 그 부분을 지우고 첨부합니다.

## English

The first beta of moru 3. Windows only.

- Lists modpacks of other launchers, downloads modpacks from CurseForge and Modrinth and starts them
- Starts the game directly after signing in with a Microsoft account. Without signing in, the official launcher opens if it is installed
- Translates text hardcoded in mods. The [Mangchi mod](https://github.com/moru-gg/mangchi) is included and displays it in the game
- Uses the matching lines of a translation on moru.gg and translates only the rest. Requires a translation published with moru 2.0 or later
- Installed in place of moru 2. Translation jobs, settings and sign-ins are kept
- Not supported: macOS, Linux, Japanese and Chinese as app languages, exporting modpacks as CurseForge ZIPs, translating a single mod of a modpack that already has your translation

### Known issues
- Games don't start if the Windows user name has characters outside the language of Windows. Choose `C:\` in Settings → Files & downloads → "Modpack folder" → "Move"
- In modpacks for Minecraft versions below 1.21, FTB Quests text that Mangchi already shows translated can be counted as untranslated. Translating it again uses your AI: 12% and 39% of the lines in the two modpacks checked. If you haven't translated the modpack yourself and its quests are already translated in the game, uncheck "Quests" in "Translate" → "What to translate" before you start. This also leaves out quests that aren't translated yet
- Lines corrected in Review aren't in the game until you choose "Add your edits" in Translate → Jobs → "View result"
- On a translation shared with moru.gg, "Add your edits" says it was uploaded, but the edits stay on your computer. Choose "Upload your edits" on the same page
- A modpack holds one translation of your own at a time. "Add to game" on an older one in Translate → Jobs takes the current one out of the game. It stays in Jobs
- Without Mangchi, adding a free translation to a modpack you translated yourself replaces your lines that it also contains. "Undo" brings your lines back
- If the lines left after a free translation are ones only Mangchi can display, translating them ends with "Translation finished, but couldn’t be added to the game". The free translation stays in the game
- "Undo" while the game is running says "Reverted in the game right away", but text that Mangchi displays stays translated until you restart the game
- Translations added with 2.2.0 to modpacks of Modrinth App, ATLauncher, GDLauncher or FTB App may not appear unless the game is 1.20 or 1.20.1. Choose "Play" and add Mangchi to display them
- A translation waiting for a usage limit can't be switched directly to another AI connected with an API key. Choose "Disconnect" for the AI that hit its limit in Settings → AI connections, then "Stop" in Translate → Jobs → "View progress". Open the same job again and choose "Resume translation" → "Choose another AI". Lines already translated are kept
- A translation that stopped because your AI balance ran out resumes 15 minutes to an hour after you top up, while moru is open. To resume right away, disconnect the API key in Settings → AI connections and connect it again
- Turning on a resource pack in moru before the first start of a modpack can make the game start without the settings of the modpack and in English. Delete `options.txt` in the modpack folder, start the game again, then turn the resource pack on again
- Restoring a modpack can fail if it was deleted while its lines were being counted. In Settings → Files & downloads → "Modpack folder" → "Open", move the folder in `i` that the message names to the desktop, then choose "Restore" under "Recently deleted"

To return to 2.2.0, run the [2.2.0 installer](https://github.com/moru-gg/moru-app/releases/download/v2.2.0/moru_2.2.0_x64-setup.exe) and leave "Delete translations and settings too" unchecked in the uninstaller of moru 3. Microsoft accounts are signed out.
