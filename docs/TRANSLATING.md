# Translating Raf

Raf's windows can show in your language. Translations are gettext `.po` files in
[`po/`](../po), the format Poedit, Lokalize, GNOME Translation Editor and most
translation tools open. English is the source language. The command line, the log
and `raf config template` stay in English on purpose, so commands and bug reports
read the same everywhere.

## Start a translation

1. Fork and clone the repository.
2. Copy the template and name the copy after your language code, the one your system
   uses in `LANG`, such as `de`, `fr` or `pt_BR`:

   ```sh
   cp po/raf.pot po/de.po
   ```

3. In the header of the new file, set `Language: de` and the
   [plural rule](https://www.gnu.org/software/gettext/manual/html_node/Plural-forms.html)
   of your language, for example `Plural-Forms: nplurals=2; plural=(n != 1);`.
4. Tell Raf about the file in [`src/locale/mod.rs`](../src/locale/mod.rs): add your
   code to `CHOICES`, and add an entry to `LANGUAGES` with the code, the name of the
   language in that language (`Deutsch`), and `include_str!("../../po/de.po")`.
   The tests fail until both are there.
5. Fill in every `msgstr`. An empty one shows the English text, and an entry marked
   `#, fuzzy` is ignored until you remove the mark.

## What to keep in mind

- Translate the meaning, not word for word. Short labels should stay short: most
  are row titles and buttons.
- Keep the placeholders in braces, such as `{name}` or `{count}`, exactly as they
  are. You can move them; the tests check that every one is still there.
- Leave `Raf`, file names such as `config.toml`, setting names such as
  `programs.raf.settings` and commands such as `raf config check` as they are.
- An entry with `msgid_plural` needs one `msgstr[N]` for each form your
  `Plural-Forms` line declares.
- Write headings in normal case. Raf upper-cases section headings itself, with the
  rules of your language.
- Some English words appear in more than one place, such as *Home* (the folder in the
  sidebar and the shortcut that goes there). The `#:` lines above an entry say which
  files use it.

## Try it

Check the file:

```sh
nix develop -c cargo test locale
```

Then build Raf and switch to your language. The running service follows
`language` in `config.toml` at once, so there is no need to restart it for the
language, only for the new build:

```sh
nix develop -c cargo build --release
raf quit
./target/release/raf daemon &
./target/release/raf config set language de
```

`raf config set language auto` goes back to the system language.

## When the strings change

The template is generated from the code. When a pull request adds or changes a
string, the tests fail until the template is rewritten:

```sh
RAF_UPDATE_POT=1 nix develop -c cargo test locale
```

Bring a translation up to date with the new template using `msgmerge`, which marks
changed entries as fuzzy:

```sh
nix shell nixpkgs#gettext -c msgmerge --update --backup=none po/de.po po/raf.pot
```

The tests also fail when a `.po` file has an entry the template no longer has, so
remove the leftovers, or let `msgmerge` turn them into `#~` lines.

## Open a pull request

Commit `po/de.po` and your lines in `src/locale/mod.rs`, run `nix flake check`, and
open a pull request titled "Add German translation". Say whether you use the
translation yourself, so reviewers know who to ask about it later.
