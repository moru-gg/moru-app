# Contributing to moru

**한국어** | [English](CONTRIBUTING_EN.md)

버그 신고, 파일 형식과 런처 추가, 번역 품질 개선을 환영합니다. 번역은 이 저장소가 아닌 [moru.gg](https://moru.gg)에서 등록하고 수정합니다. 게임 안에서 번역을 표시하는 모드는 [망치](https://github.com/moru-gg/mangchi) 저장소에 있습니다.

질문은 [Issues](https://github.com/moru-gg/moru-app/issues)와 [Discord](https://discord.gg/UBkvjNgvYX)에서 한국어와 영어로 받습니다.

## 버그 신고

[이슈](https://github.com/moru-gg/moru-app/issues)에 다음 내용을 적습니다.

- 모루 버전, 운영체제
- 모드팩이나 맵의 이름과 버전
- 오류 메시지 원문, 문제가 표시된 화면의 스크린샷
- 로그 파일. 3.0은 설정 → 일반 → 모루 기록, 2.2.0은 설정 → 런처 · 저장소 → 기록 파일에 있습니다.

## 개발 환경

```bash
git clone https://github.com/moru-gg/moru-app.git
cd moru-app
cargo test -p moru-core --lib
```

AI 계정과 게임 없이 빌드하고 테스트할 수 있습니다. Rust는 [rustup](https://rustup.rs)으로 설치합니다. C 컴파일러는 운영체제에 따라 다음을 설치합니다.

| 운영체제 | 설치 |
|---|---|
| Windows | [Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)의 "C++를 사용한 데스크톱 개발" |
| macOS | `xcode-select --install` |
| Linux | `sudo apt install build-essential` |

이 문서의 명령은 Windows에서 Git Bash로 실행합니다.

### 모루 3 실행

```bash
cd desktop
MORU_SAMPLE=1 cargo run --features moru-window/sample    # 예시 데이터로 실행
MORU_ROOT=<폴더> cargo run                               # 설치된 모루와 다른 폴더 사용
```

Linux에서는 Vulkan을 지원하는 그래픽 드라이버와 다음 패키지가 필요합니다.

```bash
sudo apt install pkg-config cmake libfontconfig-dev libfreetype-dev libwayland-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev
```

## 코드 구조

| 폴더 | 역할 |
|---|---|
| `crates/moru-core` | 텍스트 추출, 번역 적용, 리소스팩 생성, `moru.lock` |
| `crates/moru-translate` | 번역과 검수, 중단된 작업 재개 |
| `crates/moru-llm` | AI 연결, 모델 목록, 비용 계산 |
| `crates/moru-launcher` | 게임과 모드 로더 설치, 실행, 다른 런처의 모드팩 검색 |
| `crates/moru-runtime` | 번역 작업 저장, 게임에 적용 |
| `crates/moru-picture`, `moru-recipe` | 이미지 속 글자 번역 |
| `crates/moru-agent` | 도구를 사용하는 AI 실행 |
| `crates/moru-login` | 브라우저 로그인, 암호 저장소 |
| `crates/moru-web-client` | moru.gg API |
| `crates/moru-cli` | `moru` 명령 |
| `crates/moru-wasm` | 브라우저의 맵 번역 (moru.gg) |
| `desktop` | 모루 3 화면. 별도의 Cargo workspace |
| `app` | 모루 2 화면. `app/src-tauri`의 번역 작업 관리는 모루 3에서도 사용 |

모루 3의 화면을 만드는 방법은 [desktop/README.md](desktop/README.md)에 있습니다.

## 파일 형식 추가

다음 명령은 모루가 읽는 파일과 텍스트 수를 출력합니다. 추가할 파일이 목록에 없거나 텍스트 수가 다른지 먼저 확인합니다.

```bash
cargo run -q -p moru-cli -- scan <모드팩 폴더>
```

### 모드의 설정 파일

`config` 폴더의 JSON에서 텍스트의 위치가 정해져 있으면 `crates/moru-core/src/structured/datapack/names.rs`의 `CONFIGS`에 파일 이름과 텍스트 경로만 추가합니다.

### 새로운 형식

1. `crates/moru-core/src/structured`에 파일을 만들고 다음 함수를 작성합니다. 예시는 `menu.rs`입니다.
   - `accepts`: 경로로 대상 파일을 선택합니다.
   - `extract`: 텍스트와 키를 추출합니다.
   - `check`: 파일에 저장할 수 없는 번역을 거절합니다.
   - `apply`: 번역을 원래 위치에 저장합니다.
2. 다음 위치에 형식을 등록합니다.
   - `handlers.rs`: `Handler`, `REGISTRY`
   - `structured.rs`: `extract`, `apply`
   - `structured/rules.rs`: `refusals`
   - `crates/moru-translate/src/scope.rs`: `TextKind::read_by`
3. `scanner/cache.rs`의 `SCHEMA`를 1 올립니다.
4. 직접 만든 예시 파일로 테스트를 작성합니다.

구현 시 다음 조건을 지킵니다.

- 화면에 표시되는 텍스트만 추출합니다. ID, 명령어, 파일 이름은 제외합니다.
- 번역하지 않은 부분은 공백과 줄바꿈까지 원본과 같아야 합니다. 번역이 없으면 파일을 변경하지 않습니다.
- 키는 파일 안에서 중복되지 않아야 합니다. 모드팩이 업데이트되어도 같은 텍스트는 같은 키를 사용합니다.
- 읽을 수 없는 파일은 원인을 적은 오류를 반환합니다.

## 런처 추가

다른 런처의 모드팩을 찾는 코드는 `crates/moru-launcher/src/elsewhere.rs`와 `elsewhere/records.rs`에 있습니다. 다른 런처의 폴더는 읽기만 합니다.

1. `Other`에 런처를 추가하고 `Folders::roots`에 운영체제별 폴더를 추가합니다.
2. `records.rs`의 `read`에 이 런처의 파일을 구분하는 조건을 추가합니다.
3. 모드팩의 이름, 게임 버전, 모드 로더, 게임 폴더를 읽는 함수를 작성합니다. 게임 버전을 알 수 없는 모드팩은 표시하지 않습니다.
4. 모드팩을 복사할 때 제외할 런처의 파일 이름을 `THEIRS`에 추가합니다.
5. `elsewhere/tests.rs`에 테스트를 추가합니다. 예시는 `packs_of_ftb_atlauncher_and_gdlauncher_are_told_apart`입니다.

파일 형식은 런처가 저장한 파일을 보고 확인합니다. GPL 라이선스인 런처의 코드는 사용하지 않습니다.

## AI 추가

OpenAI 호환 서버는 코드 변경 없이 사용할 수 있습니다. 모델과 단가 목록(`crates/moru-llm/data`)은 [oh-my-pi](https://github.com/can1357/oh-my-pi)에서 가져오므로 새 모델은 해당 저장소에 추가합니다. 갱신 방법은 [data/README.md](crates/moru-llm/data/README.md)에 있습니다.

다른 프로토콜은 `crates/moru-llm/src/wire`에 추가합니다. 테스트는 저장된 응답을 사용하며 실제 서버에 연결하지 않습니다. 정상 응답, 중단된 응답, 잘못된 키, 사용 한도 초과를 포함합니다.

구독 로그인은 AI 회사가 다른 프로그램의 사용을 허용하는 경우에만 추가합니다.

## 번역 언어 개선

언어별 번역 지침은 `crates/moru-translate/src/prompt/languages.rs`에 있습니다. 한국어, 영어, 일본어, 중국어, 독일어, 프랑스어, 스페인어, 포르투갈어, 러시아어의 지침이 있으며, 나머지 언어는 공통 지침을 사용합니다.

- 플레이어를 부르는 말, 버튼과 설명의 문체, 이름 표기, 문장 부호를 영어로 적습니다. 예시는 해당 언어로 적습니다.
- 게임의 공식 번역을 기준으로 합니다.
- PR에 같은 모델로 번역한 변경 전후 결과를 첨부합니다.

코드를 수정하지 않고 이슈에 지침을 적어도 됩니다.

## Pull Request

- 규모가 큰 작업은 시작하기 전에 이슈를 엽니다.
- `main` 브랜치로 보냅니다. PR 하나에는 변경 하나만 포함합니다.
- 제출 전에 다음 명령을 실행합니다. CI도 같은 검사를 실행합니다.

  ```bash
  cargo fmt --all --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  cargo run -p moru-cli -- golden check
  ```

- `moru-core`를 변경하면 `cargo clippy -p moru-wasm --target wasm32-unknown-unknown -- -D warnings`도 실행합니다. 대상은 `rustup target add wasm32-unknown-unknown`으로 설치합니다.
- `desktop`과 `app/src-tauri`를 변경하면 해당 폴더에서 `cargo test --workspace`를, `app`을 변경하면 `bun run check`와 `bun run test`를 실행합니다.
- `golden check`는 1.4.0의 결과와 비교합니다. 결과가 달라지는 것이 맞으면 `golden`을 수정하고 PR에 이유를 적습니다.
- 커밋 메시지는 종류와 변경 내용을 한 줄로 적습니다. 예: `fix: FancyMenu 버튼 번역 누락 수정`, `docs: 지원 형식 갱신`. 영어도 가능합니다.
- 설명과 동작의 일치, 확인한 모드팩, 변경 전에는 실패하는 테스트를 검토합니다. 화면 변경은 스크린샷을 첨부합니다.
- CI를 통과하고 메인테이너 한 명이 승인하면 병합합니다. 사소한 수정은 메인테이너가 직접 반영합니다.

다음은 받지 않습니다.

- GPL, LGPL, AGPL 코드. 문장 단위로 옮겨 쓴 코드도 포함합니다.
- 모드, 모드팩, 맵, 게임의 파일. 테스트에는 직접 만든 예시를 사용합니다.
- API 키, 토큰, 개인 정보가 포함된 로그
