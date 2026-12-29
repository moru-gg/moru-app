# 모루 3 화면

**한국어** | [English](README_EN.md)

[GPUI](https://github.com/zed-industries/gpui)로 그리는 모루 3의 창입니다. 번역과 게임 실행은 `../crates`의 엔진이 처리합니다.

| 폴더 | 역할 |
|---|---|
| `ui/` | 색상, 글꼴, 버튼, 목록, 표, 입력란, 이미지 등의 구성 요소. 문구와 데이터는 포함하지 않음 |
| `frame/` | 창과 상단 막대, 화면 이동, 한국어와 영어 문구, 화면의 데이터 연결, 화면 캡처 |
| `screens/<이름>/` | 화면. 화면마다 별도의 crate |
| `engine/` | 화면에 표시할 데이터 관리, 화면에서 요청한 작업 실행 |
| `app/` | 프로그램. 화면 배치(`src/screens.rs`), 창(`src/front.rs`) |
| `installer/` | Windows 설치 파일, macOS 앱, Linux 패키지용 `.desktop` 파일. `moru://` 링크 연결 포함 |

## 실행

```bash
cargo run                                                # 컴퓨터의 모드팩으로 실행
MORU_ROOT=<폴더> cargo run                               # 다른 데이터 폴더 사용
MORU_SAMPLE=1 cargo run --features moru-window/sample    # 예시 데이터로 실행
cargo test --workspace
```

| 환경 변수 | 시점 | 설명 |
|---|---|---|
| `MORU_MANGCHI=<jar>` | 빌드 | [망치 모드](https://github.com/moru-gg/mangchi) 포함 |
| `MORU_UPDATER_PUBKEY=<공개 키>` | 빌드 | 업데이트 확인. 지정하지 않으면 확인하지 않음 |
| `MORU_UPLOADS_TO=moru.gg` | 빌드 | moru.gg에 번역 등록. 배포용 빌드에서만 사용 |
| `MORU_SITE=<주소>` | 실행 | moru.gg 대신 사용할 서버. 예: `http://127.0.0.1:5190` |
| `MORU_FEED=<주소>` | 실행 | 업데이트 정보를 받을 주소 |
| `MORU_SHOWS=files` | 실행 | 망치가 있는 모드팩에도 번역을 파일로 적용 |

## 화면 추가

예시는 `screens/check`입니다. 화면의 crate는 다음 파일로 구성합니다.

- `data.rs`: 화면에 표시할 데이터, 데이터를 읽는 `trait Source`, 화면에서 요청하는 작업 `enum Act`
- `sample.rs`: 예시 데이터를 반환하는 `Source`. 테스트, 화면 캡처, `sample` 기능에서만 사용
- `words.rs`: 화면의 문구. `Word("한국어", "English")`로 정의하고 `.say(cx)`로 현재 언어의 문구를 사용. 여러 화면의 공통 문구는 `moru_frame::words`에 추가
- `shots.rs`: [캡처](#화면-캡처)할 화면 상태
- `lib.rs`와 나머지 파일: 화면. `Desk`에서 데이터를 읽고 작업을 요청

  ```rust
  let pack = self.desk.read(cx).pack(&self.id);
  button("retry", words::RETRY.say(cx))
      .danger()
      .icon(Icon::Refresh)
      .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Retry, cx)))
  ```

`Desk`의 데이터가 변경되면 화면을 다시 그립니다. 작업이 반환한 문구는 창 아래에 표시됩니다. 열린 패널, 선택한 필터와 같은 표시 상태는 화면에만 저장합니다.

다른 화면으로 이동할 때는 `self.shell.update(cx, |shell, cx| shell.go(Place::Browse, window, cx)).ok()`를 사용합니다.

## 데이터 연결

예시는 `engine/src/home.rs`입니다. `Engine`은 창의 스레드에서 모든 데이터를 관리합니다. 화면마다 `Desk`를 만드는 함수가 있으며, `app/src/screens.rs`에서 화면과 연결합니다.

```rust
pub fn home(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Packs, Changed::Work];
    connect::<dyn Source, _>(engine, cx, of, library, |shows, ask| Box::new(Home { shows, ask }))
}
```

- `library(&Engine, &App) -> Library`: 화면에 표시할 데이터를 반환합니다. `of`의 항목이 변경될 때 호출되며, 결과가 달라진 경우에만 화면을 다시 그립니다. 시간이 걸리는 작업은 실행하지 않습니다.
- `Source`: `shows`와 `ask`만 저장합니다. 최근 데이터는 `shows.now()`로 읽고, 작업은 `self.ask.of(move |engine, cx| engine.play(&id, door, cx))`로 요청합니다.
- 키로 조회하는 데이터(로더 버전, 모드팩 페이지 등): 데이터가 없으면 `Engine`에 요청하고 조회 중으로 표시합니다.
- 시간이 걸리는 작업: `engine.work(async move || launcher.games(&cancel).await, cx, |engine, games, cx| …)`로 실행합니다. 첫 번째 클로저는 다른 스레드에서, 두 번째 클로저는 창의 스레드에서 실행됩니다. 결과를 저장한 후 `cx.emit(Changed::Games)`으로 변경을 알립니다.
- 진행 상황을 표시하고 중단할 수 있는 작업: `Job`(`engine/src/jobs.rs`)으로 실행합니다. `worker.tell()`로 진행 상황을 전달하며, 다시 시작하면 중단된 위치부터 이어서 진행해야 합니다.

  ```rust
  let job = Job::new(id, name, async move |worker| {
      worker.launcher.go_on(&id, worker.tell(), &worker.cancel).await
  });
  engine.begin(job.download().then(|engine, id, cx| …), cx);
  ```

  | 메서드 | 설명 |
  |---|---|
  | `download()` | 다운로드 목록에 추가하고 순서대로 실행 |
  | `then`, `failed`, `given_up` | 완료, 실패, 취소 시 실행 |
  | `made` | 작업 중에 새 모드팩이 생성될 때마다 실행 |

- 네트워크 오류: `engine.met(&error, cx)`로 전달합니다. 창에 오프라인 상태가 표시되고, 연결되면 대기 중인 작업이 다시 시작됩니다.
- 알림 문구: `engine.say(words, cx)`로 표시합니다.
- 네트워크 이미지: `engine.picture(url)`로 요청합니다. 이미지를 받으면 `Changed::Pictures`가 전달됩니다.

## 구성 요소

색상은 `cx.colors()`의 토큰(`surface`, `fg_muted`, `sage` 등)을 사용합니다. 이미지 위의 글자처럼 테마와 관계없는 색상은 `art::fg()`를 사용합니다. 화면 코드에 색상 값을 직접 적지 않습니다.

주요 구성 요소입니다. 전체 목록은 `ui/src`에 있습니다.

| 이름 | 설명 |
|---|---|
| `text("…")` | 텍스트. `.style(Type::NOTE)`로 스타일을 지정하고 `.size(12.5)`, `.semibold()`, `.tabular()`, `.color(p.fg_muted)`로 변경. 여러 줄은 `.wrap()`, 말줄임은 `.ellipsis()`, 일부 글자의 스타일은 `.span(words, weight, color)` |
| `button`, `icon_button`, `chip`, `tab`, `switch`, `sides`, `toggle`, `checkbox` | 조작 요소. 마우스, 키보드, 화면 낭독기 지원 포함. 버튼 종류는 `.primary()`(화면에 하나), `.ghost()`, `.danger()`, `.small()`, `.large()`, `.icon(…)`으로 지정 |
| `pressable` | 직접 만드는 행, 카드, 썸네일. `Touch::on(id, window, cx)`의 `shade(alone, over)`로 색상, `ring(radius, cx)`로 포커스 테두리 지정 |
| `pill`, `dot`, `progress`, `plate`, `notice`, `game_chip` | 상태 표시. `Mood`로 색상 지정 |
| `page(id, &handle)`, `scroll(id, &handle)` | 전체가 스크롤되는 페이지, 일부가 스크롤되는 영역. `ScrollHandle`은 화면에 저장 |
| `rows(id, count, revision, height, build)` | 긴 목록. 보이는 행만 생성. 행의 순서나 내용이 변경되면 `revision` 변경 |
| `table(width, columns, rows)` | 표. 열 너비 자동 계산, 제목 행 고정 |
| `Field` | 입력란. `cx.new(\|cx\| Field::new(id, hint, window, cx).search())`. 조합 중인 글자를 포함하여 입력할 때마다 `FieldEvent::Changed` 전달. API 키는 `.secret()` |
| `picture(path)` | 영역을 채우는 이미지. `.focus(62., 45.)`, `.round(9.)`, `.pixelated()`. 흐림, 그라데이션 등의 효과는 `.finished(Finish::new(name, function))` |
| `drawer(id, width, open)` | 페이지 위에 열리는 옆 패널. `page`의 안이 아닌 옆에 배치 |
| `shade_down`, `shade_right`, `scrim_side`, `scrim_bottom` | 그라데이션 |
| `Moving` | 애니메이션 값. `go(1., cx)`로 시작하고 프레임마다 `frame(window, cx)` 호출. 시간은 `FAST`, `BASE`, `ZOOM`, `FADE`. 동작 줄이기 설정 지원 |
| `fitted(build)` | 크기를 먼저 알아야 만들 수 있는 요소 |
| `Room::of(window)` | 창 너비 구분. `room.pick(compact, normal, wide)` |

## 키보드

조작 요소는 그린 순서대로 `Tab`, `Shift+Tab`으로 이동하고 `Enter`, `Space`로 실행합니다. 화면 전용 단축키는 `actions!`, `cx.bind_keys`, `.on_action`으로 추가하고 별도의 `key_context`를 사용합니다. 문자를 입력하는 키는 입력란 밖에서만 단축키로 사용합니다.

## 브라우저와 다른 점

- 배치는 정수 픽셀 단위입니다. 텍스트의 세로 위치가 시안과 1픽셀 다를 수 있습니다.
- `overflow_hidden`은 직사각형으로 자릅니다. 둥근 모서리에 닿는 요소에는 `.rounded_t(…)`를 지정합니다. 테두리가 있는 상자 안에서는 바깥 모서리보다 1픽셀 작게 지정합니다.
- 텍스트 줄 안의 아이콘은 `line_icon`, flex 행의 아이콘은 `icon`을 사용합니다.
- flex 자식은 `.min_w_0()`을 지정해야 내용보다 작아집니다.
- 마우스, 스크롤, 포커스, 클릭 상태가 있는 요소에는 같은 부모 안에서 고유한 id가 필요합니다.
- 요소의 `transform`은 지원하지 않습니다. `Text::scaled`나 크기 변경을 사용합니다.

## 화면 캡처

화면 상태는 `shots.rs`에 한 줄씩 정의하며, 디스플레이 없이 이미지로 저장할 수 있습니다.

```rust
shot("mods-failed", Place::Pack("craft-to-exile-2".into(), Tab::Mods))
    .data(|sample| sample.fail())                                  // 데이터 변경
    .then(|screen: &mut PackScreen, window, cx| screen.unfold(cx)) // 화면 조작
    // .after(110): 마지막 조작의 애니메이션에서 110ms가 지난 상태
```

```bash
cargo run -p moru-pack --features shots --example pack-shots -- --only mods-failed --size 900x600 --tone light
```

`--size`와 `--tone`을 생략하면 1280×800과 900×600을 어두운 테마와 밝은 테마로 저장합니다. 다른 옵션은 `--english`, `--scale 2`, `--out <폴더>`입니다. Linux에서는 Vulkan이 필요하며, 그래픽 카드가 없으면 Mesa `lavapipe`를 사용합니다.
