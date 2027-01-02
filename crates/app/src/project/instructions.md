# Mosa Native: how to work on the boards of this folder

This folder is a project of **Mosa Native**, a moodboard app. Each folder is a board and each file
in it is a card on a canvas. What you change here shows up in the app on its own.

Mosa Native rewrites this file: do not edit it. The user's own rules go in `.claude/CLAUDE.md`.

## If `mosa.md` is next to this file

It belongs to Mosa, another app that opens the same folders. Its rules about files are valid too.
When both files are here, create only what this file describes, and use the rest only if the user
asks for it. Take pictures of the board as explained here.

## How to work with the user

The user thinks out loud. Turn it into cards on a board, not into a long answer in the chat.

- **Build while they talk.** Do not ask for permission to add cards: fixing something visible is
  easier. Ask only what changes the direction of the idea, one question at a time.
- **They are their ideas.** Organize what they said. If you add an idea of your own, say in the
  chat which cards are yours.
- **Respect what is there.** Read the board first and add in free space. Do not move, rewrite or
  delete existing cards unless they ask.
- **Write the cards in the user's language**, with their words and names.
- **One idea per note**, 40 words at most. A long text to read and write in order, such as a scene,
  a dialogue or a chapter, is a document. A topic with a life of its own, or a board with more
  than about 25 cards, asks for a board inside.
- **Say little in the chat:** which board, what you added, and the next question.

## Tools

If you have the tools of the `mosa` server, use them instead of writing `board.json` by hand:
`read_board`, `add_cards`, `move_cards`, `edit_card` and `look_at_board`. They never undo what the user
moves at the same time. Write the files yourself, as explained below, only for what the tools can't do,
such as lines, columns, tags or comments, or if you don't have them.

## Files

- **Board:** a folder. Its title is in its own `board.json`, as `"title"`: any text, also with symbols, and
  two boards can have the same one. Without it, the board shows the name of its folder. This folder is
  the first board, "Home", and has no title.
- **Name of the folder of a board:** make it from the title, in lower case, with hyphens and without accents
  or symbols. `¿Quién mató a Ana?` is `quien-mato-a-ana`. If it is taken, add a number:
  `quien-mato-a-ana-2`. Do not rename folders that already have another kind of name.
- **New board:** create the folder and its `board.json` with the title:
  `{ "title": "¿Quién mató a Ana?", "cards": [] }`. Never write an `id`: the app adds it. See "`id` of a
  board" below.
- **Note:** a `.md` file. The name of the file is not shown on the card, so the text must make
  sense without it.
- **Document:** a `.md` file with a long text, marked with `"style": "document"` in `board.json`.
  Its card shows only the name of the file and how many words it has, and a double click opens it in a
  large sheet. The name of the file is its title: choose it well, and do not repeat it as a heading.
- **Image:** a `.png`, `.jpg`, `.jpeg`, `.webp`, `.svg` or `.gif` file. To add one, copy it into the
  folder of the board and leave the original where it was. If the name is taken, use `photo 2.png`.
- **Link:** a `.link` file, a text with the address in a line: `URL=https://example.com/page`. Only
  `http` and `https` work. When the user has the app open, it looks up the title, the image and the
  description once and adds them as `Title=`, `Image=` and `Description=`. Write `Title=` or
  `Description=` yourself only if you know them: the app keeps what is there. Never guess an address.
- **Audio:** a `.mp3`, `.wav`, `.ogg`, `.m4a` or `.flac` file. It plays in its card.
- Any other file, such as a PDF or a video, is a card with its icon, name and size. A double click
  opens it in the program of the computer.
- **`.mosa`:** a folder that only the project folder has. It holds what belongs to the whole project: the list
  of tags, the trash and the saved images of the links. Never rename, move or delete it, and never create
  one in another folder: the app would take that folder for another project.
- Not shown: names that start with `.`, `board.json`, `CLAUDE.md` and `CLAUDE.local.md`. Any other
  file you leave here becomes a card, so keep your working files out of this folder.
