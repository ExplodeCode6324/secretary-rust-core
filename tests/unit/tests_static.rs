//! WP04-D static architecture and boundary checks: d04 (1 control + 6 negative edges).
//!
//! Verifies inward-port composition, absence of SQL/client/model/cross-table/write
//! leaks in inner layers, private ChangeSet construction, and absence of client or
//! adapter write connections directly against the crate source tree and Cargo.toml.
//! No new dependencies; pure static inspection plus type-boundary assertions.

use crate::types::Error;
use crate::{Handle, Store};
use std::fs;
use std::path::{Path, PathBuf};

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_src(rel: &str) -> String {
    let p = crate_root().join(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

/// Strips `//` line comments, `/* ... */` block comments (nested), and string
/// literals so static dependency checks inspect actual Rust code tokens rather
/// than documentation comments or prose.
fn strip_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str("\"\"");
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Lists all production `.rs` files under `src/`, excluding test modules (`tests*`, `probe.rs`).
fn prod_rs_files() -> Vec<(String, String)> {
    let src_dir = crate_root().join("src");
    let mut out = Vec::new();
    let mut stack = vec![src_dir.clone()];
    while let Some(dir) = stack.pop() {
        for entry in
            fs::read_dir(&dir).unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy();
            if path.is_dir() {
                if name == "tests" {
                    continue;
                }
                stack.push(path);
            } else if name.ends_with(".rs") && !name.starts_with("tests") && name != "probe.rs" {
                let rel = path
                    .strip_prefix(&src_dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = fs::read_to_string(&path).unwrap();
                out.push((format!("src/{rel}"), text));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn find_forbidden<'a>(code: &str, patterns: &[&'a str]) -> Vec<&'a str> {
    patterns
        .iter()
        .copied()
        .filter(|pat| code.contains(pat))
        .collect()
}

/// Positive self-check ensuring our static scanner actually catches a real
/// violation before trusting any negative result.
fn assert_scanner_catches(sample_violation: &str, patterns: &[&str], label: &str) {
    let stripped = strip_comments_and_strings(sample_violation);
    let hits = find_forbidden(&stripped, patterns);
    assert!(
        !hits.is_empty(),
        "{label}: static scanner failed to detect synthetic violation"
    );
}

fn check_file_clean(rel: &str, patterns: &[&str], variant: &str) {
    let raw = read_src(rel);
    let code = strip_comments_and_strings(&raw);
    let hits = find_forbidden(&code, patterns);
    assert!(
        hits.is_empty(),
        "{variant}: forbidden dependency/call {hits:?} found in {rel}"
    );
}

/// Normalizes whitespace and rustfmt-style multiline punctuation so trait/function
/// signature checks tolerate formatting wraps without relaxing parameter types or lifetimes.
fn normalize_sig(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(",)", ")")
        .replace("< ", "<")
        .replace(" >", ">")
}

fn has_normalized_sig(code: &str, expected: &str) -> bool {
    normalize_sig(code).contains(&normalize_sig(expected))
}

/// Verifies a single-field tuple struct `struct_header ( ... );` has a strictly
/// private field matching `expected_inner` (no `pub`, `pub(crate)`, `pub(super)`, etc.).
fn check_private_tuple_struct(
    code: &str,
    struct_header: &str,
    expected_inner: &str,
) -> Result<(), String> {
    let norm = normalize_sig(code);
    let header_norm = normalize_sig(struct_header);
    let start = norm
        .find(&header_norm)
        .ok_or_else(|| format!("missing tuple struct {struct_header:?}"))?;
    let rest = norm[start + header_norm.len()..].trim_start();
    if !rest.starts_with('(') {
        return Err(format!(
            "expected tuple struct parens after {struct_header:?}"
        ));
    }
    let close = rest
        .find(')')
        .ok_or_else(|| format!("unclosed tuple struct parens for {struct_header:?}"))?;
    let inner = rest[1..close].trim();
    if inner.starts_with("pub") && inner[3..].starts_with(|c: char| c.is_whitespace() || c == '(') {
        return Err(format!("non-private tuple struct field {inner:?}"));
    }
    if inner != normalize_sig(expected_inner) {
        return Err(format!(
            "tuple struct field mismatch for {struct_header:?}: expected {expected_inner:?}, found {inner:?}"
        ));
    }
    Ok(())
}

fn extract_braced_block<'a>(code: &'a str, anchor: &str) -> Option<&'a str> {
    let start = code.find(anchor)?;
    let rest = &code[start + anchor.len()..];
    let open = rest.find('{')?;
    let bytes = rest.as_bytes();
    let mut depth = 0usize;
    for (i, &b) in bytes[open..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[open + 1..open + i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Verifies every field inside `struct_header { ... }` is strictly private (no `pub`,
/// `pub(crate)`, `pub(super)`, or `pub(in ...)`) and matches `expected_fields`.
fn check_private_struct_fields(
    code: &str,
    struct_header: &str,
    expected_fields: &[&str],
) -> Result<(), String> {
    let body = extract_braced_block(code, struct_header)
        .ok_or_else(|| format!("missing struct {struct_header:?}"))?;
    let mut found = Vec::new();
    for raw in body.split(',') {
        let mut s = raw.trim();
        while s.starts_with("#[") {
            let end = s
                .find(']')
                .ok_or_else(|| format!("unclosed attr in {s:?}"))?;
            s = s[end + 1..].trim();
        }
        if s.is_empty() {
            continue;
        }
        let Some((lhs, _rhs)) = s.split_once(':') else {
            return Err(format!("unexpected struct item {s:?}"));
        };
        let lhs = lhs.trim();
        // A strictly private field has no visibility prefix (`pub`, `pub(crate)`, `pub(super)`, etc.).
        if lhs.starts_with("pub") && lhs[3..].starts_with(|c: char| c.is_whitespace() || c == '(') {
            return Err(format!("non-private field declaration {lhs:?}"));
        }
        if !lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("unexpected tokens before field name {lhs:?}"));
        }
        found.push(lhs);
    }
    if found.as_slice() != expected_fields {
        return Err(format!(
            "struct fields mismatch: expected {expected_fields:?}, found {found:?}"
        ));
    }
    Ok(())
}

/// Returns the names of every `fn` in `code` whose body constructs `struct_name { ... }`
/// (or `Self { ... }` inside `impl struct_name`).
fn find_struct_constructors(code: &str, struct_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let literal = format!("{struct_name} {{");
    let literal_tight = format!("{struct_name}{{");
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_impl_target = false;
    let mut impl_end = 0usize;
    while i < len {
        if in_impl_target && i >= impl_end {
            in_impl_target = false;
        }
        let rest = &code[i..];
        if rest.starts_with("impl")
            && rest[4..].starts_with(|c: char| c.is_whitespace() || c == '<')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && let Some(open) = rest.find('{')
        {
            let header = &rest[..open];
            if header.contains(struct_name)
                && !header.contains(" for ")
                && let Some(block) = extract_braced_block(rest, header)
            {
                in_impl_target = true;
                impl_end = i + open + 1 + block.len() + 1;
            }
        }
        if rest.starts_with("fn ")
            && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_'))
        {
            let after_fn = &rest[3..];
            let name_len = after_fn
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            if name_len > 0 {
                let fn_name = &after_fn[..name_len];
                if let Some(open) = after_fn.find('{') {
                    let sig = &after_fn[..open];
                    if !sig.contains(';')
                        && let Some(body) = extract_braced_block(after_fn, sig)
                    {
                        let constructs_named =
                            body.contains(&literal) || body.contains(&literal_tight);
                        let constructs_self =
                            in_impl_target && (body.contains("Self {") || body.contains("Self{"));
                        if constructs_named || constructs_self {
                            out.push(fn_name.to_owned());
                        }
                        i += 3 + open + 1 + body.len() + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// Finds plain `pub use ...;` exposing `forbidden_uses` or `pub mod <ident>` exposing
/// `forbidden_mods`, distinguishing `pub` from crate-private `pub(crate)` / `pub(super)`.
fn find_public_reexports(
    code: &str,
    forbidden_uses: &[&str],
    forbidden_mods: &[&str],
) -> Vec<String> {
    let mut hits = Vec::new();
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        let rest = &code[i..];
        let boundary = i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_');
        if boundary && rest.starts_with("pub") {
            let after_pub = &rest[3..];
            // Only plain `pub` (followed by whitespace, not `(` like `pub(crate)`).
            if after_pub.starts_with(char::is_whitespace) {
                let trimmed = after_pub.trim_start();
                if let Some(after_use) = trimmed.strip_prefix("use")
                    && after_use.starts_with(char::is_whitespace)
                {
                    if let Some(semi) = after_use.find(';') {
                        let stmt = &after_use[..semi];
                        for &ident in forbidden_uses {
                            if contains_ident(stmt, ident) {
                                hits.push(format!("pub use {stmt} (matches {ident})"));
                            }
                        }
                    }
                } else if let Some(after_mod) = trimmed.strip_prefix("mod")
                    && after_mod.starts_with(char::is_whitespace)
                {
                    let mod_name: String = after_mod
                        .trim_start()
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if forbidden_mods.contains(&mod_name.as_str()) {
                        hits.push(format!("pub mod {mod_name}"));
                    }
                }
            }
        }
        i += 1;
    }
    hits
}

fn contains_ident(text: &str, ident: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = text[start..].find(ident) {
        let abs = start + pos;
        let left_ok = abs == 0
            || !text.as_bytes()[abs - 1].is_ascii_alphanumeric()
                && text.as_bytes()[abs - 1] != b'_';
        let end = abs + ident.len();
        let right_ok = end == text.len()
            || !text.as_bytes()[end].is_ascii_alphanumeric() && text.as_bytes()[end] != b'_';
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

#[test]
fn t01_04_tx_cut_d04_build_ports_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_ports_none_c_normal_wp04";
    // Positive negative-control self-checks for our structural scanners:
    // 1) Distinguish real private vs `pub` / `pub(crate)` / `pub(super)` struct fields.
    assert!(
        check_private_struct_fields(
            "pub(crate) struct ChangeSet { pub text: Object, attachment: Option<Object>, canonical: Vec<u8>, intent: String, }",
            "pub(crate) struct ChangeSet",
            &["text", "attachment", "canonical", "intent"],
        )
        .is_err(),
        "{V}: scanner must reject pub field on ChangeSet"
    );
    assert!(
        check_private_struct_fields(
            "pub(crate) struct ChangeSet { pub(crate) text: Object, attachment: Option<Object>, canonical: Vec<u8>, intent: String, }",
            "pub(crate) struct ChangeSet",
            &["text", "attachment", "canonical", "intent"],
        )
        .is_err(),
        "{V}: scanner must reject pub(crate) field on ChangeSet"
    );
    assert!(
        check_private_struct_fields(
            "pub(crate) struct ChangeSet { text: Object, attachment: Option<Object>, canonical: Vec<u8>, pub(super) intent: String, }",
            "pub(crate) struct ChangeSet",
            &["text", "attachment", "canonical", "intent"],
        )
        .is_err(),
        "{V}: scanner must reject pub(super) field on ChangeSet"
    );
    // 2) Catch an added constructor bypassing `decide()` (free fn or `impl ChangeSet` method).
    assert_eq!(
        find_struct_constructors(
            "pub(crate) fn decide() -> ChangeSet { ChangeSet { text } }\npub(crate) fn forge() -> ChangeSet { ChangeSet { text } }",
            "ChangeSet",
        ),
        vec!["decide", "forge"],
        "{V}: scanner must catch extra free constructor for ChangeSet"
    );
    assert_eq!(
        find_struct_constructors(
            "impl ChangeSet { pub(crate) fn raw() -> Self { Self { text } } }",
            "ChangeSet",
        ),
        vec!["raw"],
        "{V}: scanner must catch impl ChangeSet Self{{}} bypass constructor"
    );
    // 3) Catch cross-file `pub use` / `pub mod` while distinguishing `pub(crate) use`.
    assert!(
        !find_public_reexports("pub use crate::domain::ChangeSet;", &["ChangeSet"], &[]).is_empty(),
        "{V}: scanner must catch pub use ChangeSet"
    );
    assert!(
        !find_public_reexports("pub mod sqlite;", &[], &["sqlite"]).is_empty(),
        "{V}: scanner must catch pub mod sqlite"
    );
    assert!(
        find_public_reexports(
            "pub(crate) use crate::domain::ChangeSet;",
            &["ChangeSet"],
            &[]
        )
        .is_empty(),
        "{V}: scanner must distinguish pub(crate) use from public pub use"
    );
    // 4) Tolerate rustfmt multiline signature wraps while rejecting wrong ID types/lifetimes.
    assert!(
        has_normalized_sig(
            "fn commit(\n    &self,\n    actor: &Principal,\n    key: CommandId<'_>,\n    change: &ChangeSet,\n) -> Result<Receipt>;",
            "fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt>;",
        ),
        "{V}: signature check must tolerate rustfmt multiline wrapping and trailing comma"
    );
    assert!(
        has_normalized_sig(
            "fn begin_recovery(&self, actor: &Principal, key: CommandId<'_>, intent: &str)\n    -> Result<String>;",
            "fn begin_recovery(&self, actor: &Principal, key: CommandId<'_>, intent: &str) -> Result<String>;",
        ),
        "{V}: signature check must tolerate rustfmt wrapped return arrow"
    );
    assert!(
        !has_normalized_sig(
            "fn commit(&self, actor: &Principal, key: &str, change: &ChangeSet) -> Result<Receipt>;",
            "fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt>;",
        ),
        "{V}: signature check must reject legacy &str key parameter"
    );
    assert!(
        !has_normalized_sig(
            "fn commit(&self, actor: &Principal, key: CorrelationId<'_>, change: &ChangeSet) -> Result<Receipt>;",
            "fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt>;",
        ),
        "{V}: signature check must reject CorrelationId substituted for CommandId"
    );
    assert!(
        check_private_tuple_struct(
            "pub(crate) struct CommandId<'a>(&'a str);",
            "pub(crate) struct CommandId<'a>",
            "&'a str",
        )
        .is_ok(),
        "{V}: private CommandId tuple struct must pass"
    );
    assert!(
        check_private_tuple_struct(
            "pub(crate) struct CommandId<'a>(pub &'a str);",
            "pub(crate) struct CommandId<'a>",
            "&'a str",
        )
        .is_err(),
        "{V}: scanner must reject pub field on CommandId"
    );
    assert!(
        check_private_tuple_struct(
            "pub(crate) struct CorrelationId<'a>(pub(crate) Cow<'a, str>);",
            "pub(crate) struct CorrelationId<'a>",
            "Cow<'a, str>",
        )
        .is_err(),
        "{V}: scanner must reject pub(crate) field on CorrelationId"
    );

    // 1. Composition root in src/lib.rs wires sqlite into Store; no production file
    //    publicly exposes ChangeSet, UnitOfWork, sqlite, domain, files, Local, or rusqlite.
    let lib = strip_comments_and_strings(&read_src("src/lib.rs"));
    assert!(
        lib.contains("crate::sqlite::create") && lib.contains("crate::sqlite::open"),
        "{V}: composition root must wire sqlite::create and sqlite::open"
    );
    let forbidden_uses = [
        "ChangeSet",
        "UnitOfWork",
        "sqlite",
        "domain",
        "files",
        "Local",
        "rusqlite",
    ];
    let forbidden_mods = [
        "sqlite",
        "domain",
        "files",
        "application",
        "marker",
        "backup",
    ];
    for (rel, text) in prod_rs_files() {
        let code = strip_comments_and_strings(&text);
        let leaks = find_public_reexports(&code, &forbidden_uses, &forbidden_mods);
        assert!(
            leaks.is_empty(),
            "{V}: forbidden public export {leaks:?} in {rel}"
        );
        let norm = normalize_sig(&code);
        for alias in [
            "type CommandId =",
            "type CommandId=",
            "type CorrelationId =",
            "type CorrelationId=",
            "type SourceId =",
            "type SourceId=",
        ] {
            assert!(
                !norm.contains(alias),
                "{V}: nominal ID type must not be aliased ({alias:?}) in {rel}"
            );
        }
        if rel != "src/domain.rs" {
            assert!(
                !code.contains("ChangeSet {") && !code.contains("ChangeSet{"),
                "{V}: ChangeSet literal constructed outside src/domain.rs in {rel}"
            );
        }
    }

    // 2. Domain layer (src/domain.rs:49) defines strictly private 4-field ChangeSet
    //    whose sole constructor in the entire crate is domain::decide().
    let domain = strip_comments_and_strings(&read_src("src/domain.rs"));
    check_private_struct_fields(
        &domain,
        "pub(crate) struct ChangeSet",
        &["text", "attachment", "canonical", "intent"],
    )
    .unwrap_or_else(|e| panic!("{V}: src/domain.rs ChangeSet field visibility violated: {e}"));
    let ctors = find_struct_constructors(&domain, "ChangeSet");
    assert_eq!(
        ctors,
        vec!["decide"],
        "{V}: ChangeSet must only be constructed by domain::decide(), found {ctors:?}"
    );

    // 3. Application layer defines inward port UnitOfWork: LogPort and routes every
    //    ChangeSet installation through UnitOfWork::commit(&ChangeSet).
    let app = strip_comments_and_strings(&read_src("src/application.rs"));
    assert!(
        app.contains("pub(crate) trait UnitOfWork: crate::log::LogPort"),
        "{V}: application must define inward port UnitOfWork extending LogPort"
    );
    let uow = extract_braced_block(&app, "pub(crate) trait UnitOfWork: crate::log::LogPort")
        .unwrap_or_else(|| panic!("{V}: missing trait UnitOfWork block"));
    assert!(
        has_normalized_sig(
            uow,
            "fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt>;"
        ),
        "{V}: UnitOfWork::commit must require CommandId<'_> and a domain-approved &ChangeSet"
    );
    assert_eq!(
        app.matches("io.commit(").count(),
        1,
        "{V}: application must have a single ChangeSet installation point (install_append -> io.commit)"
    );
    assert!(
        app.contains("domain::decide") && app.contains("self.install_append("),
        "{V}: application must call domain::decide and install through install_append"
    );
    let queue_code = strip_comments_and_strings(&read_src("src/queue.rs"));
    assert!(
        queue_code.contains("crate::domain::decide(") && queue_code.contains(".append_prepared("),
        "{V}: queue prepared path must build ChangeSet via domain::decide before append_prepared"
    );

    // 4. Type-boundary check (src/application.rs:81): Handle<'a> borrows &'a Store,
    //    while token: &'b str has an independent lifetime; no raw SQL connection exposed.
    let _: for<'a, 'b> fn(&'a Store, &'b str) -> Result<Handle<'a>, Error> = Store::authenticate;
    let _: fn(&Path) -> Result<Store, Error> = Store::open;

    // 5. Distinct nominal ID types (CommandId, CorrelationId, SourceId) and real
    //    port/validation paths.
    assert_ne!(
        std::any::TypeId::of::<crate::types::CommandId<'static>>(),
        std::any::TypeId::of::<crate::types::CorrelationId<'static>>(),
        "{V}: CommandId and CorrelationId must be distinct nominal types"
    );
    assert_ne!(
        std::any::TypeId::of::<crate::types::CommandId<'static>>(),
        std::any::TypeId::of::<crate::types::SourceId>(),
        "{V}: CommandId and SourceId must be distinct nominal types"
    );
    assert_ne!(
        std::any::TypeId::of::<crate::types::CorrelationId<'static>>(),
        std::any::TypeId::of::<crate::types::SourceId>(),
        "{V}: CorrelationId and SourceId must be distinct nominal types"
    );

    let types_code = strip_comments_and_strings(&read_src("src/types.rs"));
    check_private_tuple_struct(&types_code, "pub(crate) struct CommandId<'a>", "&'a str")
        .unwrap_or_else(|e| panic!("{V}: src/types.rs CommandId violated: {e}"));
    check_private_tuple_struct(
        &types_code,
        "pub(crate) struct CorrelationId<'a>",
        "Cow<'a, str>",
    )
    .unwrap_or_else(|e| panic!("{V}: src/types.rs CorrelationId violated: {e}"));
    assert!(
        has_normalized_sig(&types_code, "pub struct SourceId(pub(crate) String);"),
        "{V}: SourceId must remain a distinct nominal struct in src/types.rs"
    );

    for sig in [
        "fn begin_recovery(&self, actor: &Principal, key: CommandId<'_>, intent: &str) -> Result<String>;",
        "fn preflight(&self, actor: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>>;",
        "fn lookup(&self, actor: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>>;",
        "fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt>;",
        "fn set_read(&self, admin: &Principal, source: &SourceId, allow: bool, expected: Option<u64>) -> Result<u64>;",
        "fn verified_page(&self, source: &SourceId, attachment: bool, nonempty: bool) -> Result<()>;",
        "fn read_object(&self, actor: &Principal, source: &SourceId, role: Role) -> Result<(Object, Vec<u8>)>;",
        "fn backup_object(&self, actor: &Principal, backup: &crate::Backup, source: &SourceId, role: Role, repair: bool) -> Result<Vec<u8>>;",
    ] {
        assert!(
            has_normalized_sig(uow, sig),
            "{V}: UnitOfWork missing expected nominal ID port signature: {sig}"
        );
    }

    let log_code = strip_comments_and_strings(&read_src("src/log.rs"));
    let log_port = extract_braced_block(&log_code, "pub(crate) trait LogPort")
        .unwrap_or_else(|| panic!("{V}: missing trait LogPort block in src/log.rs"));
    for sig in [
        "fn original(&self, p: &Principal, key: CommandId<'_>) -> Result<Option<Original>>;",
        "fn withdraw(&self, w: &Principal, key: CommandId<'_>, request: &Withdrawal<'_>) -> Result<Receipt>;",
        "fn withdraw_receipt(&self, w: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>>;",
        "fn append_batch(&self, p: &Principal, key: CommandId<'_>, batch: &Batch<'_>) -> Result<Receipt>;",
        "fn grant_withdraw(&self, g: &Principal, token: &str, source: &SourceId, allow: bool) -> Result<u64>;",
        "fn withdrawal_revision(&self, w: &Principal, source: &SourceId) -> Result<u64>;",
        "fn current_version(&self, principal: &str, source: &SourceId) -> Result<u64>;",
    ] {
        assert!(
            has_normalized_sig(log_port, sig),
            "{V}: LogPort missing expected nominal ID port signature: {sig}"
        );
    }

    let log_sql = strip_comments_and_strings(&read_src("src/log_sql.rs"));
    let (cmd_s, _cmd_e, cmd_body) = extract_fn_span(&log_sql, "fn command(")
        .unwrap_or_else(|| panic!("{V}: missing fn command in src/log_sql.rs"));
    let cmd_open = log_sql[cmd_s..]
        .find('{')
        .unwrap_or_else(|| panic!("{V}: missing body brace for fn command"));
    let cmd_sig = &log_sql[cmd_s..cmd_s + cmd_open];
    assert!(
        has_normalized_sig(cmd_sig, "key: CommandId<'_>"),
        "{V}: log_sql::command must accept CommandId<'_>"
    );
    assert!(
        has_normalized_sig(
            cmd_body,
            "CommandId::new(&receipt.command_id).map_err(|_| Error::Domain)? != key"
        ),
        "{V}: log_sql::command must verify bound CommandId on replay/install"
    );
    let (_, _, verify_body) = extract_fn_span(&log_sql, "pub(crate) fn verify_input(")
        .unwrap_or_else(|| panic!("{V}: missing fn verify_input in src/log_sql.rs"));
    assert!(
        verify_body.contains("CommandId::new(&r.command_id)")
            && verify_body.contains("CorrelationId::new(")
            && verify_body.contains("InputRef::from_record("),
        "{V}: log_sql::verify_input must rebuild and validate CommandId and CorrelationId"
    );
    let (_, _, members_body) = extract_fn_span(&log_sql, "fn members(")
        .unwrap_or_else(|| panic!("{V}: missing fn members in src/log_sql.rs"));
    assert!(
        members_body.contains("CorrelationId::new"),
        "{V}: log_sql::members must validate CorrelationId"
    );

    let original_code = strip_comments_and_strings(&read_src("src/log/original.rs"));
    assert!(
        has_normalized_sig(
            &original_code,
            "pub(crate) fn from_record(receipt: Receipt, session: String, correlation: CorrelationId<'_>, length: usize, digest: String) -> Self"
        ),
        "{V}: InputRef::from_record must accept CorrelationId<'_>"
    );

    let paging_code = strip_comments_and_strings(&read_src("src/log/paging.rs"));
    let (_, _, valid_member_body) = extract_fn_span(&paging_code, "fn valid_member(")
        .unwrap_or_else(|| panic!("{V}: missing fn valid_member in src/log/paging.rs"));
    assert!(
        has_normalized_sig(
            valid_member_body,
            "CorrelationId::new(m.correlation.as_str()).is_ok()"
        ),
        "{V}: paging::valid_member must re-validate member correlation via CorrelationId::new"
    );
}

#[test]
fn t01_04_tx_cut_d04_build_domain_sql_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_domain_sql_none_c_normal_wp04";
    let forbidden = [
        "rusqlite",
        "crate::sqlite",
        "Transaction",
        "Connection",
        "OpenFlags",
        "sqlite3",
        "PRAGMA",
    ];
    assert_scanner_catches("use rusqlite::Connection;", &forbidden, V);
    for rel in [
        "src/domain.rs",
        "src/log.rs",
        "src/log/original.rs",
        "src/log/paging.rs",
        "src/log/sync.rs",
        "src/log/wal.rs",
    ] {
        check_file_clean(rel, &forbidden, V);
    }
    // Also verify no raw SQL keywords in string literals inside src/domain.rs.
    let domain_raw = read_src("src/domain.rs").to_uppercase();
    for sql in [
        "SELECT ",
        "INSERT INTO ",
        "UPDATE ",
        "DELETE FROM ",
        "CREATE TABLE",
    ] {
        assert!(
            !domain_raw.contains(sql),
            "{V}: raw SQL {sql:?} found in src/domain.rs"
        );
    }
}

#[test]
fn t01_04_tx_cut_d04_build_domain_client_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_domain_client_none_c_normal_wp04";
    let forbidden = [
        "std::net",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "UnixStream",
        "reqwest",
        "hyper",
        "axum",
        "tonic",
        "crate::queue",
    ];
    assert_scanner_catches("use std::net::TcpStream;", &forbidden, V);
    for rel in ["src/domain.rs", "src/log.rs", "src/types.rs"] {
        check_file_clean(rel, &forbidden, V);
    }
    // Handle and TaskReader must never expose a public SQL/write connection field.
    let app = strip_comments_and_strings(&read_src("src/application.rs"));
    assert!(
        !app.contains("pub io:") && !app.contains("pub store:") && !app.contains("pub db:"),
        "{V}: Handle/Store must not expose internal io/store/db fields to clients or adapters"
    );
}

#[test]
fn t01_04_tx_cut_d04_build_model_dependency_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_model_dependency_none_c_normal_wp04";
    let cargo = read_src("Cargo.toml").to_lowercase();
    let forbidden_deps = [
        "openai",
        "anthropic",
        "gemini",
        "genai",
        "ollama",
        "llama",
        "candle",
        "ort",
        "reqwest",
        "hyper",
        "ureq",
        "tokio",
    ];
    for dep in forbidden_deps {
        assert!(
            !cargo.contains(dep),
            "{V}: forbidden model/network dependency {dep:?} in Cargo.toml"
        );
    }
    let forbidden_code = [
        "std::net",
        "std::process::Command",
        "TcpStream",
        "http://",
        "https://",
    ];
    assert_scanner_catches("use std::process::Command;", &forbidden_code, V);
    for (rel, text) in prod_rs_files() {
        let code = strip_comments_and_strings(&text);
        let hits = find_forbidden(&code, &forbidden_code);
        assert!(
            hits.is_empty(),
            "{V}: forbidden model/network/process call {hits:?} in {rel}"
        );
    }
}

/// Strips `//` line comments and nested `/* ... */` block comments while preserving
/// string literals verbatim so SQL statements and pragma names remain inspectable.
fn strip_comments_preserve_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        if bytes[i] == b'"' {
            out.push('"');
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    out.push(bytes[i] as char);
                    out.push(bytes[i + 1] as char);
                    i += 2;
                } else if bytes[i] == b'"' {
                    out.push('"');
                    i += 1;
                    break;
                } else {
                    let ch = src[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Extracts the braced body following `anchor`, ignoring braces inside string literals.
/// Returns `(anchor_start, closing_brace_end_exclusive, inner_body)`.
fn extract_fn_span<'a>(code: &'a str, anchor: &str) -> Option<(usize, usize, &'a str)> {
    let start = code.find(anchor)?;
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = start + anchor.len();
    let mut in_str = false;
    let mut open = None;
    while i < len {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'{' {
            open = Some(i);
            break;
        }
        i += 1;
    }
    let open = open?;
    let mut depth = 0usize;
    let mut j = open;
    while j < len {
        if in_str {
            if bytes[j] == b'\\' && j + 1 < len {
                j += 2;
                continue;
            }
            if bytes[j] == b'"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        match bytes[j] {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((start, j + 1, &code[open + 1..j]));
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

fn extract_string_literals(code: &str) -> Vec<String> {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'"' {
            i += 1;
            let mut lit = String::new();
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    lit.push(bytes[i] as char);
                    lit.push(bytes[i + 1] as char);
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    let ch = code[i..].chars().next().unwrap();
                    lit.push(ch);
                    i += ch.len_utf8();
                }
            }
            out.push(lit);
        } else {
            let ch = code[i..].chars().next().unwrap();
            i += ch.len_utf8();
        }
    }
    out
}

fn find_method_calls<'a>(code: &'a str, method: &str) -> Vec<(String, &'a str)> {
    let pat = format!(".{method}(");
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    let mut in_str = false;
    while i < len {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if code[i..].starts_with(&pat) {
            let mut r_end = i;
            while r_end > 0 && bytes[r_end - 1].is_ascii_whitespace() {
                r_end -= 1;
            }
            let mut r_start = r_end;
            while r_start > 0
                && (bytes[r_start - 1].is_ascii_alphanumeric() || bytes[r_start - 1] == b'_')
            {
                r_start -= 1;
            }
            let receiver = code[r_start..r_end].to_owned();
            let args_start = i + pat.len();
            let mut j = args_start;
            let mut depth = 1usize;
            let mut arg_in_str = false;
            while j < len && depth > 0 {
                if arg_in_str {
                    if bytes[j] == b'\\' && j + 1 < len {
                        j += 2;
                        continue;
                    }
                    if bytes[j] == b'"' {
                        arg_in_str = false;
                    }
                    j += 1;
                    continue;
                }
                match bytes[j] {
                    b'"' => arg_in_str = true,
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            out.push((receiver, &code[args_start..j]));
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        let ch = code[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    out
}

fn count_free_calls(code: &str, name: &str) -> usize {
    let pat = format!("{name}(");
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut count = 0usize;
    let mut i = 0;
    let mut in_str = false;
    while i < len {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if code[i..].starts_with(&pat) {
            let left_ok = i == 0
                || (!bytes[i - 1].is_ascii_alphanumeric()
                    && bytes[i - 1] != b'_'
                    && bytes[i - 1] != b':'
                    && bytes[i - 1] != b'.');
            let is_fn_def = code[..i].trim_end().ends_with("fn");
            if left_ok && !is_fn_def {
                count += 1;
            }
            i += pat.len();
            continue;
        }
        let ch = code[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    count
}

/// Audits `src/backup.rs` SQL boundary:
/// - `offline()` opens read-only (`SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NOFOLLOW`, `query_only=true`, `trusted_schema=false`);
/// - `capture()` isolates the destination under a new private snapshot `core.sqlite3` disjoint from `dir.root`;
/// - `copy()` reads live DB via `source = offline(&dir.database())`, writes only `target = Connection::open(destination)`,
///   passes `Backup::new(&source, &mut target)` without swapping roles, and permits solely the offline `cursor_key` rotation
///   (`UPDATE domain SET cursor_key=randomblob(32)`), `journal_mode=DELETE`, and `VACUUM` on `target`;
/// - no other mutating SQL, unknown execute/execute_batch calls, or live-domain writes exist anywhere in `backup.rs`.
fn audit_backup_sql_boundary(raw: &str) -> Result<(), String> {
    const ALLOWED_TARGET_UPDATE: &str = "UPDATE domain SET cursor_key=randomblob(32)";
    const MUTATING_SQL: &[&str] = &[
        "INSERT ", "INSERT\n", "UPDATE ", "UPDATE\n", "DELETE ", "DELETE\n", "DROP ", "ALTER ",
        "CREATE ", "REPLACE ", "ATTACH ", "DETACH ", "REINDEX", "VACUUM",
    ];

    let code = strip_comments_preserve_strings(raw);

    // 1. Read-only role in `fn offline`.
    let (off_s, off_e, offline_body) =
        extract_fn_span(&code, "fn offline(").ok_or_else(|| "missing fn offline".to_owned())?;
    if !offline_body.contains("Connection::open_with_flags(")
        || !offline_body.contains("OpenFlags::SQLITE_OPEN_READ_ONLY")
        || !offline_body.contains("OpenFlags::SQLITE_OPEN_NOFOLLOW")
        || offline_body.contains("SQLITE_OPEN_READ_WRITE")
        || offline_body.contains("SQLITE_OPEN_CREATE")
        || !offline_body.contains("pragma_update(None, \"trusted_schema\", false)")
        || !offline_body.contains("pragma_update(None, \"query_only\", true)")
    {
        return Err("fn offline must open strictly READ_ONLY | NOFOLLOW with trusted_schema=false and query_only=true".to_owned());
    }
    if code.matches("Connection::open_with_flags").count() != 1 {
        return Err("Connection::open_with_flags must only appear in fn offline".to_owned());
    }

    // 2. Connection roles, direction, receiver, and allowlisted offline SQL in `fn copy`.
    let (copy_s, copy_e, copy_body) =
        extract_fn_span(&code, "fn copy(").ok_or_else(|| "missing fn copy".to_owned())?;
    if !copy_body.contains("let source = offline(&dir.database())")
        || copy_body.contains("let mut source")
    {
        return Err(
            "fn copy must open live DB strictly via immutable `source = offline(&dir.database())`"
                .to_owned(),
        );
    }
    if !copy_body.contains("let mut target = Connection::open(destination)") {
        return Err("fn copy must open destination strictly via `let mut target = Connection::open(destination)`".to_owned());
    }
    if code.matches("Connection::open(").count() != 1 {
        return Err(
            "Connection::open must only appear once (for offline destination in fn copy)"
                .to_owned(),
        );
    }
    if !copy_body.contains("rusqlite::backup::Backup::new(&source, &mut target)")
        || copy_body.contains("Backup::new(&target")
        || copy_body.contains("Backup::new(&mut")
    {
        return Err(
            "Backup::new must copy from &source into &mut target without connection swap"
                .to_owned(),
        );
    }
    for method in [
        "execute",
        "execute_batch",
        "pragma_update",
        "prepare",
        "prepare_cached",
        "query_row",
    ] {
        for (recv, args) in find_method_calls(copy_body, method) {
            if recv == "source" {
                return Err(format!(
                    "live source connection must not call .{method}({args})"
                ));
            }
        }
    }
    let execs = find_method_calls(copy_body, "execute");
    let expected_exec_args = format!("\"{ALLOWED_TARGET_UPDATE}\", []");
    if execs.len() != 1 || execs[0].0 != "target" || execs[0].1.trim() != expected_exec_args {
        return Err(format!(
            "fn copy .execute() must be solely `target.execute({expected_exec_args})`, found {execs:?}"
        ));
    }
    let batches = find_method_calls(copy_body, "execute_batch");
    if batches.len() > 1
        || batches
            .iter()
            .any(|(recv, args)| recv != "target" || args.trim() != "\"VACUUM\"")
    {
        return Err(format!(
            "fn copy .execute_batch() must only run `target.execute_batch(\"VACUUM\")`, found {batches:?}"
        ));
    }
    let pragmas = find_method_calls(copy_body, "pragma_update");
    if pragmas.len() > 1
        || pragmas.iter().any(|(recv, args)| {
            recv != "target" || args.trim() != "None, \"journal_mode\", \"DELETE\""
        })
    {
        return Err(format!(
            "fn copy .pragma_update() must only set target journal_mode=DELETE, found {pragmas:?}"
        ));
    }
    for lit in extract_string_literals(copy_body) {
        let upper = lit.to_uppercase();
        if MUTATING_SQL.iter().any(|kw| upper.contains(kw))
            && lit != ALLOWED_TARGET_UPDATE
            && lit != "VACUUM"
        {
            return Err(format!(
                "disallowed mutating SQL literal in fn copy: {lit:?}"
            ));
        }
    }

    // 3. Zero mutating SQL or execute/execute_batch calls anywhere outside `fn copy`.
    let outside_copy = format!("{}\n{}", &code[..copy_s], &code[copy_e..]);
    let stray_exec = find_method_calls(&outside_copy, "execute");
    if !stray_exec.is_empty() {
        return Err(format!(
            "unexpected .execute() outside fn copy: {stray_exec:?}"
        ));
    }
    let stray_batch = find_method_calls(&outside_copy, "execute_batch");
    if !stray_batch.is_empty() {
        return Err(format!(
            "unexpected .execute_batch() outside fn copy: {stray_batch:?}"
        ));
    }
    let mut spans = [(off_s, off_e), (copy_s, copy_e)];
    spans.sort_by_key(|s| s.0);
    if spans[0].1 > spans[1].0 {
        return Err("fn offline and fn copy spans must not overlap".to_owned());
    }
    let outside_copy_and_offline = format!(
        "{}\n{}\n{}",
        &code[..spans[0].0],
        &code[spans[0].1..spans[1].0],
        &code[spans[1].1..]
    );
    let stray_pragma = find_method_calls(&outside_copy_and_offline, "pragma_update");
    if !stray_pragma.is_empty() {
        return Err(format!(
            "unexpected .pragma_update() outside fn offline/copy: {stray_pragma:?}"
        ));
    }
    for lit in extract_string_literals(&outside_copy) {
        let upper = lit.to_uppercase();
        if let Some(kw) = MUTATING_SQL.iter().find(|&&kw| upper.contains(kw)) {
            return Err(format!(
                "mutating SQL keyword {kw:?} found outside fn copy in literal {lit:?}"
            ));
        }
    }

    // 4. Destination path isolation in `fn capture`.
    let (_, _, capture_body) =
        extract_fn_span(&code, "fn capture(").ok_or_else(|| "missing fn capture".to_owned())?;
    if !capture_body.contains("root.starts_with(&dir.root) || dir.root.starts_with(&root)")
        || !capture_body.contains("let snapshot = root.join(&name);")
        || !capture_body.contains("fs::DirBuilder::new().mode(0o700).create(&snapshot)")
        || !capture_body.contains("let path = snapshot.join(\"core.sqlite3\");")
        || !capture_body.contains("copy(dir, &path)")
        || capture_body.contains("copy(dir, &dir.database()")
    {
        return Err("fn capture must isolate destination under a new private snapshot/core.sqlite3 disjoint from dir.root".to_owned());
    }
    if count_free_calls(&outside_copy, "copy") != 1 {
        return Err(
            "fn copy must be called exclusively from fn capture with the offline snapshot path"
                .to_owned(),
        );
    }

    Ok(())
}

#[test]
fn t01_04_tx_cut_d04_build_cross_table_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_cross_table_none_c_normal_wp04";
    // 1. Only the storage adapters (sqlite.rs, log_sql.rs, backup.rs) may touch rusqlite.
    let allowed_sql_files = ["src/sqlite.rs", "src/log_sql.rs", "src/backup.rs"];
    let forbidden = [
        "rusqlite",
        "Connection::open",
        "execute_batch",
        "pragma_update",
    ];
    assert_scanner_catches("rusqlite::Connection::open(p)", &forbidden, V);
    for (rel, text) in prod_rs_files() {
        if allowed_sql_files.contains(&rel.as_str()) {
            continue;
        }
        let code = strip_comments_and_strings(&text);
        let hits = find_forbidden(&code, &forbidden);
        assert!(
            hits.is_empty(),
            "{V}: direct SQL/table access {hits:?} outside storage adapter in {rel}"
        );
    }

    // 2. Positive control + single-factor negative controls for backup.rs SQL boundary.
    const LEGAL_BACKUP_SAMPLE: &str = r#"
fn offline(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "query_only", true)?;
    Ok(db)
}
fn copy(dir: &Directory, destination: &Path) -> Result<()> {
    let source = offline(&dir.database())?;
    let mut target = Connection::open(destination)?;
    {
        let copy = rusqlite::backup::Backup::new(&source, &mut target)?;
    }
    target.pragma_update(None, "journal_mode", "DELETE")?;
    target.execute("UPDATE domain SET cursor_key=randomblob(32)", [])?;
    target.execute_batch("VACUUM")?;
    Ok(())
}
pub(crate) fn capture(dir: &Directory, repository: &Path) -> Result<Backup> {
    if root.starts_with(&dir.root) || dir.root.starts_with(&root) {
        return Err(Error::Domain);
    }
    let snapshot = root.join(&name);
    fs::DirBuilder::new().mode(0o700).create(&snapshot)?;
    let path = snapshot.join("core.sqlite3");
    copy(dir, &path)?;
    Ok(backup)
}
"#;
    audit_backup_sql_boundary(LEGAL_BACKUP_SAMPLE)
        .unwrap_or_else(|e| panic!("{V}: positive backup control must pass: {e}"));

    // Single-factor negative controls: each mutates exactly one boundary condition.
    let single_factor_negatives = [
        (
            "source_write_receiver",
            LEGAL_BACKUP_SAMPLE.replace(
                "target.execute(\"UPDATE domain SET cursor_key=randomblob(32)\", [])?;",
                "source.execute(\"UPDATE domain SET cursor_key=randomblob(32)\", [])?;",
            ),
        ),
        (
            "active_domain_path_passed_to_copy",
            LEGAL_BACKUP_SAMPLE.replace("copy(dir, &path)?;", "copy(dir, &dir.database())?;"),
        ),
        (
            "offline_missing_query_only",
            LEGAL_BACKUP_SAMPLE.replace(
                "db.pragma_update(None, \"query_only\", true)?;",
                "// query_only removed",
            ),
        ),
        (
            "offline_read_write_flag",
            LEGAL_BACKUP_SAMPLE.replace(
                "OpenFlags::SQLITE_OPEN_READ_ONLY",
                "OpenFlags::SQLITE_OPEN_READ_WRITE",
            ),
        ),
        (
            "backup_connection_swap",
            LEGAL_BACKUP_SAMPLE.replace(
                "rusqlite::backup::Backup::new(&source, &mut target)",
                "rusqlite::backup::Backup::new(&target, &mut source)",
            ),
        ),
        (
            "target_opens_live_database",
            LEGAL_BACKUP_SAMPLE.replace(
                "let mut target = Connection::open(destination)?;",
                "let mut target = Connection::open(&dir.database())?;",
            ),
        ),
        (
            "illegal_offline_target_update",
            LEGAL_BACKUP_SAMPLE.replace(
                "\"UPDATE domain SET cursor_key=randomblob(32)\"",
                "\"UPDATE domain SET tx_head=0\"",
            ),
        ),
        (
            "illegal_offline_target_delete",
            LEGAL_BACKUP_SAMPLE.replace(
                "\"UPDATE domain SET cursor_key=randomblob(32)\"",
                "\"DELETE FROM events\"",
            ),
        ),
        (
            "illegal_offline_target_batch",
            LEGAL_BACKUP_SAMPLE.replace("\"VACUUM\"", "\"DROP TABLE receipts\""),
        ),
        (
            "stray_mutating_sql_outside_copy",
            format!(
                "{LEGAL_BACKUP_SAMPLE}\nfn stray(db: &Connection) {{ let _ = db.execute(\"UPDATE domain SET cursor_key=randomblob(32)\", []); }}\n"
            ),
        ),
    ];
    for (case, sample) in single_factor_negatives {
        assert!(
            audit_backup_sql_boundary(&sample).is_err(),
            "{V}: negative control {case} must be rejected"
        );
    }

    // 3. Audit actual src/backup.rs against the verified offline-only boundary.
    let backup = read_src("src/backup.rs");
    audit_backup_sql_boundary(&backup)
        .unwrap_or_else(|e| panic!("{V}: src/backup.rs violated SQL boundary: {e}"));
}

#[test]
fn t01_04_tx_cut_d04_build_app_write_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_app_write_none_c_normal_wp04";
    let forbidden = [
        "rusqlite",
        "crate::sqlite",
        "std::fs::write",
        "fs::write",
        "OpenOptions",
        "File::create",
        "std::fs::rename",
        "fs::rename",
        "std::fs::remove_file",
    ];
    assert_scanner_catches("std::fs::write(p, b);", &forbidden, V);
    check_file_clean("src/application.rs", &forbidden, V);
    // Verify application routes append through domain::decide -> UnitOfWork::publish/commit.
    let app = strip_comments_and_strings(&read_src("src/application.rs"));
    assert!(
        app.contains("domain::decide") && app.contains("io.publish(") && app.contains("io.commit("),
        "{V}: application must decide via domain and install via UnitOfWork"
    );
}

#[test]
fn t01_04_tx_cut_d04_build_infrastructure_policy_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_infrastructure_policy_none_c_normal_wp04";
    // Infrastructure implements inward ports and delegates policy decisions to inner layers.
    let sqlite = strip_comments_and_strings(&read_src("src/sqlite.rs"));
    let log_sql = strip_comments_and_strings(&read_src("src/log_sql.rs"));
    assert!(
        sqlite.contains("impl UnitOfWork for Local"),
        "{V}: sqlite infrastructure must implement inward port UnitOfWork"
    );
    assert!(
        sqlite.contains("domain::replay("),
        "{V}: sqlite infrastructure must delegate replay policy to domain::replay"
    );
    assert!(
        sqlite.contains("crate::application::revision_next("),
        "{V}: sqlite infrastructure must delegate revision increment to application::revision_next"
    );
    assert!(
        log_sql.contains("request.decide("),
        "{V}: log_sql infrastructure must delegate withdrawal decision to log::Withdrawal::decide"
    );
    // Inner layers must never import infrastructure (sqlite/files/marker/backup).
    let infra = [
        "crate::sqlite",
        "crate::files",
        "crate::marker",
        "crate::backup",
    ];
    assert_scanner_catches("use crate::sqlite;", &infra, V);
    check_file_clean("src/domain.rs", &infra, V);
    check_file_clean("src/application.rs", &infra, V);
}
