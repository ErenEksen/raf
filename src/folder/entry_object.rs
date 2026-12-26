use gtk::glib;
use gtk::glib::subclass::prelude::*;

use crate::folder::entry::Entry;

mod imp {
    use std::cell::OnceCell;

    use super::*;

    #[derive(Default)]
    pub struct EntryObject {
        pub entry: OnceCell<Entry>,
        _live: crate::diagnostics::census::EntryObjectCount,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for EntryObject {
        const NAME: &'static str = "RafEntry";
        type Type = super::EntryObject;
    }

    impl ObjectImpl for EntryObject {}
}

glib::wrapper! {
    pub struct EntryObject(ObjectSubclass<imp::EntryObject>);
}

impl EntryObject {
    pub fn new(entry: Entry) -> Self {
        let object: Self = glib::Object::new();
        object
            .imp()
            .entry
            .set(entry)
            .expect("a new entry object has no entry yet");
        object
    }

    pub fn entry(&self) -> &Entry {
        self.imp()
            .entry
            .get()
            .expect("entry objects are always created with an entry")
    }
}