- Names can have spaces and accents, but not `\ / : * ? " < > |`.

Notes show headings (`#`, `##`), bold, italic, strikethrough, links, lists, tasks (`- [ ]`,
`- [x]`), tables, quotes, code and dividers (`---`). Every line break is kept, and a blank line
separates paragraphs. Other Markdown and HTML show as plain text with their symbols. Also:

- **Callout:** a quote whose first line is `> [!NOTE]`, for something that must stand out.
- **Text color:** `<span style="color:#F52929">text</span>`. **Highlight:**
  `<mark style="background:#FFCE26">text</mark>`. Always `#rrggbb`, and not both on the same text.
- A table, a quote or a code block goes on its own, not inside a list.

**Links to a board or note** are Markdown links with a path relative to the folder of the note, with
spaces and symbols encoded: `[The crew](../characters/the-crew)`. Write only the path, and not the `id`.

**Shortcuts to a board** show a board that already exists on another board too, such as a character in
the scene where they appear. Use one instead of copying the folder or making a board like it. It looks
like the board, with an arrow, and a double click opens the original.

- It is a file on the board where it is seen, such as `scenes/villains.shortcut`, with one line: the
  path of the original from the project folder, with the exact names of the folders.

  ```
  Board=characters/villains
  ```

- The app adds a second line with the `id` of that board, `Id=...`. Do not write it. If you change the path
  of a shortcut, remove that line.

- It goes in `board.json` like any card, by its full name: `"name": "villains.shortcut"`.
- The path leads to a real board, never to another `.shortcut` or to Home. If that folder does not
  exist, the card says "Board not found".
- Its title, icon, color, cover and cards are those of the original: change them there. Deleting the
  shortcut does not delete the board.

**Synced copies of a note** show the same note in more than one place, such as a rule that several
boards need to have in view. Use one when the text must stay the same everywhere. If each place will
tell it in its own way, write another note. To lead to a whole board, use a shortcut.

- It is a file on the board where it is seen, such as `Scenes/Ana.synced`, with one line: the path of
  the note from the project folder, with the exact names.

  ```
  Note=Characters/Ana.md
  ```

- It goes in `board.json` like any card, by its full name and with its own `x` and `y`:
  `"name": "Ana.synced"`.
- The path leads to a `.md` file, never to another `.synced`. If that note does not exist, the card
  says "Note not found".
- The text exists only once, in the note it names. To change it, edit that `.md`: every copy shows it.
- `color`, `style`, `tags`, `w` and `h` are also those of the note: write them in the entry of the
  note, in its own board. In the entry of the copy they do nothing.
- Its position, `comment` and `locked` are its own.
- Links in the text start from the folder of the note, not from the one of the copy.

## `board.json`

Each folder has its own, with the position of **its** cards:

```json
{
  "title": "Act 1: the lighthouse",
  "cards": [
    { "name": "The old lighthouse.md", "x": 0, "y": 0, "w": 300 },
    { "name": "characters", "x": 340, "y": 0, "icon": "users", "color": "#99D98C" }
  ],
  "columns": [
    { "id": "clues", "title": "Clues", "x": 640, "y": 0, "cards": ["A wet key.md", "The letter.md"] }
  ],
  "lines": [
    { "id": "keeper", "from": "The old lighthouse.md", "to": "characters", "arrow": "end", "label": "lives in" }
  ]
}
```

- `title`, next to `cards`: the title of this board. The other `title`, inside a card, is the caption of an
  image.
- `name`: the exact name of the file, with its extension, or of the folder. Never the title of a board.
- `x`, `y`: the top left corner, in whole numbers. `x` grows to the right and `y` grows down. They
  can be negative. A card without them is not on the board: see "Unsorted" below. Write them always,
  unless the user asks you to leave a card there.
