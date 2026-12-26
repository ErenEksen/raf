use std::path::PathBuf;

use serde::Deserialize;

use crate::sorting::{SortKey, SortOrder, SortSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ViewConfig {
    pub default: ViewMode,
    pub show_hidden: bool,
    pub folders_first: bool,
    pub list_icon_size: i32,
    pub grid_icon_size: i32,
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            default: ViewMode::List,
            show_hidden: false,
            folders_first: true,
            list_icon_size: 16,
            grid_icon_size: 48,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct SortConfig {
    pub by: SortKey,
    pub order: SortOrder,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CacheConfig {
    pub max_folders: usize,
    pub max_entries: usize,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            max_folders: 24,
            max_entries: 120_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub width: i32,
    pub height: i32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 960,
            height: 640,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub view: ViewConfig,
    pub sort: SortConfig,
    pub cache: CacheConfig,
    pub window: WindowConfig,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn load() -> Self {
        let path = config_directory().join("config.toml");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse(&text).unwrap_or_else(|error| {
            eprintln!("raf: ignoring {}: {error}", path.display());
            Self::default()
        })
    }

    pub fn sort_spec(&self) -> SortSpec {
        SortSpec {
            key: self.sort.by,
            order: self.sort.order,
            folders_first: self.view.folders_first,
        }
    }
}

pub fn config_directory() -> PathBuf {
    gtk::glib::user_config_dir().join("raf")
}

pub fn user_stylesheet() -> PathBuf {
    config_directory().join("style.css")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let config = Config::parse("").unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(config.view.default, ViewMode::List);
        assert!(!config.view.show_hidden);
        assert_eq!(config.sort_spec(), SortSpec::default());
    }

    #[test]
    fn every_key_is_read() {
        let config = Config::parse(
            r#"
            [view]
            default = "grid"
            show_hidden = true
            folders_first = false
            list_icon_size = 24
            grid_icon_size = 64

            [sort]
            by = "modified"
            order = "descending"

            [cache]
            max_folders = 4
            max_entries = 1000

            [window]
            width = 1200
            height = 800
            "#,
        )
        .unwrap();
        assert_eq!(config.view.default, ViewMode::Grid);
        assert!(config.view.show_hidden);
        assert_eq!(config.view.list_icon_size, 24);
        assert_eq!(config.view.grid_icon_size, 64);
        assert_eq!(
            config.sort_spec(),
            SortSpec {
                key: SortKey::Modified,
                order: SortOrder::Descending,
                folders_first: false,
            }
        );
        assert_eq!(config.cache.max_folders, 4);
        assert_eq!(config.cache.max_entries, 1000);
        assert_eq!((config.window.width, config.window.height), (1200, 800));
    }

    #[test]
    fn partial_tables_keep_other_defaults() {
        let config = Config::parse("[sort]\nby = \"size\"\n").unwrap();
        assert_eq!(config.sort.by, SortKey::Size);
        assert_eq!(config.sort.order, SortOrder::Ascending);
        assert_eq!(config.view, ViewConfig::default());
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let config = Config::parse("[view]\nfuture_option = 1\n[later]\nx = 2\n").unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn invalid_values_are_errors() {
        assert!(Config::parse("[view]\ndefault = \"tree\"\n").is_err());
        assert!(Config::parse("[sort]\nby = 3\n").is_err());
        assert!(Config::parse("[view\n").is_err());
    }
}
