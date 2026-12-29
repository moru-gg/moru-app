<p align="center">
  <img src="docs/images/icon.png" alt="모루 로고" width="128" />
</p>

<h1 align="center">모루 (moru)</h1>

<p align="center">
  <strong>모드팩과 맵을 원하는 언어로</strong><br/>
  <em>Minecraft modpacks and maps in your language</em>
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
  <strong>한국어</strong> | <a href="README_EN.md">English</a>
</p>

---

모루는 마인크래프트 모드팩과 맵을 번역하는 데스크톱 앱입니다. 모드팩이나 맵에서 텍스트를 찾아 AI로 번역하고 게임에 적용합니다. [moru.gg](https://moru.gg)에 등록된 번역은 무료로 받아 적용합니다. 3.0 베타에는 모드팩을 받고 실행하는 런처가 추가되었습니다.

> **[다운로드](https://moru.gg/ko/download-app)** | **[moru.gg](https://moru.gg)** | **[망치 모드](https://github.com/moru-gg/mangchi)** | **[Discord](https://discord.gg/UBkvjNgvYX)**

<p align="center">
  <img src="docs/images/home-ko.webp" alt="내 모드팩 화면 (3.0 베타)" width="800" />
</p>

## 버전

| | [2.2.0](https://github.com/moru-gg/moru-app/releases/tag/v2.2.0) | [3.0.0-beta.1](https://github.com/moru-gg/moru-app/releases/tag/v3.0.0-beta.1) |
|---|---|---|
| 상태 | 안정 버전 | 베타 |
| 운영체제 | Windows, macOS | Windows |
| 앱 언어 | 한국어, 영어, 일본어, 중국어 | 한국어, 영어 |
| 모드팩, 맵, 이미지 번역 | 지원 | 지원 |
| 하드코딩된 텍스트 번역 | - | 지원 ([망치 모드](https://github.com/moru-gg/mangchi) 필요) |
| 모드팩 다운로드, 실행, 관리 | - | 지원 |

## Features

### Translation (번역)
- 모드팩: 언어 파일, 퀘스트, 안내서, 메뉴, 스크립트, 데이터팩
- 맵: 표지판, 책, 아이템, 몹 이름, 명령 블록, 함수, 데이터팩, 리소스팩
- 이미지: 벽에 걸린 지도, 메뉴 버튼, 안내서 그림의 글자
- 원문 언어, 번역 언어 선택: 한국어, 영어, 일본어, 중국어, 독일어, 스페인어, 프랑스어, 포르투갈어, 러시아어
- 전체 목록: [지원 형식](docs/formats.md)

### Quality (번역 품질)
- 모드팩의 세계관과 말투를 먼저 확인하고, 함께 표시되는 줄을 묶어서 번역
- 아이템, 퀘스트, 안내서의 이름 통일. 사용자 용어집을 가장 먼저 적용
- 다른 모델이 번역을 원문과 비교하여 수정. 검수 범위 선택 가능
- `%s`, `§a`, `$(item)` 등의 코드 유지. 코드가 맞지 않는 줄은 원문으로 표시
- 모드에 포함된 번역 유지. 모드팩이 업데이트되면 추가, 변경된 줄만 번역
- 줄 단위 수정, 다시 번역, 용어 일괄 변경. 표지판, 책, 채팅은 게임에 표시되는 모습으로 확인

<p align="center">
  <img src="docs/images/review-ko.webp" alt="맵 번역 검수 화면 (3.0 베타)" width="800" />
</p>

### Launcher (런처, 3.0 베타)
- Modrinth 모드팩 검색, 다운로드
- CurseForge, Modrinth App, Prism Launcher, FTB App, ATLauncher, GDLauncher의 모드팩을 자동으로 찾아 원래 폴더에서 실행. MultiMC는 폴더를 한 번 지정
- Microsoft 계정으로 로그인하여 바로 실행. 로그인하지 않으면 공식 런처로 실행
- Forge, NeoForge, Fabric, Quilt, Java 자동 설치
- 모드 추가, 업데이트, 끄기
- 모루에서 받은 모드팩의 버전 변경, 되돌리기. 변경 전 월드 백업
- 모드팩 만들기, 가져오기, 내보내기 (`.mrpack`, Prism Launcher와 MultiMC의 ZIP)

## 설치

| 운영체제 | 파일 |
|---|---|
| Windows | `moru_2.2.0_x64-setup.exe` |
| macOS (Apple Silicon) | `moru_2.2.0_aarch64.dmg` |
| macOS (Intel) | `moru_2.2.0_x64.dmg` |
| Windows (베타) | `moru_3.0.0-beta.1_x64-setup.exe` |

[다운로드 페이지](https://moru.gg/ko/download-app)나 [Releases](https://github.com/moru-gg/moru-app/releases)에서 받습니다. Linux는 소스에서 빌드합니다.

- 설치 파일에 코드 서명이 없습니다. Windows의 PC 보호 창에서는 "추가 정보" → "실행"을 선택합니다. macOS에서는 시스템 설정의 개인정보 보호 및 보안에서 "그래도 열기"를 선택합니다.
- 업데이트는 자동으로 다운로드되고 앱을 다시 시작할 때 설치됩니다. 2.2.0은 베타를 알리지 않습니다.
- 베타는 2.2.0이 설치된 위치에 설치되며 번역 작업, 설정, 로그인을 유지합니다. 2.2.0으로 되돌리는 방법은 [릴리스 노트](https://github.com/moru-gg/moru-app/releases/tag/v3.0.0-beta.1)에 있습니다.

### 모루 1.x

1.6.0이 마지막 버전입니다. 2.x는 별도의 앱으로 설치되며 1.x의 작업, 설정, API 키를 가져오지 않습니다. 1.x로 번역한 모드팩의 번역은 유지됩니다.

번역 메모리는 2.2.0의 설정 → 도구 모음 → "이전 모루의 번역 가져오기"에서 `tm.sqlite3`를 선택하여 가져옵니다. 파일은 Windows의 `%LOCALAPPDATA%\moru\moru`, macOS의 `~/Library/Application Support/moru`에 있습니다.

## 사용법

1. 모드팩이나 맵을 선택합니다. 다른 런처의 모드팩은 자동으로 표시되며, 폴더와 ZIP은 창에 끌어다 놓습니다.
2. moru.gg에 같은 버전의 번역이 있으면 무료로 적용합니다.
3. 등록된 번역이 없으면 줄 수, 예상 시간, 비용을 확인하고 번역을 시작합니다.
4. 번역이 끝나면 게임에 적용됩니다. 되돌리면 변경된 파일이 복원됩니다.

사용 한도 초과, 인터넷 연결 끊김, 앱 종료로 중단된 번역은 이어서 진행됩니다. 화면 없이 사용하는 `moru` 명령은 [명령줄](docs/cli.md)에 있습니다.

## AI 연결

직접 번역하려면 다음 중 하나가 필요합니다.

| 연결 | 지원 | 비용 |
|---|---|---|
| 구독 | ChatGPT (무료 요금제 포함) | 추가 비용 없음 |
| API 키 | OpenAI, Anthropic, Google Gemini, DeepSeek, OpenRouter | 사용량에 따라 AI 회사에 지불 |
| 컴퓨터에서 실행하는 모델 | Ollama, LM Studio, vLLM, llama.cpp, LiteLLM | 무료 |
| 직접 지정한 서버 | OpenAI 호환 서버 | 서버에 따라 다름 |

2.2.0은 xAI, Mistral, Groq, Qwen, Kimi, GLM, MiniMax 등의 API 키도 지원합니다. API 키는 운영체제의 암호 저장소에 저장됩니다.

## 비용

- 번역을 시작하기 전에 최대 비용을 표시합니다. 최대 비용을 넘는 요청은 보내지 않고 중단합니다.
- 실패한 요청에 청구된 비용도 포함하여 계산합니다. 요청 중에 앱이 강제로 종료되면 기록되지 않을 수 있습니다.
- 구독 한도를 모두 사용하면 초기화될 때까지 기다리거나 다른 AI로 이어서 번역합니다.
- 단가를 알 수 없는 모델은 "단가 미확인"으로 표시되며 최대 비용을 적용할 수 없습니다.
- "느긋하게"를 선택하면 Anthropic, OpenAI의 배치 API를 사용합니다. 비용은 약 절반이며 최대 하루가 걸립니다.

## 공유

번역을 moru.gg에 등록하면 누구나 무료로 받을 수 있습니다. 계정은 필요하지 않습니다. Discord로 로그인하면 등록한 번역에 이름이 표시되고 나중에 삭제할 수 있습니다.

| 대상 | 등록하는 내용 |
|---|---|
| 모드팩 | 리소스팩, 덮어쓸 파일, 모드별 번역, [`moru.lock`](docs/moru-lock.md), 모드팩의 이름과 버전, 사용한 AI 이름 |
| 맵 | 번역한 줄과 이미지, 맵의 이름과 버전, 사용한 AI 이름 |

- 모드팩의 이미지, 맵 파일, 맵의 원문은 등록하지 않습니다.
- 2.2.0은 번역이 끝나면 자동으로 등록하며 설정에서 끌 수 있습니다. 3.0 베타는 등록하기 전에 확인합니다.

## 알려진 문제

- 3.0 베타는 CurseForge에서 모드팩을 직접 받을 수 없습니다. CurseForge 앱에서 받은 모드팩은 실행할 수 있습니다.
- 스크립트가 실행 중에 조합하는 텍스트는 번역하지 않고 목록에 표시합니다.
- 이미 생성된 구조물의 텍스트는 번역되지 않습니다.
- 베드락 에디션 월드와 마인크래프트 1.2보다 이전 버전에서 저장한 월드는 지원하지 않습니다.

## 빌드

### Requirements
- Rust (`rust-toolchain.toml`의 버전), C 컴파일러
- 모루 2: [Bun](https://bun.sh)

```bash
cargo test                                    # 번역 엔진 테스트
cargo build --release -p moru-cli             # target/release/moru 생성
(cd desktop && cargo run)                     # 모루 3 실행
(cd app && bun install && bun x tauri dev)    # 모루 2 실행
```

직접 빌드한 앱은 번역을 moru.gg에 등록하지 않습니다.

## Project Structure

```
moru-app/
├── crates/      # 번역 엔진, 런처, AI 연결, 명령줄 (Rust)
├── desktop/     # 모루 3 화면 (GPUI)
├── app/         # 모루 2 (Tauri, Svelte)
├── design/      # 색상, 글꼴 토큰
├── golden/      # 1.4.0의 처리 결과 (테스트 기준)
├── contracts/   # moru.gg API 명세
├── scripts/     # 빌드, 릴리스 스크립트
└── docs/        # 문서
```

망치 모드와 공유하는 추출, 렌더링 엔진은 [`mangchi`](https://github.com/moru-gg/moru-app/tree/mangchi) 브랜치에 있습니다. 모루 1.x의 소스는 [`v1.4.0`](https://github.com/moru-gg/moru-app/tree/v1.4.0) 태그에 있습니다.

## Contributing

기여 환영합니다. 버그 신고에는 오류 메시지 원문과 모드팩의 이름, 버전을 적습니다. 개발 환경과 코드 구조는 [CONTRIBUTING.md](CONTRIBUTING.md)에 있습니다. 번역은 이 저장소가 아닌 moru.gg에서 받습니다.

## Special Thanks

- [TheOnlyMann](https://github.com/TheOnlyMann) (맵 번역)
- [StrawberrySushi_](https://github.com/Strawberry-Sushi) (모드팩 번역)
- moru.gg에 번역을 등록한 기여자분들

## Third Party

모루에 포함된 다른 프로젝트의 코드와 데이터는 [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES)에 있습니다.

## Notice

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

## License

[MIT License](LICENSE) — Copyright (c) 2026 Moru contributors
