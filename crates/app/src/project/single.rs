use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::thread;
use std::time::Duration;

use async_channel::Receiver;
use interprocess::local_socket::{GenericNamespaced, Listener, ListenerOptions, prelude::*};

const END: u8 = 0;
const TRIES: usize = 40;
const PAUSE: Duration = Duration::from_millis(50);

pub enum Copy {
    First(Receiver<Request>),
    Second,
}

pub struct Request {
    pub folder: Option<PathBuf>,
    stream: LocalSocketStream,
}

impl Request {
    fn receive(stream: LocalSocketStream) -> io::Result<Self> {
        let mut bytes = Vec::new();
        BufReader::new(&stream).read_until(END, &mut bytes)?;
        if bytes.pop() != Some(END) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let folder = String::from_utf8(bytes).map_err(io::Error::other)?;
        Ok(Self {
            folder: (!folder.is_empty()).then(|| folder.into()),
            stream,
        })
    }

    pub fn answer(self) {
        let _ = (&self.stream).write_all(&[END]);
    }
}

pub fn default_name() -> Option<String> {
    let folder = dirs::data_local_dir()?.join("mosa-native");
    Some(folder.to_string_lossy().replace([MAIN_SEPARATOR, ':'], "-"))
}

pub fn start(name: &str, folder: Option<&Path>) -> io::Result<Copy> {
    let mut tries = 0;
    loop {
        if hand_over(name, folder).is_ok() {
            return Ok(Copy::Second);
        }
        match listen(name) {
            Ok(listener) => return Ok(Copy::First(receive_all(listener))),
            Err(error) if tries == TRIES => return Err(error),
            Err(_) => thread::sleep(PAUSE),
        }
        tries += 1;
    }
}

fn hand_over(name: &str, folder: Option<&Path>) -> io::Result<()> {
    let mut stream = LocalSocketStream::connect(name.to_ns_name::<GenericNamespaced>()?)?;
    let folder = folder.map(Path::to_string_lossy).unwrap_or_default();
    let mut message = folder.as_bytes().to_vec();
    message.push(END);
    stream.write_all(&message)?;
    stream.read_exact(&mut [0])
}

fn listen(name: &str) -> io::Result<Listener> {
    ListenerOptions::new()
        .name(name.to_ns_name::<GenericNamespaced>()?)
        .try_overwrite(true)
        .create_sync()
}

fn receive_all(listener: Listener) -> Receiver<Request> {
    let (sender, requests) = async_channel::unbounded();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                thread::sleep(PAUSE);
                continue;
            };
            let sender = sender.clone();
            thread::spawn(move || {
                if let Ok(request) = Request::receive(stream) {
                    let _ = sender.send_blocking(request);
                }
            });
        }
    });
    requests
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(test: &str) -> String {
        format!("mosa-native-test-{}-{test}", std::process::id())
    }

    fn first(name: &str) -> Receiver<Request> {
        match start(name, None).unwrap() {
            Copy::First(requests) => requests,
            Copy::Second => panic!("another copy is running"),
        }
    }

    #[test]
    fn the_second_copy_hands_over_its_folder_and_ends() {
        let name = name("folder");
        let requests = first(&name);
        for folder in [Some(Path::new("ideas/Año 1")), None] {
            let second = thread::spawn({
                let name = name.clone();
                move || start(&name, folder).unwrap()
            });
            let request = requests.recv_blocking().unwrap();
            assert_eq!(request.folder.as_deref(), folder);
            assert!(!second.is_finished());
            request.answer();
            assert!(matches!(second.join().unwrap(), Copy::Second));
        }
    }

    #[test]
    fn several_copies_at_once_leave_only_one() {
        let name = name("several");
        let copies: Vec<_> = (0..8)
            .map(|_| {
                let name = name.clone();
                thread::spawn(move || match start(&name, None).unwrap() {
                    Copy::First(requests) => {
                        for _ in 0..7 {
                            requests.recv_blocking().unwrap().answer();
                        }
                        true
                    }
                    Copy::Second => false,
                })
            })
            .collect();
        let copies = copies.into_iter().map(|copy| copy.join().unwrap());
        assert_eq!(copies.filter(|is_first| *is_first).count(), 1);
    }

    #[test]
    fn a_copy_that_ends_without_answering_is_replaced() {
        let name = name("replaced");
        let listener = listen(&name).unwrap();
        let second = thread::spawn({
            let name = name.clone();
            move || start(&name, None).unwrap()
        });
        drop(listener.accept().unwrap());
        drop(listener);
        assert!(matches!(second.join().unwrap(), Copy::First(_)));
    }
}
