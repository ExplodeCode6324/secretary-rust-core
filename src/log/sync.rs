//! Watermarks advance only between entire transactions. The consumer installs
//! complete frames or discards its projection and requests a fresh snapshot.
use super::{Filter, Member, list_digest};
use crate::Handle;
use crate::types::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub members: Vec<Member>,
    pub watermark: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncBatch {
    pub transactions: Vec<Vec<Member>>,
    pub watermark: String,
    pub invalidated: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Watermark {
    tx: u64,
    event: u64,
    grant: u64,
    visibility: u64,
    scope: String,
    prefix: String,
}

impl Handle<'_> {
    fn projection(&self, filter: &Filter) -> Result<(Snapshot, Watermark)> {
        self.store.admit_list()?;
        let io = &self.store.io;
        let view = io.view(&self.actor)?;
        let members = io.members(&self.actor, filter, view.upper, None)?;
        let state = Watermark {
            tx: view.tx,
            event: view.upper,
            grant: view.grant,
            visibility: view.visibility,
            scope: digest(&serde_json::to_vec(filter).map_err(|_| Error::Invalid)?),
            prefix: list_digest(&members),
        };
        let watermark = view.sign("sync", &state)?;
        view.check(&io.view(&self.actor)?)?;
        Ok((Snapshot { members, watermark }, state))
    }
    pub fn snapshot(&self, filter: &Filter) -> Result<Snapshot> {
        let _scope = self.store.trace.operation("snapshot", None, None);
        Ok(self.projection(filter)?.0)
    }

    pub fn sync(&self, filter: &Filter, watermark: &str, max_frame: usize) -> Result<SyncBatch> {
        let _scope = self.store.trace.operation("sync", None, None);
        let view = self.store.io.view(&self.actor)?;
        let old: Watermark = view.parse("sync", watermark)?;
        let (snap, now) = self.projection(filter)?;
        if old.grant != now.grant
            || old.visibility != now.visibility
            || old.scope != now.scope
            || old.tx > now.tx
            || old.event > now.event
        {
            return Err(Error::ResyncRequired);
        }
        let offset = snap.members.partition_point(|m| m.tx_seq <= old.tx);
        if list_digest(&snap.members[..offset]) != old.prefix
            || snap.members[offset..]
                .iter()
                .any(|m| m.event_seq <= old.event)
        {
            return Err(Error::ResyncRequired);
        }
        let mut transactions = Vec::new();
        for frame in snap.members[offset..].chunk_by(|a, b| a.tx_seq == b.tx_seq) {
            let n = serde_json::to_vec(frame).map_err(|_| Error::Invalid)?.len();
            if n > max_frame {
                return Ok(SyncBatch {
                    transactions: vec![],
                    watermark: watermark.into(),
                    invalidated: true,
                });
            }
            transactions.push(frame.to_vec());
        }
        view.check(&self.store.io.view(&self.actor)?)?;
        Ok(SyncBatch {
            transactions,
            watermark: snap.watermark,
            invalidated: false,
        })
    }
}

