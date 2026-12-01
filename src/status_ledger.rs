//! Which status messages an operation's success may clear.

use std::collections::HashMap;
use std::hash::Hash;

/// Orders a window's status messages against the operations it submitted.
#[derive(Debug)]
pub struct StatusLedger<K> {
    messages: u64,
    /// Message count at the time each pending operation was submitted.
    pending: HashMap<K, u64>,
}

/// What is known about an operation that has just ended.
#[derive(Debug, PartialEq, Eq)]
pub struct Finished {
    /// A message appeared after the operation was submitted.
    pub has_newer_message: bool,
}

impl<K> Default for StatusLedger<K> {
    fn default() -> Self {
        Self {
            messages: 0,
            pending: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> StatusLedger<K> {
    pub fn generation(&self) -> u64 {
        self.messages
    }

    pub fn message_shown(&mut self) {
        self.messages += 1;
    }

    pub fn submitted(&mut self, operation: K) {
        self.pending.insert(operation, self.messages);
    }

    /// Returns `None` for an operation this window did not submit.
    pub fn finished(&mut self, operation: K) -> Option<Finished> {
        let at_submission = self.pending.remove(&operation)?;
        Some(Finished {
            has_newer_message: self.messages > at_submission,
        })
    }
}

#[cfg(test)]
mod tests;
