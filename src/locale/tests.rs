use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;

const MARKERS: &[&str] = &["tr(", "tr_n(", "noop(", "heading("];
const UPDATE: &str = "RAF_UPDATE_POT";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn rust_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "locale") {
                rust_files(&path, found);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

fn literal(text: &str) -> Option<(String, &str)> {
    let text = text.trim_start();
    let body = text.strip_prefix('"')?;
    let mut out = String::new();
    let mut characters = body.char_indices();
    while let Some((index, character)) = characters.next() {
        match character {
            '"' => return Some((out, &body[index + 1..])),
            '\\' => match characters.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '\'' => out.push('\''),
                '\n' => {
                    while characters
                        .clone()
                        .next()
                        .is_some_and(|(_, next)| next.is_whitespace())
                    {
                        characters.next();
                    }
                }
                other => panic!("unexpected escape \\{other} in a translatable string"),
            },
            other => out.push(other),
        }
    }
    None
}

struct Found {
    id: String,
    plural: Option<String>,
    place: String,
}

fn strings_in(text: &str, place: &str) -> Vec<Found> {
    let mut found: Vec<(usize, Found)> = Vec::new();
    for marker in MARKERS {
        let mut from = 0;
        while let Some(offset) = text[from..].find(marker) {
            let start = from + offset;
            from = start + marker.len();
            let before = text[..start].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let Some((id, rest)) = literal(&text[from..]) else {
                continue;
            };
            let plural = if *marker == "tr_n(" {
                let rest = rest.trim_start().strip_prefix(',').unwrap_or(rest);
                literal(rest).map(|(plural, _)| plural)
            } else {
                None
            };
            found.push((
                start,
                Found {
                    id,
                    plural,
                    place: place.to_string(),
                },
            ));
        }
    }
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, item)| item).collect()
}

fn template_entries() -> Vec<po::Template> {
    let mut files = Vec::new();
    rust_files(&root().join("src"), &mut files);
    let mut found = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let place = path.strip_prefix(root()).unwrap().display().to_string();
        found.extend(strings_in(&text, &place));
    }
    found.extend(
        crate::ui::preferences::registry_texts()
            .into_iter()
            .map(|id| Found {
                id,
                plural: None,
                place: "src/config/settings.rs".to_string(),
            }),
    );
    let mut entries: Vec<po::Template> = Vec::new();
    for item in found {
        match entries.iter_mut().find(|entry| entry.id == item.id) {
            Some(entry) => {
                if !entry.places.contains(&item.place) {
                    entry.places.push(item.place);
                }
                if entry.plural.is_none() {
                    entry.plural = item.plural;
                }
            }
            None => entries.push(po::Template {
                id: item.id,
                plural: item.plural,
                places: vec![item.place],
            }),
        }
    }
    entries
}

fn read_po(path: &Path) -> Vec<po::Message> {
    let text = std::fs::read_to_string(path).unwrap();
    po::parse(&text).unwrap_or_else(|problem| panic!("{}: {problem}", path.display()))
}

fn ids(messages: &[po::Message]) -> BTreeSet<String> {
    messages
        .iter()
        .filter(|message| !message.id.is_empty())
        .map(|message| message.id.clone())
        .collect()
}

