use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;

use super::plan::split_extension;
use super::worker::valid_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Invalid,
    Duplicate,
    Taken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub index: usize,
    pub old: String,
    pub new: String,
    pub problem: Option<Problem>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub changes: Vec<Change>,
    pub lines: usize,
    pub items: usize,
}

impl Check {
    pub fn mismatched(&self) -> bool {
        self.lines != self.items
    }

    pub fn has(&self, problem: Problem) -> bool {
        self.changes
            .iter()
            .any(|change| change.problem == Some(problem))
    }

    pub fn ready(&self) -> bool {
        !self.mismatched()
            && !self.changes.is_empty()
            && self.changes.iter().all(|change| change.problem.is_none())
    }
}

pub fn lines(text: &str) -> Vec<&str> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n').collect()
}

pub fn check(old: &[String], text: &str, mut exists: impl FnMut(&str) -> bool) -> Check {
    let new = lines(text);
    let mut check = Check {
        changes: Vec::new(),
        lines: new.len(),
        items: old.len(),
    };
    if check.mismatched() {
        return check;
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for name in &new {
        *counts.entry(name).or_default() += 1;
    }
    let selected: HashSet<&str> = old.iter().map(String::as_str).collect();
    for (index, (old, new)) in old.iter().zip(&new).enumerate() {
        if old == new {
            continue;
        }
        let problem = if valid_name(new).is_err() {
            Some(Problem::Invalid)
        } else if counts.get(new).copied().unwrap_or(0) > 1 {
            Some(Problem::Duplicate)
        } else if !selected.contains(new) && exists(new) {
            Some(Problem::Taken)
        } else {
            None
        };
        check.changes.push(Change {
            index,
            old: old.clone(),
            new: new.to_string(),
            problem,
        });
    }
    check
}

pub fn replace(text: &str, find: &str, with: &str) -> String {
    if find.is_empty() {
        return text.to_string();
    }
    text.replace(find, with)
}

fn numbered(pattern: &str, stem: &str, number: usize, width: usize) -> String {
    let mut out = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '#' => {
                let mut run = 1;
                while chars.peek() == Some(&'#') {
                    chars.next();
                    run += 1;
                }
                out.push_str(&format!("{number:0width$}", width = run.max(width)));
            }
            '*' => out.push_str(stem),
            other => out.push(other),
        }
    }
    out
}

