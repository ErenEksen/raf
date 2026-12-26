mod app;
mod batching;
mod cache;
mod config;
mod entry;
mod entry_list;
mod entry_object;
mod file_manager1;
mod folders;
mod icons;
mod launcher;
mod listing;
mod location;
mod messages;
mod monitor;
mod runtime;
mod sorting;
mod tab;
mod timing;
mod typeahead;
mod views;
mod window;
mod workers;

use gtk::glib;

fn main() -> glib::ExitCode {
    app::run()
}
