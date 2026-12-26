use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send + 'static>;

struct State {
    jobs: VecDeque<Job>,
    idle_threads: usize,
    threads: usize,
    shutting_down: bool,
}

struct Shared {
    state: Mutex<State>,
    job_available: Condvar,
    idle_lifetime: Duration,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn run_worker(&self) {
        let mut state = self.lock();
        loop {
            if let Some(job) = state.jobs.pop_front() {
                drop(state);
                job();
                state = self.lock();
                continue;
            }
            if state.shutting_down {
                break;
            }
            state.idle_threads += 1;
            let (resumed, wait) = self
                .job_available
                .wait_timeout(state, self.idle_lifetime)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = resumed;
            state.idle_threads -= 1;
            if wait.timed_out() && state.jobs.is_empty() {
                break;
            }
        }
        state.threads -= 1;
    }
}

pub struct WorkerPool {
    shared: Arc<Shared>,
    max_threads: usize,
}

impl WorkerPool {
    pub fn new(max_threads: usize, idle_lifetime: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    jobs: VecDeque::new(),
                    idle_threads: 0,
                    threads: 0,
                    shutting_down: false,
                }),
                job_available: Condvar::new(),
                idle_lifetime,
            }),
            max_threads: max_threads.max(1),
        }
    }

    pub fn spawn(&self, job: impl FnOnce() + Send + 'static) {
        let mut state = self.shared.lock();
        state.jobs.push_back(Box::new(job));
        if state.jobs.len() > state.idle_threads && state.threads < self.max_threads {
            state.threads += 1;
            let shared = Arc::clone(&self.shared);
            let started = thread::Builder::new()
                .name("raf-worker".into())
                .spawn(move || shared.run_worker());
            if started.is_err() {
                state.threads -= 1;
            }
        }
        drop(state);
        self.shared.job_available.notify_one();
    }

    #[cfg(test)]
    fn thread_count(&self) -> usize {
        self.shared.lock().threads
    }
}

impl Drop for WorkerPool {
    fn drop(&mut self) {
        self.shared.lock().shutting_down = true;
        self.shared.job_available.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Instant;

    const PATIENCE: Duration = Duration::from_secs(10);

    #[test]
    fn runs_every_job() {
        let pool = WorkerPool::new(3, Duration::from_secs(5));
        let (sender, receiver) = mpsc::channel();
        for number in 0..50 {
            let sender = sender.clone();
            pool.spawn(move || sender.send(number).unwrap());
        }
        let mut seen: Vec<i32> = (0..50)
            .map(|_| receiver.recv_timeout(PATIENCE).unwrap())
            .collect();
        seen.sort();
        assert_eq!(seen, (0..50).collect::<Vec<_>>());
        assert!(pool.thread_count() <= 3);
    }

    #[test]
    fn a_blocked_job_does_not_block_the_next_one() {
        let pool = WorkerPool::new(2, Duration::from_secs(5));
        let (release, blocked) = mpsc::channel::<()>();
        let (sender, receiver) = mpsc::channel();
        pool.spawn(move || {
            let _ = blocked.recv_timeout(PATIENCE);
        });
        pool.spawn(move || sender.send("second").unwrap());
        assert_eq!(receiver.recv_timeout(PATIENCE).unwrap(), "second");
        release.send(()).unwrap();
    }

    #[test]
    fn idle_threads_exit_and_new_ones_start_on_demand() {
        let pool = WorkerPool::new(2, Duration::from_millis(20));
        let (sender, receiver) = mpsc::channel();
        let first = sender.clone();
        pool.spawn(move || first.send(1).unwrap());
        assert_eq!(receiver.recv_timeout(PATIENCE).unwrap(), 1);

        let deadline = Instant::now() + PATIENCE;
        while pool.thread_count() > 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(pool.thread_count(), 0);

        pool.spawn(move || sender.send(2).unwrap());
        assert_eq!(receiver.recv_timeout(PATIENCE).unwrap(), 2);
    }
}
