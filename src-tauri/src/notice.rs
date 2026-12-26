//! System notifications, sent without holding the app's own workers.
//!
//! On Linux a notification is a call to the desktop's notification service
//! that waits for its answer. A desktop whose service is slow or absent can
//! leave that call waiting for a long time, so it runs on a thread of its
//! own here. If several are still waiting, new ones are not sent.

/// At most this many notifications may be waiting for the desktop at once.
#[cfg(any(target_os = "linux", test))]
const WAITING_AT_MOST: usize = 4;

#[cfg(any(target_os = "linux", test))]
static WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Takes a place among the waiting notifications, if one is free.
#[cfg(any(target_os = "linux", test))]
fn take_place(waiting: &std::sync::atomic::AtomicUsize) -> bool {
    use std::sync::atomic::Ordering;
    let mut n = waiting.load(Ordering::SeqCst);
    while n < WAITING_AT_MOST {
        match waiting.compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(now) => n = now,
        }
    }
    false
}

/// Shows a system notification titled "Flowsta Vault".
#[cfg(target_os = "linux")]
pub(crate) fn show(_app: &tauri::AppHandle, body: impl Into<String>) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    if !take_place(&WAITING) {
        return Err("the desktop has not answered the earlier ones".into());
    }
    let body = body.into();
    let started = std::thread::Builder::new().name("notification".into()).spawn(move || {
        let mut notification = notify_rust::Notification::new();
        notification.summary("Flowsta Vault").body(&body).auto_icon();
        if let Err(e) = notification.show() {
            log::info!("[notification] not shown: {}", e);
        }
        WAITING.fetch_sub(1, Ordering::SeqCst);
    });
    if let Err(e) = started {
        WAITING.fetch_sub(1, Ordering::SeqCst);
        return Err(e.to_string());
    }
    Ok(())
}

/// Shows a system notification titled "Flowsta Vault".
#[cfg(not(target_os = "linux"))]
pub(crate) fn show(app: &tauri::AppHandle, body: impl Into<String>) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification().builder().title("Flowsta Vault").body(body.into()).show().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn only_a_few_wait_at_once() {
        let waiting = AtomicUsize::new(0);
        for _ in 0..WAITING_AT_MOST {
            assert!(take_place(&waiting));
        }
        assert!(!take_place(&waiting));
        assert_eq!(waiting.load(Ordering::SeqCst), WAITING_AT_MOST);
        waiting.fetch_sub(1, Ordering::SeqCst);
        assert!(take_place(&waiting));
    }
}
