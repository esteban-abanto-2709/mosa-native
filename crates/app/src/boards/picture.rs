use std::env;
use std::ffi::OsString;
use std::fmt::Display;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf, absolute};
use std::process;
use std::time::Duration;

use board::{Card, Contents};
use gpui_kit::base::Root;
use gpui_kit::*;
use image::{ImageFormat, Rgba, RgbaImage, imageops};

use crate::boards::{is_missing, read_patiently};
use crate::canvas::Canvas;
use crate::canvas::geometry::{Area, Spot, View};
use crate::i18n::{explain, tr};
use crate::images::Images;
use crate::saver::Saver;
use crate::{icons, theme};

pub const COMMAND: &str = "picture";
const USAGE: &str = include_str!("../usage.txt");
const MARGIN: f64 = 32.0;
const OPTIONS: Options = Options {
    scale: 1.0,
    side: 2000.0,
    pixels: 4_000_000.0,
    is_clear: false,
};
const WAIT: Duration = Duration::from_millis(5);

#[derive(Debug, PartialEq)]
struct Request {
    project: PathBuf,
    board: PathBuf,
    image: PathBuf,
    area: Option<Area>,
}

pub struct Options {
    pub scale: f64,
    pub side: f64,
    pub pixels: f64,
    pub is_clear: bool,
}

pub struct Drawn {
    pub pixels: RgbaImage,
    pub frame: Frame,
    unsorted: String,
}

#[derive(Debug, PartialEq)]
pub struct Frame {
    area: Area,
    pub scale: f64,
    width: u32,
    height: u32,
}

pub fn run() {
    let request = parse(env::args_os().skip(2)).and_then(|request| {
        let folder = find_board(&request)?;
        let found = board::find_project(&folder);
        let (root, path) = found.unwrap_or_else(|| {
            let names = request.board.iter();
            let path = names.map(|name| name.to_string_lossy().into_owned());
            (request.project.clone(), path.collect())
        });
        check_image(&request.image, &root)?;
        Ok((root, path, request))
    });
    let (root, path, request) = match request {
        Ok(request) => request,
        Err(problem) => finish(Err(problem)),
    };
    gpui_kit::application()
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::add_fonts(cx);
            theme::init(theme::default_file(), cx);
            cx.spawn(async move |cx| {
                finish(take(root, path, &request.image, request.area, cx).await)
            })
            .detach();
        });
}

fn finish(result: Result<String, String>) -> ! {
    match result {
        Ok(message) => {
            println!("{message}");
            process::exit(0)
        }
        Err(problem) => {
            eprintln!("{problem}");
            process::exit(1)
        }
    }
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut args = args.into_iter();
    let mut paths = Vec::new();
    let mut board = PathBuf::new();
    let mut area = None;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        if !text.starts_with("--") {
            paths.push(PathBuf::from(arg));
            continue;
        }
        match &*text {
            "--board" => {
                let value = args.next();
                board = value
                    .ok_or(format!("--board needs a name.\n{USAGE}"))?
                    .into();
            }
            "--area" => area = Some(parse_area(&mut args)?),
            _ => return Err(format!("Unknown option: {text}\n{USAGE}")),
        }
    }
    let [project, image] = <[PathBuf; 2]>::try_from(paths)
        .map_err(|_| format!("Give the project folder and where to save the image.\n{USAGE}"))?;
    Ok(Request {
        project,
        board,
        image,
        area,
    })
}

fn parse_area(args: &mut impl Iterator<Item = OsString>) -> Result<Area, String> {
    let mut numbers = Vec::new();
    while numbers.len() < 4
        && let Some(arg) = args.next()
    {
        let arg = arg.to_string_lossy();
        numbers.extend(arg.split(',').map(|part| part.trim().parse::<f64>().ok()));
    }
    match numbers[..] {
        [Some(x), Some(y), Some(w), Some(h)]
            if [x, y, w, h].iter().all(|n| n.is_finite()) && w > 0.0 && h > 0.0 =>
        {
            Ok(Area { x, y, w, h })
        }
        _ => Err(format!(
            "--area needs four numbers, with a width and a height above zero.\n{USAGE}"
        )),
    }
}

