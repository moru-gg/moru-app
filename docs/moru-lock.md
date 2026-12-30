# moru.lock

**한국어** | [English](moru-lock_EN.md)

번역한 줄의 번역, 출처, 원문의 해시를 기록하는 JSON 파일입니다. 모드팩이 업데이트되었을 때 다시 번역할 줄을 찾고, 다른 사람의 번역을 이어서 작업하는 데 사용합니다.

## 저장 위치

- 번역 작업 폴더와 내보내기 폴더
- moru.gg에 등록한 번역: `https://moru.gg/api/packs/<ID>/lock`
- moru.gg에 등록한 모드별 리소스팩의 내부. 해당 모드의 줄만 포함하며 모드팩과 AI의 이름은 포함하지 않습니다.

모드팩 폴더, 모드팩의 리소스팩과 덮어쓸 파일에는 저장하지 않습니다.

## 용도

- 모드팩 업데이트: 원문이 같은 줄은 번역을 유지하고, 추가되거나 변경된 줄만 번역합니다. 변경된 줄은 이전 번역을 참고합니다. 이전 버전의 모드팩은 필요하지 않습니다.
- 번역 이어서 하기: moru.gg에 등록된 `moru.lock`을 받아 같은 모드팩의 번역을 이어서 작업합니다.
- 번역 합치기: 같은 줄이 두 파일에 있으면 `review`, `hand`, `tm`, `model` 순으로 선택합니다. 원본 파일의 버전이 다르면 첫 번째 파일의 번역을 유지하고 충돌로 표시합니다.

## 형식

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

| 항목 | 설명 |
|---|---|
| `lockfileVersion` | 형식 버전. 지원하지 않는 버전은 읽지 않음 |
| `moru` | 파일을 저장한 모루의 버전 |
| `source`, `target` | 원문 언어, 번역 언어 |
| `modpack` | 모드팩의 CurseForge ID, 버전, 이름 (선택) |
| `glossary` | 사용한 용어집의 버전 (선택) |
| `files` | 번역한 파일. `resourcepack/`은 리소스팩의 파일, `overrides/`는 모드팩 폴더에 덮어쓸 파일 |
| `files`의 `source` | 원본 파일의 해시 |
| `entries` | 키별 원문의 해시, 번역, 출처. AI 번역은 모델 이름 포함 |

| 출처 | 설명 |
|---|---|
| `model` | AI 번역 |
| `tm` | 번역 메모리에서 재사용 |
| `hand` | 직접 입력 |
| `review` | 검수 완료 |

- 해시는 64비트 xxHash3의 16진수 값입니다. 원문은 저장하지 않습니다.
- 파일과 키는 정렬하여 저장하며, 번역 하나가 한 줄을 차지합니다. 같은 번역은 항상 같은 파일로 저장됩니다.

## 명령

```bash
moru lock show moru.lock                                 # 내용 요약
moru lock plan --lock moru.lock --entries scan.json      # 재사용, 변경, 추가, 삭제된 줄 수
moru lock merge mine.lock theirs.lock -o moru.lock       # 두 파일 합치기
```

`plan`의 입력은 `{"파일": {"키": "원문"}}` 형식의 JSON입니다. `merge`는 충돌이 있어도 결과를 저장하고 종료 코드 1을 반환합니다.