pub fn number(text: &str, pattern: &str, directories: &[bool]) -> String {
    let lines = lines(text);
    let pattern = if pattern.trim().is_empty() {
        "* #".to_string()
    } else if pattern.contains('#') {
        pattern.to_string()
    } else {
        format!("{pattern} #")
    };
    let width = lines.len().to_string().len();
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let (stem, extension) = if directories.get(index).copied().unwrap_or(false) {
                (*line, "")
            } else {
                split_extension(line)
            };
            let mut name = numbered(&pattern, stem, index + 1, width);
            name.push_str(extension);
            name
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step<K> {
    pub from: K,
    pub to: K,
    pub last: bool,
}

pub fn order<K: Clone + Eq + Hash>(
    pairs: &[(K, K)],
    mut temporary: impl FnMut(&K) -> K,
) -> Vec<Step<K>> {
    let pairs: Vec<&(K, K)> = pairs.iter().filter(|(from, to)| from != to).collect();
    let sources: HashSet<&K> = pairs.iter().map(|(from, _)| from).collect();
    let waiting: HashMap<&K, usize> = pairs
        .iter()
        .enumerate()
        .filter(|(_, (_, to))| sources.contains(to))
        .map(|(index, (_, to))| (to, index))
        .collect();
    let mut moved = vec![false; pairs.len()];
    let mut steps = Vec::with_capacity(pairs.len());
    let mut ready: VecDeque<usize> = (0..pairs.len())
        .filter(|index| !sources.contains(&pairs[*index].1))
        .collect();
    while let Some(index) = ready.pop_front() {
        let (from, to) = pairs[index];
        steps.push(Step {
            from: from.clone(),
            to: to.clone(),
            last: true,
        });
        moved[index] = true;
        if let Some(&next) = waiting.get(from)
            && !moved[next]
        {
            ready.push_back(next);
        }
    }
    for start in 0..pairs.len() {
        if moved[start] {
            continue;
        }
        let (from, to) = pairs[start];
        let parked = temporary(from);
        steps.push(Step {
            from: from.clone(),
            to: parked.clone(),
            last: false,
        });
        moved[start] = true;
        let mut free = from;
        while let Some(&next) = waiting.get(free) {
            if moved[next] {
                break;
            }
            let (from, to) = pairs[next];
            steps.push(Step {
                from: from.clone(),
                to: to.clone(),
                last: true,
            });
            moved[next] = true;
            free = from;
        }
        steps.push(Step {
            from: parked,
            to: to.clone(),
            last: true,
        });
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    fn apply(start: &[&str], steps: &[Step<String>]) -> Vec<String> {
        let mut present: Vec<String> = names(start);
        for step in steps {
            assert!(present.contains(&step.from), "{} is missing", step.from);
            assert!(!present.contains(&step.to), "{} is taken", step.to);
            present.retain(|name| *name != step.from);
            present.push(step.to.clone());
        }
        present.sort();
        present
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(from, to)| (from.to_string(), to.to_string()))
            .collect()
    }

    #[test]
    fn only_changed_lines_become_changes() {
        let old = names(&["a.txt", "b.txt", "c.txt"]);
        let check = check(&old, "a.txt\nB.txt\nc.md\n", |_| false);
        assert_eq!(check.lines, 3);
        assert!(check.ready());
        let changed: Vec<(usize, &str, &str)> = check
            .changes
            .iter()
            .map(|change| (change.index, change.old.as_str(), change.new.as_str()))
            .collect();
        assert_eq!(changed, [(1, "b.txt", "B.txt"), (2, "c.txt", "c.md")]);
        assert!(!super::check(&old, "a.txt\nb.txt\nc.txt", |_| false).ready());
    }

    #[test]
    fn problems_are_found_for_each_line() {
        let old = names(&["a", "b", "c", "d"]);
        let check = check(&old, "x\nx\n\nkept", |name| name == "kept");
        let problems: Vec<Option<Problem>> =
            check.changes.iter().map(|change| change.problem).collect();
        assert_eq!(
            problems,
            [
                Some(Problem::Duplicate),
                Some(Problem::Duplicate),
                Some(Problem::Invalid),
                Some(Problem::Taken)
            ]
        );
        assert!(!check.ready());
        assert!(check.has(Problem::Taken));

        let unchanged_clash = super::check(&old, "b\nb\nc\nd", |_| false);
        assert_eq!(unchanged_clash.changes[0].problem, Some(Problem::Duplicate));

        let swap = super::check(&old, "b\na\nc\nd", |name| ["a", "b"].contains(&name));
        assert!(swap.ready());

        for bad in ["a/b", "..", " "] {
            let text = format!("{bad}\nb\nc\nd");
            let check = super::check(&old, &text, |_| false);
            assert_eq!(check.changes[0].problem, Some(Problem::Invalid), "{bad:?}");
        }
    }

    #[test]
    fn a_different_number_of_lines_is_a_mismatch() {
        let old = names(&["a", "b"]);
        let fewer = check(&old, "a", |_| false);
        assert!(fewer.mismatched() && !fewer.ready());
        assert_eq!((fewer.lines, fewer.items), (1, 2));
        assert!(check(&old, "a\nb\nc", |_| false).mismatched());
        assert!(check(&old, "", |_| false).mismatched());
        assert!(!check(&old, "a\nb\n", |_| false).mismatched());
    }

    #[test]
    fn find_and_replace_rewrites_every_line() {
        assert_eq!(
            replace("IMG_1.jpg\nIMG_2.jpg", "IMG_", "Trip "),
            "Trip 1.jpg\nTrip 2.jpg"
        );
        assert_eq!(replace("a\nb", "", "x"), "a\nb");
    }

    #[test]
    fn numbering_pads_to_the_count_and_keeps_extensions() {
        let text = (1..=12)
            .map(|index| format!("photo{index}.jpg"))
            .collect::<Vec<_>>()
            .join("\n");
        let numbered = number(&text, "Trip #", &[]);
        let lines = lines(&numbered);
        assert_eq!(lines[0], "Trip 01.jpg");
        assert_eq!(lines[11], "Trip 12.jpg");
        assert_eq!(
            number("a.txt\nb.txt", "* - ###", &[]),
            "a - 001.txt\nb - 002.txt"
        );
        assert_eq!(number("a.txt\nb.txt", "Day", &[]), "Day 1.txt\nDay 2.txt");
        assert_eq!(number("a.txt\nb.txt", "", &[]), "a 1.txt\nb 2.txt");
        assert_eq!(
            number("my.folder\nnotes.tar.gz", "#_*", &[true, false]),
            "1_my.folder\n2_notes.tar.gz"
        );
    }

    #[test]
    fn chains_run_in_an_order_that_never_overwrites() {
        let steps = order(
            &pairs(&[("a", "b"), ("b", "c"), ("x", "x")]),
            |_| unreachable!(),
        );
        assert_eq!(
            steps
                .iter()
                .map(|step| (step.from.as_str(), step.to.as_str()))
                .collect::<Vec<_>>(),
            [("b", "c"), ("a", "b")]
        );
        assert!(steps.iter().all(|step| step.last));
        assert_eq!(apply(&["a", "b", "x"], &steps), ["b", "c", "x"]);
    }

    #[test]
    fn cycles_go_through_a_temporary_name() {
        let swaps = pairs(&[
            ("a", "b"),
            ("b", "a"),
            ("1", "2"),
            ("2", "3"),
            ("3", "1"),
            ("p", "q"),
        ]);
        let steps = order(&swaps, |from| format!(".{from}.tmp"));
        assert_eq!(
            apply(&["a", "b", "1", "2", "3", "p"], &steps),
            ["1", "2", "3", "a", "b", "q"]
        );
        assert_eq!(steps.iter().filter(|step| !step.last).count(), 2);
        assert_eq!(steps.iter().filter(|step| step.last).count(), 6);
        assert_eq!(steps[0].from, "p");
    }
}
