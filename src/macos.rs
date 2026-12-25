//! AppKit can request termination without ever asking the window to close.
use async_channel::{Receiver, Sender, TrySendError};
use std::sync::OnceLock;

static QUIT: OnceLock<Sender<()>> = OnceLock::new();

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn ogb_intercept_quit(request: extern "C" fn() -> bool) -> bool;
}

// AppKit can call back while GPUI is borrowed. Queue the request and leave
// the normal event loop running so the save and retry UI stays responsive.
extern "C" fn request_quit() -> bool {
    QUIT.get()
        .is_some_and(|sender| !matches!(sender.try_send(()), Err(TrySendError::Closed(()))))
}

fn quit_channel() -> Option<Receiver<()>> {
    let (sender, requests) = async_channel::bounded(1);
    QUIT.set(sender).ok()?;
    Some(requests)
}

#[cfg(target_os = "macos")]
pub fn intercept_quit() -> Option<Receiver<()>> {
    let requests = quit_channel()?;
    // SAFETY: Called once on the AppKit thread after GPUI sets its delegate.
    // The callback has static lifetime and never calls into GPUI directly.
    unsafe { ogb_intercept_quit(request_quit) }.then_some(requests)
}

pub fn allow_quit() {
    if let Some(sender) = QUIT.get() {
        sender.close();
    }
}

#[test]
fn appkit_quit_requests_are_coalesced_until_the_window_closes() {
    let requests = quit_channel().unwrap();
    assert!(request_quit());
    assert!(request_quit());
    assert_eq!(requests.len(), 1);
    requests.try_recv().unwrap();
    // A cancelled save must still gate the next quit.
    assert!(request_quit());
    requests.try_recv().unwrap();
    allow_quit();
    assert!(!request_quit());
}