fn find_board(request: &Request) -> Result<PathBuf, String> {
    let Request { project, board, .. } = request;
    if !project.is_dir() {
        return Err(format!("Folder not found: {}", project.display()));
    }
    let is_inside = board
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let folder = project.join(board);
    if !is_inside || !folder.is_dir() {
        let (board, project) = (board.display(), project.display());
        return Err(format!("There is no board \"{board}\" in {project}"));
    }
    Ok(folder)
}

pub fn check_image(image: &Path, project: &Path) -> Result<(), String> {
    let is_png = image
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("png"));
    if !is_png {
        return Err(tr!("export-not-png", file = image.display().to_string()).into());
    }
    check_outside(image, project, "png")
}

pub fn check_outside(file: &Path, project: &Path, kind: &str) -> Result<(), String> {
    let real = |path: &Path| absolute(path)?.canonicalize();
    let parent = absolute(file).ok().and_then(|path| {
        let parent = path.parent()?;
        real(parent).ok()
    });
    let Some(parent) = parent else {
        let file = file.display().to_string();
        return Err(tr!("export-no-folder", kind = kind, file = file).into());
    };
    if real(project).is_ok_and(|project| parent.starts_with(project)) {
        return Err(tr!("export-inside", kind = kind).into());
    }
    Ok(())
}

fn surround(cards: &[Area]) -> Option<Area> {
    let all = cards.iter().copied().reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Area {
            x,
            y,
            w: (a.x + a.w).max(b.x + b.w) - x,
            h: (a.y + a.h).max(b.y + b.h) - y,
        }
    })?;
    let (x, y) = ((all.x - MARGIN).floor(), (all.y - MARGIN).floor());
    Some(Area {
        x,
        y,
        w: (all.x + all.w + MARGIN).ceil() - x,
        h: (all.y + all.h + MARGIN).ceil() - y,
    })
}

impl Frame {
    fn new(area: Area, options: &Options) -> Self {
        let by_side = options.side / area.w.max(area.h);
        let by_pixels = (options.pixels / (area.w * area.h)).sqrt();
        let scale = options.scale.min(by_side).min(by_pixels);
        let side = |length: f64| (length * scale).ceil().clamp(1.0, options.side) as u32;
        Self {
            area,
            scale,
            width: side(area.w),
            height: side(area.h),
        }
    }

    fn describe(&self, image: &Path) -> String {
        let Area { x, y, w, h } = self.area;
        let size = if self.scale < 1.0 {
            format!("{:.0}% of its real size", self.scale * 100.0)
        } else {
            "its real size".into()
        };
        let hint = if self.scale < 1.0 {
            "\nTo read small text, ask for a part of it with --area \"x,y,width,height\"."
        } else {
            ""
        };
        format!(
            "Saved {} ({} x {} pixels).\nIt shows the area {x},{y},{w},{h} of the board at {size}.{hint}",
            image.display(),
            self.width,
            self.height
        )
    }
}

fn choose(asked: Option<Area>, cards: &[Area]) -> Result<Area, String> {
    let all = surround(cards).ok_or_else(|| String::from(tr!("export-no-cards")))?;
    let Some(area) = asked else {
        return Ok(all);
    };
    if cards.iter().any(|card| card.overlaps(&area)) {
        return Ok(area);
    }
    let Area { x, y, w, h } = all;
    let all = format!("{x},{y},{w},{h}");
    Err(tr!("export-no-cards-there", area = all).into())
}

fn describe_unsorted(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => "\n1 card is in Unsorted, not in the picture: it has no position.".into(),
        _ => format!("\n{count} cards are in Unsorted, not in the picture: they have no position."),
    }
}

fn undrawn(error: impl Display) -> String {
    tr!("export-undrawn", error = error.to_string()).into()
}

async fn take(
    root: PathBuf,
    path: Vec<String>,
    image: &Path,
    area: Option<Area>,
    cx: &mut AsyncApp,
) -> Result<String, String> {
    let drawn = draw_board(root, path, area, &OPTIONS, cx).await?;
    save(&drawn.pixels, image)?;
    Ok(drawn.frame.describe(image) + &drawn.unsorted)
}

