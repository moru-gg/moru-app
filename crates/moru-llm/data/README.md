# 모델 목록

[oh-my-pi](https://github.com/can1357/oh-my-pi) (MIT)의 `6b96042` 커밋(2026-11-24)에서 가져온 데이터입니다. 라이선스는 [THIRD_PARTY_NOTICES](../../../THIRD_PARTY_NOTICES)에 있습니다.

| 파일 | 원본 | 내용 |
|---|---|---|
| `models.json` | `packages/catalog/src/models.json` | 모델별 프로토콜, 주소, 컨텍스트 크기, 최대 출력, 100만 토큰당 단가(캐시 포함), 추론 단계, 입력 종류. 압축된 형식이며 `src/catalog.rs`에서 해석 |
| `rules.json` | `packages/catalog/src/compat/rules.json` | 제공자별 기본 모델, API 키의 환경 변수, 키가 필요 없는 제공자, 로그인 설명 |

- 두 파일은 빌드할 때 crate에 포함됩니다.
- `models.json`은 원본과 같습니다. `rules.json`에서는 `anthropic` 로그인을 제외합니다. Claude 구독은 설치된 Claude Code를 실행하여 사용합니다(`src/claude_code`).

## 갱신

1. oh-my-pi를 받아 사용할 커밋으로 이동한 후 데이터를 복사합니다.

   ```bash
   OMP=<oh-my-pi 폴더>
   cp "$OMP/packages/catalog/src/models.json" crates/moru-llm/data/
   jq -c 'del(.auth.providers[] | select(.id == "anthropic"))' "$OMP/packages/catalog/src/compat/rules.json" \
     > crates/moru-llm/data/rules.json
   ```

2. 이 문서의 커밋을 변경합니다.
3. `cargo test -p moru-llm`을 실행합니다.

`tests/fixtures`에는 oh-my-pi의 스트림 코드가 생성한 결과가 있습니다. 해당 코드가 변경되면 `tests/fixtures/record.ts`로 다시 생성합니다. oh-my-pi 폴더에 `bun install`과 `pi-natives` 애드온이 필요합니다.
