use std::cell::RefCell;
use std::ffi::OsString;
use std::rc::Rc;

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::config::{Config, ViewMode};
use crate::diagnostics::timing;
use crate::locale::{fill, noop, tr};
use crate::places::Target;
use crate::places::mounting::{Attempt, MOUNT_TIMEOUT};
use crate::service::runtime::Runtime;
use crate::ui::location::{display_location, parse_location};
use crate::ui::sidebar::{ConnectServer, OpenPlace, Sidebar};
use crate::ui::tab::Tab;

struct Page {
    tab: Rc<Tab>,
    title: gtk::Label,
    close: gtk::Button,
}

pub struct Window {
    runtime: Rc<Runtime>,
    window: gtk::ApplicationWindow,
    notebook: gtk::Notebook,
    paned: gtk::Paned,
    sidebar: Sidebar,
    location: gtk::Entry,
    status: gtk::Label,
    spinner: gtk::Spinner,
    pages: RefCell<Vec<Page>>,
    tooltips: Vec<(gtk::Button, &'static str)>,
    shown_location: RefCell<Option<gio::File>>,
    id: u64,
    _live: crate::diagnostics::census::WindowCount,
}

static NEXT_WINDOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

const TOOLS: &[(&str, &str, &str)] = &[
    ("go-previous-symbolic", noop("Back"), "win.go-back"),
    ("go-next-symbolic", noop("Forward"), "win.go-forward"),
    ("go-up-symbolic", noop("Parent folder"), "win.go-up"),
    ("view-refresh-symbolic", noop("Reload"), "win.reload"),
    ("view-list-symbolic", noop("List view"), "win.view-list"),
    ("view-grid-symbolic", noop("Grid view"), "win.view-grid"),
    ("list-add-symbolic", noop("New tab"), "win.new-tab"),
    (
        "emblem-system-symbolic",
        noop("Preferences"),
        "app.preferences",
    ),
];
const LOCATION_AFTER: usize = 4;

fn tool_button(icon: &str, tooltip: &'static str, action: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tr(tooltip)));
    button.set_action_name(Some(action));
    button.set_has_frame(false);
    button.set_focus_on_click(false);
    button
}

impl Window {
    pub fn new(application: &gtk::Application, runtime: &Rc<Runtime>) -> Rc<Self> {
        let window = gtk::ApplicationWindow::new(application);
        window.set_title(Some("Raf"));
        window.add_css_class("raf-window");
        window.connect_realize(timing::log_frame_costs);
        window.set_icon_name(Some(crate::service::app::APPLICATION_ID));
        let config = runtime.config();
        window.set_default_size(config.window.width, config.window.height);

        let location = gtk::Entry::new();
        location.set_hexpand(true);
        location.add_css_class("raf-location");

        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        toolbar.add_css_class("raf-toolbar");
        let mut tooltips = Vec::new();
        for (index, (icon, tooltip, action)) in TOOLS.iter().enumerate() {
            if index == LOCATION_AFTER {
                toolbar.append(&location);
            }
            let button = tool_button(icon, tooltip, action);
            toolbar.append(&button);
            tooltips.push((button, *tooltip));
        }

        let notebook = gtk::Notebook::new();
        notebook.add_css_class("raf-tabs");
        notebook.set_show_border(false);
        notebook.set_scrollable(true);
        notebook.set_show_tabs(false);
        notebook.set_vexpand(true);

        let spinner = gtk::Spinner::new();
        spinner.set_visible(false);
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_hexpand(true);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let statusbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        statusbar.add_css_class("raf-statusbar");
        statusbar.append(&status);
        statusbar.append(&spinner);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&toolbar);
        content.append(&notebook);
        content.append(&statusbar);