fn translations() -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(root().join("po"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "po"))
        .map(|path| {
            (
                path.file_stem().unwrap().to_string_lossy().into_owned(),
                path,
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn the_template_lists_every_translatable_string() {
    let expected = po::write_template(&template_entries());
    let path = root().join("po/raf.pot");
    if std::env::var_os(UPDATE).is_some() {
        std::fs::write(&path, &expected).unwrap();
    }
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    let have = ids(&po::parse(&written).unwrap());
    let want = ids(&po::parse(&expected).unwrap());
    let missing: Vec<&String> = want.difference(&have).collect();
    let stale: Vec<&String> = have.difference(&want).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "po/raf.pot is out of date; run `{UPDATE}=1 cargo test locale` to rewrite it.\nmissing: {missing:?}\nno longer used: {stale:?}"
    );
    assert_eq!(
        written, expected,
        "po/raf.pot is out of date; run `{UPDATE}=1 cargo test locale`"
    );
}

#[test]
fn every_translation_matches_the_template() {
    let template = read_po(&root().join("po/raf.pot"));
    let known = ids(&template);
    for (code, path) in translations() {
        let messages = read_po(&path);
        let shown = path.display();
        assert_eq!(
            po::header_field(&messages, "Language"),
            Some(code.as_str()),
            "{shown}: the Language header must be {code}"
        );
        let rule = po::header_field(&messages, "Plural-Forms")
            .unwrap_or_else(|| panic!("{shown}: no Plural-Forms header"));
        let rule = plural::Rule::parse(rule).unwrap_or_else(|problem| panic!("{shown}: {problem}"));
        let stale: Vec<String> = ids(&messages).difference(&known).cloned().collect();
        assert!(
            stale.is_empty(),
            "{shown} has entries the template no longer has; remove them or run msgmerge: {stale:?}"
        );
        for message in messages.iter().filter(|message| !message.id.is_empty()) {
            let line = message.line;
            let wanted = po::placeholders(&message.id);
            let source = template.iter().find(|entry| entry.id == message.id);
            assert_eq!(
                message.plural.is_some(),
                source.is_some_and(|entry| entry.plural.is_some()),
                "{shown}:{line}: plural forms differ from the template for {:?}",
                message.id
            );
            if message.plural.is_some() {
                assert_eq!(
                    message.strings.len(),
                    rule.count,
                    "{shown}:{line}: {:?} needs {} forms",
                    message.id,
                    rule.count
                );
            }
            for text in message.strings.iter().filter(|text| !text.is_empty()) {
                assert_eq!(
                    po::placeholders(text),
                    wanted,
                    "{shown}:{line}: {text:?} must use the placeholders of {:?}",
                    message.id
                );
            }
        }
    }
}

#[test]
fn every_translation_is_built_in_and_can_be_chosen() {
    let codes: Vec<String> = translations().into_iter().map(|(code, _)| code).collect();
    let built_in: Vec<&str> = LANGUAGES.iter().map(|language| language.code).collect();
    assert_eq!(
        codes, built_in,
        "add each po file to LANGUAGES in src/locale/mod.rs"
    );
    let mut choices = vec!["auto", "en"];
    choices.extend(built_in);
    assert_eq!(CHOICES, choices.as_slice());
    for (index, language) in LANGUAGES.iter().enumerate() {
        let messages = po::parse(language.source).unwrap();
        assert!(po::Catalog::new(&messages).is_ok(), "{}", language.code);
        assert!(
            CATALOGS[index].get("Preferences").is_some(),
            "{}",
            language.code
        );
    }
}

#[test]
fn turkish_is_complete() {
    let template = ids(&read_po(&root().join("po/raf.pot")));
    let messages = read_po(&root().join("po/tr.po"));
    let catalog = po::Catalog::new(&messages).unwrap();
    let untranslated: Vec<&String> = template
        .iter()
        .filter(|id| {
            let message = messages.iter().find(|message| &&message.id == id);
            match message {
                Some(message) if message.plural.is_some() => catalog.get_plural(id, 2).is_none(),
                Some(_) => catalog.get(id).is_none(),
                None => true,
            }
        })
        .collect();
    assert!(untranslated.is_empty(), "po/tr.po misses {untranslated:?}");
}

#[test]
fn the_system_language_or_the_setting_picks_the_catalog() {
    let turkish = LANGUAGES.iter().position(|language| language.code == "tr");
    assert_eq!(
        resolve("auto", &["tr_TR.UTF-8", "tr_TR", "tr", "C"]),
        turkish
    );
    assert_eq!(resolve("auto", &["en_US.UTF-8", "tr_TR.UTF-8", "C"]), None);
    assert_eq!(resolve("auto", &["de_DE.UTF-8", "tr", "C"]), turkish);
    assert_eq!(resolve("auto", &["C"]), None);
    assert_eq!(resolve::<&str>("auto", &[]), None);
    assert_eq!(resolve("tr", &["en_US.UTF-8"]), turkish);
    assert_eq!(resolve("en", &["tr_TR.UTF-8"]), None);
    assert_eq!(resolve("auto", &["trk"]), None);
}

#[test]
fn headings_are_upper_cased_in_their_own_language() {
    assert_eq!(upper_in("en", "Devices"), "DEVICES");
    assert_eq!(upper_in("tr", "Simgeler"), "SİMGELER");
    assert_eq!(upper_in("tr", "Aygıtlar"), "AYGITLAR");
}

#[test]
fn placeholders_are_filled_by_name() {
    assert_eq!(
        fill(
            "{shown} of {count} items",
            &[("count", &12), ("shown", &"3")]
        ),
        "3 of 12 items"
    );
    assert_eq!(name_of("tr"), Some("Türkçe"));
    assert_eq!(name_of("en"), Some("English"));
    assert_eq!(name_of("xx"), None);
}

#[test]
fn the_scanner_finds_calls_and_their_strings() {
    let source = "let a = tr(\"Back\");\nlet b = tr_n(\n    \"{count} item\",\n    \"{count} items\",\n    n,\n);\nlet c = attr(\"no\");\nconst D: &str = noop(\"Quote \\\"x\\\"\");\n";
    let found = strings_in(source, "x.rs");
    let ids: Vec<&str> = found.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["Back", "{count} item", "Quote \"x\""]);
    assert_eq!(found[1].plural.as_deref(), Some("{count} items"));
}

#[test]
fn fill_never_fills_inside_what_it_inserted() {
    assert_eq!(
        fill(
            "A file named “{name}” is already in “{folder}”",
            &[("name", &"{folder}"), ("folder", &"Docs")],
        ),
        "A file named “{folder}” is already in “Docs”"
    );
    assert_eq!(
        fill("{a} {b} {missing} {", &[("a", &1), ("b", &"x")]),
        "1 x {missing} {"
    );
}

#[test]
fn deep_plural_expressions_are_refused_not_overflowed() {
    let deep = format!("{}n{}", "(".repeat(200_000), ")".repeat(200_000));
    assert!(super::plural::parse(&deep).is_err());
    assert!(super::plural::parse(&format!("{}n", "!".repeat(100_000))).is_err());
    assert!(super::plural::parse("(n != 1)").is_ok());
}
