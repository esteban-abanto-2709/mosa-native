## The name of this language, in this same language. It is shown in the list of languages

language-name = English

## View menu

view = View
view-zoom = Zoom
view-zoom-hint = Hold Ctrl and scroll to zoom
view-zoom-out = Zoom out
view-zoom-in = Zoom in
view-zoom-level = { $percent }, reset to 100%
view-zoom-reset = Reset to 100% (Ctrl+0)
view-fit = Scale to fit
view-fit-hint = Scale to fit (Shift+1)
view-theme = Theme
view-theme-hint = { $key } switches light and dark
theme-light = Light
theme-dark = Dark
theme-system = System
language = Language
language-current = Language: { $language }

## Toolbar

tool-note = Note
tool-link = Link
tool-to-do = To-do
tool-table = Table
tool-line = Line
tool-board = Board
tool-column = Column
tool-color = Color
tool-document = Document
tool-heading = Heading
card-convert-to-board = Convert to Board
card-convert-to-document = Convert to Document
card-convert-to-heading = Convert to Heading
card-convert-to-note = Convert to Note
card-create-a-shortcut-to-this-board = Create a Shortcut to This Board
card-create-synced-copy = Create Synced Copy
card-find-original-board = Find Original Board
tool-trash = Trash
tool-upload = Upload
tool-icon = Icon
tool-edit = Edit
tool-caption = Caption
tool-weight = Weight
tool-back = Back
tool-more-options = More options
tool-upload-hint = Upload a file (you can also drag it from your computer)
tool-thin = Thin
tool-medium = Medium
tool-thick = Thick
tool-tags = Tags
tool-loop = Loop
tool-comment = Comment
tool-more = More
tool-text-style = Text style
tool-insert = Insert
tool-strikethrough = Strikethrough
tool-start = Start
tool-end = End
tool-label = Label
tool-dashed = Dashed
tool-bold = Bold
tool-italic = Italic
tool-list = List
tool-numbered = Numbered
tool-row = Row
tool-delete-row = Delete row
tool-delete-column = Delete column
tool-add-hint = Click or drag to add: { $tool }
color-light-grey = Light grey
color-grey = Grey
color-teal = Teal
color-green = Green
color-brown = Brown
color-yellow = Yellow
color-orange = Orange
color-red = Red
color-pink = Pink
color-purple = Purple
color-blue = Blue
color-dark-blue = Dark blue
color-no-color = No color
color-hex = Hex code of the color
color-group = Colors
color-wrong = Write a hex code, such as { $example }.
format-large-heading = Large heading
format-heading = Heading
format-normal-text = Normal text
format-code-block = Code block
format-callout = Callout
format-quote = Quote
color-gray = Gray
color-black = Black
color-lime = Lime
format-swatch = { $group }: { $color }
format-color = Color
format-default = Default
format-highlight = Highlight
format-divider-line = Divider line
format-link-to-board = Link to board
format-link-url = Link URL
format-inline-code = Inline code
format-inline-code-hint = Inline code ({ $key }+E)
icon-recommended = Recommended
icon-letters-numbers = Letters & numbers
icon-upload-an-image = Upload an image
board-picker-search-boards = Search boards
board-picker-no-results = No results.
board-picker-loading = Loading…
board-picker-boards = Boards
icon-remove-image = Remove image
icon-upload-image = Upload image
icon-no-icons-found = No icons found
icon-group = Icons
icon-search = Search icons
icon-search-placeholder = Search icons...
card-bring-to-front = Bring to Front
card-send-to-back = Send to Back
card-unlock-position = Unlock Position
card-lock-position = Lock Position

## Start window and projects

