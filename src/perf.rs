use std::hint::black_box;

use crate::config::settings;
use crate::config::{check, edit};
use crate::folder::entry::{Entry, EntryKind, sample};
use crate::folder::entry_list::EntryListModel;
use crate::folder::entry_object::EntryObject;
use crate::folder::sorting::{SortSpec, compare_entries, merge_sorted};

const ENTRIES: usize = 50_000;
const BATCH: usize = 1_000;

struct Shuffle(u64);

impl Shuffle {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

pub fn folder(count: usize) -> Vec<Entry> {
    let mut shuffle = Shuffle(0x5eed);
    let stems = [
        "IMG_", "Report ", "notes-", "track", ".cache-", "Video ", "a", "Z",
    ];
    let mut entries: Vec<Entry> = (0..count)
        .map(|index| {
            let stem = stems[index % stems.len()];
            let kind = if index % 9 == 0 {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            let number = shuffle.next() % 100_000;
            sample(
                &format!("{stem}{number}.{index}"),
                kind,
                shuffle.next(),
                (shuffle.next() % 2_000_000_000) as i64,
            )
        })
        .collect();
    for index in (1..entries.len()).rev() {
        let other = (shuffle.next() % (index as u64 + 1)) as usize;
        entries.swap(index, other);
    }
    entries
}

#[inline(never)]
pub fn workload_sort(mut entries: Vec<Entry>) -> usize {
    let spec = SortSpec::default();
    entries.sort_by(|left, right| compare_entries(left, right, spec));
    black_box(entries).len()
}

#[inline(never)]
pub fn workload_merge(entries: Vec<Entry>) -> usize {
    let spec = SortSpec::default();
    let mut sorted: Vec<Entry> = Vec::new();
    let mut entries = entries.into_iter();
    loop {
        let batch: Vec<Entry> = entries.by_ref().take(BATCH).collect();
        if batch.is_empty() {
            break;
        }
        merge_sorted(&mut sorted, batch, |left, right| {
            compare_entries(left, right, spec)
        });
    }
    black_box(sorted).len()
}

#[inline(never)]
pub fn workload_model(objects: Vec<EntryObject>) -> u32 {
    use gtk::gio::prelude::*;
    let model = EntryListModel::new(SortSpec::default(), false);
    for batch in objects.chunks(BATCH) {
        model.append(batch);
    }
    black_box(model.n_items())
}

pub fn full_config() -> String {
    settings::all()
        .iter()
        .filter_map(|setting| Some((setting, setting.default.as_ref()?)))
        .fold(String::new(), |text, (setting, value)| {
            edit::set(&text, &setting.key, &value.shown())
                .map(|edited| edited.text)
                .unwrap_or(text)
        })
}

#[inline(never)]
pub fn workload_config(text: &str) -> usize {
    (0..20)
        .map(|_| black_box(check::check(black_box(text))).values.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "run by the perf check under callgrind"]
    fn sort() {
        assert_eq!(workload_sort(folder(ENTRIES)), ENTRIES);
    }

    #[test]
    #[ignore = "run by the perf check under callgrind"]
    fn merge() {
        assert_eq!(workload_merge(folder(ENTRIES)), ENTRIES);
    }

    #[test]
    #[ignore = "run by the perf check under callgrind"]
    fn model() {
        let objects: Vec<EntryObject> = folder(ENTRIES).into_iter().map(EntryObject::new).collect();
        assert!(workload_model(objects) > 0);
    }

    #[test]
    #[ignore = "run by the perf check under callgrind"]
    fn config() {
        assert!(workload_config(&full_config()) > 0);
    }

    #[test]
    fn the_full_config_sets_every_setting_with_a_default() {
        let text = full_config();
        let checked = check::check(&text);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let with_defaults = settings::all()
            .iter()
            .filter(|setting| setting.default.is_some())
            .count();
        assert_eq!(checked.values.len(), with_defaults);
    }

    #[test]
    fn the_sample_folder_is_the_same_every_time() {
        let first: Vec<String> = folder(50)
            .iter()
            .map(|entry| entry.sort_key().to_string())
            .collect();
        let second: Vec<String> = folder(50)
            .iter()
            .map(|entry| entry.sort_key().to_string())
            .collect();
        assert_eq!(first, second);
        assert_eq!(
            folder(50)
                .iter()
                .filter(|entry| entry.is_directory())
                .count(),
            6
        );
    }
}
