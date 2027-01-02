<div align="center">

<img src="crates/app/assets/icon.svg" alt="" width="88">

# Mosa Native

**A fast, native moodboard where every board is a folder on your disk.**

Lay out images, notes and ideas on an endless canvas, alone or with an AI.<br>
No account. No cloud. No browser inside.

[![Latest version](https://img.shields.io/github/v/release/esteban-abanto-2709/mosa-native?label=version&color=f6a32b)](https://github.com/esteban-abanto-2709/mosa-native/releases/latest)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-5fa8a0)](LICENSE)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-a63d33)](https://www.rust-lang.org)

### [Download for Windows](https://github.com/esteban-abanto-2709/mosa-native/releases/latest/download/mosa-native-setup.exe)

[Guide](docs/guide.md) · [What's new](https://github.com/esteban-abanto-2709/mosa-native/releases) · [Contributing](CONTRIBUTING.md)

<img src="docs/images/moodboard.gif" alt="Opening a board of game levels, moving one with its arrows, writing a note and reading a story" width="100%">

<sub>The example project, <a href="examples/Lantern%20Trail">Lantern Trail</a>. Art by <a href="https://www.peppercarrot.com">David Revoy</a>, <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>.</sub>

</div>

## What it is for

Designing a game, a character, a story, a brand, a room: anything that starts as a pile of pictures and
half ideas. Put them where you can see them all at once, and move them until they make sense.

- **Boards inside boards.** Keep the characters, the world and the art apart, each with its own cover.
- **Everything on one canvas.** Images, GIFs, audio, links, tables, color swatches, tasks and notes with
  real formatting. Long texts open in their own sheet.
- **Show how things connect.** Stack cards in columns and join them with arrows that follow them.
- **Find it again.** `Ctrl` + `K` searches every board. Tags and comments cross all of them.
- **Reuse without copying.** The same board or note can be in several places and stay up to date.

<table>
<tr>
<td width="50%"><img src="docs/images/dark.webp" alt="Three character sheets joined by arrows, in the dark theme"></td>
<td width="50%"><img src="docs/images/light.webp" alt="The same board in the light theme"></td>
</tr>
</table>

## Made for people and AI together

Boards are plain files, so an AI that can edit files can build one with you. You talk, it writes and
arranges the cards, and they show up while you watch.

<img src="docs/images/with-an-ai.gif" alt="An empty board fills with a storyboard, arrows and notes while an AI writes its files" width="100%">

**With [Claude Code](https://claude.com/claude-code) there is almost nothing to set up.** Open a folder in Mosa
Native, start Claude Code in that folder and ask:

> Turn the story into a trailer of thirty seconds. Six shots, with arrows between them.

Accept the `mosa` server when it asks: with it, the AI adds and moves cards without undoing what you move at
the same time. The app also leaves instructions in the folder, so it already knows how cards are stored, how
to place them without overlaps, and how to look at a picture of the board to check its work. With another AI,
ask it to read `.claude/rules/mosa-native.md` first. [More about working with an AI](docs/guide.md#working-with-an-ai).

## Your ideas are yours

A board is a folder. A note is a Markdown file. You can read them, back them up or put them in Git, with or
without the app.

```text
Lantern Trail/
├── board.json             where each card is, the columns and the lines
├── Pitch.md               a note
├── The last lantern.jpg   an image
└── Characters/            another board
```

It works offline and nothing is uploaded. The app only uses the network to get the title and image of the
links that you add.

## Light on your computer

It is written in Rust and draws its own interface. Compared with Mosa, the web version, in its desktop app:

|                                | Mosa Native | Mosa   |
| ------------------------------ | ----------- | ------ |
| Installer                      | 11 MB       | 125 MB |
| From launch to a visible board | 404 ms      | 929 ms |
| Memory in use                  | 22 MB       | 184 MB |

[How it was measured](docs/guide.md#size-speed-and-memory).

## Get started

1. Download [`mosa-native-setup.exe`](https://github.com/esteban-abanto-2709/mosa-native/releases/latest/download/mosa-native-setup.exe),
   for Windows 10 or 11, 64 bits, and open it. It needs no administrator permission.
2. The app is not signed, so Windows may warn about an unknown publisher. To go on, choose **More info** and
   then **Run anyway**. Each installer is built on GitHub from the code of its version.
3. Create a project, or open a folder that you already have. To look around first, download this repository
   and open a copy of `examples/Lantern Trail`.

[Updating and uninstalling](docs/guide.md#installing-updating-and-uninstalling) never touch your folders.

> **Good to know:** the app is young and has only been tried on Windows. It saves your changes to your files
> as you make them, so keep a copy of what matters. Videos and PDF files open in their own program, not
> inside a card.

## Run it from the code

You need [Rust](https://rustup.rs). On Windows, it also asks for the Visual Studio C++ build tools.

```sh
git clone https://github.com/esteban-abanto-2709/mosa-native
cd mosa-native
cp -r "examples/Lantern Trail" "../Lantern Trail"
cargo run --release -- "../Lantern Trail"
```

## Contributing

Bugs, ideas and code are welcome, also if you don't know Rust. [CONTRIBUTING.md](CONTRIBUTING.md) explains
how to take part.

## License

[AGPL-3.0](LICENSE). You can use, study, change and share Mosa Native. If you distribute a modified version,
or offer it over a network, you must share its source code under the same license.

The images in `examples/Lantern Trail` and `docs/images` show art from
[Pepper&Carrot](https://www.peppercarrot.com) by David Revoy, under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). It was made smaller, and cropped in some places.
The game in the example is made up, and is not one of his projects.
