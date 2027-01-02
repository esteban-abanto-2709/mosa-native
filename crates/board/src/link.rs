use std::fs;
use std::path::Path;

use url::Url;

use crate::{Error, write_file};

pub(crate) const EXTENSION: &str = ".link";

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct Link {
    pub url: Option<String>,
    pub title: Option<String>,
    pub image: Option<String>,
    pub description: Option<String>,
}

impl Link {
    pub(crate) fn read(text: &str) -> Self {
        let value = |key: &str| {
            let mut lines = text.trim_start_matches('\u{feff}').lines();
            lines.find_map(|line| {
                let (name, value) = line.split_once('=')?;
                let value = value.trim();
                (name.eq_ignore_ascii_case(key) && !value.is_empty()).then(|| value.to_string())
            })
        };
        Self {
            url: value("URL").and_then(|url| web_address(&url)),
            title: value("Title"),
            image: value("Image").and_then(|url| web_address(&url)),
            description: value("Description"),
        }
    }

    fn filled(&self, found: &Link) -> Self {
        let either = |mine: &Option<String>, found: &Option<String>| {
            let found = found.as_ref().map(|text| one_line(text));
            mine.clone().or(found).filter(|text| !text.is_empty())
        };
        Self {
            url: self.url.clone(),
            title: either(&self.title, &found.title),
            image: either(&self.image, &found.image),
            description: either(&self.description, &found.description),
        }
    }

    fn lines_since(&self, before: &Link) -> String {
        let fields = [
            ("Title", &self.title, &before.title),
            ("Image", &self.image, &before.image),
            ("Description", &self.description, &before.description),
        ];
        let new = fields.into_iter().filter(|(_, now, before)| now != before);
        let line = |(key, now, _): (&str, &Option<String>, _)| {
            Some(format!("{key}={}\r\n", now.as_ref()?))
        };
        new.filter_map(line).collect()
    }

    pub fn site(&self) -> Option<String> {
        site(self.url.as_deref()?)
    }
}

pub fn preview_name(address: &str) -> String {
    let mix = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    let key = address.bytes().fold(0xcbf2_9ce4_8422_2325, mix);
    format!("{key:016x}.jpg")
}

pub(crate) fn site(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host).into())
}

fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ")
}

pub fn fill_link(path: &Path, url: &str, found: &Link) -> Result<Link, Error> {
    let bytes = fs::read(path)?;
    let before = Link::read(&String::from_utf8_lossy(&bytes));
    if before.url.as_deref() != Some(url) {
        return Err(Error::Changed);
    }
    let link = before.filled(found);
    let new = link.lines_since(&before);
    if new.is_empty() {
        return Ok(link);
    }
    let is_address = |line: &&[u8]| {
        let line = line.strip_prefix("\u{feff}".as_bytes()).unwrap_or(line);
        let start = line.get(..4);
        start.is_some_and(|start| start.eq_ignore_ascii_case(b"url="))
    };
    let mut written = Vec::new();
    let mut new = Some(new);
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        written.extend(line);
        if let Some(new) = new.take_if(|_| is_address(&line)) {
            if !line.ends_with(b"\n") {
                written.extend(b"\r\n");
            }
            written.extend(new.bytes());
        }
    }
    write_file(path, &written)?;
    Ok(link)
}

pub fn is_link(name: &str) -> bool {
    name.to_lowercase().ends_with(EXTENSION)
}

pub fn web_address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(text).ok()?;
    (["http", "https"].contains(&url.scheme()) && url.has_host()).then(|| url.into())
}
