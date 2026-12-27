use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use super::archive::{Start, buttons, dialog, label};
use crate::locale::{fill, tr, tr_n};
use crate::operations::Request;
use crate::operations::rename::{self, Check, Problem};

const SHOWN: usize = 200;

fn tool_entry(placeholder: &str, width: i32) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.set_width_chars(width);
    entry.set_hexpand(true);
    entry
}

fn tool_button(title: &str) -> gtk::Button {
    let button = gtk::Button::with_label(title);
    button.add_css_class("raf-pref-button");
    button
}

fn reason(problem: Problem) -> &'static str {
    match problem {
        Problem::Invalid => tr("cannot be used"),
        Problem::Duplicate => tr("used twice"),
        Problem::Taken => tr("already exists"),
    }
}

fn status(check: &Check) -> (String, bool) {
    let count = check.items as u64;
    if check.mismatched() {
        let text = fill(
            tr_n(
                "Write one name per line: {lines} of {count} line.",
                "Write one name per line: {lines} of {count} lines.",
                count,
            ),
            &[("lines", &check.lines), ("count", &count)],
        );
        return (text, true);
    }
    for (problem, text) in [
        (Problem::Invalid, tr("Some names cannot be used.")),
        (
            Problem::Duplicate,
            tr("Two items cannot get the same name."),
        ),
        (
            Problem::Taken,
            tr("Some names are already taken in this folder."),
        ),
    ] {
        if check.has(problem) {
            return (text.to_string(), true);
        }
    }
    if check.changes.is_empty() {
        return (tr("Nothing changes yet.").to_string(), false);
    }
    let changed = check.changes.len() as u64;
    let text = fill(
        tr_n(
            "{count} item will be renamed.",
            "{count} items will be renamed.",
            changed,
        ),
        &[("count", &changed)],
    );
    (text, false)
}

fn show_changes(grid: &gtk::Grid, check: &Check) {
    while let Some(child) = grid.first_child() {
        grid.remove(&child);
    }
    if check.changes.is_empty() {
        let empty = label(tr("Changed names show up here."), "raf-bulk-old");
        grid.attach(&empty, 0, 0, 1, 1);
    }
    for (row, change) in check.changes.iter().take(SHOWN).enumerate() {
        let row = row as i32;
        let old = label(&change.old, "raf-bulk-old");
        old.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        old.set_max_width_chars(28);
        old.set_hexpand(true);
        grid.attach(&old, 0, row, 1, 1);
        grid.attach(&label("→", "raf-bulk-arrow"), 1, row, 1, 1);
        let new = label(&change.new, "raf-bulk-new");
        new.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        new.set_max_width_chars(28);
        new.set_hexpand(true);
        grid.attach(&new, 2, row, 1, 1);
        if let Some(problem) = change.problem {
            new.add_css_class("raf-pref-error");
            grid.attach(&label(reason(problem), "raf-pref-error"), 3, row, 1, 1);
        }
    }
    let hidden = check.changes.len().saturating_sub(SHOWN) as u64;
    if hidden > 0 {
        let more = fill(
            tr_n("and {count} more", "and {count} more", hidden),
            &[("count", &hidden)],
        );
        grid.attach(&label(&more, "raf-pref-message"), 0, SHOWN as i32, 4, 1);
    }
}

fn replace_text(view: &gtk::TextView, text: &str) {
    let buffer = view.buffer();
    buffer.begin_user_action();
    let (mut start, mut end) = buffer.bounds();
    buffer.delete(&mut start, &mut end);
    buffer.insert(&mut start, text);
    buffer.end_user_action();
}

fn text_of(view: &gtk::TextView) -> String {
    let buffer = view.buffer();
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .to_string()
}

