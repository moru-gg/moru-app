# 명령줄

**한국어** | [English](cli_EN.md)

`moru` 명령은 화면 없이 번역, 검수, 등록을 실행합니다. 소스에서 빌드하여 사용합니다.

```bash
cargo build --release -p moru-cli    # target/release/moru 생성
```

## AI 설정

API 키는 AI 회사의 환경 변수로 지정하거나 `moru auth login`으로 저장합니다. 모델은 `제공자/모델` 형식으로 지정합니다.

```bash
moru llm providers                       # 제공자와 환경 변수 목록
moru llm models --provider anthropic     # 모델 목록
moru auth login anthropic                # API 키 저장
moru auth login openai-codex             # ChatGPT 로그인
```

## 번역

```bash
moru scan <모드팩>                                              # 텍스트가 있는 파일 목록
moru translate <모드팩> --target ko_kr --model <제공자/모델>    # 모드팩 번역
moru translate <맵> --target ko_kr --model <제공자/모델> --out <사본>
moru translate --resume <작업 ID>                               # 중단된 작업 재개
```

| 옵션 | 설명 |
|---|---|
| `--target` | 번역 언어. `ko_kr`, `ja_jp` 등 Minecraft 언어 코드 |
| `--source` | 원문 언어. 기본값 `en_us` |
| `--review` | 검수 범위. `full`: 전체 (기본값), `flagged`: 검사에 걸린 줄, `off`: 검수하지 않음 |
| `--review-model` | 검수 모델. 기본값은 번역 모델 |
| `--out` | 결과를 저장할 위치. 맵은 `.zip`으로 끝나면 ZIP으로 저장 |
| `--output` | 맵의 저장 방식. `overwrite`: 맵 전체, `pack`: 리소스팩만, `both`: 모두 |
| `--pack` | 맵과 함께 사용하는 리소스팩 |

- 모드팩의 결과는 작업 폴더의 `export`에 저장됩니다. 게임에 자동으로 적용되지 않습니다.
- 월드 폴더를 `--out` 없이 번역하면 원본 월드에 적용됩니다. `moru map undo <작업 ID>`로 되돌립니다. 리소스팩으로 모두 번역할 수 있는 맵은 리소스팩만 만듭니다.

## 검수

```bash
moru review <작업 ID> list --filter failed                    # 적용할 수 없는 줄 목록
moru review <작업 ID> replace <단어> <새 단어> > edit.json    # 일괄 변경 미리 보기
moru review <작업 ID> apply edit.json                         # 변경 적용
moru review <작업 ID> undo <번호>                             # 변경 되돌리기
moru review <작업 ID> --all                                   # AI로 전체 검수
moru review <작업 ID> export <폴더>                           # 게임에 적용할 파일 생성
```

## 등록

```bash
moru publish <작업 ID> --name <모드팩 이름> --web https://moru.gg
```

## 1.x 번역 메모리 가져오기

```bash
moru tm import-v1 [tm.sqlite3]
```

전체 옵션은 `moru <명령> --help`로 확인합니다.
