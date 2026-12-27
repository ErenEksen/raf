mod plan;
pub mod rename;
pub mod tools;
mod worker;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

pub use plan::{Kind, can_drop_into, chosen_kind, drag_action, kind_of_action, only_in};
pub use worker::{Answer, Choice, Conflict, Progress, Report, Request, Secret, valid_name};

use crate::diagnostics::log;

const UNDO_DEPTH: usize = 20;

enum Message {
    Progress(Progress),
    Ask(Conflict, async_channel::Sender<Answer>),
    Done(Report),
}

struct ChannelHost {
    sender: async_channel::Sender<Message>,
}

impl worker::Host for ChannelHost {
    fn progress(&mut self, progress: &Progress) {
        let _ = self
            .sender
            .send_blocking(Message::Progress(progress.clone()));
    }

    fn ask(&mut self, conflict: Conflict) -> Answer {
        let (reply, answer) = async_channel::bounded(1);
        if self
            .sender
            .send_blocking(Message::Ask(conflict, reply))
            .is_err()
        {
            return Answer {
                choice: Choice::Cancel,
                for_all: true,
            };
        }
        answer.recv_blocking().unwrap_or(Answer {
            choice: Choice::Cancel,
            for_all: true,
        })
    }
}

pub struct Job {
    kind: Kind,
    cancellable: gio::Cancellable,
    progress: RefCell<Progress>,
    started: Instant,
}

impl Job {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn cancel(&self) {
        self.cancellable.cancel();
    }

    pub fn progress(&self) -> Progress {
        self.progress.borrow().clone()
    }

    pub fn bytes_per_second(&self) -> u64 {
        let seconds = self.started.elapsed().as_secs_f64();
        if seconds < 0.5 {
            return 0;
        }
        (self.progress.borrow().bytes_done as f64 / seconds) as u64
    }
}

enum Undo {
    Trash(Vec<gio::File>),
    PutBack(Vec<(gio::File, gio::File)>),
    Restore(Vec<gio::File>),
}

pub type Asker = Rc<dyn Fn(Conflict, gio::Cancellable, Box<dyn FnOnce(Answer)>)>;

#[derive(Default)]
pub struct Operations {
    jobs: RefCell<Vec<Rc<Job>>>,
    undo: RefCell<Vec<Undo>>,
    watchers: RefCell<Vec<Weak<dyn Fn()>>>,
    next: Cell<u64>,
}

fn undo_step(kind: Kind, report: &Report) -> Option<Undo> {
    match kind {
        Kind::Copy | Kind::Link | Kind::Create | Kind::Compress | Kind::Convert
            if !report.created.is_empty() =>
        {
            Some(Undo::Trash(report.created.clone()))
        }
        Kind::Move | Kind::Rename if !report.moved.is_empty() => {
            let mut back: Vec<(gio::File, gio::File)> = report.moved.clone();
            back.reverse();
            Some(Undo::PutBack(back))
        }
        Kind::Move if !report.created.is_empty() => Some(Undo::Trash(report.created.clone())),
        Kind::Trash if !report.trashed.is_empty() => Some(Undo::Restore(report.trashed.clone())),
        Kind::Restore if !report.restored.is_empty() => Some(Undo::Trash(report.restored.clone())),
        _ => None,
    }
}

impl Operations {
    pub fn watch(&self, watcher: &Rc<dyn Fn()>) {
        self.watchers.borrow_mut().push(Rc::downgrade(watcher));
    }

    fn notify(&self) {
        let watchers: Vec<Rc<dyn Fn()>> = {
            let mut list = self.watchers.borrow_mut();
            list.retain(|watcher| watcher.strong_count() > 0);
            list.iter().filter_map(Weak::upgrade).collect()
        };
        for watcher in watchers {
            watcher();
        }
    }

    pub fn jobs(&self) -> Vec<Rc<Job>> {
        self.jobs.borrow().clone()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.borrow().is_empty()
    }

    pub fn start(
        self: &Rc<Self>,
        request: Request,
        asker: Asker,
        done: impl FnOnce(&Report) + 'static,
    ) {
        self.run(request, asker, true, done);
    }

