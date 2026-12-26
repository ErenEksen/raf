use gtk::gio;

use crate::config::Config;
use crate::folders::FolderCache;

pub struct Runtime {
    pub config: Config,
    pub folders: FolderCache,
    pub home: gio::File,
}
