use std::env::{self, consts::EXE_SUFFIX};
use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Value, json};

const FILE: &str = ".mcp.json";
const SERVERS: &str = "mcpServers";
const NAME: &str = "mosa";

pub fn write(project: &Path) -> io::Result<()> {
    let command = env::current_exe()?.with_file_name(format!("mosa{EXE_SUFFIX}"));
    if !command.is_file() {
        return Ok(());
    }
    add(project, &command.to_string_lossy())
}

fn add(project: &Path, command: &str) -> io::Result<()> {
    let file = project.join(FILE);
    let before: Value = match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error),
    };
    let mut config = before.clone();
    let server = config
        .as_object_mut()
        .map(|config| config.entry(SERVERS).or_insert_with(|| json!({})))
        .and_then(Value::as_object_mut)
        .map(|servers| servers.entry(NAME).or_insert_with(|| json!({})))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| io::Error::other(format!("{FILE} does not have the expected shape")))?;
    server.insert("command".into(), command.into());
    server.insert("args".into(), json!(["mcp"]));
    if config == before {
        return Ok(());
    }
    let mut bytes = serde_json::to_vec_pretty(&config)?;
    bytes.push(b'\n');
    board::write_file(&file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_entry_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let saved = || serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap();
        add(dir.path(), "C:/mosa.exe").unwrap();
        let mosa = json!({ "command": "C:/mosa.exe", "args": ["mcp"] });
        assert_eq!(saved(), json!({ "mcpServers": { "mosa": mosa } }));
        assert!(board::read(dir.path()).unwrap().is_empty());

        let mine = json!({
            "mcpServers": {
                "other": { "command": "other" },
                "mosa": { "command": "old", "args": [], "env": { "A": "1" } },
            },
            "more": true,
        });
        fs::write(&file, mine.to_string()).unwrap();
        add(dir.path(), "C:/mosa.exe").unwrap();
        let mut expected = mine;
        expected["mcpServers"]["mosa"]["command"] = "C:/mosa.exe".into();
        expected["mcpServers"]["mosa"]["args"] = json!(["mcp"]);
        assert_eq!(saved(), expected);

        let written = fs::metadata(&file).unwrap().modified().unwrap();
        add(dir.path(), "C:/mosa.exe").unwrap();
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), written);
    }

    #[test]
    fn a_damaged_file_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        for damaged in ["{ \"mcpServers\": ", "[]", r#"{ "mcpServers": [] }"#] {
            fs::write(&file, damaged).unwrap();
            assert!(add(dir.path(), "C:/mosa.exe").is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), damaged);
        }
    }
}
