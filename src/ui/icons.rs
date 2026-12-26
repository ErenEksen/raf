use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gtk::gio;
use gtk::prelude::*;

use crate::folder::entry::ContentType;

const FALLBACK_ICON: &str = "text-x-generic";

thread_local! {
    static ICONS: RefCell<HashMap<usize, gio::Icon>> = RefCell::default();
}

fn themed_icon(content_type: &ContentType) -> gio::Icon {
    let names: Vec<&str> = content_type
        .icon_names
        .iter()
        .map(String::as_str)
        .chain([FALLBACK_ICON])
        .collect();
    gio::ThemedIcon::from_names(&names).upcast()
}

pub fn icon_for(content_type: &Arc<ContentType>) -> gio::Icon {
    let key = Arc::as_ptr(content_type) as usize;
    ICONS.with_borrow_mut(|icons| {
        icons
            .entry(key)
            .or_insert_with(|| themed_icon(content_type))
            .clone()
    })
}
