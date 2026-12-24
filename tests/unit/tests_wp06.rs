//! WP06 #16 S1 tests (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md).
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
