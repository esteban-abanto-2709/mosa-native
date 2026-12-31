# Mosa Native

A fast, native moodboard app where every board is a folder on your disk.

Mosa Native is written in Rust and draws its own interface: there is no browser inside.
Your ideas stay in plain files that you can open, move and back up without the app. No
account, no database, no cloud.

![The example board, with formatted notes and an image](docs/board.png)

> **Status:** early. You can open a board and the boards inside it, move, resize, create
> and delete cards, add images, GIFs, links and any other file, play audio, see images large, edit notes, use colors
> and headings, write long texts in documents, stack cards in columns, join them with lines, tag them, comment on them, and give boards an icon or a cover.

## Download

For Windows 10 or 11, 64 bits:

1. Download [`mosa-native-setup.exe`](https://github.com/esteban-abanto-2709/mosa-native/releases/latest/download/mosa-native-setup.exe).
2. Open it. It installs the app in a few seconds, without administrator permission, and opens it.
   After that, **Mosa Native** is in the Start menu.

The app is not signed, so Windows may warn about an unknown publisher. To go on, choose **More
info** and then **Run anyway**. Each installer is built on GitHub from the code of its version.

To update, download the new installer and open it: it replaces the previous version. If the app is
open, it asks you to close it first, so nothing you are writing is lost. To uninstall, use
**Installed apps** in the Windows settings. Neither of them touches the folders with your ideas or the
list of recent projects.

It can be installed next to Mosa, the web version: each one has its own folder, data and icon. If you
used the `.zip` of an earlier version, delete its folder. Your recent projects are kept.

On other systems, [run it from the code](#run-it-from-the-code). It has only been tried on
Windows.

## Guide

The [guide](docs/guide.md) explains the controls, the files of a board, and how to work with an AI.

## Run it from the code

You need [Rust](https://rustup.rs). On Windows, it also asks for the Visual Studio C++
build tools.

```sh
cargo run
```

To open a folder directly, such as the example in this repository:

```sh
cargo run -- "examples/Garden Party"
```

Moving a card or editing a note changes the files of that folder, so use a copy to play
around.

## Contributing

Bugs, ideas and code are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to take part.

## License

[AGPL-3.0](LICENSE). You can use, study, change and share Mosa Native. If you distribute a
modified version, or offer it over a network, you must share its source code under the same
license.
