# Contributing

Mosa Native is built with the community. You can report a bug, share an idea, or change the code or
the docs. You don't need to know Rust to run the app and try things.

For bugs and ideas, [open an issue](https://github.com/esteban-abanto-2709/mosa-native/issues/new/choose).
For the rest, start here.

## Run the app

These steps are for Windows, the only system where the app has been tried.

1. Install [Git](https://git-scm.com/downloads).
2. Install Rust: download `rustup-init.exe` from [rustup.rs](https://rustup.rs) and open it. If it
   offers to install the Visual Studio C++ tools, accept: Rust needs them. Then press `Enter` to go on
   with the default options.
3. Fork this repository with the **Fork** button on GitHub.
4. Open a new PowerShell window and download your fork, with your GitHub name in place of `YOUR-NAME`:

   ```sh
   git clone https://github.com/YOUR-NAME/mosa-native
   cd mosa-native
   ```

5. Copy the example board, because the app saves what you change in it:

   ```sh
   cp -r "examples/Garden Party" "$HOME/Garden Party"
   ```

6. If Mosa Native is already open, close it. Then run your copy of the code:

   ```sh
   cargo run -- "$HOME/Garden Party"
   ```

   The first time takes several minutes, because it builds every library. After that it is much
   faster. When it ends, a window opens with the board.

The [guide](docs/guide.md) explains what you can do in the app.

Only one copy of the app runs at a time. To try a change in the code, close the app first: otherwise
`cargo run` shows the copy that was already open.

## Folders of the code

| Folder         | What it is                                        |
| -------------- | ------------------------------------------------- |
| `crates/app`   | The app: window, canvas and mouse                 |
| `crates/board` | Reads and saves boards, without any interface     |
| `crates/note`  | Reads and edits the Markdown of a note            |
| `docs`         | The guide, how to publish a version, and images   |
| `scripts`      | What the release needs besides Cargo              |
| `installer`    | The installer for Windows                         |
| `examples`     | Two projects to try the app. The tests use one    |
| `target`       | What Cargo builds. It is created on its own       |

## Take an issue

- The ones marked [`good first issue`](https://github.com/esteban-abanto-2709/mosa-native/labels/good%20first%20issue)
  are small and a good place to start.
- Leave a comment to say that you are working on it, so nobody does it twice.
- What an issue lists as already decided stays that way. If you see a problem with it, say so in the
  issue before you write code.
- If there is no issue for your change, open one first, unless it is as small as a typo.

## Open a pull request

1. Create a branch from `dev`, which is the one you get when you clone:

   ```sh
   git switch -c my-change
   ```

2. Make the change. Keep it to one issue, and add a test if it changes how something works.
3. Check it:

   ```sh
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

4. Commit it, push your branch and open the pull request to `dev`, never to `main`. The title follows
   `type(part): what it does`, such as `fix(app/search): ignore accents`.

GitHub runs the same checks on every pull request. If it is your first one, they wait until the
maintainer starts them.

## Rules

- **Everything is in English:** code, interface, docs, commits, issues and pull requests.
- **No `unsafe` code.** The project does not compile with it, and that rule is never turned off. Look
  for a safe way, or a well-known library.
- **Tests use made-up content.** Never your own boards, notes or images.
- **No personal data**, such as names, private texts or the paths of your computer. Check your
  screenshots too.
- **Contributions made with an AI are welcome.** Read and try everything before you send it: you
  answer for it, not the AI.

The maintainer decides what is merged, and may ask for changes or say no.

By contributing, you agree to publish your work under the [AGPL-3.0](LICENSE), like the rest of the
project.
