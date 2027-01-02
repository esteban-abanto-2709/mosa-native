# Vendored libraries

## gpui_platform_windows

A copy of [gpui_platform_windows 0.3.0](https://crates.io/crates/gpui_platform_windows/0.3.0), the
part of GPUI that talks to Windows. `Cargo.toml` uses it instead of the published one, through
`[patch.crates-io]`. It keeps its own license, Apache-2.0.

It is here because the published version draws the arrow where the app asks for an open or a closed
hand. What was changed:

- `src/util.rs`: the two hands are loaded from the resources of the app. `crates/app/build.rs` adds
  them there, with the same numbers: 2 is the open hand and 3 the closed one. Windows has no hands of
  its own for this.
- `src/events.rs`: a hand is shown, and taken away, at once. Windows only asks for a new cursor when
  the mouse moves with no button pressed, so without this the closed hand appeared after the drag.
  The other cursors work as before.
- `src/window.rs`: the title of a question of Windows is the name of the app. The published version
  writes `Warning`, in English in every language.

### When GPUI is updated

A copy of another version is not used, and Cargo only gives a warning. So, when `Cargo.lock` asks for
a new version of `gpui_platform_windows`:

1. Check if the new version already shows the hands, and lets the app choose that title. If it
   does both, delete this folder and its lines in `Cargo.toml`.
2. If not, replace the copy with the new version and make the same changes.
3. Move the board with the middle button: the hand must be closed until the button is released.
4. Open a card of a `.bat` file: the title of the question must be `Mosa Native`.
