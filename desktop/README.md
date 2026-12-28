# The desktop program

moru's window, drawn with [GPUI](https://github.com/zed-industries/gpui). Translating, launching and everything else that
isn't a picture is done by the engine in `../crates`.

| | |
|---|---|
| `ui/` | What every screen is made of: colours, type, buttons, long lists, tables, the text field, pictures, drawers, movement. It knows no words and no data. |
| `frame/` | What stands around a screen: the window with its bar, the places one can be in, both languages, the way to a screen's data, taking pictures. |
| `screens/<name>/` | One screen each, in a crate of its own: it is built, looked at and broken without the others. |
| `engine/` | The owner of everything the screens show, and what does what they ask for. |
| `app/` | The program: which screen stands at which place (`src/screens.rs`), what is behind it, and its window, which is there before the packs are and makes room for a game (`src/front.rs`). |
| `installer/` | What people download: the installer for Windows, which also takes the place of moru 2, and the app for a Mac. Both have the system open `moru://…` with moru. For Linux there are the two files a package needs for that. |

```sh
cargo run                    # the program, with the packs of this computer; MORU_ROOT=<folder> has them somewhere else
MORU_SAMPLE=1 cargo run --features moru-window/sample   # with the design's data; MORU_SAMPLE_ART=<folder> gives it its pictures
cargo test --workspace
```

