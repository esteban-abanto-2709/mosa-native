use std::path::PathBuf;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};

use crate::cards::{self, AddCards, MoveCards};
use crate::edit::{self, EditCard};
use crate::picture::{self, LookAtBoard};
use crate::read::{self, ReadBoard};

pub struct Server {
    folder: PathBuf,
    app: PathBuf,
}

impl Server {
    pub fn new(folder: PathBuf, app: PathBuf) -> Self {
        Self { folder, app }
    }
}

#[tool_router]
impl Server {
    #[tool(
        description = "Read a board: its cards with their text and position, its columns and its lines. \
            A card without x and y is in Unsorted, or in a column that lists it. Cards at the end \
            are drawn on top. A document comes without its text: name it in `card` to read it.",
        annotations(read_only_hint = true)
    )]
    fn read_board(&self, Parameters(asked): Parameters<ReadBoard>) -> Result<String, String> {
        read::read_board(&self.folder, &asked)
    }

    #[tool(
        description = "Add cards to a board. Returns the name of each one, which the other tools ask \
            for. To add an image or another file, copy it into the folder of the board and place it \
            with move_cards. Leave 40 pixels or more between cards.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn add_cards(&self, Parameters(asked): Parameters<AddCards>) -> Result<String, String> {
        cards::add_cards(&self.folder, &asked)
    }

    #[tool(
        description = "Move cards of a board, or change their width. It also places a card that is in \
            Unsorted. If one of them can't be moved, none is.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    fn move_cards(&self, Parameters(asked): Parameters<MoveCards>) -> Result<String, String> {
        cards::move_cards(&self.folder, &asked)
    }

    #[tool(
        description = "Change a card: a part of its text, its color, or the title and the icon of a \
            board. Give only what changes. Returns the name of the card, because a board with a new \
            title also gets a new folder name.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    fn edit_card(&self, Parameters(asked): Parameters<EditCard>) -> Result<String, String> {
        edit::edit_card(&self.folder, &asked)
    }

    #[tool(
        description = "Look at a picture of a board, as the user sees it. Use it after you add or move \
            cards, to check that nothing overlaps or is cut. It changes nothing.",
        annotations(read_only_hint = true)
    )]
    fn look_at_board(
        &self,
        Parameters(asked): Parameters<LookAtBoard>,
    ) -> Result<CallToolResult, String> {
        let (image, told) = picture::look_at_board(&self.folder, &self.app, &asked)?;
        let image = ContentBlock::image(image, "image/png");
        Ok(CallToolResult::success(vec![
            image,
            ContentBlock::text(told),
        ]))
    }
}

#[tool_handler(
    name = "mosa",
    instructions = "Tools for the boards of the Mosa Native project in this folder. Prefer them to \
        writing board.json by hand: they never undo what the user moves at the same time. Read a \
        board before you change it. Coordinates are whole numbers of pixels from the top left \
        corner of each card: x grows to the right and y grows down."
)]
impl ServerHandler for Server {}
