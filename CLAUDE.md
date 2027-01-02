# Mosa Native

## Goal

Moodboards with nested boards, made of plain files on disk, in a native Rust app with no
browser inside. It should open almost instantly and use little memory.

**Who it is for:** anyone who wants to use it or contribute. It is public and open source.

**Pillars:**

1. **A visual board that feeds creativity.** Seeing notes and images laid out on a canvas is
   what helps to structure ideas and keep creating.
2. **Made for people and AI together.** The user talks, and an AI writes and arranges the
   cards by working on the same files. Using it by hand must feel just as good.
3. **Local and private.** It works offline. Ideas stay on the user's computer, with no
   account, server or upload.

**Done (0.1):**

- I open a folder and see its notes on a canvas.
- I pan, zoom and move notes with the mouse.
- I edit a note and it is saved to its Markdown file.
- I close the app, open it again, and everything is where I left it.

**Later:** changes made by an AI show up on their own, and it can ask for a picture of the
board; then images, nested boards, lines and columns.

## Decisions

- **Language:** everything in the repo is in English: code, docs, commits, issues and pull requests.
  Only the translations of the app, in `crates/app/locales`, are in other languages. No text that
  people read goes in the code: `CONTRIBUTING.md` says how to add one.
- **Data:** the same folders and `board.json` format as Mosa, the web version. Whatever this
  app does not understand in a `board.json` is kept when saving.
- **Moving never waits for the disk:** while the app is open, what is on screen is the truth.
  Files are written in the background, and an older read never moves a card back.
- **Testing:** always on a copy of the boards, never on the originals.
- **Instructions for the AI:** the app writes `crates/app/src/project/instructions.md` in each folder it
  opens, as `.claude/rules/mosa-native.md`. Whoever changes the file format, or what the app can
  show, updates it in the same pull request.
- **Structure:** a Cargo workspace, with each part in its own folder inside `crates/`.
- **No `unsafe` code:** the workspace forbids it, and every new crate adds
  `[lints] workspace = true` to its `Cargo.toml`. If something seems to need it, look for a
  safe way or a well-known library. Never turn the rule off.
- **Changed libraries go in `vendor/`:** only when a library has to be fixed and there is no other
  way. `vendor/README.md` says what was changed and what to do when the library is updated.
- **Issues say what and why, not how:** whoever takes one reads the code first and decides how
  to do it. What an issue lists as already decided is not reopened without asking.
- **Branches:** work goes to `dev` through pull requests. `main` only receives stable versions
  from `dev`.
- **License:** AGPL-3.0.
- **Nothing personal in the repo:** it is public. No texts, images or board names from the
  user, and no paths from their computer.
