//! app.log: where a program without a console says what went wrong.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
};

/// Adds a line. A log that cannot be written is left: there is nowhere else to say it.
pub fn write(path: &Path, message: &str) {
    let add = || -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(file, "[{}] {message}", lumina_capture::local_time())
    };
    let _ = add();
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn lines_are_added_and_a_log_that_cannot_be_written_is_no_error() {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-log", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let path = folder.join("deeper/app.log");
        write(&path, "first");
        write(&path, "second");
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.len() == 2 && lines[0].ends_with("] first"), "{text}");
        assert!(lines[1].starts_with('['), "{text}");
        // A folder stands where the file would be.
        write(&folder, "lost");
    }
}
