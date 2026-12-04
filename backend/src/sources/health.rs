//! Last known state of each external service, so the UI can say which one is failing.

use std::sync::Mutex;

use serde::Serialize;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Ok,
    /// Configured but its last call failed.
    Error,
    /// Not configured: the feature is off.
    Off,
}

#[derive(Serialize, Clone, Debug)]
pub struct ServiceStatus {
    pub id: &'static str,
    pub name: &'static str,
    /// What stops working when it fails.
    pub feature: &'static str,
    pub state: State,
    pub message: Option<String>,
    /// Unix ms of the failure.
    pub since: Option<i64>,
}

/// The last error of a service, cleared by the next successful call.
#[derive(Default)]
pub struct Health(Mutex<Option<(String, i64)>>);

impl Health {
    pub fn ok(&self) {
        if let Ok(mut h) = self.0.lock() {
            *h = None;
        }
    }

    pub fn fail(&self, message: impl Into<String>) {
        if let Ok(mut h) = self.0.lock() {
            // Keep the time of the first failure while it keeps failing.
            let since = h
                .as_ref()
                .map_or_else(crate::sources::history::now_ms, |e| e.1);
            *h = Some((message.into(), since));
        }
    }

    pub fn status(
        &self,
        id: &'static str,
        name: &'static str,
        feature: &'static str,
        configured: bool,
    ) -> ServiceStatus {
        let error = self.0.lock().ok().and_then(|h| h.clone());
        let (state, message, since) = match (configured, error) {
            (false, _) => (State::Off, Some("Not configured".to_string()), None),
            (true, Some((m, t))) => (State::Error, Some(m), Some(t)),
            (true, None) => (State::Ok, None, None),
        };
        ServiceStatus {
            id,
            name,
            feature,
            state,
            message,
            since,
        }
    }
}

/// Short, user-facing reason for an HTTP failure of an external API.
pub fn reason(status: u16) -> &'static str {
    match status {
        400 | 401 | 403 => "API key rejected",
        402 => "Plan or credits exhausted",
        404 => "Model or resource not found",
        429 => "Quota exhausted",
        500..=599 => "Service down or overloaded",
        _ => "Unexpected error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_cleared_by_a_success() {
        let h = Health::default();
        assert_eq!(h.status("x", "X", "f", true).state, State::Ok);
        h.fail("API key rejected");
        let since = h.status("x", "X", "f", true).since;
        h.fail("API key rejected");
        let s = h.status("x", "X", "f", true);
        assert_eq!((s.state, s.since), (State::Error, since));
        h.ok();
        assert_eq!(h.status("x", "X", "f", true).state, State::Ok);
        assert_eq!(h.status("x", "X", "f", false).state, State::Off);
    }
}
