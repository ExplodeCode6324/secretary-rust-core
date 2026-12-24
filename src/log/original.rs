//! Storage identities only. Recording an authorized request original is not
//! a provider slot, acceptance by Main, or permission to dispatch anything.
//! Each route owns one immutable source. The route tag in the canonical
//! intent distinguishes them even from an ordinary event with identical data.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputId {
    input: SourceId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallId {
    call: SourceId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputRef {
    pub id: InputId,
    pub receipt: Receipt,
    pub session: String,
    pub correlation: String,
    pub length: usize,
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallRef {
    pub id: CallId,
    pub receipt: Receipt,
    pub input: InputRef,
    pub stream: Stream,
    pub length: usize,
    pub digest: String,
}

/// Optional extension of the versioned append intent. Absent for an ordinary
/// append. A call always carries its exact immutable input, not a name.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Origin {
    Accept(SourceId),
    Text(Option<SourceId>, Option<crate::main::NoticeGrant>),
    Session(Box<crate::main::Change>),
    Turn(Box<crate::main_turn::Command>),
    Input,
    Call(Box<InputRef>),
}

impl Origin {
    pub(crate) fn parse(intent: &serde_json::Value) -> Result<Option<Self>> {
        if intent[1] != "log.append_events" {
            return Ok(None);
        }
        intent
            .get(4)
            .map(|v| serde_json::from_value(v.clone()).map_err(|_| Error::Domain))
            .transpose()
    }
}

impl InputRef {
    pub(crate) fn from_record(
        receipt: Receipt,
        session: String,
        correlation: CorrelationId<'_>,
        length: usize,
        digest: String,
    ) -> Self {
        Self {
            id: InputId {
                input: receipt.source_id.clone(),
            },
            receipt,
            session,
            correlation: correlation.into_string(),
            length,
            digest,
        }
    }

    pub(crate) fn request_entry(&self, stream: &Stream) -> Result<Entry> {
        if matches!(stream, Stream::System) {
            return Err(Error::Invalid);
        }
        Ok(Entry {
            stream: stream.clone(),
            author: Author::Environment,
            causes: vec![self.receipt.event_seq],
            dependencies: vec![Span {
                source: self.receipt.source_id.clone(),
                rev: 1,
                start: 0,
                end: self.length,
            }],
            correlation: Some(self.correlation.clone()),
            ..Entry::main("call.request")
        })
    }
}

/// An internal projection from an already authorized, keyed lookup.
pub(crate) enum Original {
    Input(Box<InputRef>),
    Call(Box<CallRef>),
}

impl CallRef {
    pub(crate) fn from_record(
        receipt: Receipt,
        input: InputRef,
        stream: Stream,
        length: usize,
        digest: String,
    ) -> Self {
        Self {
            id: CallId {
                call: receipt.source_id.clone(),
            },
            receipt,
            input,
            stream,
            length,
            digest,
        }
    }
}

impl Store {
    /// Store one authorized Main input. This does not implement main.accept.
    pub fn record_input(&self, token: &str, key: &str, text: &str) -> Result<Receipt> {
        self.record_batch(token, key, &[Entry::main(text)], Some(Origin::Input), None)
    }

    /// Whole, non-secret logical request bytes only. Authentication, raw
    /// response frames, provider state and external effects are out of scope.
    pub fn record_call(
        &self,
        token: &str,
        key: &str,
        input: &InputRef,
        stream: &Stream,
        request: &[u8],
    ) -> Result<Receipt> {
        if request.is_empty() {
            return Err(Error::Invalid);
        }
        self.record_batch(
            token,
            key,
            &[input.request_entry(stream)?],
            Some(Origin::Call(Box::new(input.clone()))),
            Some(request),
        )
    }
}

impl Handle<'_> {
    fn original(&self, key: &str) -> Result<Option<Original>> {
        let _scope = self.store.trace.operation("receipt", Some(key), None);
        self.store.io.original(&self.actor, CommandId::new(key)?)
    }

    pub fn input(&self, key: &str) -> Result<Option<InputRef>> {
        match self.original(key)? {
            Some(Original::Input(input)) => Ok(Some(*input)),
            Some(_) => Err(Error::Conflict),
            None => Ok(None),
        }
    }

    pub fn call(&self, key: &str) -> Result<Option<CallRef>> {
        match self.original(key)? {
            Some(Original::Call(call)) => Ok(Some(*call)),
            Some(_) => Err(Error::Conflict),
            None => Ok(None),
        }
    }

    /// A saved reference cannot replace a current grant. Check the full
    /// association, including the input and the intended stream, before CAS.
    pub fn call_original(&self, call: &CallRef) -> Result<Vec<u8>> {
        if self.call(&call.receipt.command_id)?.as_ref() != Some(call) {
            return Err(Error::Conflict);
        }
        self.attachment(&call.receipt.source_id)
    }

    pub fn input_original(&self, input: &InputRef) -> Result<Vec<u8>> {
        if self.input(&input.receipt.command_id)?.as_ref() != Some(input) {
            return Err(Error::Conflict);
        }
        let _scope = self
            .store
            .trace
            .operation("read", None, Some(&input.receipt.source_id));
        Ok(self
            .store
            .io
            .read_object(&self.actor, &input.receipt.source_id, Role::Text)?
            .1)
    }
}
