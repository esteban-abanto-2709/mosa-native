use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct File {
    pub size: u64,
    pub loops: bool,
}

impl File {
    pub(crate) fn read(path: &Path, name: &str, loops: bool) -> Self {
        let file = fs::metadata(path).ok().filter(fs::Metadata::is_file);
        Self {
            size: file.map_or(0, |file| file.len()),
            loops: loops && is_audio(name),
        }
    }
}

pub fn is_audio(name: &str) -> bool {
    let extension = Path::new(name).extension().unwrap_or_default();
    let extension = extension.to_string_lossy().to_lowercase();
    ["mp3", "wav", "ogg", "m4a", "flac"].contains(&extension.as_str())
}

pub fn first_byte(text: &[u8]) -> u8 {
    unsafe { *text.as_ptr() }
}
