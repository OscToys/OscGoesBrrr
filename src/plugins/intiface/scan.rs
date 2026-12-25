//! One outstanding scan request at a time. A scan starts when the engine
//! accepts it, so a rejection never schedules a spurious StopScanning.
use anyhow::Result;
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(1);
const SCAN: Duration = Duration::from_secs(10);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Start,
    Stop,
}

impl Command {
    fn name(self) -> &'static str {
        match self {
            Self::Start => "StartScanning",
            Self::Stop => "StopScanning",
        }
    }
}

pub(super) struct Scanner {
    command: Command,
    deadline: Instant,
    pending: Option<u32>,
}

impl Scanner {
    pub fn new(now: Instant) -> Self {
        Self {
            command: Command::Start,
            deadline: now + RETRY,
            pending: None,
        }
    }

    /// Returns the expired request ID, if any, for the session log.
    pub fn tick(
        &mut self,
        now: Instant,
        send: impl FnOnce(&'static str) -> Result<u32>,
    ) -> Result<Option<u32>> {
        if now < self.deadline {
            return Ok(None);
        }
        if let Some(id) = self.pending {
            *self = Self::new(now);
            return Ok(Some(id));
        }
        self.pending = Some(send(self.command.name())?);
        self.deadline = now + RESPONSE_TIMEOUT;
        Ok(None)
    }

    pub fn reply(&mut self, id: u32, accepted: bool, now: Instant) {
        if self.pending != Some(id) {
            return;
        }
        *self = if accepted && self.command == Command::Start {
            Self {
                command: Command::Stop,
                deadline: now + SCAN,
                pending: None,
            }
        } else {
            Self::new(now)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expect(scanner: &mut Scanner, at: Instant, command: &'static str, id: u32) {
        let mut sent = None;
        scanner
            .tick(at, |name| {
                sent = Some(name);
                Ok(id)
            })
            .unwrap();
        assert_eq!(sent, Some(command));
    }

    #[test]
    fn only_a_matching_acknowledgement_starts_the_scan_timer() {
        let start = Instant::now();
        let mut scan = Scanner::new(start);
        expect(&mut scan, start + RETRY, "StartScanning", 3);
        scan.reply(4, true, start + RETRY);
        let accepted = start + Duration::from_secs(4);
        scan.reply(3, true, accepted);
        scan.tick(start + RETRY + SCAN, |_| panic!("stopped early"))
            .unwrap();
        expect(&mut scan, accepted + SCAN, "StopScanning", 5);
        scan.reply(5, true, accepted + SCAN);
        expect(&mut scan, accepted + SCAN + RETRY, "StartScanning", 6);
    }

    #[test]
    fn rejected_and_timed_out_requests_retry_and_ignore_late_replies() {
        let mut at = Instant::now();
        let mut scan = Scanner::new(at);
        at += RETRY;
        expect(&mut scan, at, "StartScanning", 1);
        scan.reply(1, false, at);
        scan.tick(at, |_| panic!("retried immediately")).unwrap();
        at += RETRY;
        expect(&mut scan, at, "StartScanning", 2);
        at += RESPONSE_TIMEOUT;
        assert_eq!(scan.tick(at, |_| unreachable!()).unwrap(), Some(2));
        at += RETRY;
        expect(&mut scan, at, "StartScanning", 3);
        scan.reply(2, true, at);
        scan.reply(3, false, at);
        expect(&mut scan, at + RETRY, "StartScanning", 4);
    }
}