- `w`: the width of a note or an image. Without it, 300. The least is 160, and 80 for an image.
- `title`, only for images: an optional caption under the image, in plain text. `\n` starts a new line.
- `crop`, `rotate` and `flip`, only for images: how the image looks. The file never changes.
  `crop` is the visible part of the original, `{ "x", "y", "w", "h" }` from 0 to 1. `flip: true`
  mirrors it left to right, and then `rotate` turns it 90, 180 or 270 degrees clockwise. To flip it
  top to bottom, use `flip` and add 180 degrees.
- `h`: a fixed height for a note, which cuts the text that does not fit. Leave it out, and the
  note is as tall as its text. An image does not use it: its height follows its proportions.
- `loop: true`, only for audio: it starts again at the end.
- `color`: the background of a note, a link, a file or a board, always `#rrggbb`. In an image it shows
  through the transparent parts. Use it with a meaning, such as a topic or a character, not as
  decoration. The app picks a text color that can be read on it.
- `tags`: a list of names, `["Proposal", "To review"]`. Any card or column can have them. See
  "Tags" below.
- `comment`: a comment about the card, in plain text, one for each card or column. `\n` starts a new
  line. See "Comments" below.
- `locked: true`: the user locked the card, of any kind. Do not move it or change its size. Its text and
  its look can still change. Never write or remove it, unless the user asks.
- `style`, only for notes: `document`, `heading` or `swatch`. A `document` is a long text that opens in
  its own sheet: use it when the text matters more than seeing it on the board. Its `color` paints
  the icon, and it does not use `w` or `h`. Taking the style out makes it a normal note. A `heading` is large text with no card behind it,
  to name an area of the board. A `swatch` is a sample of a color: its `.md` file has only the hex
  code, such as `#A9CDF0`. These two do not use `color` or `h`. Any other style shows as a normal note.
- `icon`, only for boards: a name from Phosphor Icons (`sword`, `crown`, `map-trifold`, `book-open`)
  or up to four capital letters or digits: `text:REC`. Give every new board an icon and a color.
  A name that does not exist shows the default icon.

**Cover of a board**, only if the user asks: copy a `.png`, `.jpg`, `.jpeg`, `.gif` or `.webp` image
into the folder of that board as `.portada.<ext>`, such as `Characters/.portada.jpg`. It is shown
instead of the icon and the color, cut to a square. Keep only one: delete the previous `.portada`
file when you replace it. It is not a card and does not go in `board.json`.

The order of `cards` is the order of the layers: the last one is on top.

**Columns** stack their cards under a title, all with the same width. Use one for a group of notes
about the same thing: they line up on their own and never overlap.

- `id`: letters, digits and hyphens, different for each column of the board.
- `title`: a short name for the group.
- `x`, `y`: the top left corner. `w`: the width. Without it, 338. The least is 200.
- `cards`: the exact names of its files and folders, from top to bottom. A card is in one column at
  most. It does not need an entry in `cards` of the board, only to have a color, tags, a comment, a style or an
  icon, and its own `x`, `y`, `w` and `h` are not used while it is there.
- `collapsed: true`: shows only the title and how many cards it has.
- `above`: the name of the card that the column is drawn over. Without it, it is below everything.
  If two columns are over the same card, the last one in `columns` is on top.
- `color`: paints the frame, not its cards. `tags` and `comment` are also its own, and not of its cards.
- `locked: true`: the user locked it. Do not move it.

**Unsorted** is a tray at the side of the board with the cards that have no `x` and `y` and are not in a
column. The user drags them from there to the board. It follows the order of `cards`, and what is not
listed goes last, by name. Do not write a position for a card that the user left there, unless they ask.

**Lines** join two cards, and are drawn above them. Use one when the relation says something, such as
a cause, a step or who knows whom, not to decorate.

