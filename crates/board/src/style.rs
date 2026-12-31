use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Heading,
    Swatch,
    Document,
    Unknown,
}

impl Style {
    pub(crate) fn read(entry: &Value) -> Option<Self> {
        let style = entry.get("style").filter(|style| !style.is_null())?;
        Some(match style.as_str() {
            Some("heading") => Style::Heading,
            Some("swatch") => Style::Swatch,
            Some("document") => Style::Document,
            _ => Style::Unknown,
        })
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Style::Heading => "heading",
            Style::Swatch => "swatch",
            Style::Document => "document",
            Style::Unknown => "",
        }
    }
}

pub fn parse_color(hex: &str) -> Option<u32> {
    let digits = hex.strip_prefix('#')?;
    let is_hex = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_hex.then(|| u32::from_str_radix(digits, 16).ok())?
}

pub fn write_color(color: u32) -> String {
    format!("#{color:06x}")
}

pub(crate) fn read_color(entry: &Value) -> Option<u32> {
    parse_color(entry.get("color")?.as_str()?)
}
