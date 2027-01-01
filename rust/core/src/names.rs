//! The names of one game, which its translation leaves as they are.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    /// Names are kept untranslated, and new ones learned.
    pub keep: bool,
    /// In the order they were learned.
    pub known: Vec<String>,
    /// Removed by the user: never learned again.
    pub blocked: Vec<String>,
}

impl Default for Names {
    fn default() -> Self {
        Self {
            keep: true,
            known: Vec::new(),
            blocked: Vec::new(),
        }
    }
}

impl Names {
    /// Adds what was seen to be a name, unless known or blocked; an entry in small letters
    /// stands for the word however it is written. True if one was new.
    pub fn learn(&mut self, seen: &[String]) -> bool {
        let before = self.known.len();
        for name in seen {
            let small = name.to_lowercase();
            let listed = |list: &[String]| list.contains(name) || list.contains(&small);
            if !listed(&self.known) && !listed(&self.blocked) {
                self.known.push(name.clone());
            }
        }
        self.known.len() > before
    }

    /// A name the user gives, or takes back from the blocked ones.
    pub fn add(&mut self, name: &str) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        self.blocked.retain(|blocked| *blocked != name);
        if !self.known.contains(&name) {
            self.known.push(name);
        }
    }

    pub fn block(&mut self, name: &str) {
        self.known.retain(|known| known != name);
        if !self.blocked.iter().any(|blocked| blocked == name) {
            self.blocked.push(name.to_string());
        }
    }

    /// What a line in which `seen` are names is to keep.
    pub fn to_keep(&self, seen: &[String]) -> Vec<String> {
        if !self.keep {
            return Vec::new();
        }
        let mut kept = self.clone();
        kept.learn(seen);
        kept.known
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_name_is_learned_once_and_a_blocked_one_never_again() {
        let mut names = Names::default();
        assert!(names.learn(&seen(&["Mirel", "Aldren"])));
        assert!(!names.learn(&seen(&["Mirel"])));
        names.block("Mirel");
        assert!(!names.learn(&seen(&["Mirel"])));
        assert_eq!(names.known, ["Aldren"]);
        assert_eq!(names.blocked, ["Mirel"]);
        names.add(" Mirel ");
        assert_eq!(names.known, ["Aldren", "Mirel"]);
        assert!(names.blocked.is_empty());
    }

    #[test]
    fn a_small_letter_entry_covers_the_same_word_with_capitals() {
        let mut names = Names::default();
        names.add("mana");
        names.block("rune");
        assert!(!names.learn(&seen(&["Mana", "Rune"])));
        assert_eq!(names.known, ["mana"]);
    }

    #[test]
    fn a_line_keeps_what_is_known_and_what_it_shows_itself() {
        let mut names = Names::default();
        names.add("Aldren");
        names.block("Dusk");
        let kept = names.to_keep(&seen(&["Mirel", "Dusk"]));
        assert_eq!(kept, ["Aldren", "Mirel"]);
        assert_eq!(names.known, ["Aldren"], "seeing is not learning");
        names.keep = false;
        assert!(names.to_keep(&seen(&["Mirel"])).is_empty());
    }
}