`MORU_MANGCHI=<mangchi-….jar>` while it is built puts [Mangchi](https://moru.gg), the mod that shows the translations, into
the program. Without it games start without their translations. What is translated here Mangchi shows wherever it is in a pack,
and no file of the pack changes; into every other pack it goes as files. Started with `MORU_SHOWS=files` the program puts the
files in everywhere.

`MORU_UPDATER_PUBKEY=<text of the .pub file>` while it is built has the program look for newer ones that are signed with that
key, on moru.gg or where `MORU_FEED=<address>` says. Without it the program never looks.

`MORU_UPLOADS_TO=moru.gg` while it is built lets the program share translations there. Only what people get is built with it.
Any other build shares nothing until it is started with a site to do that on: `MORU_SITE=http://127.0.0.1:5190`.

## Making a screen

`screens/check` is a whole one to read. A screen's crate has:

- `data.rs`: what it shows, as plain structs, and `trait Source` with what it reads and `enum Act` with what a person can
  ask for. This is the only thing the engine has to fill later, so nothing in it is about looks.
- `sample.rs`: `Sample`, a `Source` with the design's own data. Its buttons do what they do in the design. It is only there
  for tests, pictures and the feature `sample`: a program for people must have no way to it.
- `words.rs`: everything it says, as `Word("한국어", "English")`; `.say(cx)` gives the one for the language that is on. A
  word more than one screen has is in `moru_frame::words`.
- `lib.rs` and a file per part: the view. It reads from its `Desk` and hands on what was pressed:

  ```rust
  let pack = self.desk.read(cx).pack(&self.id);
  button("retry", words::RETRY.say(cx))
      .danger()
      .icon(Icon::Refresh)
      .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::Retry, cx)))
  ```

  It is drawn again whenever its desk changes. Words that come back from an act appear at the bottom of the window. What
  only concerns how it looks (an open drawer, a chosen filter) stays in the view and never reaches the desk.
- `shots.rs`: its states, one line each (below).

To go somewhere else: `self.shell.update(cx, |shell, cx| shell.go(Place::Browse, window, cx)).ok()`.

## Connecting a screen

`engine/src/home.rs` is a whole one to read. `Engine` lives on the window's thread and knows everything; the screen knows
nothing of it. A screen's file there has one function that makes its desk:

```rust
pub fn home(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[Changed::Packs, Changed::Work];
    connect::<dyn Source, _>(engine, cx, of, library, |shows, ask| Box::new(Home { shows, ask }))
}
```

- `library(&Engine, &App) -> Library` says what the screen shows. It is asked again when something of `of` has changed, and
  the screen is only drawn again when the answer is another one than before. It takes from what is known and never waits.
- The `Source` holds nothing but `shows` (`.now()` is the last answer) and `ask`. An act hands a closure on, which runs right
  after with the engine and its `cx`: `self.ask.of(move |engine, cx| engine.play(&id, door, cx))`.
- Something that is looked up by a key (the versions of a loader, a pack's page): if the answer doesn't have it yet, ask
  the engine for it and say that it is being looked for. It is there the next time.
- What takes longer than a frame: `engine.work(async move || launcher.games(&cancel).await, cx, |engine, games, cx| …)`. The
  first closure runs on another thread, the second one here with what came of it; it puts that away and says what is
  different: `cx.emit(Changed::Games)`.
- What the person can watch, pause and give up is a `Job` (`engine/src/jobs.rs`). It says how far it is through
  `worker.tell()`, and has to go on where it was when it is begun again.

  ```rust
  let job = Job::new(id, name, async move |worker| {
      worker.launcher.go_on(&id, worker.tell(), &worker.cancel).await
  });
  engine.begin(job.download().then(|engine, id, cx| …), cx);
  ```

  `download()` puts it in line with the others and into the drawer. `then`, `failed` and `given_up` say what follows;
  `made` is for each pack that has come to be on the way.
- An error that may have come from there being no network goes to `engine.met(&error, cx)`. Then the bar says so, and what
  waits for the network goes on when it is back (`engine/src/network.rs`).
- Words for later: `engine.say(words, cx)` shows them whatever screen is on. The icon or cover of something on the network:
  `engine.picture(url)` has the file, or none yet; name `Changed::Pictures`.

`app/src/screens.rs` puts the desk in the place of the sample. `cargo check -p moru-engine` needs none of the other screens.

## What it is made of

Colours have the names of the design's tokens: `let p = cx.colors();` then `p.surface`, `p.fg_muted`, `p.sage`. On
artwork, which is the same in dark and light, `art::fg()`. Never a number in a screen.

| | |
|---|---|
| `text("…")` | `.style(Type::NOTE)`, then what differs: `.size(12.5) .semibold() .tabular() .color(p.fg_muted)`. One line; `.wrap()` for as many as it takes, `.ellipsis()` for one that is cut. `.span(words, weight, color)` goes on in another weight or colour. |
| `button`, `icon_button`, `chip`, `tab`, `switch`, `sides`, `toggle`, `checkbox` | `button(id, words)` with `.primary()` (one in a view), `.ghost()`, `.danger()`, `.small()`, `.large()`, `.icon(…)`. They have their hover, press, focus ring, keyboard and screen reader. |
| `pressable` | For a row, a card, a thumbnail of your own: `let touch = Touch::on(id, window, cx);`, then `touch.shade(alone, over)` for its colours, `touch.ring(radius, cx)` as its last child. |
| `pill`, `dot`, `progress`, `plate`, `notice`, `game_chip` | What only says something. `Mood` gives the colours. |
| `page(id, &handle)` | A page that scrolls as a whole, with the margins its window has. `scroll(id, &handle)` for a part that scrolls. Keep the `ScrollHandle` in the view. |
| `rows(id, count, revision, height, build)` | Any number of rows inside a page or a `scroll`; only those in sight are built. `height` is what a row should have, to a fraction of a pixel; `revision` changes when a number stands for another row. |
| `table(width, columns, rows)` | Columns as wide as a browser makes them, titles that stay at the top. |
| `Field` | An entity: `cx.new(\|cx\| Field::new(id, hint, window, cx).search())`. `FieldEvent::Changed` comes with every stroke, a syllable that isn't finished included. `.secret()` for a key. |
| `picture(path)` | Fills the box it is given, cut as `object-fit: cover` does; `.focus(62., 45.)`, `.round(9.)`, `.pixelated()`. Read, cut and shrunk off the main thread, once for each size. A blur or a shade with more than two colours to it is done there too: `.finished(Finish::new(name, function))`. |
| `drawer(id, width, open)` | Slides in over the page; put it beside the `page`, not in it. |
| `shade_down`, `shade_right`, `scrim_side`, `scrim_bottom` | Gradients with as many stops as they need. |
| `Moving` | A value on its way: `go(1., cx)` once, `frame(window, cx)` in every frame. Times are `FAST`, `BASE`, `ZOOM`, `FADE`. It stands still for people who want no movement. |
| `fitted(build)` | Something that has to know its size before it can be built. |
| `Room::of(window)` | `room.pick(compact, normal, wide)` for what differs between the three widths. |

## Focus and keys

Everything above that can be pressed takes part in Tab and Shift+Tab, in the order it is drawn, and answers Enter and the
space bar. For keys of a screen's own: `actions!`, `cx.bind_keys` with a `key_context` of its own, `.on_action`. A key that
could be typed is only bound outside of fields.

## Where GPUI isn't a browser

- Layout is in whole device pixels. A column of texts can be a pixel higher or lower than the design; that is as close as
  it gets, and it doesn't add up over a long list (`rows` keeps the fractions).
- `overflow_hidden` cuts straight: what lies in a round corner needs `.rounded_t(…)` of its own, 1 px less than the box
  around it if that has an edge.
- An `<svg>` in a line of text stands on the baseline: `line_icon`. In a flex row it stands in the middle: `icon`.
- Nothing shrinks a flex child below its content unless it says `.min_w_0()`.
- An element that keeps anything (hover, scroll, focus, clicks) needs an id no other has in the same parent.
- There is no `transform` for elements. `Text::scaled` and a size that moves do the same.

## Its pictures

Every state of a screen is a line in its `shots.rs`, and is drawn without a display:

```rust
shot("mods-failed", Place::Pack("craft-to-exile-2".into(), Tab::Mods))
    .data(|sample| sample.fail())                                  // the data first
    .then(|screen: &mut PackScreen, window, cx| screen.unfold(cx)) // then what is done on the screen
    // .after(110) takes it 110 ms into the movement that begins with the last step
```

```sh
cargo run -p moru-pack --features shots --example pack-shots -- --only mods-failed --size 900x600 --tone light
```

Without `--size` and `--tone` it takes 1280×800 and 900×600, dark and light. `--english`, `--scale 2`, `--out folder`.
On Linux it draws with Vulkan; Mesa's `lavapipe` will do.
