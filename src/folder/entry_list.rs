use std::cmp::Ordering;
use std::ffi::OsStr;

use gtk::gio;
use gtk::gio::prelude::*;
use gtk::gio::subclass::prelude::*;
use gtk::glib;

use crate::folder::entry_object::EntryObject;
use crate::folder::sorting::{SortSpec, compare_entries, merge_sorted};

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Default)]
    pub struct EntryListModel {
        pub items: RefCell<Vec<EntryObject>>,
        pub spec: Cell<SortSpec>,
        pub show_hidden: Cell<bool>,
        pub filter: RefCell<Option<super::Filter>>,
        _live: crate::diagnostics::census::ListModelCount,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for EntryListModel {
        const NAME: &'static str = "RafEntryListModel";
        type Type = super::EntryListModel;
        type Interfaces = (gio::ListModel,);
    }

    impl ObjectImpl for EntryListModel {}

    impl ListModelImpl for EntryListModel {
        fn item_type(&self) -> glib::Type {
            EntryObject::static_type()
        }

        fn n_items(&self) -> u32 {
            u32::try_from(self.items.borrow().len()).unwrap_or(u32::MAX)
        }

        fn item(&self, position: u32) -> Option<glib::Object> {
            self.items
                .borrow()
                .get(position as usize)
                .map(|object| object.clone().upcast())
        }
    }
}

glib::wrapper! {
    pub struct EntryListModel(ObjectSubclass<imp::EntryListModel>) @implements gio::ListModel;
}

pub type Filter = std::rc::Rc<dyn Fn(&crate::folder::entry::Entry) -> bool>;

fn as_count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

impl EntryListModel {
    pub fn new(spec: SortSpec, show_hidden: bool) -> Self {
        let model: Self = glib::Object::new();
        model.imp().spec.set(spec);
        model.imp().show_hidden.set(show_hidden);
        model
    }

    pub fn sort_spec(&self) -> SortSpec {
        self.imp().spec.get()
    }

    pub fn show_hidden(&self) -> bool {
        self.imp().show_hidden.get()
    }

    fn comparator(&self) -> impl Fn(&EntryObject, &EntryObject) -> Ordering + use<> {
        let spec = self.sort_spec();
        move |a, b| compare_entries(a.entry(), b.entry(), spec)
    }

    fn visible(&self, source: &[EntryObject]) -> Vec<EntryObject> {
        let show_hidden = self.show_hidden();
        let filter = self.imp().filter.borrow().clone();
        source
            .iter()
            .filter(|object| show_hidden || !object.entry().is_hidden())
            .filter(|object| filter.as_ref().is_none_or(|keep| keep(object.entry())))
            .cloned()
            .collect()
    }

    pub fn reset(&self, source: &[EntryObject]) {
        let mut visible = self.visible(source);
        visible.sort_by(self.comparator());
        let added = visible.len();
        let removed = self.imp().items.replace(visible).len();
        if removed > 0 || added > 0 {
            self.items_changed(0, as_count(removed), as_count(added));
        }
    }

    pub fn is_filtered(&self) -> bool {
        self.imp().filter.borrow().is_some()
    }

    pub fn set_filter(&self, filter: Option<Filter>, source: &[EntryObject]) {
        self.imp().filter.replace(filter);
        self.reset(source);
    }

    pub fn configure(&self, spec: SortSpec, show_hidden: bool, source: &[EntryObject]) {
        self.imp().spec.set(spec);
        self.imp().show_hidden.set(show_hidden);
        self.reset(source);
    }

    pub fn append(&self, batch: &[EntryObject]) {
        let visible = self.visible(batch);
        let changed = merge_sorted(
            &mut self.imp().items.borrow_mut(),
            visible,
            self.comparator(),
        );
        if let Some(range) = changed {
            self.items_changed(
                as_count(range.position),
                as_count(range.removed),
                as_count(range.added),
            );
        }
    }

    pub fn remove(&self, object: &EntryObject) {
        let compare = self.comparator();
        let position = {
            let mut items = self.imp().items.borrow_mut();
            let found = items
                .binary_search_by(|candidate| compare(candidate, object))
                .ok()
                .filter(|position| items[*position] == *object)
                .or_else(|| items.iter().position(|candidate| candidate == object));
            if let Some(position) = found {
                items.remove(position);
            }
            found
        };
        if let Some(position) = position {
            self.items_changed(as_count(position), 1, 0);
        }
    }

    pub fn entry_at(&self, position: u32) -> Option<EntryObject> {
        self.imp().items.borrow().get(position as usize).cloned()
    }

    pub fn position_of_name(&self, file_name: &OsStr) -> Option<u32> {
        self.imp()
            .items
            .borrow()
            .iter()
            .position(|object| object.entry().file_name() == file_name)
            .map(as_count)
    }