start-list-unread = Could not read the list of projects: { $error }
start-search-projects = Search projects
start-project-name = Project name
start-list-unsaved = Could not save the list of projects: { $error }
start-zip-unopened = The ZIP could not be opened: { $error }
start-cant-create = The project can't be created in that location.
start-zip-foreign = { $name } was not exported from Mosa Native.
start-choose = Choose
start-picker-failed = Could not open the picker: { $error }
start-no-projects-found = No projects found
project-not-found = Folder not found: { $folder }
start-more-options = More options for { $name }
start-show-in-file-explorer = Show in File Explorer
start-remove-from-list = Remove from list
start-create = Create
start-open = Open
start-browse = Browse
start-back = Back
start-create-new-project = Create new project
start-open-zip-as-project = Open ZIP as project
start-create-detail = Create a new Mosa project under a folder.
start-open-folder-as-project = Open folder as project
start-open-detail = Choose an existing folder on this computer.
start-zip-detail = Choose a ZIP exported from Mosa Native.
start-location-label = Location: { $folder }
start-location = Location
start-result = Your project will be created in { $folder }
start-result-unnamed = A new folder with this name will be created there.
start-minimize = Minimize
start-close = Close
start-opening-zip = Opening the ZIP...
start-version = Version { $version }
start-no-name = Write a name for the project.
start-bad-name = A name can't start or end with a dot or have \ / : * ? " < > |
start-taken = Something with that name already exists there.
project-unopened = Could not open { $folder }: { $error }
project-no-window = Could not open a window: { $error }
project-unprepared = The trash and the tags of an earlier version can't be moved: { $error }

## Boards

board-home = Home
board-back-to = Back to { $board }
board-links-left =
    { $more ->
        [0] Couldn't correct the links in { $board }
       *[other] Couldn't correct the links in { $board } and { $more } more
    }
board-tool-hint = { $tool } ({ $keys })
board-undo = Undo
board-redo = Redo
board-open-another-project = Open another project
board-open-another-hint = Open another project (Ctrl+O)
board-upload = Upload
board-import = Import
board-file-unchosen = Could not choose a file: { $error }
board-image-unchosen = Could not choose an image: { $error }
board-tags = Tags
board-comments = Comments
board-search = Search
board-search-hint = Search (Ctrl+K)
board-card-gone = It is no longer on this board.
board-unwatched = Changes made by other programs won't show up: { $error }
board-gone = This board no longer exists.
board-old = This is the last version that could be read. { $error }
board-folder-gone = The folder of this board is gone. It may have been renamed, moved or deleted.

## Export and import

export-zip-working = Exporting the ZIP...
zip-what-to-export = What to export
zip-this-board = This board
zip-whole-project = Whole project
zip-about-project = { $project }, with all its boards.
zip-about-board = { $board }, with the boards inside it.
zip-tags = Tags
zip-tags-detail = With their names and colors
zip-comments = Comments
zip-comments-detail = The ones on cards and columns
zip-outside-shortcuts =
    { $count ->
        [one] { $count } shortcut leads outside this board. It goes in as a note.
       *[other] { $count } shortcuts lead outside this board. They go in as notes.
    }
zip-outside-copies =
    { $count ->
        [one] { $count } synced copy leads outside this board. It goes in as a note.
       *[other] { $count } synced copies lead outside this board. They go in as notes.
    }
zip-shortcuts =
    { $count ->
        [one] { $count } shortcut
       *[other] { $count } shortcuts
    }
zip-copies =
    { $count ->
        [one] { $count } synced copy
       *[other] { $count } synced copies
    }
zip-outside-both = { $shortcuts } and { $copies } lead outside this board. They go in as notes.
zip-export-as-zip = Export as ZIP
zip-export = Export
zip-cancel = Cancel
zip-zip-saved = ZIP saved
zip-failed = The ZIP was not exported. { $problem }
export-working = Exporting the image...
export-empty = There is nothing in that part of the board
export-failed = The image was not exported. { $problem }
export = Export
export-as-zip = Export as ZIP...
import-a-zip = Import a ZIP...
export-save-as-png = Save as PNG
export-copy-image = Copy image
export-transparent = Transparent background
export-whole = Export the whole board
export-part = Export a part of the board
export-share = Share as a ZIP
export-taken =
    { $kind ->
        [zip] There is already a ZIP called { $file } in that folder.
       *[png] There is already an image called { $file } in that folder.
    }
