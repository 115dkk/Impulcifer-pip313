#![forbid(unsafe_code)]

use impulcifer_jobs::registry::JobRegistry;
use impulcifer_types::job::{JobKind, JobStatus, MAX_JOB_EVENTS};
use serde_json::json;
use std::future::Future;
use std::pin::pin;
use std::sync::mpsc;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

struct Unpark(std::thread::Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}
/// An executor without a runtime: park until woken.
fn block_on<T>(future: impl Future<Output = T>) -> T {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park_timeout(Duration::from_secs(60)),
        }
    }
}

#[test]
fn slow_subscriber_neither_slows_a_job_of_10000_events_nor_misses_its_end() {
    const EVENTS: u64 = 10_000;
    let registry = JobRegistry::new();
    let (go, start) = mpsc::channel::<()>();
    let job = registry
        .start(JobKind::Brir, true, move |context| {
            start.recv().unwrap();
            for index in 0..EVENTS {
                context.log(json!({"index":index}));
            }
            Ok(json!({"done":true}))
        })
        .unwrap();
    let (woken, on_woken) = mpsc::channel();
    let (resume, on_resume) = mpsc::channel::<()>();
    let reader = std::thread::spawn({
        let registry = registry.clone();
        let id = job.job_id.clone();
        move || {
            let mut subscription = registry.subscribe();
            let (mut after, mut seen, mut dropped, mut rounds) = (0, 0, 0, 0);
            loop {
                block_on(subscription.changed());
                rounds += 1;
                if rounds == 2 {
                    // Busy from the first change until the job is long over.
                    woken.send(()).unwrap();
                    on_resume.recv().unwrap();
                }
                let poll = registry.poll(&id, after).unwrap();
                seen += poll.events.len() as u64;
                dropped += poll.dropped;
                after = poll.next_seq;
                if poll.job.status.is_terminal() {
                    let last = poll.events.last().unwrap().payload.clone();
                    return (seen, dropped, rounds, poll.job, last);
                }
                if rounds == 1 {
                    go.send(()).unwrap();
                }
            }
        }
    });
    on_woken.recv_timeout(Duration::from_secs(60)).unwrap();
    registry.join(&job.job_id).unwrap();
    resume.send(()).unwrap();
    let (seen, dropped, rounds, snapshot, last) = reader.join().unwrap();
    assert_eq!(snapshot.status, JobStatus::Succeeded);
    assert_eq!(snapshot.result, Some(json!({"done":true})));
    assert_eq!(last, json!({"status":"succeeded"}));
    assert_eq!(rounds, 2, "changes made meanwhile count once");
    assert_eq!(seen, 1 + MAX_JOB_EVENTS as u64);
    assert_eq!(seen + dropped, snapshot.next_seq);
    assert_eq!(snapshot.next_seq, EVENTS + 2);
}

#[test]
fn every_subscriber_learns_of_start_cancel_and_end() {
    struct Count(AtomicUsize);
    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let registry = JobRegistry::new();
    let mut readers: Vec<_> = (0..3)
        .map(|_| (registry.subscribe(), Arc::new(Count(AtomicUsize::new(0)))))
        .collect();
    // Each round is ready once, then waits with its waker registered.
    let mut expect_change = |round: usize| {
        for (subscription, count) in &mut readers {
            let waker = Waker::from(Arc::clone(count));
            let mut cx = Context::from_waker(&waker);
            assert_eq!(count.0.load(Ordering::SeqCst), round);
            assert!(subscription.poll_changed(&mut cx).is_ready());
            assert!(subscription.poll_changed(&mut cx).is_pending());
        }
    };
    expect_change(0);
    let (finish, finished) = mpsc::channel::<()>();
    let job = registry
        .start(JobKind::Brir, true, move |context| {
            finished.recv().unwrap();
            context.check_cancelled()?;
            Ok(json!({}))
        })
        .unwrap();
    expect_change(1);
    registry.cancel(&job.job_id).unwrap();
    expect_change(2);
    finish.send(()).unwrap();
    registry.join(&job.job_id).unwrap();
    expect_change(3);
    assert_eq!(
        registry.poll(&job.job_id, 0).unwrap().job.status,
        JobStatus::Cancelled
    );
}

#[test]
fn subscriber_dropped_or_panicking_mid_job_is_harmless() {
    struct Panics;
    impl Wake for Panics {
        fn wake(self: Arc<Self>) {
            panic!("subscriber panic");
        }
    }
    let registry = JobRegistry::new();
    let (step, steps) = mpsc::channel::<()>();
    let job = registry
        .start(JobKind::Brir, true, move |context| {
            for index in 0..2 {
                steps.recv().unwrap();
                context.progress(0.5, json!({"index":index}));
            }
            Ok(json!({}))
        })
        .unwrap();
    let mut dropped = registry.subscribe();
    let mut panicking = registry.subscribe();
    let mut kept = registry.subscribe();
    let waker = Waker::from(Arc::new(Panics));
    let mut cx = Context::from_waker(&waker);
    for subscription in [&mut dropped, &mut panicking] {
        assert!(subscription.poll_changed(&mut cx).is_ready());
        assert!(subscription.poll_changed(&mut cx).is_pending());
    }
    block_on(kept.changed());
    step.send(()).unwrap();
    block_on(kept.changed());
    drop(dropped);
    step.send(()).unwrap();
    registry.join(&job.job_id).unwrap();
    block_on(kept.changed());
    let poll = registry.poll(&job.job_id, 0).unwrap();
    assert_eq!(poll.job.status, JobStatus::Succeeded);
    assert_eq!((poll.next_seq, poll.dropped), (4, 0));
}
