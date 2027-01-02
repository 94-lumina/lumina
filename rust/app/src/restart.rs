//! What an app that opens itself again tells the new one.

/// Starts the program again; it waits for this process to end.
pub fn start(watch: Option<isize>) -> std::io::Result<()> {
    let told = arguments(std::process::id(), watch);
    let program = std::env::current_exe()?;
    std::process::Command::new(program)
        .args(told.split(' '))
        .spawn()
        .map(|_| ())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Restart {
    /// The process to see ended before starting.
    pub after: Option<u32>,
    /// The window to go on reading.
    pub watch: Option<isize>,
}

/// The command line for the new one.
pub fn arguments(after: u32, watch: Option<isize>) -> String {
    let watch = watch.map_or_else(String::new, |window| format!(" --watch {window}"));
    format!("--after {after}{watch}")
}

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Restart {
    let mut said = Restart::default();
    let mut arguments = arguments.into_iter();
    while let Some(name) = arguments.next() {
        match name.as_str() {
            "--after" => said.after = arguments.next().and_then(|value| value.parse().ok()),
            "--watch" => said.watch = arguments.next().and_then(|value| value.parse().ok()),
            _ => {}
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Restart {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn what_is_said_is_what_is_heard() {
        let said = arguments(42, Some(-7));
        assert_eq!(
            read(&said),
            Restart {
                after: Some(42),
                watch: Some(-7)
            }
        );
        assert_eq!(read(&arguments(42, None)).watch, None);
    }

    #[test]
    fn a_plain_start_or_nonsense_asks_for_nothing() {
        assert_eq!(read(""), Restart::default());
        assert_eq!(read("--after x --watch"), Restart::default());
    }
}