impl Handle<'_> {
    /// Install all transactions together. Never trust an unsigned list of
    /// edits even when its claimed new watermark is authentic.
    pub fn apply_sync(
        &self,
        filter: &Filter,
        cache: &mut Option<Snapshot>,
        batch: &SyncBatch,
    ) -> Result<()> {
        let _scope = self.store.trace.operation("apply_sync", None, None);
        let previous = cache.take().ok_or(Error::ResyncRequired)?;
        if batch.invalidated {
            return Err(Error::ResyncRequired);
        }
        let view = self.store.io.view(&self.actor)?;
        let old: Watermark = view.parse("sync", &previous.watermark)?;
        let target: Watermark = view.parse("sync", &batch.watermark)?;
        let (current, state) = self.projection(filter)?;
        let prefix = |w: &Watermark| -> Result<&[Member]> {
            let n = current.members.partition_point(|m| m.tx_seq <= w.tx);
            let slice = &current.members[..n];
            if w.scope != state.scope
                || w.grant != state.grant
                || w.visibility != state.visibility
                || w.tx > state.tx
                || w.event > state.event
                || list_digest(slice) != w.prefix
                || slice.last().is_some_and(|m| m.event_seq > w.event)
            {
                return Err(Error::ResyncRequired);
            }
            Ok(slice)
        };
        let prior = prefix(&old)?;
        let next = prefix(&target)?;
        if prior != previous.members {
            return Err(Error::ResyncRequired);
        }
        let mut frames = next.chunk_by(|a, b| a.tx_seq == b.tx_seq);
        if target.tx <= old.tx {
            // A duplicate must still be an exact suffix of a proven history.
            if !frames.rev().take(batch.transactions.len()).eq(batch
                .transactions
                .iter()
                .rev()
                .map(Vec::as_slice))
            {
                return Err(Error::ResyncRequired);
            }
            *cache = Some(previous);
        } else {
            if !frames
                .by_ref()
                .filter(|t| t[0].tx_seq > old.tx)
                .eq(batch.transactions.iter().map(Vec::as_slice))
            {
                return Err(Error::ResyncRequired);
            }
            *cache = Some(Snapshot {
                members: next.to_vec(),
                watermark: batch.watermark.clone(),
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestrictedMember {
    pub transaction: String,
    pub event: String,
    pub source: String,
    pub author: super::Author,
    pub length: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestrictedSnapshot {
    pub members: Vec<RestrictedMember>,
    pub watermark: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestrictedBatch {
    pub transactions: Vec<Vec<RestrictedMember>>,
    pub watermark: String,
    pub invalidated: bool,
}

impl Handle<'_> {
    /// A peer with a restricted projection never receives an encoded raw
    /// sequence or a domain-wide watermark. Rebuild its prefix from the
    /// authorized transactions alone, so hidden writes leave no visible gap.
    fn restricted(
        &self,
        filter: &Filter,
        from: Option<&str>,
        max_frame: usize,
    ) -> Result<RestrictedBatch> {
        let view = self.store.io.view(&self.actor)?;
        let (snapshot, state) = self.projection(filter)?;
        let key = (&state.scope, state.grant, state.visibility);
        let mut watermark = view.marker("restricted", &key)?;
        let mut matched = from.is_none_or(|v| v == watermark);
        let mut transactions = Vec::new();
        for frame in snapshot.members.chunk_by(|a, b| a.tx_seq == b.tx_seq) {
            let transaction = view.marker("tx", &(key, frame[0].tx_seq))?;
            let mut members = Vec::with_capacity(frame.len());
            for member in frame {
                members.push(RestrictedMember {
                    transaction: transaction.clone(),
                    event: view.marker("event", &(key, member.event_seq))?,
                    source: view.marker("source", &(key, &member.source))?,
                    author: member.author,
                    length: member.length,
                });
            }
            watermark = view.marker("restricted-next", &(&watermark, list_digest(frame)))?;
            if matched {
                if serde_json::to_vec(&members)
                    .map_err(|_| Error::Invalid)?
                    .len()
                    > max_frame
                {
                    return Ok(RestrictedBatch {
                        transactions: Vec::new(),
                        watermark: from.unwrap_or_default().into(),
                        invalidated: true,
                    });
                }
                transactions.push(members);
            } else if from.is_some_and(|v| v == watermark) {
                matched = true;
            }
        }
        if !matched {
            return Err(Error::ResyncRequired);
        }
        view.check(&self.store.io.view(&self.actor)?)?;
        Ok(RestrictedBatch {
            transactions,
            watermark,
            invalidated: false,
        })
    }

    pub fn restricted_snapshot(&self, filter: &Filter) -> Result<RestrictedSnapshot> {
        let _scope = self
            .store
            .trace
            .operation("restricted_snapshot", None, None);
        let batch = self.restricted(filter, None, usize::MAX)?;
        Ok(RestrictedSnapshot {
            members: batch.transactions.into_iter().flatten().collect(),
            watermark: batch.watermark,
        })
    }

    pub fn restricted_sync(
        &self,
        filter: &Filter,
        watermark: &str,
        max_frame: usize,
    ) -> Result<RestrictedBatch> {
        let _scope = self.store.trace.operation("restricted_sync", None, None);
        self.restricted(filter, Some(watermark), max_frame)
    }
}
