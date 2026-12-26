use std::collections::HashMap;
#[cfg(test)]
use std::fmt::Write;

use super::plural::Rule;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub context: Option<String>,
    pub id: String,
    pub plural: Option<String>,
    pub strings: Vec<String>,
    pub fuzzy: bool,
    pub line: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Context,
    Id,
    Plural,
    String(usize),
}

fn unescape(quoted: &str, line: usize) -> Result<String, String> {
    let inner = quoted
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| format!("line {line}: expected a quoted string"))?;
    let mut out = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            other => {
                return Err(format!(
                    "line {line}: unknown escape \\{}",
                    other.map(String::from).unwrap_or_default()
                ));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

struct Reader {
    messages: Vec<Message>,
    current: Message,
    field: Option<Field>,
    started: bool,
    fuzzy: bool,
}

impl Reader {
    fn finish(&mut self) {
        if self.started {
            let mut message = std::mem::take(&mut self.current);
            message.fuzzy = self.fuzzy;
            self.messages.push(message);
        }
        self.started = false;
        self.fuzzy = false;
        self.field = None;
    }

    fn text_of(&mut self, field: Field) -> &mut String {
        match field {
            Field::Context => self.current.context.get_or_insert_default(),
            Field::Id => &mut self.current.id,
            Field::Plural => self.current.plural.get_or_insert_default(),
            Field::String(index) => {
                if self.current.strings.len() <= index {
                    self.current.strings.resize(index + 1, String::new());
                }
                &mut self.current.strings[index]
            }
        }
    }
}

pub fn parse(text: &str) -> Result<Vec<Message>, String> {
    let mut reader = Reader {
        messages: Vec::new(),
        current: Message::default(),
        field: None,
        started: false,
        fuzzy: false,
    };
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            reader.finish();
            continue;
        }
        if let Some(flags) = trimmed.strip_prefix("#,") {
            if reader.started
                && reader
                    .field
                    .is_some_and(|field| matches!(field, Field::String(_)))
            {
                reader.finish();
            }
            reader.fuzzy |= flags.split(',').any(|flag| flag.trim() == "fuzzy");
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('"') {
            let Some(field) = reader.field else {
                return Err(format!(
                    "line {line}: a string without msgid or msgstr before it"
                ));
            };
            let more = unescape(trimmed, line)?;
            reader.text_of(field).push_str(&more);
            continue;
        }
        let (keyword, rest) = trimmed
            .split_once(char::is_whitespace)
            .ok_or_else(|| format!("line {line}: expected a keyword and a string"))?;
        let field = match keyword {
            "msgctxt" => Field::Context,
            "msgid" => Field::Id,
            "msgid_plural" => Field::Plural,
            "msgstr" => Field::String(0),
            other => {
                let index = other
                    .strip_prefix("msgstr[")
                    .and_then(|rest| rest.strip_suffix(']'))
                    .and_then(|number| number.parse::<usize>().ok())
                    .filter(|index| *index < 16)
                    .ok_or_else(|| format!("line {line}: unknown keyword {other}"))?;
                Field::String(index)
            }
        };
        let after_string = reader
            .field
            .is_some_and(|field| matches!(field, Field::String(_)));
        if matches!(field, Field::Context | Field::Id) && after_string {
            reader.finish();
        }
        if !reader.started {
            reader.started = true;
            reader.current.line = line;
        }
        reader.field = Some(field);
        let value = unescape(rest, line)?;
        *reader.text_of(field) = value;
    }
    reader.finish();
    for message in &reader.messages {
        if message.strings.is_empty() {
            return Err(format!("line {}: msgid without msgstr", message.line));
        }
    }
    Ok(reader.messages)
}

pub fn header_field<'m>(messages: &'m [Message], name: &str) -> Option<&'m str> {
    let header = messages
        .iter()
        .find(|message| message.id.is_empty() && message.context.is_none())?;
    header.strings.first()?.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == name).then(|| value.trim())
    })
}

