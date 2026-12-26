use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ContentType {
    pub name: Box<str>,
    pub description: Box<str>,
    pub icon_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    file_name: OsString,
    folded_name: Option<Box<str>>,
    kind: EntryKind,
    hidden: bool,
    size: u64,
    modified: i64,
    content_type: Arc<ContentType>,
}

impl Entry {
    pub fn new(
        file_name: OsString,
        kind: EntryKind,
        hidden: bool,
        size: u64,
        modified: i64,
        content_type: Arc<ContentType>,
    ) -> Self {
        let folded = file_name.to_string_lossy().to_lowercase();
        let folded_name =
            (file_name.to_str() != Some(folded.as_str())).then(|| folded.into_boxed_str());
        Self {
            file_name,
            folded_name,
            kind,
            hidden,
            size,
            modified,
            content_type,
        }
    }

    pub fn file_name(&self) -> &OsStr {
        &self.file_name
    }

    pub fn display_name(&self) -> Cow<'_, str> {
        self.file_name.to_string_lossy()
    }

    pub fn sort_key(&self) -> &str {
        match &self.folded_name {
            Some(folded) => folded,
            None => self.file_name.to_str().unwrap_or_default(),
        }
    }

    pub fn is_directory(&self) -> bool {
        self.kind == EntryKind::Directory
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn modified(&self) -> i64 {
        self.modified
    }

    pub fn content_type(&self) -> &Arc<ContentType> {
        &self.content_type
    }
}

#[cfg(test)]
pub fn sample_content_type(name: &str) -> Arc<ContentType> {
    Arc::new(ContentType {
        name: name.into(),
        description: name.into(),
        icon_names: Vec::new(),
    })
}

#[cfg(test)]
pub fn sample(name: &str, kind: EntryKind, size: u64, modified: i64) -> Entry {
    Entry::new(
        OsString::from(name),
        kind,
        name.starts_with('.'),
        size,
        modified,
        sample_content_type("application/octet-stream"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn sort_key_is_the_lowercased_display_name() {
        let entry = sample("ReadMe.TXT", EntryKind::File, 0, 0);
        assert_eq!(entry.sort_key(), "readme.txt");
        assert_eq!(entry.display_name(), "ReadMe.TXT");
    }

    #[test]
    fn lowercase_names_need_no_separate_sort_key() {
        let entry = sample("notes.txt", EntryKind::File, 0, 0);
        assert_eq!(entry.folded_name, None);
        assert_eq!(entry.sort_key(), "notes.txt");
    }

    #[test]
    fn invalid_utf8_names_stay_intact() {
        let raw = OsString::from_vec(vec![b'a', 0xff, b'b']);
        let entry = Entry::new(
            raw.clone(),
            EntryKind::File,
            false,
            0,
            0,
            sample_content_type("x"),
        );
        assert_eq!(entry.file_name(), raw.as_os_str());
        assert_eq!(entry.display_name(), "a\u{fffd}b");
        assert_eq!(entry.sort_key(), "a\u{fffd}b");
    }
}
