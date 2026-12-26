use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use async_channel::Sender;
use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib;

use crate::config::Config;
use crate::config::check::Diagnostic;

const CONFIG_FILE: &str = "config.toml";
const STYLE_FILE: &str = "style.css";
const QUIET_TIME_BEFORE_RELOAD: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub config: Config,
    pub diagnostics: Vec<Diagnostic>,
    pub user_styles: String,
}

pub fn snapshot(directory: &Path) -> Snapshot {
    let text = std::fs::read_to_string(directory.join(CONFIG_FILE)).unwrap_or_default();
    let (config, diagnostics) = Config::read(&text);
    Snapshot {
        config,
        diagnostics,
        user_styles: std::fs::read_to_string(directory.join(STYLE_FILE)).unwrap_or_default(),
    }
}

fn watch_files(directory: PathBuf, changes: Sender<Snapshot>) -> Vec<gio::FileMonitor> {
    let reload_is_scheduled = Rc::new(Cell::new(false));
    [CONFIG_FILE, STYLE_FILE]
        .into_iter()
        .filter_map(|name| {
            let monitor = gio::File::for_path(directory.join(name))
                .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
                .ok()?;
            let directory = directory.clone();
            let changes = changes.clone();
            let reload_is_scheduled = Rc::clone(&reload_is_scheduled);
            monitor.connect_changed(move |_, _, _, _| {
                if reload_is_scheduled.replace(true) {
                    return;
                }
                let directory = directory.clone();
                let changes = changes.clone();
                let reload_is_scheduled = Rc::clone(&reload_is_scheduled);
                glib::MainContext::ref_thread_default().spawn_local(async move {
                    glib::timeout_future(QUIET_TIME_BEFORE_RELOAD).await;
                    reload_is_scheduled.set(false);
                    let _ = changes.try_send(snapshot(&directory));
                });
            });
            Some(monitor)
        })
        .collect()
}

pub fn watch(directory: PathBuf, changes: Sender<Snapshot>) {
    let spawned = thread::Builder::new()
        .name("raf-config".into())
        .spawn(move || {
            let context = glib::MainContext::new();
            let main_loop = glib::MainLoop::new(Some(&context), false);
            let _ = context.with_thread_default(|| {
                let monitors = watch_files(directory, changes);
                main_loop.run();
                drop(monitors);
            });
        });
    if let Err(error) = spawned {
        crate::diagnostics::log::warn(
            "config",
            "the configuration will not reload on change",
            &[("reason", &error)],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ViewMode;
    use std::fs;
    use std::time::Instant;

    #[test]
    fn snapshot_of_a_missing_folder_is_the_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let found = snapshot(&directory.path().join("absent"));
        assert_eq!(found.config, Config::default());
        assert!(found.diagnostics.is_empty());
        assert!(found.user_styles.is_empty());
    }

    #[test]
    fn snapshot_reads_both_files() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            directory.path().join(CONFIG_FILE),
            "[view]\ndefault = \"grid\"\nzoom = 1\n",
        )
        .unwrap();
        fs::write(
            directory.path().join(STYLE_FILE),
            ".raf-toolbar { padding: 0; }",
        )
        .unwrap();
        let found = snapshot(directory.path());
        assert_eq!(found.config.view.default, ViewMode::Grid);
        assert_eq!(found.diagnostics.len(), 1);
        assert_eq!(found.user_styles, ".raf-toolbar { padding: 0; }");
    }

    fn next_snapshot(
        changes: &async_channel::Receiver<Snapshot>,
        mut while_waiting: impl FnMut(),
        accept: impl Fn(&Snapshot) -> bool,
    ) -> Option<Snapshot> {
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            match changes.try_recv() {
                Ok(found) if accept(&found) => return Some(found),
                Ok(_) => {}
                Err(_) => {
                    while_waiting();
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
        None
    }

    #[test]
    fn saving_either_file_sends_a_fresh_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let config_path = directory.path().join(CONFIG_FILE);
        let style_path = directory.path().join(STYLE_FILE);
        let (sender, changes) = async_channel::unbounded();
        watch(directory.path().to_path_buf(), sender);

        let grid = next_snapshot(
            &changes,
            || fs::write(&config_path, "[view]\ndefault = \"grid\"\n").unwrap(),
            |found| found.config.view.default == ViewMode::Grid,
        );
        assert!(grid.is_some());

        let replaced = directory.path().join("config.toml.new");
        let renamed = next_snapshot(
            &changes,
            || {
                fs::write(&replaced, "[view]\nshow_hidden = true\n").unwrap();
                fs::rename(&replaced, &config_path).unwrap();
            },
            |found| found.config.view.show_hidden,
        );
        assert!(renamed.is_some());

        let styled = next_snapshot(
            &changes,
            || fs::write(&style_path, "window { margin: 0; }").unwrap(),
            |found| found.user_styles == "window { margin: 0; }",
        );
        assert!(styled.is_some());
    }
}
