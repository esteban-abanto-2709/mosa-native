use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use board::Link;
use html5ever::tendril::TendrilSink;
use html5ever::{Attribute, parse_document};
use image::{DynamicImage, ImageFormat, ImageReader, RgbImage, imageops};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use serde_json::Value;
use ureq::Agent;
use ureq::ResponseExt;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use url::Url;

const WAIT: Duration = Duration::from_secs(8);
const AGENT: &str = "Mozilla/5.0 (compatible; Mosa)";
const PAGE_LIMIT: u64 = 2 << 20;
const IMAGE_LIMIT: u64 = 20 << 20;
const LARGEST: u32 = 800;
const LONGEST: usize = 300;

enum Answer<T> {
    Found(T),
    Nothing,
    Silence,
}

fn key(address: &str) -> String {
    let mix = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    format!("{:016x}", address.bytes().fold(0xcbf2_9ce4_8422_2325, mix))
}

fn saved(root: &Path, address: &str) -> PathBuf {
    root.join(board::PREVIEWS).join(key(address) + ".jpg")
}

fn nothing(root: &Path, address: &str) -> PathBuf {
    root.join(board::PREVIEWS).join(key(address) + ".none")
}

pub fn picture_file(root: &Path, link: &Link) -> Option<PathBuf> {
    Some(saved(root, link.image.as_deref()?))
}

pub fn is_complete(root: &Path, link: &Link) -> bool {
    match (&link.url, &link.image) {
        (None, _) => true,
        (_, Some(image)) => saved(root, image).exists() || nothing(root, image).exists(),
        (Some(url), None) => nothing(root, url).exists(),
    }
}

pub fn complete(root: &Path, file: &Path, link: &Link) -> Link {
    let mut link = link.clone();
    let Some(url) = link.url.clone() else {
        return link;
    };
    let agent = agent();
    if link.image.is_none() {
        let found = look_up(&agent, &url);
        if let Answer::Found(found) = &found {
            match board::fill_link(file, &url, found) {
                Ok(filled) => link = filled,
                Err(_) => return link,
            }
        }
        if link.image.is_none() && !matches!(found, Answer::Silence) {
            save(&nothing(root, &url), &[]);
        }
    }
    if let Some(image) = &link.image
        && !is_complete(root, &link)
    {
        match download(&agent, image) {
            Answer::Found(bytes) => save(&saved(root, image), &bytes),
            Answer::Nothing => save(&nothing(root, image), &[]),
            Answer::Silence => {}
        }
    }
    link
}

fn save(path: &Path, bytes: &[u8]) {
    let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
    if let Err(error) = folder.and_then(|()| board::write_file(path, bytes)) {
        eprintln!("The preview of a link could not be saved: {error}");
    }
}

fn agent() -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(WAIT))
        .user_agent(AGENT)
        .build();
    config.new_agent()
}

fn get(agent: &Agent, address: &str, limit: u64) -> Answer<(String, String, Vec<u8>)> {
    let mut response = match agent.get(address).call() {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(code)) if code < 500 && code != 429 => return Answer::Nothing,
        Err(_) => return Answer::Silence,
    };
    let kind = response.body().mime_type().unwrap_or_default().to_string();
    let end = response.get_uri().to_string();
    let mut bytes = Vec::new();
    let body = response.body_mut().as_reader();
    match body.take(limit).read_to_end(&mut bytes) {
        Ok(_) => Answer::Found((end, kind, bytes)),
        Err(_) => Answer::Silence,
    }
}

fn look_up(agent: &Agent, url: &str) -> Answer<Link> {
    if let Some(service) = video_service(url)
        && let Answer::Found((_, _, bytes)) = get(agent, &service, PAGE_LIMIT)
        && let Some(link) = read_video(&bytes)
    {
        return Answer::Found(link);
    }
    match get(agent, url, PAGE_LIMIT) {
        Answer::Found((end, kind, bytes)) if kind.contains("html") => {
            Answer::Found(read_page(&String::from_utf8_lossy(&bytes), &end))
        }
        Answer::Found(_) | Answer::Nothing => Answer::Nothing,
        Answer::Silence => Answer::Silence,
    }
}

