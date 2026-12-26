use std::time::{Duration, Instant};

const PAUSE_THAT_STARTS_A_NEW_SEARCH: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Typeahead {
    text: String,
    last_key: Option<Instant>,
}

impl Typeahead {
    pub fn is_active(&self, now: Instant) -> bool {
        !self.text.is_empty()
            && self
                .last_key
                .is_some_and(|last| now.duration_since(last) < PAUSE_THAT_STARTS_A_NEW_SEARCH)
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.last_key = None;
    }

    pub fn push(&mut self, character: char, now: Instant) -> Option<&str> {
        if !self.is_active(now) {
            self.clear();
        }
        if character.is_control() || (self.text.is_empty() && character.is_whitespace()) {
            return None;
        }
        self.text.extend(character.to_lowercase());
        self.last_key = Some(now);
        Some(&self.text)
    }

    pub fn pop(&mut self, now: Instant) -> Option<&str> {
        if !self.is_active(now) {
            self.clear();
            return None;
        }
        self.text.pop();
        self.last_key = Some(now);
        Some(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_accumulate_into_a_lowercase_prefix() {
        let now = Instant::now();
        let mut search = Typeahead::default();
        assert_eq!(search.push('D', now), Some("d"));
        assert_eq!(search.push('o', now), Some("do"));
        assert_eq!(search.push(' ', now), Some("do "));
        assert!(search.is_active(now));
    }

    #[test]
    fn a_pause_starts_a_new_search() {
        let now = Instant::now();
        let mut search = Typeahead::default();
        search.push('a', now);
        let later = now + Duration::from_secs(2);
        assert!(!search.is_active(later));
        assert_eq!(search.push('b', later), Some("b"));
    }

    #[test]
    fn leading_space_and_control_keys_are_not_consumed() {
        let now = Instant::now();
        let mut search = Typeahead::default();
        assert_eq!(search.push(' ', now), None);
        assert_eq!(search.push('\r', now), None);
        assert!(!search.is_active(now));
    }

    #[test]
    fn backspace_edits_an_active_search_only() {
        let now = Instant::now();
        let mut search = Typeahead::default();
        assert_eq!(search.pop(now), None);
        search.push('a', now);
        search.push('b', now);
        assert_eq!(search.pop(now), Some("a"));
        assert_eq!(search.pop(now), Some(""));
        assert_eq!(search.pop(now), None);
    }
}
