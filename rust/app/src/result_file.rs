//! result.txt: a line per subtitle, its translation under it, and the words at the end.

use std::{
    collections::{HashMap, VecDeque},
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

use lumina_core::reading::vote::unique_words;

/// The width of the time in front of a line, which its translation is set in by.
const INDENT: usize = 11;

struct Line {
    key: String,
    position: f64,
    area: usize,
    text: String,
}

/// The translation asked for last for a subtitle.
struct Asked {
    source: String,
    /// None until the answer; empty if there is nothing to write.
    answer: Option<String>,
}

pub struct ResultFile {
    file: File,
    finals: Vec<String>,
    /// By the subtitle's key.
    asked: HashMap<String, Asked>,
    /// Lines not yet written: the first still waits for its translation.
    waiting: VecDeque<Line>,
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
            asked: HashMap::new(),
            waiting: VecDeque::new(),
        })
    }

    /// A translation of `source` is on its way.
    pub fn asked(&mut self, key: &str, source: &str) {
        let source = source.to_string();
        self.asked.insert(
            key.to_string(),
            Asked {
                source,
                answer: None,
            },
        );
    }

    /// The answer to it; None if there is no translation.
    pub fn translated(
        &mut self,
        key: &str,
        source: &str,
        translation: Option<&str>,
    ) -> io::Result<()> {
        if let Some(asked) = self.asked.get_mut(key) {
            if asked.source == source {
                asked.answer = Some(translation.unwrap_or_default().to_string());
            }
        }
        self.write_ready(false)
    }

    /// A subtitle that has left. Written at once unless its translation is still awaited.
    pub fn line(&mut self, key: &str, position: f64, area: usize, text: &str) -> io::Result<()> {
        self.finals.push(text.to_string());
        self.waiting.push_back(Line {
            key: key.to_string(),
            position,
            area,
            text: text.to_string(),
        });
        self.write_ready(false)
    }

    /// The lines in their order, up to one whose translation has not arrived, or all of them.
    fn write_ready(&mut self, all: bool) -> io::Result<()> {
        while let Some(line) = self.waiting.front() {
            let asked = self.asked.get(&line.key);
            let answer = asked.and_then(|asked| asked.answer.as_deref());
            if !all && asked.is_some() && answer.is_none() {
                break;
            }
            let tag = if line.area > 0 {
                format!(" (area {})", line.area + 1)
            } else {
                String::new()
            };
            writeln!(self.file, "[{:7.1}s]{tag} {}", line.position, line.text)?;
            if let Some(translation) = answer.filter(|translation| !translation.is_empty()) {
                writeln!(self.file, "{:INDENT$}{translation}", "")?;
            }
            self.asked.remove(&line.key);
            self.waiting.pop_front();
        }
        Ok(())
    }

    pub fn finish(&mut self) -> io::Result<()> {
        self.write_ready(true)?;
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
        file.line("a", 3.25, 0, "Go now.").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[    3.2s] Go now.\n");
        file.line("b", 12.0, 1, "Now go.").unwrap();
        file.finish().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[    3.2s] Go now.\n[   12.0s] (area 2) Now go.\n\nWords:\nGo\nnow\n"
        );
    }

    fn opened(name: &str) -> (ResultFile, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let path = folder.join("result.txt");
        (ResultFile::create(&path).unwrap(), path)
    }

    fn written(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn a_translation_goes_under_its_line_and_stays_out_of_the_words() {
        let (mut file, path) = opened("result-translated");
        file.asked("a", "Go.");
        file.translated("a", "Go.", Some("\u{110}i.")).unwrap();
        file.line("a", 1.0, 0, "Go.").unwrap();
        file.finish().unwrap();
        assert_eq!(
            written(&path),
            "[    1.0s] Go.\n           \u{110}i.\n\nWords:\nGo\n"
        );
    }

    #[test]
    fn a_line_waits_for_its_translation_and_those_after_it_keep_their_order() {
        let (mut file, path) = opened("result-waiting");
        file.asked("a", "G0.");
        file.translated("a", "G0.", Some("?")).unwrap();
        // The text was put right and is being translated again.
        file.asked("a", "Go.");
        file.line("a", 1.0, 0, "Go.").unwrap();
        file.line("b", 2.0, 0, "Now.").unwrap();
        assert_eq!(written(&path), "");
        // The answer for the old text is not the one waited for.
        file.translated("a", "G0.", Some("?")).unwrap();
        assert_eq!(written(&path), "");
        file.translated("a", "Go.", Some("\u{110}i.")).unwrap();
        assert_eq!(
            written(&path),
            "[    1.0s] Go.\n           \u{110}i.\n[    2.0s] Now.\n"
        );
    }

    #[test]
    fn a_line_without_a_translation_is_written_alone() {
        let (mut file, path) = opened("result-untranslated");
        file.asked("a", "Go.");
        file.line("a", 1.0, 0, "Go.").unwrap();
        file.translated("a", "Go.", None).unwrap();
        file.asked("b", "[Bang]");
        file.translated("b", "[Bang]", Some("")).unwrap();
        file.line("b", 2.0, 0, "[Bang]").unwrap();
        assert_eq!(written(&path), "[    1.0s] Go.\n[    2.0s] [Bang]\n");
    }

    #[test]
    fn closing_writes_what_still_waits() {
        let (mut file, path) = opened("result-closed");
        file.asked("a", "Go.");
        file.line("a", 1.0, 0, "Go.").unwrap();
        file.finish().unwrap();
        assert_eq!(written(&path), "[    1.0s] Go.\n\nWords:\nGo\n");
    }
}
