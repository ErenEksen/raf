use gtk::gio;
use gtk::prelude::*;

use crate::config::settings::Value;
use crate::config::{config_file, store};
use crate::places::{pinned_file, pinned_text};
use crate::service::runtime::Runtime;

pub fn is_pinned(runtime: &Runtime, folder: &gio::File) -> bool {
    runtime
        .config()
        .sidebar
        .pinned
        .iter()
        .any(|text| pinned_file(text, &runtime.home).equal(folder))
}

pub fn with_pinned(current: &[String], home: &gio::File, folders: &[gio::File]) -> Vec<String> {
    let mut pinned = current.to_vec();
    for folder in folders {
        let present = pinned
            .iter()
            .any(|text| pinned_file(text, home).equal(folder));
        if !present {
            pinned.push(pinned_text(folder, home));
        }
    }
    pinned
}

pub fn without_pinned(current: &[String], home: &gio::File, folders: &[gio::File]) -> Vec<String> {
    current
        .iter()
        .filter(|text| {
            let file = pinned_file(text, home);
            !folders.iter().any(|folder| folder.equal(&file))
        })
        .cloned()
        .collect()
}

pub fn write(pinned: Vec<String>) -> Result<(), String> {
    store::set(
        &config_file(),
        "sidebar.pinned",
        &Value::List(pinned).shown(),
    )
    .map(|_| ())
}

pub fn pin(runtime: &Runtime, folders: &[gio::File]) -> Result<(), String> {
    let config = runtime.config();
    write(with_pinned(&config.sidebar.pinned, &runtime.home, folders))
}

pub fn unpin(runtime: &Runtime, folders: &[gio::File]) -> Result<(), String> {
    let config = runtime.config();
    write(without_pinned(
        &config.sidebar.pinned,
        &runtime.home,
        folders,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinning_adds_once_and_unpinning_removes() {
        let home = gio::File::for_path("/home/u");
        let projects = gio::File::for_path("/home/u/Projects");
        let srv = gio::File::for_path("/srv");
        let current = vec!["~/Projects".to_string()];
        assert_eq!(
            with_pinned(&current, &home, &[projects.clone(), srv.clone()]),
            ["~/Projects", "/srv"]
        );
        assert_eq!(
            without_pinned(&current, &home, &[projects]),
            Vec::<String>::new()
        );
        assert_eq!(without_pinned(&current, &home, &[srv]), ["~/Projects"]);
    }
}
