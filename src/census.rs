use std::sync::atomic::{AtomicIsize, Ordering};

const NAMES: [&str; 5] = ["windows", "tabs", "folders", "list-models", "entry-objects"];

static LIVE: [AtomicIsize; NAMES.len()] = [const { AtomicIsize::new(0) }; NAMES.len()];

pub struct Counted<const KIND: usize>;

pub type WindowCount = Counted<0>;
pub type TabCount = Counted<1>;
pub type FolderCount = Counted<2>;
pub type ListModelCount = Counted<3>;
pub type EntryObjectCount = Counted<4>;

impl<const KIND: usize> Default for Counted<KIND> {
    fn default() -> Self {
        LIVE[KIND].fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl<const KIND: usize> Drop for Counted<KIND> {
    fn drop(&mut self) {
        LIVE[KIND].fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn is_requested() -> bool {
    std::env::var_os("RAF_CENSUS").is_some()
}

pub fn report() -> String {
    NAMES
        .iter()
        .zip(&LIVE)
        .map(|(name, live)| format!("{name}={}", live.load(Ordering::Relaxed)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(kind: usize) -> isize {
        LIVE[kind].load(Ordering::Relaxed)
    }

    #[test]
    fn a_counted_value_is_live_until_it_is_dropped() {
        let before = live(0);
        let first = WindowCount::default();
        let second = WindowCount::default();
        assert_eq!(live(0), before + 2);
        drop(first);
        assert_eq!(live(0), before + 1);
        drop(second);
        assert_eq!(live(0), before);
    }

    #[test]
    fn the_report_names_every_kind() {
        let report = report();
        for name in NAMES {
            assert!(report.contains(&format!("{name}=")), "{name}");
        }
    }
}
