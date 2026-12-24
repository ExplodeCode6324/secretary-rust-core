//! WP06 #16 tests (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md).
//! Module assembly only; each module documents its own scope.

#[path = "wp06/fixture.rs"]
mod fixture;

#[path = "wp06/control.rs"]
mod control;

#[path = "wp06/versions.rs"]
mod versions;

#[path = "wp06/storage.rs"]
mod storage;

#[path = "wp06/recovery.rs"]
mod recovery;

#[path = "wp06/admission.rs"]
mod admission;

#[path = "wp06/live.rs"]
mod live;

#[path = "wp06/fields.rs"]
mod fields;

#[path = "wp06/text_fixture.rs"]
mod text_fixture;

#[path = "wp06/text_trial.rs"]
mod text_trial;

#[path = "wp06/text_fault.rs"]
mod text_fault;

#[path = "wp06/text_controls.rs"]
mod text_controls;

#[path = "wp06/text_bind.rs"]
mod text_bind;

#[path = "wp06/text_admission.rs"]
mod text_admission;

#[path = "wp06/text_paging.rs"]
mod text_paging;

#[path = "wp06/text_d02.rs"]
mod text_d02;

#[path = "wp06/text_d03.rs"]
mod text_d03;

#[path = "wp06/text_continuity.rs"]
mod text_continuity;
#[path = "wp06/text_contract.rs"]
mod text_contract;
#[path = "wp06/text_diagnostics.rs"]
mod text_diagnostics;
#[path = "wp06/text_prefix.rs"]
mod text_prefix;
#[path = "wp06/text_promise.rs"]
mod text_promise;
#[path = "wp06/text_replay.rs"]
mod text_replay;
#[path = "wp06/text_review.rs"]
mod text_review;
#[path = "wp06/text_roles.rs"]
mod text_roles;
#[path = "wp06/text_state.rs"]
mod text_state;
#[path = "wp06/text_unknown.rs"]
mod text_unknown;
#[path = "wp06/text_write.rs"]
mod text_write;
