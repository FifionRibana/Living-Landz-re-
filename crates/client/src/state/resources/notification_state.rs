use bevy::prelude::*;
use std::collections::VecDeque;

/// A queued notification message to display as a toast.
#[derive(Debug, Clone)]
pub struct Notification {
    pub message: String,
    pub kind: NotificationKind,
    pub spawned_at: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Error,
    Success,
    Info,
}

/// A message already displayed.
#[derive(Debug, Clone, PartialEq)]
pub struct PastEvent {
    pub message: String,
    pub kind: NotificationKind,
    /// Local time, like « 14 h 05 ».
    pub hour: String,
}

/// Global notification queue. Systems push messages, UI systems pop and display.
#[derive(Resource, Default)]
pub struct NotificationState {
    pub queue: VecDeque<Notification>,
    /// Since the client started, the latest last.
    pub past: Vec<PastEvent>,
    pub unread: usize,
}

impl NotificationState {
    /// Take the next message to display, and remember it.
    pub fn next(&mut self) -> Option<Notification> {
        let next = self.queue.pop_front()?;
        self.past.push(PastEvent {
            message: next.message.clone(),
            kind: next.kind,
            hour: chrono::Local::now().format("%-H h %M").to_string(),
        });
        self.unread += 1;
        Some(next)
    }

    pub fn push_error(&mut self, message: impl Into<String>) {
        self.queue.push_back(Notification {
            message: message.into(),
            kind: NotificationKind::Error,
            spawned_at: 0.0,
        });
    }

    pub fn push_info(&mut self, message: impl Into<String>) {
        self.queue.push_back(Notification {
            message: message.into(),
            kind: NotificationKind::Info,
            spawned_at: 0.0,
        });
    }

    pub fn push_success(&mut self, message: impl Into<String>) {
        self.queue.push_back(Notification {
            message: message.into(),
            kind: NotificationKind::Success,
            spawned_at: 0.0,
        });
    }
}
