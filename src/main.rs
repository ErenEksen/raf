mod app;
mod batching;
mod cache;
mod census;
mod cli;
mod config;
mod entry;
mod entry_list;
mod entry_object;
mod file_manager1;
mod folders;
mod icons;
mod keys;
mod launcher;
mod listing;
mod location;
mod messages;
mod monitor;
mod mounting;
mod places;
mod reload;
mod renderer;
mod runtime;
mod sidebar;
mod sorting;
mod styles;
mod tab;
mod theme;
mod timing;
mod typeahead;
mod views;
mod window;
mod workers;

use std::ffi::OsString;

use gtk::glib;

fn main() -> glib::ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    if arguments.first().is_some_and(|word| word == "config") {
        return glib::ExitCode::from(cli::run(&arguments[1..]));
    }
    app::run(&arguments)
}
