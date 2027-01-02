# Guide

Everything Mosa Native does, and how it keeps your ideas in files. To get the app, see the
[README](../README.md).

- [Installing, updating and uninstalling](#installing-updating-and-uninstalling)
- [How ideas are stored](#how-ideas-are-stored)
- [Projects](#projects)
- [Light, dark and zoom](#light-dark-and-zoom)
- [Language](#language)
- [Controls](#controls)
- [Moving between boards](#moving-between-boards)
- [Search](#search)
- [Tags](#tags)
- [Comments](#comments)
- [Trash](#trash)
- [Right click menu](#right-click-menu)
- [Undo and redo](#undo-and-redo)
- [Unsorted cards](#unsorted-cards)
- [Changes from other programs](#changes-from-other-programs)
- [Shortcuts to a board](#shortcuts-to-a-board)
- [Synced copies of a note](#synced-copies-of-a-note)
- [Icons and covers](#icons-and-covers)
- [Colors, headings and swatches](#colors-headings-and-swatches)
- [Documents](#documents)
- [Lines](#lines)
- [Saving notes](#saving-notes)
- [Size, order and position](#size-order-and-position)
- [Turning a column into a board](#turning-a-column-into-a-board)
- [Images](#images)
- [Other files](#other-files)
- [Links to web pages](#links-to-web-pages)
- [Audio](#audio)
- [Markdown in notes](#markdown-in-notes)
- [Exporting an image](#exporting-an-image)
- [Sharing a board or a project](#sharing-a-board-or-a-project)
- [Picture of a board](#picture-of-a-board)
- [Working with an AI](#working-with-an-ai)
- [Size, speed and memory](#size-speed-and-memory)

## Installing, updating and uninstalling

The [README](../README.md#get-started) explains how to install the app. It takes a few seconds, and after
that **Mosa Native** is in the Start menu.

To update, download the new installer and open it: it replaces the previous version. If the app is
open, it asks you to close it first, so nothing you are writing is lost. To uninstall, use
**Installed apps** in the Windows settings. Neither of them touches the folders with your ideas or the
list of recent projects.

It can be installed next to Mosa, the web version: each one has its own folder, data and icon. If you
used the `.zip` of an earlier version, delete its folder. Your recent projects are kept.

## How ideas are stored

A board is a folder. Each Markdown file in it is a note, and any other file is a card. Positions, columns and
lines are saved in a `board.json` file next to them. A folder inside a board is another board.

```text
Ideas/
├── board.json      where each card is, the columns and the lines
├── Note.md         a note
├── photo.jpg       an image
├── example.link    a web page
├── Crew.shortcut   another way into a board
├── Rules.synced    a note shown here too
└── storyboard/     another board
```

A board has three separate things:

- **Title:** any text, also with symbols such as `?` or `:`. Two boards can have the same one. It is saved as
  `title` in the `board.json` of the board. A board without a title shows the name of its folder.
- **Folder:** a name made from the title, in lower case, with hyphens and without accents or symbols.
  `¿Quién mató a Ana?` is `quien-mato-a-ana`, and the next one is `quien-mato-a-ana-2`. Other alphabets are
  written with Latin letters, and a title with only symbols gives `board`. Changing the title changes the
  folder too. The folders of boards made with an earlier version keep their names until you change their title.
- **ID:** it never changes, and the app uses it to know which board is which. It is saved as `id` in the same
  file, and next to the name of the folder in the `board.json` of the board around it. The app writes it
  when it opens a project, in the boards that have a position, a look or a shortcut.

Because of the ID, you can rename or move the folder of a board in any program, with the app open or closed. It is
still the same board: the app corrects its card and the lines, shortcuts, links and synced copies that lead to
it. In another board, it waits in Unsorted with its color, icon, tags and comment, and without its lines. If
you copy a folder, the original keeps its ID and the copy gets another.

## Projects

A project is the folder of a board. The start screen creates one or opens a folder that already
exists. The next time, it lists the projects that were opened, with the last one selected: press
`Enter` to open it.

On the start screen:

| Control                          | What it does                                |
| -------------------------------- | ------------------------------------------- |
| Type                             | Filters the projects by name or path        |
| Up and down arrows               | Change the selected project                 |
| `Enter`, or a click on a project | Opens it in its own window                  |
| The three dots of a project      | Show its folder, or take it off the list    |

Taking a project off the list never touches its files. Several projects can be open at once, each
in its own window. Choosing one that is already open shows its window.

### The folder of a project

The folder of a project has a `.mosa` folder, in the same way that a Git repository has `.git`. It holds what
belongs to the whole project: the trash, the list of tags with their colors and the saved images of the
links. Keep it with the project when you copy it or put it in Git.

- **Opening a board of a project** opens the whole project at that board, with its tags and its trash. If the
  project is already open, its window goes to that board.
- **Opening a folder that is not in a project** makes a new project of it.
- **Creating a project** always makes a new one, also inside another project.
- **To make a project of a board that is inside another project**, create an empty `.mosa` folder in it.

A project made with an earlier version, with `.trash`, `.tags.json` and `.previews`, changes to `.mosa` by itself
when it is opened. Earlier versions, and Mosa, the web version, do not read `.mosa`: they show an empty trash and
give the tags other colors. What they leave in the old places joins the project the next time it is opened here.

If you opened a board on its own with an earlier version, its trash and its tags join those of its project.
When a tag is in both, it keeps the color of the project.

Only one copy of the app runs at a time. Starting it again shows the start screen of the one that is
already open or, with a folder, opens that folder there.

The list is stored with the data of the app, never inside the boards. On Windows it is in
`%LOCALAPPDATA%\mosa-native\recent.json`.

## Light, dark and zoom

The app is light or dark, like the rest of the system. `Ctrl` + `Shift` + `D` switches between
light and dark in every window, and the app remembers it. **View** has both, and a third choice
that follows the system again. **View** also zooms the open board, and **Scale to fit** shows all of
it.

## Language

The app is in English and Spanish. It starts in the language of the system, or in English if it does not
have that one. To change it, use the list in **View**, or the one at the bottom right of the start window.
Every window changes at once, and the app remembers it.

The language never changes your files. New cards have the same names in every language, such as `Note.md`
or `Untitled`. Your boards and notes stay as you wrote them.

## Controls

### On a board

| Control                          | What it does                                |
| -------------------------------- | ------------------------------------------- |
| Wheel                            | Moves around the board                      |
| Drag with the middle button      | Moves the board with the mouse              |
| Drag with the right button       | Does the same, from a card too              |
| `Ctrl` + wheel                   | Zooms at the cursor                         |
| `Ctrl` + `0`                     | Goes back to 100%                           |
| `Shift` + `1`                    | Shows every card, column and line           |
| Drag a card                      | Moves it, or all the selected ones          |
| Drop a card, a column or a line  | Lines it up with the dots of the board      |
| Drag a tool from the left        | Creates a note, a table, a line, a board... |
| Click a tool                     | Creates it in the middle of the view        |
| Click the dots under Board       | Offers a color, a document and a heading    |
| Click Upload                     | Chooses files from the computer             |
| Drop files on the board          | Adds them where they are dropped            |
| Drop a ZIP made by this app      | Asks to import it or keep it as a file      |
| `Ctrl` + `V`                     | Adds the copied image, files or web address |
| `Ctrl` + `V`                     | Creates a note with the copied text         |
| `Ctrl` + `C`, `X`                | Copies the selected cards, or cuts them     |
| `Ctrl` + `V`                     | Pastes them at the mouse, on any board      |
| `Ctrl` + `D`                     | Repeats the selected cards beside them      |
| Click a card                     | Selects it                                  |
| `Shift` + click a card           | Adds it to the selection, or takes it off   |
| Drag on an empty spot            | Selects what the box touches                |
| `Ctrl` + `A`                     | Selects every card, column and line         |
| Right click a card or a column   | Opens a menu with what can be done with it  |
| Right click selected cards       | Opens the menu for all of them              |
| Right click a line               | Opens its menu: copy, trash or lock it      |
| `Escape`, or click an empty spot | Clears the selection                        |
| Arrow keys, `Shift` for more     | Move the selected cards                     |
| Drag the edge of a card          | Changes its size and saves it               |
| `Delete` or `Backspace`          | Sends the selected cards to the trash       |
| `Ctrl` + `Z`                     | Undoes the last change                      |
| `Ctrl` + `Shift` + `Z`, or `Y`   | Repeats what was undone                     |
| Click a selected board's name    | Changes its title. Also a document's name   |
| Drag a column by its title       | Moves it with its cards                     |
| Drag a card over a column        | Puts it where the gap opens                 |
| Drag a card out of a column      | Takes it back to the board                  |
| Drop cards on a board            | Moves them into it, to its Unsorted tray    |
| Click **Unsorted**               | Opens the tray of cards without a position  |
| Drag a card out of the tray      | Places it, or all the selected ones         |
| Drag a card to the tray          | Takes it off the board and keeps the file   |
| Drag the right edge of a column  | Changes its width                           |
| Click a selected column's title  | Edits it                                    |
| Click the corner of a column     | Collapses it to its title, or expands it    |
| `Delete` on a selected column    | Sends it and its cards to the trash         |
| Select a column, click the dots  | Turns it into a board with its cards        |
| Drag the dot of a selected card  | Draws a line to where it is dropped         |
| Click a line                     | Selects it, with its tools at the left      |
| Drag a line                      | Moves it with its cards                     |
| Drag the middle dot of a line    | Curves it. A double click makes it straight |
| Drag an end of a line            | Takes it to another card, column or spot    |
| Click a selected line's label    | Edits it. `Shift` + `Enter` adds a line     |
| Double click a note              | Edits its text                              |
| Double click a document          | Opens its text in a large sheet             |
| Click the name in the sheet      | Renames the document and its file           |
| `Escape`, X, or click outside    | Closes the sheet, with everything saved     |
| Click a link in a note           | Opens it in the browser, or its board       |
| Double click a swatch            | Changes its color                           |
| Double click a board             | Opens it                                    |
| Select a board, click the dots   | Creates a shortcut to it                    |
| Select a shortcut, use the dots  | Finds the board it opens                    |
| Select a note, click the dots    | Creates a synced copy of it                 |
| Click the icon of a synced note  | Lists the other boards that show it         |
| Double click an image            | Shows it large                              |
| Double click a link              | Opens it in the browser                     |
| Double click any other file      | Opens it in the program of the computer     |
| Select an audio, click **Loop**  | Makes it start again at the end             |
| Select cards, click **Color**    | Changes their color, or takes it off        |
| Select cards, click **Tags**     | Adds, creates or takes off their tags       |
| Point at the tags of a card      | Shows their names. A click changes them     |
| Select a card, click **Comment** | Writes a comment about it, or changes it    |
| Point at the bubble of a card    | Shows its comment. A click edits it         |
| Select cards, click the dots     | Locks their position, or unlocks it         |
| Select cards, click the dots     | Brings them to the front, or to the back    |
| Select boards, click **Icon**    | Changes their icon, or gives them a cover   |
| Select notes, click the dots     | Turns them into headings, and back          |
| Select notes, click the dots     | Turns them into documents, and back         |
| Select an image, click **Edit**  | Opens it to crop, rotate or flip it         |
| `Ctrl` + `K`, or the magnifier   | Searches all the boards                     |
| Click the tag at the top         | Lists the tags and their cards              |
| Click the bubble at the top      | Lists the comments of all the boards        |
| Click a name in the path         | Goes back to that board                     |
| `Ctrl` + `O`, or the folder icon | Opens another project                       |
| `Enter`, while naming a board    | Keeps the new name. `Escape` discards it    |
| `Escape`, or a click outside it  | Stops editing                               |

### In a note

While you edit a note, the tools at the left change its format too:

| Control                          | What it does                                |
| -------------------------------- | ------------------------------------------- |
| `Ctrl` + `B`, `I`, `E`           | Bold, italic, inline code                   |
| `Ctrl` + `Shift` + `S`           | Strikethrough                               |
| `Ctrl` + `Alt` + `1`, `2`, `0`   | Large heading, heading, normal text         |
| `Ctrl` + `Alt` + `C`, `N`        | Code block, callout                         |
| `Ctrl` + `Shift` + `B`           | Quote                                       |
| `Ctrl` + `Shift` + `7`, `8`, `9` | Numbered list, list, tasks                  |
| `Tab`, `Shift` + `Tab`           | Moves a list item, or changes of cell       |
| `Enter`, `Shift` + `Enter`       | New paragraph, new line                     |
| `Ctrl` + `Z`                     | Undoes the last change of the text          |
| Click **Text style**             | Offers the styles, colors and highlights    |
| Click **Insert**                 | Adds a divider, or a link to another board  |
| Click **Link**                   | Adds, changes or takes off a link           |
| **Row**, **Column**, in a table  | Add one after the cell, or delete it        |
| `Ctrl` + `V`                     | Pastes with the formats of the page         |
| `Ctrl` + `Shift` + `V`           | Pastes only the text                        |

### On a large image

| Control                          | What it does                                |
| -------------------------------- | ------------------------------------------- |
| Wheel, or the buttons below      | Zooms in and out                            |
| Drag                             | Moves the image when it is zoomed in        |
| **Edit**                         | Crops, rotates or flips it, and comes back  |
| Click the percentage             | Shows it at its real size                   |
| Left and right arrows            | Go to the previous and next image           |
| Right click, **Copy image**      | Copies it at full size                      |
| `Escape`, or click outside       | Goes back to the board                      |

### Editing an image

| Control                          | What it does                                |
| -------------------------------- | ------------------------------------------- |
| **Crop**                         | Shows the whole image and the part to keep  |
| Drag a handle or an edge         | Changes the part that stays                 |
| Drag inside, or arrow keys       | Moves that part. `Shift` moves it more      |
| Drag outside of it               | Starts a new one                            |
| **Rotate left**, or a **Flip**   | Turns or mirrors the image                  |
| **Save**                         | Applies everything, as one step to undo     |
| `Escape`, or **Cancel**          | Leaves the image as it was                  |

Editing an image never changes its file: the crop, the rotation and the flip are saved in `board.json`.

## Moving between boards

The path at the top, such as `Home / Menu`, starts at the folder that was opened. The app never
goes above it. A board that was already visited keeps its position and zoom until the app closes.

## Search

The search looks in every board of the project: the names of boards and files, the text of notes,
captions, line labels, column titles, tags, and the title, description and address of links. Accents and
capital letters do not matter: `pinata` finds `Piñata`. The up and down arrows choose a result, and
`Enter` opens its board with the card selected and in view. If the card is in a collapsed column, the
column expands, and undo collapses it again. A result that is a board opens that board, and a shortcut to a board is found by the name of that board. A note with synced copies is found once, where the original is. Results can be
sorted by last viewed, last modified or relevance. Before you type, the search lists the last boards
you viewed. That list is kept with the data of the app, not in the project. The trash is not searched.

## Tags

Tags mark cards and columns that share a topic, wherever they are. A card only shows how many it has.
The Tags panel, at the top, lists every tag of the project with its number of cards. Choosing one shows
its cards in all the boards, and a click takes you to the card. The dots next to a tag, in the menu of the
toolbar, rename it, change its color or delete it. That reaches every board and the trash, and undo
brings it back. If the `board.json` of a board can't be read, nothing is changed and the app says which one.
Accents and capital letters do not make two tags different. Names and colors are kept in `.mosa/tags.json`, in the
folder of the project, and a tag that another program writes in a `board.json` joins the list by itself.

## Comments

A comment keeps a doubt or a reminder about a card or a column out of its text. There is one for each,
in plain text. `Ctrl` + `Enter` or a click outside saves it, `Escape` leaves it as it was, and deleting
all the text deletes the comment. The Comments panel, at the top, lists the ones of all the boards and
filters them by the words of the comment or the name of the card. A click takes you to the card. Only one
panel is open at a time, Tags or Comments. Comments are saved as `comment` in `board.json`.

## Trash

The trash, at the bottom left, lists what was deleted. **Restore** returns a card to its board and
position, or to Home if that board no longer exists. To use a card somewhere else, drag it from the
trash to the open board: it stays where you drop it, even if it came from another board. Dropping it
outside the board, or pressing `Escape`, leaves it in the trash. **Delete forever** and **Empty trash**
ask first. Deleted cards are kept in the `.mosa/trash` folder of the project.

## Right click menu

The menu of the right click only shows what applies to the selection. **Move to Board** sends the cards to
the Unsorted tray of the parent board, or of a board in the open one. The menu can also be used with the
arrow keys and `Enter`, and `Escape` closes it.

## Undo and redo

Undo and redo cover creating, deleting, moving, resizing, renaming, changing colors, styles,
icons, covers, tags, comments, lines or loop and editing images, and change the files back too. They are also at the top right. Undoing a new note sends it to the trash, with its text. If another
program changed a card in the meantime, the app leaves it alone and says so. The history lasts while
the board is open. While you edit a note, the shortcuts act on its text.

## Unsorted cards

A file or folder that arrives without a position, such as one that an AI adds, waits in a tray called
Unsorted and never covers another card. A button at the top right says how many there are and opens it.
When it is empty the button goes away, and it comes back while you drag a card, so that you can drop it
there. A card in the tray keeps its color, size, tags and comment, and its lines return when you place it.

## Changes from other programs

Changes made by another program, such as an AI working in the same folder, show up on their own.
Zoom, position and selection stay as they are, and a card that you are dragging, resizing or editing
is left alone until you finish. If the folder of the open board is renamed or moved inside the project, it stays
open. If it is deleted, the app says so.
While a project is open, Windows does not let you rename the folders above it.

## Shortcuts to a board

A shortcut is another way into a board, for when it is needed in more than one place. It looks like the
board it opens, with an arrow, and shows its title, icon, color, cover and number of cards. Change those on
the original. Its position, tags, comment and lock are its own. **Create a Shortcut to This Board**, in the
menu of a board, leaves one next to it, ready to be moved to any other. Cards dropped on it go into the
original, and **Find Original Board** shows where that is. The path at the top shows the way you came in.
It is a `.shortcut` file with the path of the board from the folder of the project, and its ID:
`Board=characters/villains` and `Id=...`. The app corrects that path when the board is renamed or moved. If the board is
deleted, the shortcut says "Board not found" until it is restored.

## Synced copies of a note

A synced copy shows the same note in more than one place. **Create Synced Copy**, in the menu of a note,
leaves one next to it, ready to be moved to any board. What is written in one shows in all of them, and they
share the color, style, tags and size. The position, comment and lock are of each card. An icon in the bottom
corner says how many there are, and lists the other boards that have one: choosing a board opens it with that
card selected. Duplicating or pasting a note that has copies makes another one.
It is a `.synced` file with the path of the note from the folder of the project: `Note=Characters/Ana.md`. The
app corrects that path when it renames or moves the note, and when its board is renamed or moved. If the note is deleted in the app, one
of its copies keeps the text. If its file is not there, the card says "Note not found".

## Icons and covers

A board has an icon and a color. The icon is one of the 1512 [Phosphor](https://phosphoricons.com)
icons, which are part of the app, or up to four letters. **Search icons** finds them by name or by a
related word: `food` finds a carrot. An image can be the cover of a board, in place of its icon and
color: a PNG, JPG, GIF or WebP file, copied into the folder of the board as `.portada.png`, or with its
own extension. Removing it shows the icon again. A cover that was replaced or removed can come back
with undo only while the board that shows it is open.

A new board gets both when you give it its first name: an icon that matches a word of the name, in Spanish
or English, and a pastel color. `Personajes` and `Characters` get one of people, and a name without a match
gets a generic icon. Naming it and its look are undone together. Renaming it later changes neither, and
pressing `Escape` instead of naming it leaves the default look.

## Colors, headings and swatches

Notes, images, links and other files can have a color, from the palette or written as a hex code. It is saved
as `color` in `board.json`, and the text on it changes to one that can be read. The color of an image
shows through its transparent parts.

A heading is a note with large text and no card behind it, to name an area of the board. Turning a note
into a heading only adds `"style": "heading"` to `board.json`: its text, color and size are kept for when
it comes back. A swatch shows a
color and its hex code, which is the text of its `.md` file. A note with a style that this app does not know is shown as a normal note.

## Documents

A document is a note for a long text, such as a scene or a chapter. On the board it is a small card with its
name and its number of words, and a double click opens the text in a sheet over the board. The sheet has the
same tools and shortcuts as a note and is saved in the same way. If another program changes the file, the new
text shows in the open sheet, unless you have something unsaved: then the app asks which version to keep.
Changing the name at the top renames the file, and its position, column, lines, links and synced copies
follow it. Turning a note into a document only adds `"style": "document"` to `board.json`, so it comes back
the same.

## Lines

A line follows its cards. Drop an end on a card to join it to the whole card, or hold it still for half a
second first to pin it to that point. Dropped anywhere else, it stays loose on the board. A line can have a
color, an arrow on either end, three widths, dashes and a label. **Lock Position**, behind the dots, keeps it
from being moved or curved by mistake. When a card is deleted, its lines stay in the same place with a loose
end, and undo joins them again. A line to a card that does not exist is not shown, but stays in `board.json`.

## Saving notes

A note is saved when you pause typing and when you stop editing. If another program changed
its file in the meantime, the app asks which version to keep. If Windows shuts down before you
answer, the file stays as it is and what you typed is saved beside it, as `Note (my version).md`.

## Size, order and position

To resize a card, drag its right edge, its bottom edge or the corner between them. A note grows with
its text until you change its height. From then on that height stays, and the note grows again only
when what you type no longer fits. Boards inside a board always have the same size.

When cards overlap, **Bring to Front** and **Send to Back**, behind the dots, change which one is on top.
Several selected cards and columns move together and keep the order they had. The cards of a column are always
on its layer.

**Lock Position**, behind the dots, keeps the selected cards and columns from being moved or resized by
mistake. A small padlock shows which ones are locked. They can still be edited, and a locked card inside a
column moves with it.

## Turning a column into a board

When a column grows too much, **Convert to Board**, behind the dots, puts a board in its place, with its title,
its color and the lines that reached it. Its cards wait in the Unsorted tray of the new board, in the same order.
If another program adds something to that board before you undo, the board stays above the column.

## Images

PNG, JPG, WebP, SVG and GIF files show as images, and GIFs play while they are in view. Adding a
file copies it into the folder of the board, with its own name or `photo 2.png` if that name is
taken. The original stays where it was. An image keeps its proportions when you resize it. To add a
caption, select the image and click **Caption**. Double-click a caption to change it, and leave it empty
to remove it. It is the `title` of the card in `board.json`.

## Other files

Any other file, and an image that can't be read, shows its icon, name and size. A file that could run a
program, such as `.exe`, `.bat` or `.lnk`, asks before it opens.

## Links to web pages

A link is a `.link` file with the format of a Windows shortcut: `URL=`, and optionally `Title=`, `Image=`
and `Description=`. Only `http` and `https` addresses open. The app looks up the title, image and
description of a page once, when its card is first seen, and writes them in the file. It keeps a small copy
of the image in the `.mosa/previews` folder of the project, so the card looks the same offline. This is the only
time the app uses the network. With no internet, the link shows its address, and the app tries again the
next time the project is opened. For YouTube and Vimeo, it asks the site for the title and image of the video.

## Audio

MP3, WAV, OGG, M4A and FLAC files play in their card, with a bar to jump to any part. An audio goes on
when its card leaves the view, and stops when you go to another board. One that can't be read, such as an
OGG with Opus, shows as any other file.

## Markdown in notes

Notes show headings, bold, italic, strikethrough, links, lists, tasks, tables, text color, highlight,
quotes, callouts, code and dividers. Any other Markdown stays as plain text.

## Exporting an image

**Export**, next to **View**, makes an image of the open board. **Save as PNG** asks where to save it, and
**Copy image** leaves it ready to paste in another program.

- **The whole board** has every card, column and line, also what does not fit on the screen.
- **A part of the board:** drag a rectangle over it, and the image has exactly what is inside. `Escape`, or a
  click without dragging, cancels.
- **Transparent background** leaves out the color of the board. Text outside a card keeps its color, so white
  text may not be seen on a white page. Some programs lose the transparency when they paste: save a PNG for them.

The image has twice the size of the board at 100%, so its text stays sharp, and the light or dark look that is
in use. It does not show the dots, the selection or the cards in Unsorted. An image has at most 100 million
pixels, and 16,384 on each side: a board that needs more is made smaller, and the app says so.

It can't be saved inside the project, where it would become a card. Exporting changes nothing on the board.

## Sharing a board or a project

**Export as ZIP**, in the **Export** menu, puts a board in one file that you can give to someone else.

- **This board** has the open board and the boards inside it, with its title, icon, color and cover. **Whole
  project** has every board.
- **Tags** and **Comments** go in unless you turn them off. A board takes only the tags that it uses.
- A shortcut or a synced copy that leads outside the board goes in as a note: the synced copy with its text, and
  the shortcut with the title of its board. A link to a board or note outside goes in as plain text.
- What you don't see on the boards stays out: the trash, hidden files, and the instructions for an AI in
  `.claude`, `CLAUDE.md` and `CLAUDE.local.md`.

It can't be saved inside the project. Exporting changes nothing in it.

There are two ways to use a ZIP, and both work with a board and with a whole project:

- **As one more board of an open project:** choose **Import a ZIP** in the **Export** menu, or drop the file on the
  board. If you drop it, the app asks if you want the board or only the file. The board keeps its title, and
  importing the same ZIP again makes another board. Nothing that was there changes: when a tag is in both, it keeps
  the color of the project. `Ctrl` + `Z` moves the imported board to the trash.
- **As a new project:** on the start screen, **Open ZIP as project** asks for a name and a location.

The ZIP is a normal one, with the folder of a project inside. The app refuses a ZIP that is damaged, that was not
made by it or that tries to write outside its folder, and leaves nothing behind. It also ignores instructions for an
AI that come in a ZIP.

## Picture of a board

`mosa` saves a board as a PNG from a terminal, so an AI that arranges the cards can look at the
result. It shows no window, works whether the app is open or not, and never changes the project:

```sh
mosa picture "Garden Party" party.png
mosa picture "Garden Party" drinks.png --board "Menu"
mosa picture "Garden Party" part.png --area "0,0,800,400"
```

The command is in the folder of the app. In PowerShell, write its path in place of `mosa`:
`& "$env:LOCALAPPDATA\Programs\Mosa Native\mosa.exe"`. From the code, write
`cargo run -- picture` instead of `mosa picture`.

- `--board` is the path of the folder of a board inside the project, such as `"Menu/Drinks"`. Without it, the
  picture is of the project itself.
- `--area` is `x,y,width,height`, with the same numbers as `board.json`. Without it, the picture
  shows every card.
- A picture has at most 2000 pixels on each side. What does not fit is made smaller, and the
  command says so: ask for a part of the board to read its text.
- The image replaces one with the same name. It can't be saved inside the project, where it
  would become a card.
- If something goes wrong, it writes what happened and ends with an exit code other than zero.

## Working with an AI

When a folder is opened, the app writes `.claude/rules/mosa-native.md` in it. Claude Code reads that
file by itself in any session started there, so it already knows how boards and cards are stored,
how to arrange them without overlaps, and how to look at a picture of the result.

It also adds a server named `mosa` to the `.mcp.json` of the folder. With it, Claude Code gets tools for the
boards, and asks for a change instead of writing `board.json` by hand:

| Tool            | What it does                                                                    |
| --------------- | ------------------------------------------------------------------------------- |
| `read_board`    | Reads the cards, columns and lines of a board, or the whole text of one card     |
| `add_cards`     | Adds notes, headings, documents, boards and links                               |
| `move_cards`    | Moves cards, changes their width, and takes them out of Unsorted                |
| `edit_card`     | Changes a part of a text, a color, or the title and icon of a board             |
| `look_at_board` | Shows the AI a picture of a board, or of a part of it                           |

- **To use them,** open the folder in Mosa Native once, start Claude Code in that folder and accept the `mosa`
  server when it asks.
- **You can work at the same time.** The app and the tools take turns to save, so neither undoes what the other
  did. This is not so when an AI writes `board.json` by itself.
- The server works whether the app is open or not, uses no network, and only reaches the project of the
  folder where the AI was started. It ends with the session.
- It does not move the cards that you locked. Lines, columns, tags, comments and deleting have no tool
  yet: for those, the AI still writes the files.
- In `.mcp.json` the app writes only the `mosa` entry. If the file is damaged, it leaves it as it is.
- Another AI that supports MCP can use the same server: its command is `mosa mcp`, started in the folder of
  the project.

That file belongs to the app, which rewrites it when it changes. Write your own rules in
`.claude/CLAUDE.md`: the app never touches it, or anything else in `.claude`. That file and `.mcp.json` have
the path of the `mosa` command on your computer, so leave them out if you share the folder.

## Size, speed and memory

Compared with the desktop app of Mosa, the web version:

|                                | Mosa Native | Mosa   |
| ------------------------------ | ----------- | ------ |
| Installer                      | 11 MB       | 125 MB |
| Installed                      | 45 MB       | 360 MB |
| From launch to a visible board | 404 ms      | 929 ms |
| Memory in use                  | 22 MB       | 184 MB |
| Memory reserved                | 100 MB      | 387 MB |

Mosa Native from the code of December 2026, with its memory measured again in 0.5.0, and Mosa 0.3.0.
Times and memory are the median of five runs of each app with the Garden Party example, on Windows 11
with an Intel Core i5-14600KF and 32 GB of memory.

- **Mosa Native** is a release build that gets the folder when it starts. The time ends when
  the board is visible on the screen.
- **Mosa** always shows its start screen first. Its time adds what it takes to show
  that screen, about 535 ms, and to open the board from it, about 400 ms. The time a person
  takes to click is not counted. It ran with a data folder of its own, apart from the one of daily
  use.
- **Memory** is read five seconds after the board opens, and adds up all the processes of the
  app. In use is the private working set, and reserved is the private bytes. Memory on the
  graphics card is not included.