fn video_service(url: &str) -> Option<String> {
    let host = Url::parse(url).ok()?.host_str()?.to_string();
    let is_of = |site: &str| host == site || host.ends_with(&format!(".{site}"));
    let service = if is_of("youtube.com") || is_of("youtu.be") {
        "https://www.youtube.com/oembed?format=json"
    } else if is_of("vimeo.com") {
        "https://vimeo.com/api/oembed.json?width=640"
    } else {
        return None;
    };
    let service = Url::parse_with_params(service, [("url", url)]).ok()?;
    Some(service.into())
}

fn short(text: &str) -> Option<String> {
    let words: Vec<_> = text.split_whitespace().collect();
    let text: String = words.join(" ").chars().take(LONGEST).collect();
    (!text.is_empty()).then_some(text)
}

fn read_video(bytes: &[u8]) -> Option<Link> {
    let video: Value = serde_json::from_slice(bytes).ok()?;
    let text = |key| video.get(key).and_then(Value::as_str);
    Some(Link {
        title: Some(text("title").and_then(short)?),
        image: text("thumbnail_url").and_then(board::web_address),
        ..Link::default()
    })
}

fn read_page(html: &str, address: &str) -> Link {
    let page = parse_document(RcDom::default(), Default::default()).one(html);
    let (mut title, mut tags) = (None, Vec::new());
    let mut waiting = vec![page.document.clone()];
    while let Some(node) = waiting.pop() {
        if let NodeData::Element { name, attrs, .. } = &node.data {
            match &*name.local {
                "svg" => continue,
                "title" => title = title.or_else(|| short(&text_of(&node))),
                "meta" => tags.extend(read_tag(&attrs.borrow())),
                _ => {}
            }
        }
        waiting.extend(node.children.borrow().iter().rev().cloned());
    }
    let first = |keys: &[&str]| {
        let mut found = keys.iter().filter_map(|key| {
            let (_, content) = tags.iter().find(|(name, _)| name == key)?;
            Some(content.clone())
        });
        found.next()
    };
    let image = first(&["og:image", "og:image:url", "twitter:image"]);
    let image = image.and_then(|image| Url::parse(address).ok()?.join(&image).ok());
    Link {
        url: None,
        title: first(&["og:title", "twitter:title"])
            .and_then(|title| short(&title))
            .or(title),
        image: image.and_then(|image| board::web_address(image.as_str())),
        description: first(&["og:description", "description", "twitter:description"])
            .and_then(|text| short(&text)),
    }
}

fn read_tag(attributes: &[Attribute]) -> Option<(String, String)> {
    let value = |name: &str| {
        let mut all = attributes.iter();
        let found = all.find(|attribute| &*attribute.name.local == name)?;
        Some(found.value.trim().to_string()).filter(|value| !value.is_empty())
    };
    let name = value("property").or_else(|| value("name"))?;
    Some((name.to_lowercase(), value("content")?))
}

fn text_of(node: &Handle) -> String {
    let children = node.children.borrow();
    let texts = children.iter().filter_map(|child| match &child.data {
        NodeData::Text { contents } => Some(contents.borrow().to_string()),
        _ => None,
    });
    texts.collect()
}

fn download(agent: &Agent, address: &str) -> Answer<Vec<u8>> {
    match get(agent, address, IMAGE_LIMIT) {
        Answer::Found((_, _, bytes)) => shrink(&bytes).map_or(Answer::Nothing, Answer::Found),
        Answer::Nothing => Answer::Nothing,
        Answer::Silence => Answer::Silence,
    }
}

