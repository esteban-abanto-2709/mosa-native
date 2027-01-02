use std::path::PathBuf;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::{ServerHandler, tool, tool_handler, tool_router};

use crate::read::{self, ReadBoard};

pub struct Server {
    folder: PathBuf,
}

impl Server {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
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
}

#[tool_handler(
    name = "mosa",
    instructions = "Tools for the boards of the Mosa Native project in this folder. Prefer them to \
        writing board.json by hand: they never undo what the user moves at the same time. Read a \
        board before you change it. Coordinates are whole numbers of pixels from the top left \
        corner of each card: x grows to the right and y grows down."
)]
impl ServerHandler for Server {}