pub fn save(pixels: &RgbaImage, image: &Path) -> Result<(), String> {
    let mut bytes = Cursor::new(Vec::new());
    pixels
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|error| tr!("export-uncreated", error = error.to_string()))?;
    board::write_file(image, bytes.get_ref()).map_err(|error| {
        tr!(
            "export-image-unsaved",
            file = image.display().to_string(),
            error = error.to_string()
        )
        .into()
    })
}

pub async fn draw_board(
    root: PathBuf,
    path: Vec<String>,
    area: Option<Area>,
    options: &Options,
    cx: &mut AsyncApp,
) -> Result<Drawn, String> {
    let mut folder = root.clone();
    folder.extend(&path);
    let shown = folder.display().to_string();
    let reading = cx.update(|cx| read_patiently(root.clone(), path, cx));
    let mut contents = reading.await.map_err(|error| {
        if is_missing(&error) {
            String::from(tr!("project-not-found", folder = shown.as_str()))
        } else {
            tr!(
                "project-unopened",
                folder = shown.as_str(),
                error = explain(&error)
            )
            .into()
        }
    })?;
    let columns = &contents.columns;
    let in_column = |name: &String| columns.iter().any(|column| column.cards.contains(name));
    let is_placed = |card: &Card| card.position.is_some() || in_column(&card.name);
    let all = contents.cards.len();
    contents.cards.retain(is_placed);
    let unsorted = describe_unsorted(all - contents.cards.len());
    let images = cx.new(|_| Images::default());
    let (window, canvas) = cx
        .update(|cx| open_hidden(root, folder, contents, images.clone(), options.is_clear, cx))
        .await
        .map_err(undrawn)?;
    let drawing = draw_window(window, &canvas, &images, area, options, cx).await;
    let _ = window.update(cx, |_, window, _| window.remove_window());
    let (frame, pixels) = drawing.map_err(|problem| format!("{problem}{unsorted}"))?;
    Ok(Drawn {
        pixels,
        frame,
        unsorted,
    })
}

async fn draw_window(
    window: AnyWindowHandle,
    canvas: &Entity<Canvas>,
    images: &Entity<Images>,
    area: Option<Area>,
    options: &Options,
    cx: &mut AsyncApp,
) -> Result<(Frame, RgbaImage), String> {
    let area = window
        .update(cx, |_, window, cx| {
            draw_without_mouse(window, cx);
            canvas.update(cx, |canvas, _| canvas.stack_cards());
            choose(area, &canvas.read(cx).areas())
        })
        .map_err(undrawn)??;
    let frame = Frame::new(area, options);
    if options.is_clear {
        let root = window.downcast::<Root>();
        let root = root.ok_or_else(|| undrawn(tr!("export-wrong-window")))?;
        root.update(cx, |root, _, cx| {
            root.style().background = Some(transparent_black().into());
            cx.notify();
        })
        .map_err(undrawn)?;
    }
    let drawing = draw(&frame, window, canvas, images, cx).await;
    let mut pixels = drawing.map_err(undrawn)?;
    if options.is_clear {
        pixels.pixels_mut().for_each(divide_by_alpha);
    }
    Ok((frame, pixels))
}

fn divide_by_alpha(pixel: &mut Rgba<u8>) {
    let [colors @ .., alpha] = &mut pixel.0;
    let alpha = u32::from(*alpha).max(1);
    for color in colors {
        *color = (u32::from(*color) * 255 / alpha).min(255) as u8;
    }
}

fn open_hidden(
    root: PathBuf,
    folder: PathBuf,
    contents: Contents,
    images: Entity<Images>,
    is_clear: bool,
    cx: &mut App,
) -> Task<Result<(AnyWindowHandle, Entity<Canvas>)>> {
    let options = WindowOptions {
        show: false,
        focus: false,
        titlebar: None,
        window_background: if is_clear {
            WindowBackgroundAppearance::Transparent
        } else {
            WindowBackgroundAppearance::Opaque
        },
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        theme::follow(window, cx);
        let saver = cx.new(|_| Saver::default());
        cx.new(|cx| {
            let mut canvas = Canvas::new(root, folder, contents, saver, images, window, cx);
            canvas.hide_grid();
            if is_clear {
                canvas.hide_background();
            }
            canvas
        })
    })
}