    fn run(
        self: &Rc<Self>,
        request: Request,
        asker: Asker,
        undoable: bool,
        done: impl FnOnce(&Report) + 'static,
    ) {
        let kind = request.kind;
        let job = Rc::new(Job {
            kind,
            cancellable: gio::Cancellable::new(),
            progress: RefCell::default(),
            started: Instant::now(),
        });
        let id = self.next.get();
        self.next.set(id + 1);
        self.jobs.borrow_mut().push(Rc::clone(&job));
        self.notify();

        let (sender, receiver) = async_channel::unbounded();
        let cancellable = job.cancellable.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("raf-operation-{id}"))
            .spawn(move || {
                let mut host = ChannelHost { sender };
                let report = worker::run(&request, &mut host, &cancellable);
                let _ = host.sender.send_blocking(Message::Done(report));
            });
        if let Err(error) = spawned {
            log::error(
                "operations",
                "cannot start a file operation",
                &[("reason", &error)],
            );
            self.jobs
                .borrow_mut()
                .retain(|running| !Rc::ptr_eq(running, &job));
            self.notify();
            return;
        }

        let operations = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut done = Some(done);
            let mut finished = None;
            while let Ok(message) = receiver.recv().await {
                match message {
                    Message::Progress(progress) => {
                        job.progress.replace(progress);
                        if let Some(operations) = operations.upgrade() {
                            operations.notify();
                        }
                    }
                    Message::Ask(conflict, reply) => {
                        asker(
                            conflict,
                            job.cancellable.clone(),
                            Box::new(move |answer| {
                                let _ = reply.send_blocking(answer);
                            }),
                        );
                    }
                    Message::Done(report) => {
                        finished = Some(report);
                        break;
                    }
                }
            }
            let report = finished.unwrap_or_else(|| Report {
                failures: vec!["the file operation stopped unexpectedly".to_string()],
                ..Report::default()
            });
            for failure in &report.failures {
                log::warn(
                    "operations",
                    "a file operation failed",
                    &[("kind", &format!("{kind:?}")), ("reason", failure)],
                );
            }
            if let Some(operations) = operations.upgrade() {
                operations
                    .jobs
                    .borrow_mut()
                    .retain(|running| !Rc::ptr_eq(running, &job));
                if undoable && let Some(step) = undo_step(kind, &report) {
                    let mut undo = operations.undo.borrow_mut();
                    undo.push(step);
                    let excess = undo.len().saturating_sub(UNDO_DEPTH);
                    undo.drain(..excess);
                }
                operations.notify();
            }
            if let Some(done) = done.take() {
                done(&report);
            }
        });
    }

    pub fn undo(self: &Rc<Self>, asker: Asker, done: impl FnOnce(&Report) + 'static) -> bool {
        let Some(step) = self.undo.borrow_mut().pop() else {
            return false;
        };
        let request = match step {
            Undo::Trash(created) => Request::trash(created),
            Undo::PutBack(pairs) => Request::put_back(pairs),
            Undo::Restore(originals) => Request::restore(originals),
        };
        self.notify();
        self.run(request, asker, false, done);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_keeps_what_undoes_it() {
        let a = gio::File::for_path("/tmp/a");
        let b = gio::File::for_path("/tmp/b");
        let copied = Report {
            created: vec![b.clone()],
            ..Report::default()
        };
        assert!(
            matches!(undo_step(Kind::Copy, &copied), Some(Undo::Trash(files)) if files == [b.clone()])
        );
        let moved = Report {
            moved: vec![(a.clone(), b.clone())],
            ..Report::default()
        };
        assert!(
            matches!(undo_step(Kind::Move, &moved), Some(Undo::PutBack(pairs)) if pairs == [(a.clone(), b.clone())])
        );
        let trashed = Report {
            trashed: vec![a.clone()],
            ..Report::default()
        };
        assert!(matches!(
            undo_step(Kind::Trash, &trashed),
            Some(Undo::Restore(_))
        ));
        let half_moved = Report {
            created: vec![b.clone()],
            ..Report::default()
        };
        assert!(
            matches!(undo_step(Kind::Move, &half_moved), Some(Undo::Trash(files)) if files == [b.clone()])
        );
        assert!(undo_step(Kind::Copy, &Report::default()).is_none());
        assert!(undo_step(Kind::Return, &moved).is_none());
    }
}
