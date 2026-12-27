use std::time::{Duration, Instant};

pub const PAUSE_THAT_STARTS_A_NEW_SEARCH: Duration = Duration::from_secs(1);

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

fn loose(character: char) -> Option<char> {
    match character {
        '\u{307}' => None,
        'ı' | 'İ' | 'I' => Some('i'),
        other => other.to_lowercase().next(),
    }
}

pub fn loosened(text: &str) -> String {
    text.chars().filter_map(loose).collect()
}

pub fn contains_loosely(name: &str, wanted: &str) -> bool {
    wanted.is_empty() || loosened(name).contains(wanted)
}

pub fn starts_loosely(key: &str, typed: &str) -> bool {
    let mut key = key.chars().filter_map(loose);
    typed
        .chars()
        .filter_map(loose)
        .all(|wanted| key.next() == Some(wanted))
}

fn repeats_one_character(typed: &str) -> Option<char> {
    let mut characters = typed.chars();
    let first = characters.next()?;
    let mut count = 1;
    for character in characters {
        if loose(character) != loose(first) {
            return None;
        }
        count += 1;
    }
    (count > 1).then_some(first)
}

pub fn next_match(
    count: usize,
    key_at: impl Fn(usize) -> Option<String>,
    typed: &str,
    current: Option<usize>,
) -> Option<usize> {
    if count == 0 || typed.is_empty() {
        return None;
    }
    let find = |prefix: &str, skip_current: bool| {
        let start = match current {
            Some(index) if skip_current => index + 1,
            Some(index) => index,
            None => 0,
        };
        (0..count)
            .map(|step| (start + step) % count)
            .find(|index| key_at(*index).is_some_and(|key| starts_loosely(&key, prefix)))
    };
    let single = typed.chars().count() == 1;
    if let Some(repeated) = repeats_one_character(typed)
        && find(typed, false).is_none()
    {
        return find(&repeated.to_string(), true);
    }
    find(typed, single)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(names: &[&str], typed: &str, current: Option<usize>) -> Option<usize> {
        next_match(
            names.len(),
            |index| names.get(index).map(|name| name.to_lowercase()),
            typed,
            current,
        )
    }

    #[test]
    fn a_word_finds_its_file_from_anywhere() {
        let names = ["ali.txt", "ahmet.txt", "ayşe.png", "zeki"];
        assert_eq!(pick(&names, "ahmet", Some(3)), Some(1));
        assert_eq!(pick(&names, "ah", Some(1)), Some(1));
        assert_eq!(pick(&names, "q", Some(0)), None);
    }

    #[test]
    fn the_same_letter_steps_through_its_matches() {
        let names = ["ali", "ahmet", "ayşe", "zeki"];
        assert_eq!(pick(&names, "a", None), Some(0));
        assert_eq!(pick(&names, "a", Some(0)), Some(1));
        assert_eq!(pick(&names, "aa", Some(1)), Some(2));
        assert_eq!(pick(&names, "aaa", Some(2)), Some(0));
        assert_eq!(pick(&names, "z", Some(3)), Some(3));
    }

    #[test]
    fn a_word_of_one_repeated_letter_prefers_a_real_match() {
        let names = ["aa.txt", "ab"];
        assert_eq!(pick(&names, "aa", Some(1)), Some(0));
    }

    #[test]
    fn turkish_dotted_and_dotless_i_match_each_other() {
        assert!(starts_loosely(&"Işık".to_lowercase(), "ışı"));
        assert!(starts_loosely(&"İzmir".to_lowercase(), "izm"));
        assert!(starts_loosely("istanbul", "İst"));
        assert!(!starts_loosely("ahmet", "ahmed"));
    }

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

    #[test]
    fn filtering_matches_anywhere_in_the_name_and_ignores_case() {
        assert!(contains_loosely("Holiday 2024.png", &loosened("2024")));
        assert!(contains_loosely("Holiday 2024.png", &loosened("PNG")));
        assert!(contains_loosely("ISTANBUL.jpg", &loosened("istanbul")));
        assert!(!contains_loosely("notes.txt", &loosened("png")));
        assert!(contains_loosely("anything", ""));
    }
}
