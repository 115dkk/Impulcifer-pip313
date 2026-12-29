//! The change signal of a [`JobRegistry`](crate::registry::JobRegistry). It
//! carries no events, only "read again", so any number of changes made while a
//! subscriber is busy become one and a slow subscriber costs a job nothing.

use std::future::poll_fn;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use crate::registry::lock;

#[derive(Default)]
struct State {
    changed: bool,
    waker: Option<Waker>,
}

/// The live subscribers of one registry.
#[derive(Clone, Default)]
pub(crate) struct Subscribers(Arc<Mutex<Vec<Arc<Mutex<State>>>>>);

impl Subscribers {
    pub(crate) fn subscribe(&self) -> JobSubscription {
        let state = Arc::new(Mutex::new(State {
            changed: true,
            waker: None,
        }));
        lock(&self.0).push(Arc::clone(&state));
        JobSubscription {
            state,
            subscribers: self.clone(),
        }
    }

    /// Call only after releasing the journal lock. Wakers are foreign code: they
    /// run outside every lock here, and one that panics must not fail the job.
    pub(crate) fn notify(&self) {
        let subscribers = lock(&self.0).clone();
        for state in subscribers {
            let waker = {
                let mut state = lock(&state);
                state.changed = true;
                state.waker.take()
            };
            if let Some(waker) = waker {
                let _ = catch_unwind(AssertUnwindSafe(|| waker.wake()));
            }
        }
    }
}

/// Learns that some job of the registry changed: it started, logged, made
/// progress, was asked to cancel, or ended. Works with any async executor.
///
/// The first [`changed`](Self::changed) returns at once, so a subscriber that
/// always waits and then polls after its last sequence number also sees what
/// happened before it subscribed. Dropping the subscription removes it.
pub struct JobSubscription {
    state: Arc<Mutex<State>>,
    subscribers: Subscribers,
}

impl JobSubscription {
    /// Completes when something changed since the last completion. Changes made
    /// in between count once. Dropping the future loses no change.
    pub async fn changed(&mut self) {
        poll_fn(|cx| self.poll_changed(cx)).await;
    }

    pub fn poll_changed(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        // Cloned and dropped outside the lock: both run the executor's code.
        let waker = cx.waker().clone();
        let _previous = {
            let mut state = lock(&self.state);
            if std::mem::take(&mut state.changed) {
                return Poll::Ready(());
            }
            state.waker.replace(waker)
        };
        Poll::Pending
    }
}

impl Drop for JobSubscription {
    fn drop(&mut self) {
        lock(&self.subscribers.0).retain(|state| !Arc::ptr_eq(state, &self.state));
        let _waker = lock(&self.state).waker.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_subscription_is_removed_from_the_registry() {
        let subscribers = Subscribers::default();
        let first = subscribers.subscribe();
        let second = subscribers.subscribe();
        let state = Arc::downgrade(&first.state);
        drop(first);
        assert_eq!(lock(&subscribers.0).len(), 1);
        assert!(state.upgrade().is_none());
        drop(second);
        assert!(lock(&subscribers.0).is_empty());
    }
}