export-unsaved = Your last changes are not saved yet.
export-uncopied = It could not be copied: { $error }
export-saved = Image saved
export-copied = Image copied
export-saved-smaller = Image saved. It is too big for full quality, so its size is { $percent }%.
export-copied-smaller = Image copied. It is too big for full quality, so its size is { $percent }%.
export-not-png = The image must end in .png: { $file }
export-no-folder =
    { $kind ->
        [zip] The folder for the ZIP does not exist: { $file }
       *[png] The folder for the image does not exist: { $file }
    }
export-inside =
    { $kind ->
        [zip] Save the ZIP outside the project, or it would become a card.
       *[png] Save the image outside the project, or it would become a card.
    }
export-no-cards = There are no cards on the board.
export-no-cards-there = There are no cards in that area. All the cards are in { $area }
export-undrawn = The board could not be drawn: { $error }
export-uncreated = The image could not be created: { $error }
export-image-unsaved = Could not save { $file }: { $error }
export-wrong-window = its window is not the expected one
export-mark-hint = Drag over the part to export. Press Escape to cancel.
import-working = Importing the ZIP...

## Panels and search

panel-close = Close
panel-open-board = Open { $board }
comments-search-comments = Search comments
comments-empty = Select a card and choose Comment in the toolbar to add the first one
search-none = No results.
comments = Comments
search-last-viewed = Last viewed
search-last-modified = Last modified
search-relevance = Relevance
search = Search
search-show-more = Show { $count } more
search-more = + { $count } more
search-cut = Only the first { $count } are shown.
search-none-viewed = No boards viewed yet.
search-recently-viewed = Recently viewed
search-sort = Sort results: { $order }
search-working = Searching…
search-matches =
    { $count ->
        [one] { $count } match
       *[other] { $count } matches
    }
search-all = Search all boards
search-results = Results
tags-unsaved = The colors and names of the tags can't be saved: { $error }

## Trash

trash-unread = Couldn't read the trash: { $error }
trash-restored = Restored to { $place }
trash-restored-as = Restored to { $place } as { $name }
trash-board-gone = Its board no longer exists. { $restored }
trash-cant-restore = Couldn't restore: { $error }
trash-cant-delete = Couldn't delete: { $error }
trash-cant-empty = Couldn't empty the trash: { $error }
trash-cancel = Cancel
trash-delete-board = { $name } and everything inside it will be deleted forever. This can't be undone.
trash-delete-card = { $name } will be deleted forever. This can't be undone.
trash-delete-title = Delete forever?
trash-delete-forever = Delete forever
trash-empty-title = Empty trash?
trash-empty-trash = Empty trash
trash-empty-detail = Everything in the trash will be deleted forever. This can't be undone.
trash-from = From { $place }
trash-restore = Restore
trash-unknown-date = Unknown date
trash-today = Today
trash-yesterday = Yesterday
trash-date =
    { $month ->
        [1] Jan { $day }, { $year }
        [2] Feb { $day }, { $year }
        [3] Mar { $day }, { $year }
        [4] Apr { $day }, { $year }
        [5] May { $day }, { $year }
        [6] Jun { $day }, { $year }
        [7] Jul { $day }, { $year }
        [8] Aug { $day }, { $year }
        [9] Sep { $day }, { $year }
        [10] Oct { $day }, { $year }
        [11] Nov { $day }, { $year }
       *[12] Dec { $day }, { $year }
    }
trash-is-empty = The trash is empty
trash = Trash

## Tags

tags-placeholder = Enter tag name…
tags-edit-named = Edit tag { $tag }
tags-edit-tag = Edit tag
tags-cards =
    { $count ->
        [one] { $count } card
       *[other] { $count } cards
    }
tags-show-cards =
    { $count ->
        [one] Show { $count } card
       *[other] Show { $count } cards
    }
