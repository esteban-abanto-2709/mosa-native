use std::env::{self, consts::EXE_SUFFIX};
use std::io::{self, Write};
use std::process::{Command, ExitCode, Stdio};

const MCP: &str = "mcp";
const PICTURE: &str = "picture";
const USAGE: &str = include_str!("../usage.txt");

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Mosa Native could not be started: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<ExitCode> {
    let app = env::current_exe()?.with_file_name(format!("mosa-native{EXE_SUFFIX}"));
    let mut args = env::args_os().skip(1).peekable();
    let picture = args.peek().is_some_and(|arg| arg == PICTURE);
    if picture {
        args.next();
    }
    if args.len() == 1 {
        if !picture && args.peek().is_some_and(|arg| arg == MCP) {
            return mcp::run(env::current_dir()?, app)
                .map(|()| ExitCode::SUCCESS)
                .map_err(io::Error::other);
        }
        match args.peek().and_then(|arg| arg.to_str()) {
            Some("--help") => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            Some("--version") if !picture => {
                println!("mosa {}", env!("CARGO_PKG_VERSION"));
                return Ok(ExitCode::SUCCESS);
            }
            _ => {}
        }
    }
    let mut command = Command::new(app);
    command.arg(PICTURE).stdin(Stdio::null());
    if picture {
        command.args(args);
    }
    let output = command.output()?;
    io::stdout().write_all(&output.stdout)?;
    io::stderr().write_all(&output.stderr)?;
    Ok(if output.status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
