//! result.txt: a line per subtitle and the words at the end.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

use lumina_core::reading::vote::unique_words;

pub struct ResultFile {
    file: File,
    finals: Vec<String>,
}

impl ResultFile {
    /// Overwrites what an earlier start wrote.
    pub fn create(path: &Path) -> io::Result<Self> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(Self {
            file: File::create(path)?,
            finals: Vec::new(),
        })
    }

    pub fn line(&mut self, position: f64, area: usize, text: &str) -> io::Result<()> {
        self.finals.push(text.to_string());
        let tag = if area > 0 {
            format!(" (area {})", area + 1)
        } else {
            String::new()
        };
        writeln!(self.file, "[{position:7.1}s]{tag} {text}")
    }

    pub fn finish(&mut self) -> io::Result<()> {
        writeln!(self.file, "\nWords:")?;
        for word in unique_words(self.finals.iter().map(String::as_str)) {
            writeln!(self.file, "{word}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_written_as_they_come_and_words_at_the_end() {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-result", std::process::id()));
        let path = folder.join("deeper/result.txt");
        let _ = fs::remove_dir_all(&folder);
        let mut file = ResultFile::create(&path).unwrap();
        file.line(3.25, 0, "Go now.").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[    3.2s] Go now.\n");
        file.line(12.0, 1, "Now go.").unwrap();
        file.finish().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[    3.2s] Go now.\n[   12.0s] (area 2) Now go.\n\nWords:\nGo\nnow\n"
        );
    }
}