fn draw_without_mouse(window: &mut Window, cx: &mut App) {
    let outside = MouseMoveEvent {
        position: point(px(-1.), px(-1.)),
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseMove(outside), cx);
    window.draw(cx).clear(cx);
}

async fn draw(
    frame: &Frame,
    window: AnyWindowHandle,
    canvas: &Entity<Canvas>,
    images: &Entity<Images>,
    cx: &mut AsyncApp,
) -> Result<RgbaImage> {
    let mut picture = RgbaImage::new(frame.width, frame.height);
    let scale_factor = window.update(cx, |_, window, _| window.scale_factor())?;
    let zoom = frame.scale / f64::from(scale_factor);
    let mut top = 0;
    while top < frame.height {
        let (mut left, mut row) = (0, 0);
        while left < frame.width {
            let corner = Spot {
                x: frame.area.x + f64::from(left) / frame.scale,
                y: frame.area.y + f64::from(top) / frame.scale,
            };
            let tile = loop {
                let tile = window.update(cx, |_, window, cx| {
                    canvas.update(cx, |canvas, cx| canvas.look_from(View { corner, zoom }, cx));
                    draw_without_mouse(window, cx);
                    let is_settled = images.read(cx).is_settled() && canvas.read(cx).is_settled();
                    is_settled.then(|| window.render_to_image()).transpose()
                })??;
                match tile {
                    Some(tile) => break tile,
                    None => cx.background_executor().timer(WAIT).await,
                }
            };
            imageops::replace(&mut picture, &tile, left.into(), top.into());
            left += tile.width();
            row = tile.height();
            cx.background_executor().timer(WAIT).await;
        }
        top += row;
    }
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use super::*;

    fn read(args: &[&str]) -> Result<Request, String> {
        parse(args.iter().map(OsString::from))
    }

    fn area(x: f64, y: f64, w: f64, h: f64) -> Area {
        Area { x, y, w, h }
    }

    #[test]
    fn the_command_is_understood_in_any_order() {
        let request = Request {
            project: "Año 1".into(),
            board: "Menú/Hot drinks".into(),
            image: "out.png".into(),
            area: None,
        };
        let board = ["--board", "Menú/Hot drinks"];
        for args in [
            [board[0], board[1], "Año 1", "out.png"],
            ["Año 1", "out.png", board[0], board[1]],
        ] {
            assert_eq!(read(&args).as_ref(), Ok(&request));
        }
        for args in [
            &[][..],
            &["Año 1"],
            &["a", "b", "c"],
            &["a", "b.png", "--board"],
            &["a", "b.png", "--other", "1"],
            &["a", "b.png", "--area"],
            &["a", "b.png", "--area", "1,2,3"],
            &["a", "b.png", "--area", "1,2,3,x"],
            &["a", "b.png", "--area", "1,2,0,4"],
            &["a", "b.png", "--area", "1,2,NaN,4"],
            &["a", "b.png", "--area", "1,2,3,4,5"],
        ] {
            assert!(read(args).unwrap_err().contains(USAGE), "{args:?}");
        }
    }

    #[test]
    fn an_area_can_come_split_by_the_terminal() {
        for numbers in [&["-10,2.5,300,40"][..], &["-10", "2.5", "300", "40"]] {
            let args = [&["--area"], numbers, &["a", "b.png"]].concat();
            let request = read(&args).unwrap();
            assert_eq!(request.area, Some(area(-10.0, 2.5, 300.0, 40.0)));
            assert_eq!(request.image, PathBuf::from("b.png"));
        }
    }

    #[test]
    fn an_area_must_have_cards() {
        let cards = [area(0.0, 0.0, 300.0, 64.0)];
        let part = area(290.0, 50.0, 100.0, 100.0);
        assert_eq!(choose(Some(part), &cards), Ok(part));
        assert_eq!(choose(None, &cards), Ok(surround(&cards).unwrap()));
        let nothing = choose(Some(area(400.0, 0.0, 9.0, 9.0)), &cards);
        assert!(nothing.unwrap_err().ends_with("-32,-32,364,128"));
        assert!(choose(None, &[]).is_err());
    }

    #[test]
    fn a_board_is_only_found_inside_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Año 1");
        fs::create_dir_all(project.join("Menú/Hot drinks")).unwrap();
        fs::write(project.join("Note.md"), "text").unwrap();
        let find = |project: &Path, board: &str| {
            find_board(&Request {
                project: project.into(),
                board: board.into(),
                image: PathBuf::new(),
                area: None,
            })
        };
        for board in ["", "Menú", "Menú/Hot drinks"] {
            assert_eq!(find(&project, board), Ok(project.join(board)));
        }
        for board in ["Nothing", "Note.md", "..", "Menú/../..", "/"] {
            assert!(find(&project, board).is_err(), "{board}");
        }
        assert!(find(&dir.path().join("gone"), "").is_err());
    }

    #[test]
    fn an_image_is_never_saved_inside_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Story");
        fs::create_dir_all(project.join("Menu")).unwrap();
        let check = |image: &str| check_image(&dir.path().join(image), &project);
        assert_eq!(check("Año 1.PNG"), Ok(()));
        for image in [
            "a.jpg",
            "a",
            "gone/a.png",
            "Story/a.png",
            "Story/Menu/a.png",
            "Story/../Story/a.png",
        ] {
            assert!(check(image).is_err(), "{image}");
        }
    }

    #[test]
    fn the_whole_board_fits_in_the_picture() {
        assert_eq!(surround(&[]), None);
        let cards = [
            area(-10.5, 0.0, 100.0, 50.0),
            area(200.0, 300.0, 50.0, 20.2),
        ];
        let all = surround(&cards).unwrap();
        assert_eq!(all, area(-43.0, -32.0, 325.0, 385.0));

        let frame = Frame::new(all, &OPTIONS);
        assert_eq!((frame.scale, frame.width, frame.height), (1.0, 325, 385));
        assert!(
            frame
                .describe(Path::new("a.png"))
                .ends_with("its real size.")
        );

        let frame = Frame::new(area(0.0, 0.0, 8000.0, 1000.0), &OPTIONS);
        assert_eq!((frame.scale, frame.width, frame.height), (0.25, 2000, 250));
        assert!(frame.describe(Path::new("a.png")).contains("25%"));
    }

    #[test]
    fn a_picture_stays_under_every_limit() {
        let options = Options {
            scale: 2.0,
            side: 1000.0,
            pixels: 90_000.0,
            is_clear: false,
        };
        let size = |w, h| {
            let frame = Frame::new(area(0.0, 0.0, w, h), &options);
            (frame.scale, frame.width, frame.height)
        };
        assert_eq!(size(100.0, 100.0), (2.0, 200, 200));
        assert_eq!(size(600.0, 600.0), (0.5, 300, 300));
        assert_eq!(size(2000.0, 10.0), (0.5, 1000, 5));
    }

    #[test]
    fn a_half_clear_pixel_keeps_its_color() {
        let divided = |pixel| {
            let mut pixel = Rgba(pixel);
            divide_by_alpha(&mut pixel);
            pixel.0
        };
        assert_eq!(divided([100, 50, 0, 100]), [255, 127, 0, 100]);
        assert_eq!(divided([10, 20, 30, 255]), [10, 20, 30, 255]);
        assert_eq!(divided([0; 4]), [0; 4]);
    }

    #[gpui_kit::test]
    fn the_mouse_leaves_nothing_in_the_picture(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_path_buf();
        fs::write(folder.join("A.md"), "A note").unwrap();
        let layout = r#"{"cards": [{"name": "A.md"}],
            "columns": [{"id": "1", "title": "One", "x": 0, "y": 0, "w": 300, "cards": ["A.md"]}]}"#;
        fs::write(folder.join("board.json"), layout).unwrap();
        let contents = board::open(&folder, &[]).unwrap();
        let (_canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, contents, saver, images, window, cx)
        });
        let painted = |window: &Window| format!("{:?}", window.painted_quads());
        let clean = cx.update(|window, cx| {
            draw_without_mouse(window, cx);
            draw_without_mouse(window, cx);
            painted(window)
        });
        let toggle = point(px(320.), px(60.));
        cx.simulate_mouse_move(toggle, None, Modifiers::default());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert_ne!(painted(window), clean);
            draw_without_mouse(window, cx);
            assert_eq!(painted(window), clean);
        });
    }
}
