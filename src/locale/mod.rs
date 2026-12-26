mod plural;
mod po;

use std::fmt::Display;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const CHOICES: &[&str] = &["auto", "en", "tr"];

struct Language {
    code: &'static str,
    name: &'static str,
    source: &'static str,
}

const LANGUAGES: &[Language] = &[Language {
    code: "tr",
    name: "Türkçe",
    source: include_str!("../../po/tr.po"),
}];

static CATALOGS: LazyLock<Vec<po::Catalog>> = LazyLock::new(|| {
    LANGUAGES
        .iter()
        .map(|language| {
            po::parse(language.source)
                .and_then(|messages| po::Catalog::new(&messages))
                .unwrap_or_default()
        })
        .collect()
});

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn base(locale: &str) -> &str {
    locale.split(['.', '@']).next().unwrap_or_default()
}

fn resolve<S: AsRef<str>>(setting: &str, system: &[S]) -> Option<usize> {
    let wanted: Vec<&str> = if setting == "auto" {
        system.iter().map(AsRef::as_ref).collect()
    } else {
        vec![setting]
    };
    for locale in wanted {
        let full = base(locale);
        if full == "C" || full == "POSIX" || full.is_empty() {
            continue;
        }
        let language = full.split('_').next().unwrap_or_default();
        if language == "en" {
            return None;
        }
        let found = LANGUAGES
            .iter()
            .position(|known| known.code == full)
            .or_else(|| LANGUAGES.iter().position(|known| known.code == language));
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn set_language(setting: &str) {
    let chosen = resolve(setting, &gtk::glib::language_names());
    CURRENT.store(chosen.map_or(0, |index| index + 1), Ordering::Relaxed);
}

fn catalog() -> Option<&'static po::Catalog> {
    let current = CURRENT.load(Ordering::Relaxed);
    current.checked_sub(1).and_then(|index| CATALOGS.get(index))
}

pub fn code() -> &'static str {
    let current = CURRENT.load(Ordering::Relaxed);
    current
        .checked_sub(1)
        .and_then(|index| LANGUAGES.get(index))
        .map_or("en", |language| language.code)
}

pub fn name_of(code: &str) -> Option<&'static str> {
    if code == "en" {
        return Some("English");
    }
    LANGUAGES
        .iter()
        .find(|language| language.code == code)
        .map(|language| language.name)
}

pub const fn noop(text: &'static str) -> &'static str {
    text
}

pub fn tr(text: &str) -> &str {
    catalog()
        .and_then(|catalog| catalog.get(text))
        .unwrap_or(text)
}

pub fn tr_n<'t>(one: &'t str, many: &'t str, count: u64) -> &'t str {
    if let Some(found) = catalog().and_then(|catalog| catalog.get_plural(one, count)) {
        return found;
    }
    if count == 1 { one } else { many }
}

pub fn fill(template: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let named = after.find('}').and_then(|close| {
            let name = &after[..close];
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (close, value))
        });
        match named {
            Some((close, value)) => {
                out.push_str(&value.to_string());
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn upper_in(code: &str, text: &str) -> String {
    if matches!(code, "tr" | "az") {
        text.chars()
            .flat_map(|character| match character {
                'i' => vec!['İ'],
                other => other.to_uppercase().collect(),
            })
            .collect()
    } else {
        text.to_uppercase()
    }
}

pub fn heading(english: &str) -> String {
    match catalog().and_then(|catalog| catalog.get(english)) {
        Some(translated) => upper_in(code(), translated),
        None => english.to_uppercase(),
    }
}

#[cfg(test)]
mod tests;
