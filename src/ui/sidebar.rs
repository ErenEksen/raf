use std::cell::RefCell;
use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;

use crate::config::{SIDEBAR_ENTRIES, SidebarConfig};
use crate::places::{Mounted, Place, Places, Target, place_of};
use crate::ui::location::display_location;

pub type OpenPlace = Rc<dyn Fn(Target, bool)>;
pub type ConnectServer = Rc<dyn Fn(String)>;
pub type DropOnPlace = Rc<dyn Fn(&Target) -> gtk::DropTarget>;

pub struct Sidebar {
    root: gtk::ScrolledWindow,
    lists: Vec<(gtk::ListBox, gio::ListStore)>,
    sections: Vec<(&'static str, gtk::Box, gtk::ListBox)>,
    current: Rc<RefCell<Option<gio::File>>>,
}

fn is_current(place: &Place, current: Option<&gio::File>) -> bool {
    match (place.location(), current) {
        (Some(location), Some(current)) => location.equal(current),
        _ => false,
    }
}

fn row(place: &Place, current: Option<&gio::File>) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.add_css_class("raf-sidebar-row");
    let icon = gtk::Image::from_gicon(&place.icon);
    icon.set_pixel_size(16);
    let label = gtk::Label::new(Some(&place.label));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&icon);
    content.append(&label);
    if place.mounted != Mounted::Always {
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("raf-dot");
        if place.mounted == Mounted::Yes {
            dot.add_css_class("mounted");
        }
        dot.set_valign(gtk::Align::Center);
        content.append(&dot);
    }
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    let tooltip = match place.location() {
        Some(location) => display_location(&location),
        None => format!("{} is not mounted", place.label),
    };
    row.set_tooltip_text(Some(&tooltip));
    if is_current(place, current) {
        row.add_css_class("current");
    }
    row
}

fn target_at(store: &gio::ListStore, index: i32) -> Option<Target> {
    let item = store.item(u32::try_from(index).ok()?)?;
    let place = place_of(&item)?;
    Some(place.target.clone())
}

fn connect_button(connect: &ConnectServer) -> gtk::MenuButton {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("sftp://host/folder"));
    entry.set_width_chars(28);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&entry));
    let connect = Rc::clone(connect);
    entry.connect_activate(move |entry| {
        let address = entry.text().trim().to_string();
        if address.is_empty() {
            return;
        }
        entry.set_text("");
        if let Some(popover) = entry.ancestor(gtk::Popover::static_type()) {
            popover
                .downcast_ref::<gtk::Popover>()
                .map(gtk::Popover::popdown);
        }
        connect(address);
    });
    let button = gtk::MenuButton::new();
    button.set_icon_name("list-add-symbolic");
    button.set_tooltip_text(Some("Connect to a server"));
    button.set_has_frame(false);
    button.set_popover(Some(&popover));
    button
}

impl Sidebar {
    pub fn new(
        places: &Places,
        open: &OpenPlace,
        connect: &ConnectServer,
        drops: &DropOnPlace,
    ) -> Self {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let current: Rc<RefCell<Option<gio::File>>> = Rc::default();
        let mut lists = Vec::new();
        let mut shown_sections = Vec::new();
        let sections = [
            ("places", "Places", &places.places, false),
            ("network", "Network", &places.network, true),
            ("devices", "Devices", &places.devices, false),
        ];
        for (section, title, store, can_connect) in sections {
            let heading = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            heading.add_css_class("raf-sidebar-heading");
            let label = gtk::Label::new(Some(&title.to_uppercase()));
            label.set_xalign(0.0);
            label.set_hexpand(true);
            heading.append(&label);
            if can_connect {
                heading.append(&connect_button(connect));
            }
            column.append(&heading);

            let list = gtk::ListBox::new();
            list.add_css_class("raf-sidebar-list");
            list.set_selection_mode(gtk::SelectionMode::None);
            let shown = Rc::clone(&current);
            let drops = Rc::clone(drops);
            list.bind_model(Some(store), move |item| match place_of(item) {
                Some(place) => {
                    let made = row(&place, shown.borrow().as_ref());
                    made.add_controller(drops(&place.target));
                    made.upcast()
                }
                None => gtk::ListBoxRow::new().upcast(),
            });
            let on_open = Rc::clone(open);
            let items = store.clone();
            list.connect_row_activated(move |_, row| {
                if let Some(target) = target_at(&items, row.index()) {
                    on_open(target, false);
                }
            });
            let middle = gtk::GestureClick::new();
            middle.set_button(gtk::gdk::BUTTON_MIDDLE);
            let on_open = Rc::clone(open);
            let items = store.clone();
            middle.connect_released(move |gesture, _, _, y| {
                let Some(list) = gesture.widget().and_downcast::<gtk::ListBox>() else {
                    return;
                };
                if let Some(row) = list.row_at_y(y as i32)
                    && let Some(target) = target_at(&items, row.index())
                {
                    on_open(target, true);
                }
            });
            list.add_controller(middle);
            column.append(&list);
            shown_sections.push((section, heading.clone(), list.clone()));
            lists.push((list, store.clone()));
        }
        let root = gtk::ScrolledWindow::new();
        root.add_css_class("raf-sidebar");
        root.set_hscrollbar_policy(gtk::PolicyType::Never);
        root.set_child(Some(&column));
        Self {
            root,
            lists,
            sections: shown_sections,
            current,
        }
    }

    pub fn apply(&self, sidebar: &SidebarConfig) {
        for (section, heading, list) in &self.sections {
            let visible = match *section {
                "places" => SIDEBAR_ENTRIES
                    .iter()
                    .filter(|entry| !matches!(**entry, "network" | "devices"))
                    .any(|entry| sidebar.shows(entry)),
                other => sidebar.shows(other),
            };
            heading.set_visible(visible);
            list.set_visible(visible);
        }
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.root
    }

    pub fn show_location(&self, location: &gio::File) {
        self.current.replace(Some(location.clone()));
        for (list, store) in &self.lists {
            for index in 0..store.n_items() {
                let Some(row) = i32::try_from(index).ok().and_then(|i| list.row_at_index(i)) else {
                    continue;
                };
                let matches = store
                    .item(index)
                    .and_then(|item| {
                        place_of(&item).map(|place| is_current(&place, Some(location)))
                    })
                    .unwrap_or(false);
                if matches {
                    row.add_css_class("current");
                } else {
                    row.remove_css_class("current");
                }
            }
        }
    }
}