pub fn ask_rename_all(parent: Option<&gtk::Window>, chosen: Vec<(gio::File, bool)>, start: Start) {
    let Some(folder) = chosen.first().and_then(|(file, _)| file.parent()) else {
        return;
    };
    let names: Vec<String> = chosen
        .iter()
        .map(|(file, _)| {
            file.basename()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let directories: Vec<bool> = chosen
        .iter()
        .map(|(_, is_directory)| *is_directory)
        .collect();
    let count = chosen.len() as u64;
    let title = fill(
        tr_n("Rename {count} item", "Rename {count} items", count),
        &[("count", &count)],
    );
    let (window, content) = dialog(parent, &title);
    content.add_css_class("raf-bulk");

    let replacing = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    replacing.add_css_class("raf-bulk-tools");
    let find = tool_entry(tr("Find"), 14);
    let with = tool_entry(tr("Replace with"), 14);
    let replace = tool_button(tr("Replace all"));
    replacing.append(&find);
    replacing.append(&with);
    replacing.append(&replace);
    content.append(&replacing);

    let numbering = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    numbering.add_css_class("raf-bulk-tools");
    let pattern = tool_entry(tr("Pattern, such as Trip #"), 30);
    let number = tool_button(tr("Number"));
    numbering.append(&pattern);
    numbering.append(&number);
    content.append(&numbering);
    let hint = label(
        tr("# is the number and * the current name. Extensions stay."),
        "raf-bulk-hint",
    );
    hint.set_wrap(true);
    content.append(&hint);

    let view = gtk::TextView::new();
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::None);
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view.set_left_margin(10);
    view.set_right_margin(10);
    view.add_css_class("raf-pref-editor");
    view.buffer().set_text(&names.join("\n"));
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_child(Some(&view));
    scroller.set_min_content_height(200);
    scroller.set_min_content_width(560);
    let surface = gtk::Box::new(gtk::Orientation::Vertical, 0);
    surface.add_css_class("raf-pref-editor-card");
    surface.add_css_class("raf-bulk-editor");
    surface.append(&scroller);
    content.append(&surface);

    let grid = gtk::Grid::new();
    grid.set_column_spacing(10);
    grid.set_row_spacing(2);
    grid.add_css_class("raf-bulk-changes");
    let changes = gtk::ScrolledWindow::new();
    changes.set_child(Some(&grid));
    changes.set_hscrollbar_policy(gtk::PolicyType::Never);
    changes.add_css_class("raf-bulk-preview");
    changes.set_min_content_height(132);
    changes.set_max_content_height(132);
    content.append(&changes);

    let message = label("", "raf-bulk-status");
    message.set_wrap(true);
    content.append(&message);
    let go = buttons(&content, &window, tr("Rename"));
    window.set_default_widget(None::<&gtk::Widget>);
    go.set_tooltip_text(Some("Ctrl+Enter"));

    let seen: Rc<RefCell<HashMap<String, bool>>> = Rc::default();
    let latest: Rc<RefCell<Check>> = Rc::default();
    let refresh: Rc<dyn Fn()> = {
        let view = view.downgrade();
        let grid = grid.downgrade();
        let message = message.downgrade();
        let go = go.downgrade();
        let names = names.clone();
        let latest = Rc::clone(&latest);
        Rc::new(move || {
            let (Some(view), Some(grid), Some(message), Some(go)) = (
                view.upgrade(),
                grid.upgrade(),
                message.upgrade(),
                go.upgrade(),
            ) else {
                return;
            };
            let check = rename::check(&names, &text_of(&view), |name| {
                *seen
                    .borrow_mut()
                    .entry(name.to_string())
                    .or_insert_with(|| folder.child(name).query_exists(None::<&gio::Cancellable>))
            });
            show_changes(&grid, &check);
            let (text, wrong) = status(&check);
            message.set_text(&text);
            if wrong {
                message.remove_css_class("raf-pref-message");
                message.add_css_class("raf-pref-error");
            } else {
                message.remove_css_class("raf-pref-error");
                message.add_css_class("raf-pref-message");
            }
            go.set_sensitive(check.ready());
            latest.replace(check);
        })
    };
    let changed = Rc::clone(&refresh);
    view.buffer().connect_changed(move |_| changed());

    let run_replace: Rc<dyn Fn()> = {
        let view = view.downgrade();
        let find = find.downgrade();
        let with = with.downgrade();
        Rc::new(move || {
            let (Some(view), Some(find), Some(with)) =
                (view.upgrade(), find.upgrade(), with.upgrade())
            else {
                return;
            };
            let text = text_of(&view);
            let replaced = rename::replace(&text, &find.text(), &with.text());
            if replaced != text {
                replace_text(&view, &replaced);
            }
        })
    };
    let clicked = Rc::clone(&run_replace);
    replace.connect_clicked(move |_| clicked());
    let activated = Rc::clone(&run_replace);
    find.connect_activate(move |_| activated());
    with.connect_activate(move |_| run_replace());

    let run_number: Rc<dyn Fn()> = {
        let view = view.downgrade();
        let pattern = pattern.downgrade();
        Rc::new(move || {
            let (Some(view), Some(pattern)) = (view.upgrade(), pattern.upgrade()) else {
                return;
            };
            let numbered = rename::number(&text_of(&view), &pattern.text(), &directories);
            replace_text(&view, &numbered);
        })
    };
    let clicked = Rc::clone(&run_number);
    number.connect_clicked(move |_| clicked());
    pattern.connect_activate(move |_| run_number());

    let apply: Rc<dyn Fn()> = {
        let closing = window.downgrade();
        let latest = Rc::clone(&latest);
        Rc::new(move || {
            let renames: Vec<(gio::File, String)> = {
                let check = latest.borrow();
                if !check.ready() {
                    return;
                }
                check
                    .changes
                    .iter()
                    .filter_map(|change| {
                        Some((chosen.get(change.index)?.0.clone(), change.new.clone()))
                    })
                    .collect()
            };
            start(Request::rename_all(renames));
            if let Some(window) = closing.upgrade() {
                window.close();
            }
        })
    };
    let clicked = Rc::clone(&apply);
    go.connect_clicked(move |_| clicked());
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        if enter && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            apply();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    view.add_controller(keys);

    refresh();
    window.present();
    view.grab_focus();
}
