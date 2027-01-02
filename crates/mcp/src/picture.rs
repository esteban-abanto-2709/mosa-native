use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::project::Opened;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LookAtBoard {
    /// Folders from the project to the board, such as "characters/villains". Without it, Home.
    pub board: Option<String>,
    /// A part of the board, as "x,y,width,height" with the numbers of its cards, to read small
    /// text. Without it, the whole board.
    pub area: Option<String>,
}

pub fn look_at_board(
    started: &Path,
    app: &Path,
    asked: &LookAtBoard,
) -> Result<(String, String), String> {
    let opened = Opened::find(started, asked.board.as_deref())?;
    let failed = |error| format!("The picture could not be made: {error}");
    let folder = tempfile::tempdir().map_err(failed)?;
    let image = folder.path().join("board.png");
    let mut command = Command::new(app);
    command.arg("picture").arg(&opened.root).arg(&image);
    if !opened.path.is_empty() {
        command.arg("--board").arg(opened.path.join("/"));
    }
    if let Some(area) = &asked.area {
        command.arg("--area").arg(area);
    }
    let output = command.stdin(Stdio::null()).output().map_err(failed)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    let bytes = fs::read(&image).map_err(failed)?;
    let told = String::from_utf8_lossy(&output.stdout);
    let told: Vec<_> = told.lines().skip(1).collect();
    Ok((BASE64_STANDARD.encode(bytes), told.join("\n")))
}