        let this = Rc::new_cyclic(|weak: &std::rc::Weak<Self>| {
            let opener = weak.clone();
            let open: OpenPlace = Rc::new(move |target, new_tab| {
                if let Some(window) = opener.upgrade() {
                    window.open_place(target, new_tab);
                }
            });
            let connector = weak.clone();
            let connect: ConnectServer = Rc::new(move |address| {
                if let Some(window) = connector.upgrade() {
                    window.connect_to_server(&address);
                }
            });
            let sidebar = Sidebar::new(&runtime.places, &open, &connect);
            sidebar.widget().set_visible(config.sidebar.show);
            sidebar.apply(&config.sidebar);
            let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
            paned.add_css_class("raf-paned");
            paned.set_start_child(Some(sidebar.widget()));
            paned.set_end_child(Some(&content));
            paned.set_resize_start_child(false);
            paned.set_shrink_start_child(false);
            paned.set_shrink_end_child(false);
            paned.set_position(config.sidebar.width);
            window.set_child(Some(&paned));
            Self {
                runtime: Rc::clone(runtime),
                _live: Default::default(),
                id: NEXT_WINDOW.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                window,
                notebook,
                paned,
                sidebar,
                location,
                status,
                spinner,
                pages: RefCell::default(),
                tooltips,
                shown_location: RefCell::default(),
            }
        });
        this.install_actions();
        this.connect_signals();
        this.add_tab(&runtime.home, Vec::new());
        this
    }

    pub fn widget(&self) -> &gtk::ApplicationWindow {
        &self.window
    }

    fn action(
        self: &Rc<Self>,
        name: &str,
        run: impl Fn(&Rc<Self>) + 'static,
    ) -> gio::ActionEntry<gtk::ApplicationWindow> {
        let weak = Rc::downgrade(self);
        gio::ActionEntry::builder(name)
            .activate(move |_, _, _| {
                if let Some(window) = weak.upgrade() {
                    run(&window);
                }
            })
            .build()
    }

    fn tab_action(
        self: &Rc<Self>,
        name: &str,
        run: impl Fn(&Rc<Tab>) + 'static,
    ) -> gio::ActionEntry<gtk::ApplicationWindow> {
        self.action(name, move |window| {
            if let Some(tab) = window.current_tab() {
                run(&tab);
            }
        })
    }

    fn install_actions(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let select_tab = gio::ActionEntry::builder("select-tab")
            .parameter_type(Some(glib::VariantTy::INT32))
            .activate(move |_, _, parameter| {
                let index = parameter.and_then(|value| value.get::<i32>());
                if let (Some(window), Some(index)) = (weak.upgrade(), index) {
                    window.notebook.set_current_page(u32::try_from(index).ok());
                }
            })
            .build();
        self.window.add_action_entries([
            self.tab_action("go-back", Tab::go_back),
            self.tab_action("go-forward", Tab::go_forward),
            self.tab_action("go-up", Tab::go_up),
            self.tab_action("reload", |tab| tab.reload()),
            self.tab_action("view-list", |tab| tab.set_view_mode(ViewMode::List)),
            self.tab_action("view-grid", |tab| tab.set_view_mode(ViewMode::Grid)),
            self.tab_action("toggle-hidden", |tab| {
                tab.set_show_hidden(!tab.show_hidden())
            }),
            self.action("go-home", |window| {
                if let Some(tab) = window.current_tab() {
                    tab.navigate(&window.runtime.home);
                }
            }),
            self.action("new-tab", |window| {
                let location = window
                    .current_tab()
                    .map_or_else(|| window.runtime.home.clone(), |tab| tab.location());
                window.add_tab(&location, Vec::new());
            }),
            self.action("close-tab", |window| {
                if let Some(tab) = window.current_tab() {
                    window.close_tab(&tab);
                }
            }),
            self.action("next-tab", |window| window.step_tab(1)),
            self.action("previous-tab", |window| window.step_tab(-1)),
            self.action("focus-location", |window| {
                window.location.grab_focus();
            }),
            self.action("close-window", |window| window.window.close()),
            self.action("toggle-sidebar", |window| {
                let sidebar = window.sidebar.widget();
                sidebar.set_visible(!sidebar.is_visible());
            }),
            select_tab,
        ]);
    }

