use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

use crate::sleeper::Sleeper;

pub enum PlainProgram {
    Output,
    Environment,
    Spawn,
    Window,
}

impl PlainProgram {
    pub const OUTPUT_EXIT_CODE: u8 = 3;

    pub fn from_args() -> Option<Self> {
        let mut args = std::env::args().skip(1);

        if args.next().as_deref() != Some("plain") {
            return None;
        }

        Some(match args.next().as_deref() {
            Some("output") => Self::Output,
            Some("environment") => Self::Environment,
            Some("spawn") => Self::Spawn,
            Some("window") => Self::Window,
            mode => panic!("the plain program has no mode {mode:?}"),
        })
    }

    pub fn run(self) -> ExitCode {
        match self {
            Self::Output => Self::write_output(),
            Self::Environment => Self::write_environment(),
            Self::Spawn => Self::spawn_sleeper(),
            Self::Window => {
                println!("console window: {}", Self::describe_window());

                ExitCode::SUCCESS
            }
        }
    }

    fn write_output() -> ExitCode {
        let mut input = Vec::new();

        std::io::stdin()
            .read_to_end(&mut input)
            .expect("standard input is readable");
        println!("input ended after {} bytes", input.len());
        println!("one");
        eprintln!("first error");
        println!("two\r");
        eprint!("second error");
        print!("three");

        ExitCode::from(Self::OUTPUT_EXIT_CODE)
    }

    fn write_environment() -> ExitCode {
        for (name, value) in std::env::vars_os() {
            println!("{}={}", name.to_string_lossy(), value.to_string_lossy());
        }

        ExitCode::SUCCESS
    }

    fn spawn_sleeper() -> ExitCode {
        println!("{}", Sleeper::start());
        std::thread::sleep(Duration::from_secs(30));

        ExitCode::SUCCESS
    }

    #[cfg(windows)]
    #[expect(
        unsafe_code,
        reason = "Win32 has no safe binding for reading the console window"
    )]
    fn describe_window() -> &'static str {
        // SAFETY: `GetConsoleWindow` takes no arguments and only reads the calling process's console.
        let window = unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() };

        if window.is_null() {
            "absent"
        } else {
            "present"
        }
    }

    #[cfg(not(windows))]
    fn describe_window() -> &'static str {
        "absent"
    }
}