#[derive(Debug, Default)]
pub struct Catalog {
    rule: Rule,
    singular: HashMap<String, String>,
    plural: HashMap<String, Vec<String>>,
}

impl Catalog {
    pub fn new(messages: &[Message]) -> Result<Self, String> {
        let rule = match header_field(messages, "Plural-Forms") {
            Some(header) => Rule::parse(header)?,
            None => Rule::default(),
        };
        let mut catalog = Self {
            rule,
            ..Self::default()
        };
        for message in messages {
            if message.fuzzy || message.id.is_empty() || message.context.is_some() {
                continue;
            }
            if message.plural.is_some() {
                if message.strings.iter().all(|form| !form.is_empty()) {
                    catalog
                        .plural
                        .insert(message.id.clone(), message.strings.clone());
                }
            } else if let Some(text) = message.strings.first().filter(|text| !text.is_empty()) {
                catalog.singular.insert(message.id.clone(), text.clone());
            }
        }
        Ok(catalog)
    }

    #[cfg(test)]
    pub fn plural_count(&self) -> usize {
        self.rule.count
    }

    pub fn get(&self, id: &str) -> Option<&str> {
        self.singular.get(id).map(String::as_str)
    }

    pub fn get_plural(&self, id: &str, n: u64) -> Option<&str> {
        let forms = self.plural.get(id)?;
        forms.get(self.rule.index(n)).map(String::as_str)
    }
}

#[cfg(test)]
pub struct Template {
    pub id: String,
    pub plural: Option<String>,
    pub places: Vec<String>,
}