fn shrink(bytes: &[u8]) -> Option<Vec<u8>> {
    let reader = ImageReader::new(Cursor::new(bytes));
    let image = reader.with_guessed_format().ok()?.decode().ok()?;
    let image = if image.width().max(image.height()) > LARGEST {
        image.thumbnail(LARGEST, LARGEST)
    } else {
        image
    };
    let mut paper = DynamicImage::from(RgbImage::from_pixel(
        image.width(),
        image.height(),
        image::Rgb([255; 3]),
    ));
    imageops::overlay(&mut paper, &image, 0, 0);
    let mut jpg = Cursor::new(Vec::new());
    let paper = paper.into_rgb8();
    paper.write_to(&mut jpg, ImageFormat::Jpeg).ok()?;
    Some(jpg.into_inner())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::prelude::v1::test;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use super::*;

    type Pages = HashMap<&'static str, (&'static str, &'static str, Vec<u8>)>;

    fn serve(pages: Pages) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while !lines.next().unwrap().unwrap().is_empty() {}
                let path = first.split(' ').nth(1).unwrap().to_string();
                let missing = ("404 Not Found", "text/plain", Vec::new());
                let (status, kind, body) = pages.get(&*path).unwrap_or(&missing);
                log.lock().unwrap().push(path);
                let size = body.len();
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(head.as_bytes()).unwrap();
                let _ = stream.write_all(body);
            }
        });
        (address, asked)
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let picture = image::RgbaImage::new(width, height);
        picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn link_to(dir: &Path, url: String) -> (PathBuf, Link) {
        let file = dir.join("Site.link");
        fs::write(&file, format!("URL={url}")).unwrap();
        let url = board::web_address(&url);
        (
            file,
            Link {
                url,
                ..Link::default()
            },
        )
    }

    #[test]
    fn a_page_says_its_title_image_and_description() {
        let html = r#"<!doctype html><html><head>
            <title>
              Plain &amp; old </title>
            <META content='A "good" &#241; > day' NAME="Description">
            <meta property=og:image content="/i/a.png?x=1&amp;y=2"><meta property="og:title" content="">
            </head><body><svg><title>Icon</title></svg><meta name="description" content="Late">"#;
        let link = read_page(html, "https://a.com/b/c");
        assert_eq!(link.title.as_deref(), Some("Plain & old"));
        assert_eq!(link.description.as_deref(), Some("A \"good\" ñ > day"));
        assert_eq!(link.image.as_deref(), Some("https://a.com/i/a.png?x=1&y=2"));
        let bad = r#"<meta property="og:image" content="file:///C:/a.png">"#;
        assert_eq!(read_page(bad, "https://a.com/"), Link::default());
    }

    #[test]
    fn only_videos_ask_their_service() {
        let service = video_service("https://youtu.be/abc?t=1&x=2").unwrap();
        assert!(service.ends_with("&url=https%3A%2F%2Fyoutu.be%2Fabc%3Ft%3D1%26x%3D2"));
        assert!(video_service("https://vimeo.com/1").is_some());
        assert_eq!(video_service("https://notyoutube.com/a"), None);
        let link = read_video(br#"{"title":" A  b ","thumbnail_url":"file:///a"}"#).unwrap();
        assert_eq!((link.title.as_deref(), link.image), (Some("A b"), None));
        assert!(read_video(b"no").is_none());
    }

    #[test]
    fn a_link_is_looked_up_once_and_its_image_is_saved_small() {
        let page = r#"<title>Caf&eacute;</title><meta property="og:image" content="/a.png">"#;
        let html = "text/html; charset=utf-8";
        let (site, asked) = serve(HashMap::from([
            ("/", ("200 OK", html, page.into())),
            ("/a.png", ("200 OK", "image/png", png(1600, 400))),
        ]));
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = link_to(dir.path(), format!("{site}/"));
        assert!(!is_complete(dir.path(), &link));
        let link = complete(dir.path(), &file, &link);
        assert_eq!(link.title.as_deref(), Some("Café"));
        assert!(is_complete(dir.path(), &link));
        let saved = image::open(picture_file(dir.path(), &link).unwrap()).unwrap();
        assert_eq!((saved.width(), saved.height()), (800, 200));
        assert!(fs::read_to_string(&file).unwrap().contains("Title=Café"));
        assert_eq!(*asked.lock().unwrap(), ["/", "/a.png"]);
    }

    #[test]
    fn what_is_not_there_is_not_asked_again_but_silence_is() {
        let page = r#"<title>Hi</title><meta property="og:image" content="/bad.png">"#;
        let (site, _) = serve(HashMap::from([
            ("/bad", ("200 OK", "text/html", page.into())),
            ("/bad.png", ("200 OK", "image/png", b"no image".to_vec())),
            ("/busy", ("503 Busy", "text/html", Vec::new())),
        ]));
        for (path, is_done) in [("/bad", true), ("/gone", true), ("/busy", false)] {
            let dir = tempfile::tempdir().unwrap();
            let (file, link) = link_to(dir.path(), format!("{site}{path}"));
            let link = complete(dir.path(), &file, &link);
            assert_eq!(is_complete(dir.path(), &link), is_done, "{path}");
        }
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = link_to(dir.path(), "http://127.0.0.1:1/".into());
        assert_eq!(complete(dir.path(), &file, &link), link);
        assert!(!is_complete(dir.path(), &link));
        assert!(!dir.path().join(board::PREVIEWS).exists());
    }
}