    pub fn sort_key_at(&self, position: usize) -> Option<String> {
        self.imp()
            .items
            .borrow()
            .get(position)
            .map(|object| object.entry().sort_key().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::entry::{EntryKind, sample};
    use crate::folder::sorting::{SortKey, SortOrder};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn objects(names: &[&str]) -> Vec<EntryObject> {
        names
            .iter()
            .map(|name| EntryObject::new(sample(name, EntryKind::File, 0, 0)))
            .collect()
    }

    fn names(model: &EntryListModel) -> Vec<String> {
        (0..model.n_items())
            .filter_map(|position| model.entry_at(position))
            .map(|object| object.entry().display_name().into_owned())
            .collect()
    }

    fn recorded_changes(model: &EntryListModel) -> Rc<RefCell<Vec<(u32, u32, u32)>>> {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorder = Rc::clone(&changes);
        model.connect_items_changed(move |_, position, removed, added| {
            recorder.borrow_mut().push((position, removed, added));
        });
        changes
    }

    #[test]
    fn reset_sorts_and_hides_hidden_entries() {
        let model = EntryListModel::new(SortSpec::default(), false);
        let changes = recorded_changes(&model);
        model.reset(&objects(&["b", ".hidden", "a", "C"]));
        assert_eq!(names(&model), ["a", "b", "C"]);
        assert_eq!(*changes.borrow(), [(0, 0, 3)]);
    }

    #[test]
    fn showing_hidden_entries_brings_them_back() {
        let source = objects(&["b", ".hidden", "a"]);
        let model = EntryListModel::new(SortSpec::default(), false);
        model.reset(&source);
        model.configure(SortSpec::default(), true, &source);
        assert_eq!(names(&model), [".hidden", "a", "b"]);
    }

    #[test]
    fn appended_batches_stay_sorted_and_report_their_span() {
        let model = EntryListModel::new(SortSpec::default(), false);
        model.append(&objects(&["a", "c", "e"]));
        let changes = recorded_changes(&model);
        model.append(&objects(&["d", ".skip"]));
        assert_eq!(names(&model), ["a", "c", "d", "e"]);
        assert_eq!(*changes.borrow(), [(2, 0, 1)]);
        model.append(&objects(&[".only-hidden"]));
        assert_eq!(changes.borrow().len(), 1);
    }

    #[test]
    fn removal_reports_the_position() {
        let source = objects(&["a", "b", "c"]);
        let model = EntryListModel::new(SortSpec::default(), false);
        model.reset(&source);
        let changes = recorded_changes(&model);
        model.remove(&source[1]);
        assert_eq!(names(&model), ["a", "c"]);
        assert_eq!(*changes.borrow(), [(1, 1, 0)]);
        model.remove(&source[1]);
        assert_eq!(changes.borrow().len(), 1);
    }

    #[test]
    fn changing_the_sort_reorders_everything() {
        let source = objects(&["a", "b", "c"]);
        let model = EntryListModel::new(SortSpec::default(), false);
        model.reset(&source);
        let descending = SortSpec {
            key: SortKey::Name,
            order: SortOrder::Descending,
            folders_first: true,
        };
        model.configure(descending, false, &source);
        assert_eq!(names(&model), ["c", "b", "a"]);
        assert_eq!(model.sort_spec(), descending);
    }

    #[test]
    fn lookups_by_name_and_position() {
        let model = EntryListModel::new(SortSpec::default(), false);
        model.reset(&objects(&["Alpha", "beta", "Bravo"]));
        assert_eq!(model.position_of_name(OsStr::new("Bravo")), Some(2));
        assert_eq!(model.position_of_name(OsStr::new("bravo")), None);
        assert_eq!(model.sort_key_at(2).as_deref(), Some("bravo"));
        assert_eq!(model.sort_key_at(3), None);
    }

    #[test]
    fn a_filter_keeps_only_what_it_accepts_including_later_batches() {
        let model = EntryListModel::new(SortSpec::default(), false);
        let source = objects(&["report.pdf", "photo.png", "notes.txt", ".hidden.png"]);
        model.reset(&source);
        let keep: Filter = std::rc::Rc::new(|entry| entry.display_name().contains("p"));
        model.set_filter(Some(keep), &source);
        assert!(model.is_filtered());
        assert_eq!(names(&model), ["photo.png", "report.pdf"]);
        model.append(&objects(&["paper.md", "zebra"]));
        assert_eq!(names(&model), ["paper.md", "photo.png", "report.pdf"]);
        model.set_filter(None, &source);
        assert!(!model.is_filtered());
        assert_eq!(names(&model), ["notes.txt", "photo.png", "report.pdf"]);
    }
}
