use std::collections::HashMap;
use std::ffi::OsString;
use std::thread;

use async_channel::{Receiver, Sender};
use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib;

use crate::folder::listing::{directory_stamp, query_entry};
use crate::folder::messages::{FolderId, FolderMessage};

enum Command {
    Watch(FolderId, gio::File),
    Unwatch(FolderId),
}

#[derive(Debug)]
pub enum Change {
    Refresh(gio::File),
    Forget(OsString),
    Vanished,
}

fn file_name(file: &gio::File) -> Option<OsString> {
    file.basename().map(|name| name.into_os_string())
}

pub fn changes_for_event(
    directory: &gio::File,
    file: &gio::File,
    other_file: Option<&gio::File>,
    event: gio::FileMonitorEvent,
) -> Vec<Change> {
    use gio::FileMonitorEvent as Event;
    let is_directory_itself = file.equal(directory);
    match event {
        Event::Unmounted => vec![Change::Vanished],
        Event::Deleted | Event::MovedOut if is_directory_itself => vec![Change::Vanished],
        Event::Deleted | Event::MovedOut => {
            file_name(file).map(Change::Forget).into_iter().collect()
        }
        Event::Created
        | Event::MovedIn
        | Event::Changed
        | Event::ChangesDoneHint
        | Event::AttributeChanged
            if !is_directory_itself =>
        {
            vec![Change::Refresh(file.clone())]
        }
        Event::Renamed => file_name(file)
            .map(Change::Forget)
            .into_iter()
            .chain(other_file.cloned().map(Change::Refresh))
            .collect(),
        _ => Vec::new(),
    }
}

fn message_for_change(folder: FolderId, directory: &gio::File, change: Change) -> FolderMessage {
    match change {
        Change::Vanished => FolderMessage::Vanished { folder },
        Change::Forget(file_name) => FolderMessage::Removed {
            folder,
            file_name,
            stamp: directory_stamp(directory),
        },
        Change::Refresh(file) => match (query_entry(&file), file_name(&file)) {
            (Ok(entry), _) => FolderMessage::Upserted {
                folder,
                entry,
                stamp: directory_stamp(directory),
            },
            (Err(_), Some(file_name)) => FolderMessage::Removed {
                folder,
                file_name,
                stamp: directory_stamp(directory),
            },
            (Err(_), None) => FolderMessage::Vanished { folder },
        },
    }
}

fn start_monitor(
    folder: FolderId,
    directory: gio::File,
    messages: Sender<FolderMessage>,
) -> Option<gio::FileMonitor> {
    let monitor = directory
        .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        .ok()?;
    monitor.connect_changed(move |_, file, other_file, event| {
        for change in changes_for_event(&directory, file, other_file, event) {
            let _ = messages.try_send(message_for_change(folder, &directory, change));
        }
    });
    Some(monitor)
}

async fn serve(commands: Receiver<Command>, messages: Sender<FolderMessage>) {
    let mut monitors: HashMap<FolderId, gio::FileMonitor> = HashMap::new();
    while let Ok(command) = commands.recv().await {
        match command {
            Command::Watch(folder, directory) => {
                if let Some(monitor) = start_monitor(folder, directory, messages.clone()) {
                    monitors.insert(folder, monitor);
                }
            }
            Command::Unwatch(folder) => {
                if let Some(monitor) = monitors.remove(&folder) {
                    monitor.cancel();
                }
            }
        }
    }
}

pub struct MonitorService {
    commands: Sender<Command>,
}

impl MonitorService {
    pub fn start(messages: Sender<FolderMessage>) -> Self {
        let (commands, received_commands) = async_channel::unbounded();
        let spawned = thread::Builder::new()
            .name("raf-monitor".into())
            .spawn(move || {
                let context = glib::MainContext::new();
                let main_loop = glib::MainLoop::new(Some(&context), false);
                let finished = main_loop.clone();
                let served = context.with_thread_default(|| {
                    context.spawn_local(async move {
                        serve(received_commands, messages).await;
                        finished.quit();
                    });
                    main_loop.run();
                });
                if served.is_err() {
                    crate::diagnostics::log::error(
                        "monitor",
                        "folder monitoring is unavailable",
                        &[],
                    );
                }
            });
        if let Err(error) = spawned {
            crate::diagnostics::log::error(
                "monitor",
                "folder monitoring is unavailable",
                &[("reason", &error)],
            );
        }
        Self { commands }
    }