#[cfg(test)]
pub fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            break;
        };
        let name = &after[..end];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            found.push(name.to_string());
        }
        rest = &after[end + 1..];
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
pub fn write_template(entries: &[Template]) -> String {
    let mut out = String::from(
        "# Raf's interface strings.\n\
         # Copy this file to po/LANGUAGE.po to start a translation; see docs/TRANSLATING.md.\n\
         msgid \"\"\n\
         msgstr \"\"\n\
         \"Project-Id-Version: raf\\n\"\n\
         \"Report-Msgid-Bugs-To: https://github.com/erencanucarr/raf/issues\\n\"\n\
         \"Language: \\n\"\n\
         \"MIME-Version: 1.0\\n\"\n\
         \"Content-Type: text/plain; charset=UTF-8\\n\"\n\
         \"Content-Transfer-Encoding: 8bit\\n\"\n\
         \"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n",
    );
    for entry in entries {
        out.push('\n');
        let _ = writeln!(out, "#: {}", entry.places.join(" "));
        let has_placeholders = !placeholders(&entry.id).is_empty()
            || entry
                .plural
                .as_deref()
                .is_some_and(|plural| !placeholders(plural).is_empty());
        if has_placeholders {
            out.push_str("#, python-brace-format\n");
        }
        let _ = writeln!(out, "msgid {}", escape(&entry.id));
        match &entry.plural {
            Some(plural) => {
                let _ = writeln!(out, "msgid_plural {}", escape(plural));
                out.push_str("msgstr[0] \"\"\nmsgstr[1] \"\"\n");
            }
            None => out.push_str("msgstr \"\"\n"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"# A comment
msgid ""
msgstr ""
"Language: xx\n"
"Plural-Forms: nplurals=3; plural=(n==1 ? 0 : n==2 ? 1 : 2);\n"

#: src/ui/window.rs
msgid "Back"
msgstr "Geri"

msgid ""
"Long "
"text"
msgstr "Uzun "
"metin"

#, fuzzy
msgid "Reload"
msgstr "Yenile"

msgid "Empty"
msgstr ""

msgid "{count} item"
msgid_plural "{count} items"
msgstr[0] "{count} bir"
msgstr[1] "{count} iki"
msgstr[2] "{count} çok"

msgctxt "menu"
msgid "Open"
msgstr "Aç"
#~ msgid "Gone"
#~ msgstr "Gitti"

msgid "Quote \"this\"\tand\\that"
msgstr "Alıntı \"bu\"\tve\\şu"
"#;

    #[test]
    fn messages_are_read_with_continuations_and_flags() {
        let messages = parse(SAMPLE).unwrap();
        assert_eq!(header_field(&messages, "Language"), Some("xx"));
        let long = messages
            .iter()
            .find(|message| message.id == "Long text")
            .unwrap();
        assert_eq!(long.strings, ["Uzun metin"]);
        assert!(
            messages
                .iter()
                .find(|message| message.id == "Reload")
                .unwrap()
                .fuzzy
        );
        let open = messages
            .iter()
            .find(|message| message.id == "Open")
            .unwrap();
        assert_eq!(open.context.as_deref(), Some("menu"));
        assert!(messages.iter().all(|message| message.id != "Gone"));
        let back = messages
            .iter()
            .find(|message| message.id == "Back")
            .unwrap();
        assert_eq!(back.line, 8);
    }

    #[test]
    fn the_catalog_skips_fuzzy_empty_and_context_entries() {
        let catalog = Catalog::new(&parse(SAMPLE).unwrap()).unwrap();
        assert_eq!(catalog.get("Back"), Some("Geri"));
        assert_eq!(catalog.get("Reload"), None);
        assert_eq!(catalog.get("Empty"), None);
        assert_eq!(catalog.get("Open"), None);
        assert_eq!(
            catalog.get("Quote \"this\"\tand\\that"),
            Some("Alıntı \"bu\"\tve\\şu")
        );
        assert_eq!(catalog.plural_count(), 3);
        assert_eq!(catalog.get_plural("{count} item", 1), Some("{count} bir"));
        assert_eq!(catalog.get_plural("{count} item", 2), Some("{count} iki"));
        assert_eq!(catalog.get_plural("{count} item", 7), Some("{count} çok"));
    }

    #[test]
    fn broken_files_say_where() {
        assert_eq!(
            parse("msgid \"a\"\nmsgstr \"b\\q\"\n").unwrap_err(),
            "line 2: unknown escape \\q"
        );
        assert_eq!(
            parse("msgid \"a\"\n").unwrap_err(),
            "line 1: msgid without msgstr"
        );
        assert_eq!(
            parse("\"stray\"\n").unwrap_err(),
            "line 1: a string without msgid or msgstr before it"
        );
        assert!(parse("msgid a\nmsgstr \"b\"\n").is_err());
        assert!(parse("msgfoo \"a\"\n").is_err());
    }

    #[test]
    fn placeholders_are_names_in_braces() {
        assert_eq!(
            placeholders("{shown} of {count} {count}"),
            ["count", "shown"]
        );
        assert!(placeholders("no {} or { x }").is_empty());
    }

    #[test]
    fn a_written_template_reads_back() {
        let text = write_template(&[
            Template {
                id: "Saved {key}".to_string(),
                plural: None,
                places: vec!["src/ui/preferences.rs".to_string()],
            },
            Template {
                id: "{count} item".to_string(),
                plural: Some("{count} items".to_string()),
                places: vec!["src/ui/tab.rs".to_string()],
            },
            Template {
                id: "Say \"hi\"".to_string(),
                plural: None,
                places: vec!["src/ui/window.rs".to_string()],
            },
        ]);
        assert!(text.contains(
            "#: src/ui/preferences.rs\n#, python-brace-format\nmsgid \"Saved {key}\"\nmsgstr \"\"\n"
        ));
        let messages = parse(&text).unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[2].plural.as_deref(), Some("{count} items"));
        assert_eq!(messages[2].strings.len(), 2);
        assert_eq!(messages[3].id, "Say \"hi\"");
        assert_eq!(
            header_field(&messages, "Plural-Forms"),
            Some("nplurals=2; plural=(n != 1);")
        );
    }
}
