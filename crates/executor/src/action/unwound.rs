//! Running an action so that a panic fails it rather than unwinding through its caller.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::task::Poll;

use vc_model::{ActionId, Failure};

use crate::ActionReport;

/// `work`'s report, or, when it panics, a failure of `action`: unwinding drops what it ran, so
/// the cleanups its finished parts registered are handed over, and the worker carries on. Boxed
/// once, so a caller's future holds no copy of it.
pub fn unwound(action: ActionId, work: impl Future<Output = ActionReport>) -> impl Future<Output = ActionReport> {
    let mut work = Box::pin(work);
    std::future::poll_fn(move |cx| match panic::catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx))) {
        Ok(polled) => polled,
        Err(payload) => Poll::Ready(ActionReport::failed(Failure::new(panicked(&*payload)).at(action))),
    })
}

/// What a panic with `payload` says.
fn panicked(payload: &(dyn Any + Send)) -> String {
    let message =
        payload.downcast_ref::<&str>().copied().or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    message.map_or_else(|| "the action panicked".to_owned(), |message| format!("the action panicked: {message}"))
}