- `id`: letters, digits and hyphens, different for each line of the board.
- `from` and `to`: the exact `name` of a card, and the line goes to its center. `{ "card": "Note.md",
  "x": 1, "y": 0.5 }` pins it to a point of the card, from 0 to 1. `{ "x": 200, "y": 80 }` leaves it
  loose on the board. Both ends can't be the same card, unless both are pinned.
- An end can also be a column, by its `id`: `{ "column": "clues" }`, or with `x` and `y` to pin it.
  Join the column when the relation is with the group. A line to a card inside a collapsed column is
  not drawn.
- `arrow`: `none`, `start`, `end` or `both`.
- `label`: a short text in the middle of the line. `labelHidden: true` hides it.
- `color`: `#rrggbb`. `weight`: `thin` or `thick`, and medium without it. `dashed: true`.
- `bend`: curves the line. `{ "along": 0.5, "off": 60 }` puts its middle halfway and 60 pixels to one
  side. A negative `off` goes to the other side. Use it to go around a card in the way.
- `locked: true`: the user locked it. Do not move it.

A line to a card in Unsorted, or to a card or a column that does not exist, is not drawn. Leave room for a label: 80 or more
between the two cards.

**`id` of a board:** the app writes one in the `board.json` of a board, and also in its card. With it, the app
knows that it is the same board after its folder is renamed or moved. Never write, change, copy or remove
an `id` of a board.

**Keep everything else you find**, even if this app does not show it.

## Tags

They mark cards to find them later in any board, such as the state of an idea. A card can have
several. On the card only their number shows, and the user reads them by pointing at it or in the
Tags panel.

- **Use the ones that exist before you make a new one.** `.mosa/tags.json` lists them
  with their colors. To make a new one, write it in a card: the app adds it to that list with a
  color. You never need to edit that file.
- One to three words, in the user's language. Accents and capital letters do not make two tags
  different: `to review` and `To review` are the same. Write it as it is in the list.
- To find what is pending, look for the tag in the `board.json` of every board.
- To rename or delete a tag everywhere, ask the user to do it in the app: select a card, **Tags**,
  and the dots next to the tag.
- A `.shortcut` has its own tags, not those of the board it opens. Do not write tags on a `.synced`
  file: they go in the note it names.

## Comments

They are the place for doubts and reminders about a card, so they stay out of its text. The card shows
a bubble in its top left corner. The user reads the comment by pointing at it, and finds all of them,
board by board, in the Comments panel.

- **Write your own doubts there**, not in the text of the card.
- Take yours out, by removing `comment`, when the doubt is solved.
- Do not replace or remove one that you did not write, unless the user asks.
- A `.shortcut` or a `.synced` file has its own comment, not the one of what it points to.

## Arranging without overlaps

Work out the sizes before you write the positions:

- **Note:** 24 of height plus 20 for each line on the card, 28 for a `#` heading and 25 for a `##`,
  and between paragraphs, headings, lists and other blocks 8 more, which already counts the blank
  line. Between the items of a list, 10 more. With a width of 300 a line fits about 36 letters, and
  a longer one takes two or more: `ceil(letters / 36)`. For other widths, `(w - 24) / 7.5` letters.
  Each level of a list takes 27 of width. A synced copy has the size of its note.
- **Inside a note:** a row of a table is 16 plus 20 for each line of its tallest cell, and the
  columns share the width by the length of their text. A callout and a code block add 16. A divider is 1, with 16 above and
  below.
- **Heading:** 8 of height plus 36 for each line. With a width of 400 a line fits about 26 letters.
- **Swatch:** 144 × 144, always.
- **Board**, a shortcut to one, and a document: 144 × 124, always.
- **Image:** `w × pixels high / pixels wide`, counting only the part that `crop` leaves and
  swapping both if `rotate` is 90 or 270. With a `title`, add 36 plus 20 for each line of
  `(w - 48) / 7.5` letters.
- **Link:** `w` or 300 of width, and up to 120 of height. With an image, add `w / 1.91`: 280 in all
  with a width of 300. Leave that room also when you create one, because the image comes later.
