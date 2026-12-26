use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

pub const MOUNT_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Attempt {
    pub cancellable: gio::Cancellable,
    pub operation: gtk::MountOperation,
    timer: Rc<Cell<Option<glib::SourceId>>>,
    timed_out: Rc<Cell<bool>>,
}

fn pause(timer: &Cell<Option<glib::SourceId>>) {
    if let Some(id) = timer.take() {
        id.remove();
    }
}

impl Attempt {
    pub fn start(parent: &impl IsA<gtk::Window>, timeout: Duration) -> Self {
        let cancellable = gio::Cancellable::new();
        let operation = gtk::MountOperation::new(Some(parent));
        let timer: Rc<Cell<Option<glib::SourceId>>> = Rc::default();
        let timed_out: Rc<Cell<bool>> = Rc::default();
        let id = glib::timeout_add_local_once(
            timeout,
            glib::clone!(
                #[strong]
                cancellable,
                #[strong]
                timer,
                #[strong]
                timed_out,
                move || {
                    timer.take();
                    timed_out.set(true);
                    cancellable.cancel();
                }
            ),
        );
        timer.set(Some(id));
        let waiting = Rc::clone(&timer);
        operation.connect_ask_password(move |_, _, _, _, _| pause(&waiting));
        let waiting = Rc::clone(&timer);
        operation.connect_local("ask-question", false, move |_| {
            pause(&waiting);
            None
        });
        Self {
            cancellable,
            operation,
            timer,
            timed_out,
        }
    }

    pub fn finish(&self) -> bool {
        pause(&self.timer);
        self.timed_out.get()
    }
}