    fn connect_signals(self: &Rc<Self>) {
        self.location.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| window.open_typed_location(&entry.text())
        ));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key != gdk::Key::Escape {
                    return glib::Propagation::Proceed;
                }
                window.shown_location.replace(None);
                window.refresh();
                if let Some(tab) = window.current_tab() {
                    tab.request_focus();
                }
                glib::Propagation::Stop
            }
        ));
        self.location.add_controller(keys);
        self.notebook.connect_switch_page(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, page, _| {
                if let Some(tab) = window.tab_for(page) {
                    window.show_state_of(&tab);
                    tab.request_focus();
                }
            }
        ));
    }

    fn tab_for(&self, page: &gtk::Widget) -> Option<Rc<Tab>> {
        self.pages
            .borrow()
            .iter()
            .find(|candidate| candidate.tab.widget().upcast_ref::<gtk::Widget>() == page)
            .map(|candidate| Rc::clone(&candidate.tab))
    }

    pub fn current_tab(&self) -> Option<Rc<Tab>> {
        let page = self.notebook.nth_page(self.notebook.current_page())?;
        self.tab_for(&page)
    }

    fn step_tab(&self, step: i32) {
        let count = i32::try_from(self.notebook.n_pages()).unwrap_or(0);
        let current = self
            .notebook
            .current_page()
            .and_then(|page| i32::try_from(page).ok());
        if let (Some(current), true) = (current, count > 0) {
            let next = (current + step).rem_euclid(count);
            self.notebook.set_current_page(u32::try_from(next).ok());
        }
    }

    fn tab_label(self: &Rc<Self>, tab: &Rc<Tab>) -> (gtk::Box, gtk::Label, gtk::Button) {
        let title = gtk::Label::new(Some(&tab.title()));
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_width_chars(12);
        title.set_hexpand(true);
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.set_has_frame(false);
        close.set_focus_on_click(false);
        close.set_tooltip_text(Some(tr("Close tab")));
        let weak_tab = Rc::downgrade(tab);
        close.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                if let Some(tab) = weak_tab.upgrade() {
                    window.close_tab(&tab);
                }
            }
        ));
        let label = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        label.append(&title);
        label.append(&close);
        (label, title, close)
    }

    pub fn add_tab(self: &Rc<Self>, location: &gio::File, selection: Vec<OsString>) -> Rc<Tab> {
        let (view_mode, spec, show_hidden) = match self.current_tab() {
            Some(current) => (
                current.view_mode(),
                current.sort_spec(),
                current.show_hidden(),
            ),
            None => {
                let config = self.runtime.config();
                (
                    config.view.default,
                    config.sort_spec(),
                    config.view.show_hidden,
                )
            }
        };
        let tab = Tab::new(&self.runtime, location, view_mode, spec, show_hidden);
        if !selection.is_empty() {
            tab.replace_location(location, selection);
        }
        tab.connect_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.refresh()
        ));
        let (label, title, close) = self.tab_label(&tab);
        self.pages.borrow_mut().push(Page {
            tab: Rc::clone(&tab),
            title,
            close,
        });
        let page = self
            .notebook
            .append_page(tab.widget(), None::<&gtk::Widget>);
        self.notebook.set_tab_label(tab.widget(), Some(&label));
        self.notebook.set_tab_reorderable(tab.widget(), true);
        self.notebook.set_show_tabs(self.notebook.n_pages() > 1);
        self.notebook.set_current_page(Some(page));
        self.refresh();
        tab
    }

    fn close_tab(&self, tab: &Rc<Tab>) {
        let removed = {
            let mut pages = self.pages.borrow_mut();
            pages
                .iter()
                .position(|page| Rc::ptr_eq(&page.tab, tab))
                .map(|position| pages.remove(position))
        };
        let Some(page) = removed else {
            return;
        };
        self.notebook
            .remove_page(self.notebook.page_num(page.tab.widget()));
        drop(page);
        self.runtime.folders.trim();
        if self.notebook.n_pages() == 0 {
            self.window.close();
            return;
        }
        self.notebook.set_show_tabs(self.notebook.n_pages() > 1);
        self.refresh();
    }

    fn open_typed_location(&self, text: &str) {
        let Some(tab) = self.current_tab() else {
            return;
        };
        let home = self.runtime.home.path().unwrap_or_default();
        if let Some(location) = parse_location(text, &home, Some(&tab.location())) {
            tab.navigate(&location);
            tab.request_focus();
        }
    }

    pub fn locations(&self) -> Vec<String> {
        self.pages
            .borrow()
            .iter()
            .map(|page| page.tab.location().uri().to_string())
            .collect()
    }

    pub fn show_locations(self: &Rc<Self>, locations: Vec<(gio::File, Vec<OsString>)>) {
        let mut locations = locations.into_iter();
        if let (Some((location, selection)), Some(tab)) = (locations.next(), self.current_tab()) {
            tab.replace_location(&location, selection);
        }
        let first_page = self.notebook.current_page();
        for (location, selection) in locations {
            self.add_tab(&location, selection);
        }
        self.notebook.set_current_page(first_page);
        self.refresh();
    }

    pub fn apply_config(&self, previous: &Config, current: &Config) {
        if previous.sidebar.show != current.sidebar.show {
            self.sidebar.widget().set_visible(current.sidebar.show);
        }
        if previous.sidebar.width != current.sidebar.width {
            self.paned.set_position(current.sidebar.width);
        }
        if previous.sidebar.hidden != current.sidebar.hidden {
            self.sidebar.apply(&current.sidebar);
        }
        let tabs: Vec<Rc<Tab>> = self
            .pages
            .borrow()
            .iter()
            .map(|page| Rc::clone(&page.tab))
            .collect();
        for tab in tabs {
            tab.apply_config(previous, current);
        }
        if previous.language != current.language {
            self.retranslate();
        }
    }

    fn retranslate(&self) {
        for (button, tooltip) in &self.tooltips {
            button.set_tooltip_text(Some(tr(tooltip)));
        }
        for page in self.pages.borrow().iter() {
            page.close.set_tooltip_text(Some(tr("Close tab")));
            page.tab.retranslate();
        }
        self.sidebar.retranslate();
        self.refresh();
    }

    pub fn present(&self, startup_id: Option<&str>) {
        if let Some(startup_id) = startup_id.filter(|id| !id.is_empty()) {
            self.window.set_startup_id(startup_id);
        }
        self.window.present();
        timing::mark_after_next_paint(&self.window, "window-first-frame".to_string());
        if let Some(tab) = self.current_tab() {
            tab.request_focus();
        }
    }

    fn open_in(self: &Rc<Self>, location: &gio::File, new_tab: bool) {
        match self.current_tab().filter(|_| !new_tab) {
            Some(tab) => {
                tab.navigate(location);
                tab.request_focus();
            }
            None => {
                let tab = self.add_tab(location, Vec::new());
                tab.request_focus();
            }
        }
    }

    fn report(&self, what: &str, target: &str, error: &glib::Error, timed_out: bool) {
        let waited = noop("no answer after {seconds} s");
        let seconds = MOUNT_TIMEOUT.as_secs();
        let (logged, shown) = if timed_out {
            (
                fill(waited, &[("seconds", &seconds)]),
                fill(tr(waited), &[("seconds", &seconds)]),
            )
        } else if error.matches(gio::IOErrorEnum::FailedHandled)
            || error.matches(gio::IOErrorEnum::Cancelled)
        {
            return;
        } else {
            (error.message().to_string(), error.message().to_string())
        };
        let values: [(&str, &dyn std::fmt::Display); 2] = [("name", &target), ("address", &target)];
        crate::diagnostics::log::warn(
            "mount",
            &fill(what, &values),
            &[("window", &self.id), ("reason", &logged)],
        );
        self.status
            .set_text(&format!("{}: {shown}", fill(tr(what), &values)));
    }

    fn open_place(self: &Rc<Self>, target: Target, new_tab: bool) {
        let volume = match target {
            Target::File(file) => return self.open_in(&file, new_tab),
            Target::Volume(volume) => volume,
        };
        if let Some(mount) = volume.get_mount() {
            return self.open_in(&mount.root(), new_tab);
        }
        let attempt = Attempt::start(&self.window, MOUNT_TIMEOUT);
        let (operation, cancellable) = (attempt.operation.clone(), attempt.cancellable.clone());
        let weak = Rc::downgrade(self);
        let mounted = volume.clone();
        volume.mount(
            gio::MountMountFlags::NONE,
            Some(&operation),
            Some(&cancellable),
            move |result| {
                let timed_out = attempt.finish();
                let Some(window) = weak.upgrade() else {
                    return;
                };
                match result {
                    Ok(()) => {
                        if let Some(mount) = mounted.get_mount() {
                            window.open_in(&mount.root(), new_tab);
                        }
                    }
                    Err(error) => window.report(
                        noop("Could not mount {name}"),
                        &mounted.name(),
                        &error,
                        timed_out,
                    ),
                }
            },
        );
    }

    fn connect_to_server(self: &Rc<Self>, address: &str) {
        let Some(location) = parse_location(address, &glib::home_dir(), None) else {
            return;
        };
        let attempt = Attempt::start(&self.window, MOUNT_TIMEOUT);
        let (operation, cancellable) = (attempt.operation.clone(), attempt.cancellable.clone());
        let weak = Rc::downgrade(self);
        let target = location.clone();
        let address = address.to_string();
        location.mount_enclosing_volume(
            gio::MountMountFlags::NONE,
            Some(&operation),
            Some(&cancellable),
            move |result| {
                let timed_out = attempt.finish();
                let Some(window) = weak.upgrade() else {
                    return;
                };
                match result {
                    Err(error) if !error.matches(gio::IOErrorEnum::AlreadyMounted) => window
                        .report(
                            noop("Could not connect to {address}"),
                            &address,
                            &error,
                            timed_out,
                        ),
                    _ => window.open_in(&target, false),
                }
            },
        );
    }

    fn set_action_enabled(&self, name: &str, enabled: bool) {
        if let Some(action) = self
            .window
            .lookup_action(name)
            .and_downcast::<gio::SimpleAction>()
        {
            action.set_enabled(enabled);
        }
    }

    fn refresh(&self) {
        for page in self.pages.borrow().iter() {
            page.title.set_text(&page.tab.title());
        }
        if let Some(tab) = self.current_tab() {
            self.show_state_of(&tab);
        }
    }

    fn show_state_of(&self, tab: &Tab) {
        let location = tab.location();
        let already_shown = self
            .shown_location
            .borrow()
            .as_ref()
            .is_some_and(|shown| shown.equal(&location));
        if !already_shown {
            self.location.set_text(&display_location(&location));
            self.sidebar.show_location(&location);
            self.window
                .set_title(Some(&format!("{} — Raf", tab.title())));
            self.shown_location.replace(Some(location));
        }
        self.status.set_text(&tab.status_text());
        let loading = tab.is_loading();
        self.spinner.set_visible(loading);
        self.spinner.set_spinning(loading);
        self.set_action_enabled("go-back", tab.can_go_back());
        self.set_action_enabled("go-forward", tab.can_go_forward());
        self.set_action_enabled("go-up", tab.can_go_up());
    }
}