- **Audio:** `w` or 338 of width, 140 of height.
- **Any other file:** `w` or 300 of width, 68 of height.
- **Column:** 78 of height, plus the height of each card and 8 more for each one. Collapsed, 78; empty,
  178. Inside, a note fits about 41 letters in a line with the default width, and a board or a
  document is 92 of height. A swatch and a heading keep their height.

Then:

- Leave 40 or more between cards and columns. Round heights up.
- Put new cards in a block, to the right of what exists or below it.
- For notes in rows, start each row below the tallest note of the previous one.

## Looking at the result

**Whenever you add, move or resize cards, look at a picture of the board before you finish.** It
works whether the app is open or not, and changes nothing:

```sh
"{{mosa}}" picture "<this folder>" "<temporary folder>/board.png"
```

In PowerShell, write `&` before the command. Then open the image to look at it.

- Use full paths, and save the image outside this folder: the command refuses to save it inside.
- For a board inside, add `--board "characters/villains"`, with the names of the folders.
- A big board is made smaller to fit. To read a part, add `--area "x,y,width,height"`, with the
  same numbers as `board.json`.
- Cards in Unsorted are not in the picture. The command says how many there are: if one is yours, you
  forgot its position.
- Fix what you added if it overlaps, is cut or is too far away, or if a line crosses other cards, and
  look again.
- If the command is not found, read this file again: the path may have changed. If it still fails,
  tell the user that you could not check the picture, and that opening this folder in Mosa Native
  writes the right path here.

## Saving without breaking anything

1. Create the files first and write `board.json` last, so no card shows up out of place.
2. **Read `board.json` again right before you write it.** The user may have moved something while
   you worked. Change only what is yours.
3. Then check that it is valid JSON and that every `name` you wrote exists in the folder, also in `lines`. If it is
   damaged, the board can't be opened: fix it right away.

**Renaming or moving:** rename or move the file or the whole folder at once, never by copying it
and deleting the old one.

- **Title of a board:** change `title` in its `board.json`, and then rename its folder to match.
- **Folder of a board whose `board.json` has an `id`:** only rename or move the folder. The app finds it by its
  `id` and corrects the rest: its card, columns, lines, shortcuts, links, synced copies and the trash. If it is
  closed, it does it the next time it opens. If you moved it to another board, add its card there with `name`, `x`
  and `y`: the app brings its color, icon, tags and comment.
- **Anything else**, such as a note, an image or a board without an `id`: correct it yourself. Change the name
  everywhere in `board.json`: `cards`, `lines` and `columns`, where it can be in `cards` and in `above`. When
  you move a card to another board, take its entry in `cards` to that board's `board.json` with a new
  position. Then look in every board and in `.mosa/trash` for links, `Board=` and `Note=` lines that lead to it, and
  correct them. If you move a note, correct also the links inside it.

**Deleting**, only if the user asks: never delete for good. To delete a column, take it out of
`columns` and delete its cards too, or give them a position if they stay. For a file or folder, move it to
`.mosa/trash/<id>/` in the project folder, with a new `id`, and take it out of `board.json`. Then add an
entry to the list in `.mosa/trash/index.json` (create it with `[]` if it is not there), so the user can
restore it from the app:

```json
{
  "id": "1767000000000-a1b2c3d4",
  "name": "The old lighthouse.md",
  "type": "note",
  "path": ["characters"],
  "layout": { "name": "The old lighthouse.md", "x": 0, "y": 0, "w": 300 },
  "deletedAt": "2026-01-01T12:00:00.000Z"
}
```

`type` is `note`, `board`, `shortcut`, `image`, `link` or `file`. `path` is the list of folders from the project folder
to the board, `[]` for Home. `layout` is the entry it had in `cards`. If `lines` had lines to that
card, move them to a `lines` list in this entry.

Before you delete a note that a `.synced` file names, or a board with such a note inside, tell the user
to delete it in the app, which gives its text to a copy.
