use std::cell::{OnceCell, RefCell};
use std::ffi::OsString;
use std::ops::ControlFlow;
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::config::{self, Config};
use crate::file_manager1;
use crate::folders::FolderCache;
use crate::launcher;
use crate::runtime::Runtime;
use crate::timing;
use crate::window::Window;

pub const APPLICATION_ID: &str = "dev.erencan.Raf";
const SPARE_WINDOW_DELAY: Duration = Duration::from_millis(300);
const ACCELERATORS: &[(&str, &[&str])] = &[
    ("app.new-window", &["<Control>n"]),
    ("win.new-tab", &["<Control>t"]),
    ("win.close-tab", &["<Control>w"]),
    ("win.close-window", &["<Control>q"]),
    ("win.next-tab", &["<Control>Tab", "<Control>Page_Down"]),
    (
        "win.previous-tab",
        &["<Control><Shift>Tab", "<Control>Page_Up"],
    ),
    ("win.go-back", &["<Alt>Left"]),
    ("win.go-forward", &["<Alt>Right"]),
    ("win.go-up", &["<Alt>Up"]),
    ("win.go-home", &["<Alt>Home"]),
    ("win.reload", &["F5", "<Control>r"]),
    ("win.focus-location", &["<Control>l"]),
    ("win.toggle-hidden", &["<Control>h"]),
    ("win.view-list", &["<Control>1"]),
    ("win.view-grid", &["<Control>2"]),
    ("win.select-tab(0)", &["<Alt>1"]),
    ("win.select-tab(1)", &["<Alt>2"]),
    ("win.select-tab(2)", &["<Alt>3"]),
    ("win.select-tab(3)", &["<Alt>4"]),
    ("win.select-tab(4)", &["<Alt>5"]),
    ("win.select-tab(5)", &["<Alt>6"]),
    ("win.select-tab(6)", &["<Alt>7"]),
    ("win.select-tab(7)", &["<Alt>8"]),
    ("win.select-tab(8)", &["<Alt>9"]),
];

type Locations = Vec<(gio::File, Vec<OsString>)>;

struct Service {
    application: gtk::Application,
    runtime: Rc<Runtime>,
    windows: RefCell<Vec<Rc<Window>>>,
    spare: RefCell<Option<Rc<Window>>>,
}

fn load_styles() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let defaults = gtk::CssProvider::new();
    defaults.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &display,
        &defaults,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    if let Ok(user_styles) = std::fs::read_to_string(config::user_stylesheet()) {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&user_styles);
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

impl Service {
    fn start(application: &gtk::Application) -> Rc<Self> {
        timing::mark("service-startup");
        let config = Config::load();
        load_styles();

        let (sender, messages) = async_channel::unbounded();
        let runtime = Rc::new(Runtime {
            folders: FolderCache::new(config.cache.max_folders, config.cache.max_entries, sender),
            home: gio::File::for_path(glib::home_dir()),
            config,
        });
        let pump = Rc::clone(&runtime);
        glib::spawn_future_local(async move {
            while let Ok(message) = messages.recv().await {
                pump.folders.handle(message);
            }
        });

        let service = Rc::new(Self {
            application: application.clone(),
            runtime,
            windows: RefCell::default(),
            spare: RefCell::default(),
        });
        service.install_actions();
        service.export_file_manager();
        std::mem::forget(application.hold());
        service.prepare_spare_window(Duration::ZERO);
        service
    }

    fn install_actions(self: &Rc<Self>) {
        let new_window = gio::ActionEntry::builder("new-window")
            .activate(glib::clone!(
                #[weak(rename_to = service)]
                self,
                move |_: &gtk::Application, _, _| service.show(Vec::new(), None)
            ))
            .build();
        let quit = gio::ActionEntry::builder("quit")
            .activate(|application: &gtk::Application, _, _| application.quit())
            .build();
        self.application.add_action_entries([new_window, quit]);
        for (action, accelerators) in ACCELERATORS {
            self.application.set_accels_for_action(action, accelerators);
        }
    }

    fn export_file_manager(self: &Rc<Self>) {
        let Some(connection) = self.application.dbus_connection() else {
            return;
        };
        let exported = file_manager1::export(
            &connection,
            glib::clone!(
                #[weak(rename_to = service)]
                self,
                move |call| {
                    let locations = call
                        .requests
                        .into_iter()
                        .map(|request| (request.folder, request.items))
                        .collect();
                    service.show(locations, Some(&call.startup_id));
                }
            ),
        );
        if let Err(error) = exported {
            eprintln!("raf: org.freedesktop.FileManager1 is unavailable: {error}");
        }
    }

    fn build_window(self: &Rc<Self>) -> Rc<Window> {
        let window = Window::new(&self.application, &self.runtime);
        let closing = Rc::downgrade(&window);
        window.widget().connect_close_request(glib::clone!(
            #[weak(rename_to = service)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                service.windows.borrow_mut().retain(|open| {
                    closing
                        .upgrade()
                        .is_some_and(|closing| !Rc::ptr_eq(open, &closing))
                });
                service.runtime.folders.trim();
                glib::Propagation::Proceed
            }
        ));
        window
    }

    fn prepare_spare_window(self: &Rc<Self>, delay: Duration) {
        glib::timeout_add_local_once(
            delay,
            glib::clone!(
                #[weak(rename_to = service)]
                self,
                move || {
                    if service.spare.borrow().is_none() {
                        let window = service.build_window();
                        WidgetExt::realize(window.widget());
                        service.spare.replace(Some(window));
                    }
                }
            ),
        );
    }

    fn show(self: &Rc<Self>, locations: Locations, startup_id: Option<&str>) {
        let spare = self.spare.take();
        let window = spare.unwrap_or_else(|| self.build_window());
        window.show_locations(locations);
        window.present(startup_id);
        self.windows.borrow_mut().push(window);
        self.prepare_spare_window(SPARE_WINDOW_DELAY);
    }
}

fn handle_local_options(
    _: &gtk::Application,
    options: &glib::VariantDict,
) -> ControlFlow<glib::ExitCode> {
    if options.contains("version") {
        println!("raf {}", env!("CARGO_PKG_VERSION"));
        return ControlFlow::Break(glib::ExitCode::SUCCESS);
    }
    if options.contains("quit") {
        launcher::stop_running_service(APPLICATION_ID);
        return ControlFlow::Break(glib::ExitCode::SUCCESS);
    }
    ControlFlow::Continue(())
}

pub fn run() -> glib::ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    if launcher::show_in_running_service(APPLICATION_ID, &arguments) {
        return glib::ExitCode::SUCCESS;
    }
    let application = gtk::Application::builder()
        .application_id(APPLICATION_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    application.add_main_option(
        "version",
        glib::Char::from(b'v'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Print the version and exit",
        None,
    );
    application.add_main_option(
        "quit",
        glib::Char::from(b'q'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Stop the running service",
        None,
    );
    application.connect_handle_local_options(handle_local_options);

    let service: Rc<OnceCell<Rc<Service>>> = Rc::default();
    application.connect_startup(glib::clone!(
        #[strong]
        service,
        move |application| {
            let _ = service.set(Service::start(application));
        }
    ));
    application.connect_activate(glib::clone!(
        #[strong]
        service,
        move |_| {
            if let Some(service) = service.get() {
                service.show(Vec::new(), None);
            }
        }
    ));
    application.connect_open(move |_, files, _| {
        if let Some(service) = service.get() {
            let locations = files
                .iter()
                .map(|file| (file.clone(), Vec::new()))
                .collect();
            service.show(locations, None);
        }
    });
    application.run()
}
