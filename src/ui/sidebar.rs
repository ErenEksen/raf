use std::cell::RefCell;
use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;

use crate::config::{SIDEBAR_ENTRIES, SidebarConfig};
use crate::locale::{fill, heading, noop, tr};
use crate::places::{Mounted, Place, Places, Target, place_of};
use crate::ui::location::display_location;
use crate::ui::smooth;

pub type OpenPlace = Rc<dyn Fn(Target, bool)>;
pub type ConnectServer = Rc<dyn Fn(String)>;
pub type DropOnPlace = Rc<dyn Fn(&Target) -> gtk::DropTarget>;
pub type Unpin = Rc<dyn Fn(gio::File)>;

pub struct Sidebar {
    root: gtk::ScrolledWindow,
    lists: Vec<(gtk::ListBox, gio::ListStore)>,
    sections: Vec<(&'static str, gtk::Box, gtk::ListBox)>,
    headings: Vec<(gtk::Label, &'static str)>,
    connect: Option<gtk::MenuButton>,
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
        None => fill(tr("{name} is not mounted"), &[("name", &place.label)]),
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
    button.set_tooltip_text(Some(tr("Connect to a server")));
    button.set_has_frame(false);
    button.set_popover(Some(&popover));
    button
}

fn unpin_menu(store: &gio::ListStore, unpin: &Unpin) -> gtk::GestureClick {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(gtk::gdk::BUTTON_SECONDARY);
    let items = store.clone();
    let unpin = Rc::clone(unpin);
    gesture.connect_pressed(move |gesture, _, x, y| {
        let Some(list) = gesture.widget().and_downcast::<gtk::ListBox>() else {
            return;
        };
        let Some(row) = list.row_at_y(y as i32) else {
            return;
        };
        let Some(Target::File(folder)) = target_at(&items, row.index()) else {
            return;
        };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let popover = gtk::Popover::new();
        popover.add_css_class("raf-drop-menu");
        popover.set_has_arrow(false);
        popover.set_parent(&list);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let button = gtk::Button::with_label(tr("Remove from sidebar"));
        button.set_has_frame(false);
        let unpin = Rc::clone(&unpin);
        let shown = popover.downgrade();
        button.connect_clicked(move |_| {
            if let Some(popover) = shown.upgrade() {
                popover.popdown();
            }
            unpin(folder.clone());
        });
        popover.set_child(Some(&button));
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            gtk::glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    });
    gesture
}

impl Sidebar {
    pub fn new(
        places: &Places,
        open: &OpenPlace,
        connect: &ConnectServer,
        drops: &DropOnPlace,
        unpin: &Unpin,
    ) -> Self {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let current: Rc<RefCell<Option<gio::File>>> = Rc::default();
        let mut lists = Vec::new();
        let mut shown_sections = Vec::new();
        let mut headings = Vec::new();
        let mut connect_button_shown = None;
        let sections = [
            ("places", noop("Places"), &places.places, false),
            ("pinned", noop("Pinned"), &places.pinned, false),
            ("network", noop("Network"), &places.network, true),
            ("devices", noop("Devices"), &places.devices, false),
        ];
        for (section, title, store, can_connect) in sections {
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            head.add_css_class("raf-sidebar-heading");
            let label = gtk::Label::new(Some(&heading(title)));
            label.set_xalign(0.0);
            label.set_hexpand(true);
            head.append(&label);
            headings.push((label, title));
            if can_connect {
                let button = connect_button(connect);
                head.append(&button);
                connect_button_shown = Some(button);
            }
            column.append(&head);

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
            if section == "pinned" {
                list.add_controller(unpin_menu(store, unpin));
                let weak_heading = head.downgrade();
                let weak_list = list.downgrade();
                let follow = move |store: &gio::ListStore| {
                    let any = store.n_items() > 0;
                    if let Some(heading) = weak_heading.upgrade() {
                        heading.set_visible(any);
                    }
                    if let Some(list) = weak_list.upgrade() {
                        list.set_visible(any);
                    }
                };
                follow(store);
                let handler = store.connect_items_changed(move |store, _, _, _| follow(store));
                let source = store.clone();
                let handler = std::cell::Cell::new(Some(handler));
                list.connect_destroy(move |_| {
                    if let Some(handler) = handler.take() {
                        source.disconnect(handler);
                    }
                });
            }
            column.append(&list);
            shown_sections.push((section, head.clone(), list.clone()));
            lists.push((list, store.clone()));
        }
        let root = gtk::ScrolledWindow::new();
        root.add_css_class("raf-sidebar");
        root.set_hscrollbar_policy(gtk::PolicyType::Never);
        smooth::attach(&root);
        root.set_child(Some(&column));
        Self {
            root,
            lists,
            sections: shown_sections,
            headings,
            connect: connect_button_shown,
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
                "pinned" => !sidebar.pinned.is_empty() && list.row_at_index(0).is_some(),
                other => sidebar.shows(other),
            };
            heading.set_visible(visible);
            list.set_visible(visible);
        }
    }

    pub fn retranslate(&self) {
        for (label, title) in &self.headings {
            label.set_text(&heading(title));
        }
        if let Some(button) = &self.connect {
            button.set_tooltip_text(Some(tr("Connect to a server")));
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