tags-back-to-tags = Back to tags
tags-rename-tag = Rename tag
tags-taken = There is already a tag with that name.
tags-delete-tag = Delete tag
tags-used-on = This tag is used on { $cards }
tags-create = Create tag ‘{ $tag }’
tags-hint = Tags let you mark cards and find them later in any board.
tags = Tags
tags-tag-name = Tag name
tags-all-tags = All tags
tags-empty = Select a card and choose Tags in the toolbar to add the first one
tags-none = No cards have this tag
tray-close-unsorted = Close Unsorted
tray-unsorted = Unsorted

## Cards and columns

card-board-not-found = Board not found
card-words =
    { $count ->
        [one] { $count } word
       *[other] { $count } words
    }
card-boards =
    { $count ->
        [one] { $count } board
       *[other] { $count } boards
    }
card-cards =
    { $count ->
        [one] { $count } card
       *[other] { $count } cards
    }
card-documents =
    { $count ->
        [one] { $count } document
       *[other] { $count } documents
    }
card-note-not-found = Note not found
card-card-options = Card options
card-cut = Cut
card-copy = Copy
card-duplicate = Duplicate
card-move-to-board = Move to Board
card-move-to-trash = Move to Trash
card-key-delete = Del
column-untitled = Untitled
column-column-title = Column title
column-drag-cards-here = Drag cards here
column-expand = Expand
column-collapse = Collapse
column-collapse-label = Collapse column
column-expand-label = Expand column
comment = Comment
comment-hint = Ctrl+Enter to save
comment-label = Comment: { $text }
card-locked = Locked
card-synced-copies = Synced copies
card-copies-here = There are { $count } synced copies of this card on the current board
card-copies = There are { $count } synced copies of this card
card-shortcut = Shortcut
card-invalid-link = Invalid link
card-line-label = Line label
card-paste-a-link = Paste a link
card-link-address = Address
card-document-name = Document name
card-board-name = Board name
player-unmute = Unmute
player-mute = Mute
player-volume = Volume
player-position = Position
player-pause = Pause
player-play = Play
card-tags = Tags: { $tags }
tray-hint = This board's cards are in Unsorted. Drag them onto the board to place them.
card-add-a-caption = Add a caption
card-image-caption = Image caption

## Messages of the board

warn-other-project = Cards can only be pasted in the project they were copied from.
warn-stale-copy = These cards can't be pasted any more. Copy them again.
warn-cant =
    { $action ->
        [undo] Couldn't undo: { $error }
        [redo] Couldn't redo: { $error }
        [paste] Couldn't paste: { $error }
        [duplicate] Couldn't duplicate: { $error }
        [layers] Couldn't change the layers: { $error }
        [card] Couldn't change the card: { $error }
        [column] Couldn't change the column: { $error }
       *[line] Couldn't change the line: { $error }
    }
card-parent-board = Parent board
warn-cant-move = Couldn't move to the board: { $error }
warn-renamed = { $name } came back as { $new }
warn-unread = Couldn't read the board: { $error }
warn-columns = Columns can't be copied. Choose their cards.
warn-cant-convert = Couldn't convert the column: { $error }
warn-board-stays = { $board } stays above the column, because it has something new.
warn-not-imported = { $file } could not be imported: { $error }
warn-not-pasted = The image could not be pasted.
warn-note-not-added = The note could not be added: { $error }
warn-not-added = { $name } could not be added: { $error }
warn-not-created = The card could not be created: { $error }
warn-folders = Folders can't be added. Left out: { $folders }
warn-no-address = This link has no web address that can be opened.
warn-file-gone = { $file } is no longer in the folder.
card-runs = { $file } can run a program
card-runs-detail = Open it only if you trust where it came from.
card-cancel = Cancel
card-open = Open
warn-cant-restore-here = Couldn't restore { $card }: it or this board is no longer there
warn-cant-restore = Couldn't restore { $card }: { $error }
import-title = Import this ZIP?
import-title-many = Import these ZIPs?
import-detail = { $file } has a board of Mosa Native. It can be added here as one more board, or kept as a file.
import-detail-many = { $count } of these files have boards of Mosa Native. They can be added here as more boards, or kept as files.
import-add-as-a-file = Add as a file
import-add-as-files = Add as files
import-import-board = Import board
import-import-boards = Import boards
import-cancel = Cancel
warn-bad-link = That link isn't valid. Use an address that starts with http:// or https://.
warn-cant-rename = Couldn't rename to "{ $name }": { $error }
warn-no-cover = { $file } can't be a cover: { $error }
warn-cant-cover = Couldn't change the cover of { $board }: { $error }
warn-cant-color = Couldn't change the color: { $error }
player-failed = The sound could not be played: { $error }
player-file-failed = { $file } could not be played: { $error }
player-lost = The sound stopped: the speaker is no longer there.
warn-cant-tag =
    { $action ->
        [rename] Couldn't rename the tag: { $error }
        [color] Couldn't change the color of the tag: { $error }
        [delete] Couldn't delete the tag: { $error }
       *[restore] Couldn't bring the tag back: { $error }
    }
