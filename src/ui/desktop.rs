use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::config::palettes::Palettes;
use crate::config::system::{self, Found, Rgba};

const PLAIN_THEMES: [&str; 3] = ["", "Default", "Adwaita"];
const BUNDLED_THEMES: [&str; 6] = [
    "Default-dark",
    "Default-hc",
    "Default-hc-dark",
    "Adwaita-dark",
    "HighContrast",
    "HighContrastInverse",
];
const QUIET_TIME: Duration = Duration::from_millis(150);

pub struct Desktop {
    probe: gtk::Label,
    fresh: gtk::CssProvider,
    monitor: RefCell<Option<gio::FileMonitor>>,
}

fn gtk_folder() -> PathBuf {
    glib::user_config_dir().join("gtk-4.0")
}

fn defines_colours(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .is_ok_and(|text| text.contains("@define-color") || text.contains("@import"))
}

fn is_installed(theme: &str) -> bool {
    let mut folders = vec![
        glib::user_data_dir().join("themes"),
        glib::home_dir().join(".themes"),
    ];
    folders.extend(
        glib::system_data_dirs()
            .into_iter()
            .map(|folder| folder.join("themes")),
    );
    BUNDLED_THEMES.contains(&theme)
        || folders
            .iter()
            .any(|folder| folder.join(theme).join("gtk-4.0").is_dir())
}

fn on_gnome() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktops| {
        desktops
            .split(':')
            .any(|desktop| desktop.eq_ignore_ascii_case("gnome"))
    })
}

fn rgba(colour: gtk::gdk::RGBA) -> Rgba {
    Rgba {
        red: f64::from(colour.red()),
        green: f64::from(colour.green()),
        blue: f64::from(colour.blue()),
        alpha: f64::from(colour.alpha()),
    }
}

impl Desktop {
    pub fn new() -> Self {
        let probe = gtk::Label::new(None);
        let fresh = gtk::CssProvider::new();
        #[allow(deprecated)]
        probe
            .style_context()
            .add_provider(&fresh, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
        Self {
            probe,
            fresh,
            monitor: RefCell::default(),
        }
    }

    pub fn read(&self, settings: &gtk::Settings) -> Option<Found> {
        let user_css = gtk_folder().join("gtk.css");
        let defines = defines_colours(&user_css);
        if defines {
            self.fresh.load_from_path(&user_css);
        } else {
            self.fresh.load_from_string("");
        }
        let theme = settings.gtk_theme_name().unwrap_or_default();
        let themed = !PLAIN_THEMES.contains(&theme.as_str()) && is_installed(&theme);
        if !themed && !defines && !on_gnome() {
            return None;
        }
        #[allow(deprecated)]
        let context = self.probe.style_context();
        #[allow(deprecated)]
        let lookup = |name: &str| context.lookup_color(name).map(rgba);
        system::read(&lookup)
    }

    pub fn watch(&self, changed: impl Fn() + 'static) {
        let Some(settings) = gtk::Settings::default() else {
            return;
        };
        let scheduled = Rc::new(Cell::new(false));
        let changed = Rc::new(changed);
        let schedule = Rc::new(move |delay: Duration| {
            if scheduled.replace(true) {
                return;
            }
            let scheduled = Rc::clone(&scheduled);
            let changed = Rc::clone(&changed);
            glib::timeout_add_local_once(delay, move || {
                scheduled.set(false);
                changed();
            });
        });
        for property in [
            "gtk-theme-name",
            "gtk-interface-color-scheme",
            "gtk-application-prefer-dark-theme",
        ] {
            let schedule = Rc::clone(&schedule);
            settings.connect_notify_local(Some(property), move |_, _| schedule(Duration::ZERO));
        }
        let monitor = gio::File::for_path(gtk_folder())
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            .ok();
        if let Some(monitor) = &monitor {
            monitor.connect_changed(move |_, _, _, _| schedule(QUIET_TIME));
        }
        self.monitor.replace(monitor);
    }
}

pub fn with_desktop_colours(palettes: &Palettes) -> Palettes {
    if palettes.system().is_none() || gtk::init().is_err() {
        return palettes.clone();
    }
    let Some(settings) = gtk::Settings::default() else {
        return palettes.clone();
    };
    let desktop = Desktop::new();
    let read = |scheme: gtk::InterfaceColorScheme, dark: bool| {
        settings.set_gtk_interface_color_scheme(scheme);
        let (light, dark_colours) = system::variants(desktop.read(&settings).as_ref());
        if dark { dark_colours } else { light }
    };
    let light = read(gtk::InterfaceColorScheme::Light, false);
    let dark = read(gtk::InterfaceColorScheme::Dark, true);
    palettes.with_system(light, dark)
}
