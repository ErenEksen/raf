use std::cell::{Cell, RefCell};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gtk::glib;
use gtk::prelude::*;

static LOG: LazyLock<Option<Mutex<File>>> = LazyLock::new(|| {
    let path = std::env::var_os("RAF_TIMING_LOG")?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()?;
    Some(Mutex::new(file))
});

pub fn is_enabled() -> bool {
    LOG.is_some()
}

pub fn mark(label: &str) {
    let Some(log) = LOG.as_ref() else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    if let Ok(mut file) = log.lock() {
        let _ = writeln!(file, "{label} {now}");
    }
}

pub fn mark_after_next_paint(widget: &impl IsA<gtk::Widget>, label: String) {
    if !is_enabled() || !widget.is_mapped() {
        return;
    }
    let label = Rc::new(label);
    widget.add_tick_callback(move |_, clock| {
        let handler: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
        let label = Rc::clone(&label);
        let own_handler = Rc::clone(&handler);
        let id = clock.connect_after_paint(move |clock| {
            if let Some(id) = own_handler.take() {
                mark(&label);
                clock.disconnect(id);
            }
        });
        handler.replace(Some(id));
        glib::ControlFlow::Break
    });
}

pub fn log_frame_costs(widget: &impl IsA<gtk::Widget>) {
    let Some(clock) = widget.frame_clock().filter(|_| is_enabled()) else {
        return;
    };
    let started: Rc<Cell<Option<Instant>>> = Rc::default();
    let begin = Rc::clone(&started);
    clock.connect_before_paint(move |_| begin.set(Some(Instant::now())));
    clock.connect_after_paint(move |_| {
        if let Some(start) = started.take() {
            mark(&format!("frame-cost-us={}", start.elapsed().as_micros()));
        }
    });
}
