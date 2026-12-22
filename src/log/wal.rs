//! Passive checkpoint telemetry and admission. Reader age only describes
//! readers registered by this process. External readers remain unattributed.
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Instant;

static READERS: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

pub(crate) struct ReaderGuard {
    domain: String,
    start: Instant,
}

pub(crate) fn observe_reader(domain: &str) -> ReaderGuard {
    let start = Instant::now();
    READERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((domain.to_owned(), start));
    ReaderGuard {
        domain: domain.to_owned(),
        start,
    }
}

impl Drop for ReaderGuard {
    fn drop(&mut self) {
        let mut readers = READERS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = readers
            .iter()
            .position(|(id, t)| id == &self.domain && *t == self.start)
        {
            readers.swap_remove(i);
        }
    }
}
pub(crate) fn reader_age(domain: &str) -> Option<u64> {
    READERS
        .lock()
        .ok()?
        .iter()
        .filter(|(id, _)| id == domain)
        .map(|(_, t)| t.elapsed().as_millis().try_into().unwrap_or(u64::MAX))
        .max()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyReason {
    CheckpointBusy,
    Incomplete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalObservation {
    pub sample: WalSample,
    pub backlog: u64,
    pub advanced: Option<u64>,
    pub oldest_local_reader_ms: Option<u64>,
    pub busy_reason: Option<BusyReason>,
    pub state: WalState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WalSample {
    pub busy: bool,
    pub pages: u64,
    pub checkpointed: u64,
    /// Salt from the active WAL header. Truncate or change of salt ends
    /// the current progress window.
    pub generation: u64,
    pub tx_head: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WalState {
    #[default]
    Normal,
    Limited,
    Backoff,
}

#[derive(Default)]
pub struct WalMonitor {
    previous: Option<WalSample>,
    observation: Option<WalObservation>,
    since: u64,
    state: WalState,
}

impl WalMonitor {
    pub fn state(&self) -> WalState {
        self.state
    }
    pub fn update(&mut self, sample: WalSample, now_ms: u64, window_ms: u64) -> WalState {
        self.observe(
            sample,
            now_ms,
            window_ms,
            None,
            sample.busy.then_some(BusyReason::Incomplete),
        )
    }
    pub fn observation(&self) -> Option<WalObservation> {
        self.observation
    }
    pub(super) fn observe(
        &mut self,
        sample: WalSample,
        now_ms: u64,
        window_ms: u64,
        age: Option<u64>,
        busy_reason: Option<BusyReason>,
    ) -> WalState {
        let prev = self.previous.replace(sample);
        let advanced = prev
            .filter(|p| {
                p.generation == sample.generation
                    && p.pages <= sample.pages
                    && p.tx_head <= sample.tx_head
            })
            .and_then(|p| sample.checkpointed.checked_sub(p.checkpointed));
        match prev {
            None => self.state = WalState::Normal,
            Some(p)
                if p.generation != sample.generation
                    || p.checkpointed > sample.checkpointed
                    || p.pages > sample.pages
                    || p.tx_head > sample.tx_head =>
            {
                self.state = WalState::Normal;
                self.since = now_ms;
            }
            Some(p)
                if sample.checkpointed > p.checkpointed || sample.checkpointed == sample.pages =>
            {
                self.state = WalState::Normal;
            }
            Some(p) if self.state == WalState::Normal && sample.tx_head > p.tx_head => {
                self.since = now_ms;
                self.state = WalState::Limited;
            }
            Some(_)
                if self.state == WalState::Limited
                    && now_ms.saturating_sub(self.since) >= window_ms =>
            {
                self.state = WalState::Backoff;
            }
            _ => {}
        }
        self.observation = Some(WalObservation {
            sample,
            backlog: sample.pages.saturating_sub(sample.checkpointed),
            advanced,
            oldest_local_reader_ms: age,
            busy_reason,
            state: self.state,
        });
        self.state
    }
    pub fn admit(&self) -> Result<()> {
        if self.state == WalState::Normal {
            Ok(())
        } else {
            Err(Error::Busy)
        }
    }
}
