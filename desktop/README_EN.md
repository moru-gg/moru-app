# Screens of moru 3

[한국어](README.md) | **English**

The window of moru 3, drawn with [GPUI](https://github.com/zed-industries/gpui). Translation and starting games are handled by the engine in `../crates`.

| Folder | Purpose |
|---|---|
| `ui/` | Components such as colors, fonts, buttons, lists, tables, input fields and images. Contains no words and no data |
| `frame/` | Window and top bar, navigation, Korean and English words, data connection of the screens, screen captures |
| `screens/<name>/` | Screens. A separate crate for each |
| `engine/` | Manages the data shown on the screens and runs the actions they request |
| `app/` | Program. Placement of the screens (`src/screens.rs`), window (`src/front.rs`) |
| `installer/` | Windows installer, macOS app, `.desktop` files for Linux packages. Includes the handling of `moru://` links |

## Running

```bash
cargo run                                                # Runs with the modpacks on the computer
MORU_ROOT=<folder> cargo run                             # Uses a different data folder
MORU_SAMPLE=1 cargo run --features moru-window/sample    # Runs with sample data
cargo test --workspace
```

| Environment variable | When | Description |
|---|---|---|
| `MORU_MANGCHI=<jar>` | Build | Includes the [Mangchi mod](https://github.com/moru-gg/mangchi) |
| `MORU_UPDATER_PUBKEY=<public key>` | Build | Checks for updates. Without it, no check is made |
| `MORU_UPLOADS_TO=moru.gg` | Build | Publishes translations on moru.gg. Only used for release builds |
| `MORU_SITE=<address>` | Run | Server used instead of moru.gg, for example `http://127.0.0.1:5190` |
| `MORU_FEED=<address>` | Run | Address of the update information |
| `MORU_SHOWS=files` | Run | Applies translations as files, also in modpacks with Mangchi |

## Adding a Screen

An example is `screens/check`. The crate of a screen consists of the following files.

- `data.rs`: the data shown on the screen, `trait Source` that reads it, and `enum Act` with the actions the screen requests
- `sample.rs`: a `Source` that returns sample data. Only used by tests, screen captures and the `sample` feature
- `words.rs`: the words of the screen. Defined as `Word("한국어", "English")`, `.say(cx)` returns the word in the current language. Words shared by several screens belong in `moru_frame::words`
- `shots.rs`: the states of the screen for [captures](#screen-captures)
- `lib.rs` and other files: the screen. Reads data from its `Desk` and requests actions

  ```rust
  let pack = self.desk.read(cx).pack(&self.id);
  button("retry", words::RETRY.say(cx))
      .danger()
      .icon(Icon::Refresh)
      .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Retry, cx)))
  ```

The screen is redrawn when the data of its `Desk` changes. Words returned by an action are shown at the bottom of the window. Display state such as an open panel or a selected filter is stored only in the screen.

`self.shell.update(cx, |shell, cx| shell.go(Place::Browse, window, cx)).ok()` opens another screen.

## Connecting Data

An example is `engine/src/home.rs`. `Engine` manages all data on the thread of the window. Each screen has a function that creates its `Desk`. `app/src/screens.rs` connects it to the screen.

```rust
pub fn home(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Packs, Changed::Work];
    connect::<dyn Source, _>(engine, cx, of, library, |shows, ask| Box::new(Home { shows, ask }))
}
```

- `library(&Engine, &App) -> Library`: returns the data for the screen. It is called when an item of `of` changes. The screen is redrawn only if the result is different. It does not run slow operations.
- `Source`: stores only `shows` and `ask`. `shows.now()` returns the latest data. Actions are requested with `self.ask.of(move |engine, cx| engine.play(&id, door, cx))`.
- Data looked up by a key (versions of a loader, the page of a modpack): if it is not available, it is requested from `Engine` and shown as loading.
- Slow operations: run with `engine.work(async move || launcher.games(&cancel).await, cx, |engine, games, cx| …)`. The first closure runs on another thread, the second one on the thread of the window. It stores the result and reports the change with `cx.emit(Changed::Games)`.
- Operations with progress that can be stopped: run as a `Job` (`engine/src/jobs.rs`). `worker.tell()` reports the progress. A job that is started again must continue where it stopped.

  ```rust
  let job = Job::new(id, name, async move |worker| {
      worker.launcher.go_on(&id, worker.tell(), &worker.cancel).await
  });
  engine.begin(job.download().then(|engine, id, cx| …), cx);
  ```

  | Method | Description |
  |---|---|
  | `download()` | Adds the job to the download list and runs it in order |
  | `then`, `failed`, `given_up` | Run on completion, failure or cancellation |
  | `made` | Runs for each modpack created during the job |

- Network errors: passed to `engine.met(&error, cx)`. The window shows the offline state, and waiting operations continue when the connection is back.
- Notifications: shown with `engine.say(words, cx)`.
- Images from the network: requested with `engine.picture(url)`. `Changed::Pictures` is sent when an image arrives.

## Components

Colors come from the tokens of `cx.colors()` (`surface`, `fg_muted`, `sage` and others). Colors that do not depend on the theme, such as text on artwork, come from `art::fg()`. Screens contain no color values.

The main components are listed below. All of them are in `ui/src`.

| Name | Description |
|---|---|
| `text("…")` | Text. `.style(Type::NOTE)` sets the style, `.size(12.5)`, `.semibold()`, `.tabular()` and `.color(p.fg_muted)` change it. `.wrap()` for several lines, `.ellipsis()` for truncation, `.span(words, weight, color)` for the style of a part |
| `button`, `icon_button`, `chip`, `tab`, `switch`, `sides`, `toggle`, `checkbox` | Controls. Include support for mouse, keyboard and screen readers. Buttons are configured with `.primary()` (one per screen), `.ghost()`, `.danger()`, `.small()`, `.large()` and `.icon(…)` |
| `pressable` | Custom rows, cards and thumbnails. `Touch::on(id, window, cx)` provides `shade(alone, over)` for the color and `ring(radius, cx)` for the focus ring |
| `pill`, `dot`, `progress`, `plate`, `notice`, `game_chip` | Status display. `Mood` sets the color |
| `page(id, &handle)`, `scroll(id, &handle)` | Page that scrolls as a whole, area that scrolls. The `ScrollHandle` is stored in the screen |
| `rows(id, count, revision, height, build)` | Long lists. Only visible rows are created. `revision` changes when the order or content of the rows changes |
| `table(width, columns, rows)` | Table. Automatic column widths, fixed header row |
| `Field` | Input field. `cx.new(\|cx\| Field::new(id, hint, window, cx).search())`. Sends `FieldEvent::Changed` on every input, including characters still being composed. `.secret()` for API keys |
| `picture(path)` | Image that fills its area. `.focus(62., 45.)`, `.round(9.)`, `.pixelated()`. Effects such as blur and gradients with `.finished(Finish::new(name, function))` |
| `drawer(id, width, open)` | Side panel that opens over the page. Placed next to `page`, not inside it |
| `shade_down`, `shade_right`, `scrim_side`, `scrim_bottom` | Gradients |
| `Moving` | Animated value. Started with `go(1., cx)`, `frame(window, cx)` is called in every frame. Durations are `FAST`, `BASE`, `ZOOM` and `FADE`. Supports the reduced motion setting |
| `fitted(build)` | Element that can only be created when its size is known |
| `Room::of(window)` | Window width class. `room.pick(compact, normal, wide)` |

## Keyboard

`Tab` and `Shift+Tab` move between controls in the order they are drawn. `Enter` and `Space` activate them. Shortcuts of a screen are added with `actions!`, `cx.bind_keys` and `.on_action` and use a separate `key_context`. Keys that type characters are only used as shortcuts outside of input fields.

## Differences from a Browser

- Layout uses whole pixels. The vertical position of text can differ from the design by one pixel.
- `overflow_hidden` clips to a rectangle. Elements that touch a round corner need `.rounded_t(…)`. Inside a box with a border, the radius is 1 pixel smaller than the outer one.
- Icons in a line of text use `line_icon`, icons in a flex row use `icon`.
- A flex child becomes smaller than its content only with `.min_w_0()`.
- Elements with mouse, scroll, focus or click state need an id that is unique within their parent.
- `transform` is not supported for elements. `Text::scaled` or a change of size is used instead.

## Screen Captures

The states of a screen are defined in `shots.rs`, one per line, and can be saved as images without a display.

```rust
shot("mods-failed", Place::Pack("craft-to-exile-2".into(), Tab::Mods))
    .data(|sample| sample.fail())                                  // Changes the data
    .then(|screen: &mut PackScreen, window, cx| screen.unfold(cx)) // Operates the screen
    // .after(110): the state 110 ms into the animation of the last operation
```

```bash
cargo run -p moru-pack --features shots --example pack-shots -- --only mods-failed --size 900x600 --tone light
```

Without `--size` and `--tone`, images are saved at 1280×800 and 900×600 in the dark and the light theme. Other options are `--english`, `--scale 2` and `--out <folder>`. Linux requires Vulkan. Mesa `lavapipe` works without a graphics card.