warn-cant-tag-in =
    { $action ->
        [rename] Couldn't rename the tag in { $boards }
        [color] Couldn't change the color of the tag in { $boards }
        [delete] Couldn't delete the tag in { $boards }
       *[restore] Couldn't bring the tag back in { $boards }
    }
warn-choose-version = Choose first which version of the note stays.
warn-cant-lines = Couldn't change the lines: { $error }
warn-cant-trash = Couldn't move to trash: { $error }
warn-column-stays = A column was not deleted: another program changed it.
warn-cant-restore-column = Couldn't restore a column or a line: { $error }
warn-not-in-trash = Couldn't restore { $card }: it is no longer in the trash
warn-cant-edit = { $note } cannot be edited: { $error }
warn-cant-read = { $note } cannot be read: { $error }
save-failed = Your last changes are not saved. { $problem }
save-conflict = { $note } was also changed by another program. Which one stays?
save-keep-mine = Keep mine
save-use-the-file = Use the file
save-changed-outside = { $note } was also changed by another program.
save-unsaved = Your last changes are not saved
save-keep-open = Keep open
save-close-without-saving = Close without saving

## Images

image-unread = it could not be read
image-crop = Crop
image-rotate-left = Rotate left
image-flip-horizontal = Flip horizontal
image-flip-vertical = Flip vertical
image-edit-image = Edit image
image-discard = Discard
image-cancel = Cancel
image-save = Save
image-edit-named = Edit { $image }
image-copying = Copying the image…
image-uncopied = The image could not be copied: { $error }
image-copied = Image copied
image-copy-image = Copy image
image-large-image = Large image
image-zoom-out = Zoom out
image-real-size = Real size
image-zoom-in = Zoom in
image-fit-to-the-window = Fit to the window
image-edit = Edit
image-edit-hint = Crop, rotate or flip

## Reasons of an error. Most of them go after another sentence and a colon

error-damaged = { $file } is damaged: { $reason }
error-damaged-trash = the trash index is damaged: { $reason }
error-not-object = it is not an object
error-not-list = it is not a list
error-key-not-list = "{ $key }" is not a list
error-no-tag-list = it has no list of tags
error-unreadable = nothing was changed, because the board.json of { $boards } can't be read
error-in-trash = { $board } (in the trash)
error-the-trash = the trash
error-no-tag = there is no tag called "{ $tag }"
error-tag-taken = there is already a tag called "{ $tag }"
error-changed = the file was changed by another program
error-moved = { $card } was changed or deleted by another program
error-line-moved = the line was changed or deleted by another program
error-column-moved = the column was changed or deleted by another program
error-restacked = the order of the cards was changed by another program
error-not-text = the file is not UTF-8 text
error-bad-name = a name can't be empty, start or end with a dot, or have \ / : * ? " < > |
error-taken = something with that name already exists
error-gone = { $card } is no longer in its board
error-inside-itself = a board can't go inside itself
error-not-cover = it is not a PNG, JPG, GIF or WebP image that can be read
error-zip-damaged = it is damaged
error-zip-unsafe = it has files with names that are not safe
error-zip-foreign = it was not exported from Mosa Native
error-zip-too-big = it is too big for its size