    pub fn watch(&self, folder: FolderId, directory: &gio::File) {
        let _ = self
            .commands
            .try_send(Command::Watch(folder, directory.clone()));
    }

    pub fn unwatch(&self, folder: FolderId) {
        let _ = self.commands.try_send(Command::Unwatch(folder));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gio::FileMonitorEvent as Event;
    use std::fs;
    use std::time::{Duration, Instant};

    fn directory() -> gio::File {
        gio::File::for_path("/srv/data")
    }

    fn describe(changes: Vec<Change>) -> Vec<String> {
        changes
            .into_iter()
            .map(|change| match change {
                Change::Refresh(file) => format!("refresh {}", file.path().unwrap().display()),
                Change::Forget(name) => format!("forget {}", name.to_string_lossy()),
                Change::Vanished => "vanished".to_string(),
            })
            .collect()
    }

    fn event_on(name: &str, event: Event) -> Vec<String> {
        describe(changes_for_event(
            &directory(),
            &directory().child(name),
            None,
            event,
        ))
    }

    #[test]
    fn creations_and_changes_refresh_the_entry() {
        for event in [
            Event::Created,
            Event::MovedIn,
            Event::Changed,
            Event::ChangesDoneHint,
            Event::AttributeChanged,
        ] {
            assert_eq!(event_on("a.txt", event), ["refresh /srv/data/a.txt"]);
        }
    }

    #[test]
    fn deletions_forget_the_entry() {
        assert_eq!(event_on("a.txt", Event::Deleted), ["forget a.txt"]);
        assert_eq!(event_on("a.txt", Event::MovedOut), ["forget a.txt"]);
    }

    #[test]
    fn rename_forgets_the_old_name_and_refreshes_the_new_one() {
        let changes = changes_for_event(
            &directory(),
            &directory().child("old"),
            Some(&directory().child("new")),
            Event::Renamed,
        );
        assert_eq!(describe(changes), ["forget old", "refresh /srv/data/new"]);
    }

    #[test]
    fn events_on_the_folder_itself() {
        let on_folder =
            |event| describe(changes_for_event(&directory(), &directory(), None, event));
        assert_eq!(on_folder(Event::Deleted), ["vanished"]);
        assert_eq!(on_folder(Event::Unmounted), ["vanished"]);
        assert!(on_folder(Event::AttributeChanged).is_empty());
        assert!(on_folder(Event::PreUnmount).is_empty());
    }

    fn wait_for(
        messages: &Receiver<FolderMessage>,
        mut while_waiting: impl FnMut(),
        accept: impl Fn(&FolderMessage) -> bool,
    ) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            match messages.try_recv() {
                Ok(message) if accept(&message) => return true,
                Ok(_) => {}
                Err(_) => {
                    while_waiting();
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
        false
    }

    #[test]
    fn watched_folder_reports_new_and_deleted_files() {
        let directory = tempfile::tempdir().unwrap();
        let (sender, messages) = async_channel::unbounded();
        let service = MonitorService::start(sender);
        let folder = FolderId(7);
        service.watch(folder, &gio::File::for_path(directory.path()));

        let path = directory.path().join("fresh.txt");
        let created = wait_for(
            &messages,
            || fs::write(&path, "data").unwrap(),
            |message| {
                matches!(message, FolderMessage::Upserted { folder: id, entry, .. }
                    if *id == folder && entry.file_name() == "fresh.txt")
            },
        );
        assert!(created);

        fs::remove_file(&path).unwrap();
        let removed = wait_for(
            &messages,
            || {},
            |message| {
                matches!(message, FolderMessage::Removed { folder: id, file_name, .. }
                    if *id == folder && file_name == "fresh.txt")
            },
        );
        assert!(removed);
        service.unwatch(folder);
    }
}
