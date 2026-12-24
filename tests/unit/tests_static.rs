//! WP04-D static architecture and boundary checks: d04 (1 control + 6 negative edges).
//!
//! Verifies inward-port composition, absence of SQL/client/model/cross-table/write
//! leaks in inner layers, private ChangeSet construction, and absence of client or
//! adapter write connections directly against the crate source tree and Cargo.toml.
//! No new dependencies; pure static inspection plus type-boundary assertions.
//!
//! WP05 (#14) extends the same seven entries without new names:
//! - network HTTP/TLS only in `src/call/transport.rs`; the manifest admits exactly one
//!   network dependency, `ureq` 3.6 with default features off and only its `rustls`
//!   feature (no direct rustls/crypto-provider dependency); `Cargo.lock` resolves one
//!   ureq 3.6.x and one rustls 0.23.x, confines the TLS stack and its crypto providers
//!   to the ureq → rustls edges, and carries no other HTTP/TLS stack, native or
//!   platform trust store, or high-level model SDK;
//! - SQL only in the storage adapters plus `src/sqlite/call.rs` and (WP06)
//!   `src/sqlite/turn.rs`, which must reuse the store's connection rather than open
//!   their own;
//! - the Call core (`src/call.rs`, `call/{host,provider,transport}.rs`) stays free of
//!   SQL; `SendPermit`, `Dispatch` and `Transmission` cannot be cloned or serialized,
//!   `transport`/`host` stay private and the only production endpoint is `OpenCode`.
//!
//! WP06 (#16) adds one entry, the L6 Runtime boundary
//! (`t02_05_tool_group_order_a51_advance_runtime_boundary_none_c_normal_wp06`):
//! Runtime imports no Main policy, scheduler, storage or higher semantic module,
//! reaches the Queue only through Call ledger methods, holds no durable state of
//! its own, `Role` is implemented only by registered owners, and Turn/Call rows
//! are written only by their single storage adapter.
//!
//! Every scanner is a pure function over `(path, text)` pairs and is first run against
//! a legal sample and single-factor negative controls before the real tree.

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
            if depth > 0 {
                i = len;
            }
            out.push(' ');
            continue;
        }
        // Quote character literals (`'"'`, `'\"'`) must not open a string, otherwise
        // the following code would be hidden from the scanners.
        if bytes[i] == b'\'' && i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'\'' {
            out.push_str("' '");
            i += 3;
            continue;
        }
        if bytes[i] == b'\''
            && i + 3 < len
            && bytes[i + 1] == b'\\'
            && bytes[i + 2] == b'"'
            && bytes[i + 3] == b'\''
        {
            out.push_str("' '");
            i += 4;
            continue;
        }
        // Raw strings (`r"…"`, `r#"…"#`, `br#"…"#`) may contain unescaped quotes.
        if bytes[i] == b'r' {
            let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
            let prev_ok = i == 0
                || !ident(bytes[i - 1])
                || (bytes[i - 1] == b'b' && (i < 2 || !ident(bytes[i - 2])));
            let mut j = i + 1;
            while j < len && bytes[j] == b'#' {
                j += 1;
            }
            let hashes = j - i - 1;
            if prev_ok && j < len && bytes[j] == b'"' {
                let mut k = j + 1;
                let mut end = len;
                while k < len {
                    if bytes[k] == b'"'
                        && k + hashes < len
                        && bytes[k + 1..k + 1 + hashes].iter().all(|&b| b == b'#')
                    {
                        end = k + 1 + hashes;
                        break;
                    }
                    k += 1;
                }
                out.push_str("\"\"");
                i = end;
                continue;
            }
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
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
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

fn find_forbidden_idents<'a>(code: &str, idents: &[&'a str]) -> Vec<&'a str> {
    idents
        .iter()
        .copied()
        .filter(|ident| contains_ident(code, ident))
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
        let ch = rest.chars().next().unwrap();
        i += ch.len_utf8();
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
    for (i, _) in code.char_indices() {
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
        start = abs + text[abs..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

// ---------------------------------------------------------------------------
// WP05 boundary registry. Exact paths only: submodules are not exempt.
// ---------------------------------------------------------------------------

/// The single production module allowed to introduce network HTTP/TLS.
const TRANSPORT_FILE: &str = "src/call/transport.rs";
/// WP05 Call ledger storage adapter. It issues SQL only on the store's writer.
const CALL_SQL_FILE: &str = "src/sqlite/call.rs";
/// WP06 Turn index storage adapter (`turn_events`). Same writer-only rule.
const TURN_SQL_FILE: &str = "src/sqlite/turn.rs";
/// Sub-adapters of the SQLite store that may issue SQL but must reuse the
/// store's single writer connection and never open their own.
const WRITER_REUSE_ADAPTERS: [&str; 2] = [CALL_SQL_FILE, TURN_SQL_FILE];
/// Storage adapters allowed to touch rusqlite. Exact paths: siblings and
/// nested modules are not exempt.
const SQL_ADAPTERS: [&str; 5] = [
    "src/sqlite.rs",
    "src/log_sql.rs",
    "src/backup.rs",
    CALL_SQL_FILE,
    TURN_SQL_FILE,
];
/// Call core files that must reach storage only through `CallPort`.
const CALL_CORE_FILES: [&str; 8] = [
    "src/call.rs",
    "src/call/host.rs",
    "src/call/provider.rs",
    "src/call/provider/json.rs",
    "src/call/provider/step.rs",
    "src/call/provider/tools.rs",
    "src/call/recovery.rs",
    TRANSPORT_FILE,
];

/// Forbidden in every production file, the transport included.
const ALL_FILES_FORBIDDEN: &[&str] = &["std::process::Command", "http://", "https://"];
/// Network/TLS tokens permitted only in `TRANSPORT_FILE`.
const NETWORK_TOKENS: &[&str] = &[
    "ureq",
    "rustls",
    "webpki",
    "std::net",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "UnixStream",
    "UnixListener",
    "SocketAddr",
    "http::",
    "httparse",
    "reqwest",
    "hyper",
    "tokio",
    "native_tls",
    "openssl",
    "aws_lc",
    "tonic",
    "axum",
    "isahc",
];
/// Even the transport may not use another HTTP/TLS stack, a model SDK, or
/// disable certificate verification.
const TRANSPORT_FORBIDDEN: &[&str] = &[
    "reqwest",
    "hyper",
    "tokio",
    "native_tls",
    "openssl",
    "aws_lc",
    "tonic",
    "axum",
    "isahc",
    "openai::",
    "anthropic::",
    "genai::",
    "ollama::",
    "dangerous",
    "danger::",
    "disable_verification",
];

/// Returns `path: hits` for every network/process violation in `files`.
fn network_violations(files: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, text) in files {
        let code = strip_comments_and_strings(text);
        let mut hits = find_forbidden(&code, ALL_FILES_FORBIDDEN);
        if rel == TRANSPORT_FILE {
            hits.extend(find_forbidden(&code, TRANSPORT_FORBIDDEN));
        } else {
            hits.extend(find_forbidden(&code, NETWORK_TOKENS));
        }
        if !hits.is_empty() {
            out.push(format!("{rel}: {hits:?}"));
        }
    }
    out
}

/// Returns `path: hits` for every SQL access outside the storage adapters, and for
/// a writer-reuse adapter (`sqlite/call.rs`, `sqlite/turn.rs`) opening its own
/// connection instead of the store's writer.
fn sql_violations(files: &[(String, String)]) -> Vec<String> {
    const FORBIDDEN: &[&str] = &[
        "rusqlite",
        "Connection::open",
        "execute_batch",
        "pragma_update",
    ];
    const OWN_CONNECTION: &[&str] = &["Connection::open", "open_with_flags"];
    let mut out = Vec::new();
    for (rel, text) in files {
        let code = strip_comments_and_strings(text);
        if WRITER_REUSE_ADAPTERS.contains(&rel.as_str()) {
            let hits = find_forbidden(&code, OWN_CONNECTION);
            if !hits.is_empty() {
                out.push(format!("{rel}: own connection {hits:?}"));
            }
        }
        if SQL_ADAPTERS.contains(&rel.as_str()) {
            continue;
        }
        let hits = find_forbidden(&code, FORBIDDEN);
        if !hits.is_empty() {
            out.push(format!("{rel}: {hits:?}"));
        }
    }
    out
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Parses a single-line TOML inline table `{ k = v, ... }` into raw `(key, value)` pairs.
fn parse_inline_table(rhs: &str) -> Result<Vec<(String, String)>, String> {
    let inner = rhs
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .ok_or_else(|| format!("expected single-line inline table, found {rhs:?}"))?;
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut start = 0;
    for (i, c) in inner.char_indices() {
        match c {
            '"' => in_str = !in_str,
            '[' if !in_str => depth += 1,
            ']' if !in_str => depth = depth.saturating_sub(1),
            ',' if !in_str && depth == 0 => {
                parts.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    let mut out = Vec::new();
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("malformed inline table item {part:?}"))?;
        out.push((k.trim().to_owned(), v.trim().to_owned()));
    }
    Ok(out)
}

fn toml_string(v: &str) -> Option<String> {
    v.strip_prefix('"')?.strip_suffix('"').map(str::to_owned)
}

fn toml_string_array(v: &str) -> Option<Vec<String>> {
    let inner = v.strip_prefix('[')?.strip_suffix(']')?;
    inner
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(toml_string)
        .collect()
}

/// Validates one dependency spec: plain `version` with the given `major.minor`,
/// `default-features = false`, features sorted-unique, `required` ⊆ features ⊆ `allowed`,
/// and no other keys (no git/path/registry/package/optional).
fn check_dep_spec(
    name: &str,
    rhs: &str,
    minor: &str,
    required: &[&str],
    allowed: &[&str],
) -> Result<(), String> {
    let items = parse_inline_table(rhs).map_err(|e| format!("{name}: {e}"))?;
    let mut version = None;
    let mut default_features = None;
    let mut features = None;
    for (k, v) in items {
        let slot = match k.as_str() {
            "version" => &mut version,
            "default-features" => &mut default_features,
            "features" => &mut features,
            other => return Err(format!("{name}: unexpected key {other:?}")),
        };
        if slot.replace(v).is_some() {
            return Err(format!("{name}: duplicate key {k:?}"));
        }
    }
    let version = version
        .as_deref()
        .and_then(toml_string)
        .ok_or_else(|| format!("{name}: missing plain version"))?;
    if version != minor && !version.starts_with(&format!("{minor}.")) {
        return Err(format!("{name}: version {version:?} is not {minor}"));
    }
    if default_features.as_deref() != Some("false") {
        return Err(format!("{name}: default features must be disabled"));
    }
    let mut feats = features
        .as_deref()
        .and_then(toml_string_array)
        .ok_or_else(|| format!("{name}: missing features array"))?;
    let n = feats.len();
    feats.sort();
    feats.dedup();
    if feats.len() != n {
        return Err(format!("{name}: duplicate features"));
    }
    for f in &feats {
        if !allowed.contains(&f.as_str()) {
            return Err(format!("{name}: feature {f:?} not allowed"));
        }
    }
    for r in required {
        if !feats.iter().any(|f| f == r) {
            return Err(format!("{name}: required feature {r:?} missing"));
        }
    }
    Ok(())
}

/// Manifest boundary: exactly one `ureq` line under `[dependencies]` with the frozen
/// spec (`3.6`, `default-features = false`, `features = ["rustls"]`); the rest of the
/// manifest (comments and every other section included) must not mention ureq, any
/// direct rustls/webpki/crypto-provider dependency, or a forbidden network/model crate.
fn audit_cargo_manifest(toml: &str) -> Result<(), String> {
    const FORBIDDEN: &[&str] = &[
        // WP04 list, kept verbatim.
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
        // WP05: TLS comes only through ureq's `rustls` feature; no direct TLS or
        // crypto-provider dependency, other HTTP/TLS stacks or model SDKs.
        "rustls",
        "webpki",
        "native-tls",
        "openssl",
        "aws-lc",
        "aws_lc",
        // `ring` as a quoted value (`package = "ring"`, `features = ["ring"]`); a bare
        // `ring = …` key is rejected separately to avoid matching words like "string".
        "\"ring\"",
        "isahc",
        "attohttpc",
        "surf",
        "curl",
        "tonic",
        "axum",
        "deepseek",
        "opencode",
        "mistral",
        "cohere",
        "langchain",
    ];
    let mut section = String::new();
    let mut residual = String::new();
    let mut ureq = 0usize;
    for line in toml.lines() {
        let t = strip_toml_comment(line).trim();
        if t.starts_with('[') {
            section = t.trim_matches(['[', ']']).trim().to_owned();
            if section.contains("dependencies")
                && section
                    .rsplit('.')
                    .next()
                    .is_some_and(|k| k.trim_matches('"').eq_ignore_ascii_case("ring"))
            {
                return Err(format!(
                    "direct crypto-provider dependency table [{section}]"
                ));
            }
        } else if let Some((name, rhs)) = t.split_once('=') {
            let name = name.trim().trim_matches('"');
            if section.contains("dependencies") && name.eq_ignore_ascii_case("ring") {
                return Err(format!(
                    "direct crypto-provider dependency ring in [{section}]"
                ));
            }
            if section == "dependencies" && name == "ureq" {
                check_dep_spec("ureq", rhs, "3.6", &["rustls"], &["rustls"])?;
                ureq += 1;
                continue;
            }
        }
        residual.push_str(line);
        residual.push('\n');
    }
    if ureq != 1 {
        return Err(format!(
            "ureq must be declared exactly once under [dependencies], found {ureq}"
        ));
    }
    let lower = residual.to_lowercase();
    let hits = find_forbidden(&lower, FORBIDDEN);
    if !hits.is_empty() {
        return Err(format!(
            "forbidden dependency mention {hits:?} outside the frozen specs"
        ));
    }
    Ok(())
}

/// Lockfile boundary: the resolved graph has one ureq 3.6.x and one rustls 0.23.x, no
/// other HTTP/TLS stack, native/platform trust store or model SDK, and every TLS-stack
/// or crypto-provider crate is reached only through the frozen edges below (root →
/// ureq → rustls → provider), so nothing else in the crate graph links TLS directly.
fn audit_cargo_lock(lock: &str) -> Result<(), String> {
    /// (crate, the only packages allowed to depend on it).
    const TLS_EDGES: &[(&str, &[&str])] = &[
        ("ureq", &["secretary-rust-core"]),
        ("rustls", &["ureq"]),
        ("webpki-roots", &["ureq"]),
        ("rustls-webpki", &["rustls"]),
        ("aws-lc-rs", &["rustls", "rustls-webpki"]),
        ("aws-lc-sys", &["aws-lc-rs"]),
        ("ring", &["rustls", "rustls-webpki"]),
    ];
    const FORBIDDEN_EXACT: &[&str] = &[
        "tokio",
        "hyper",
        "hyper-util",
        "hyper-rustls",
        "reqwest",
        "h2",
        "native-tls",
        "openssl",
        "openssl-sys",
        "curl",
        "curl-sys",
        "isahc",
        "surf",
        "attohttpc",
        "rustls-native-certs",
        "rustls-platform-verifier",
        "tonic",
        "axum",
        "ort",
        "candle-core",
    ];
    const FORBIDDEN_PART: &[&str] = &[
        "openai",
        "anthropic",
        "gemini",
        "genai",
        "ollama",
        "llama",
        "deepseek",
        "opencode",
        "langchain",
    ];
    // (name, version, dependency names). Dependency entries may carry a version or
    // source suffix (`"windows-sys 0.52.0"`); only the name is kept.
    let mut pkgs: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut in_deps = false;
    for line in lock.lines() {
        let t = line.trim();
        if in_deps {
            if t == "]" {
                in_deps = false;
            } else if let Some(last) = pkgs.last_mut() {
                let dep = t.trim_end_matches(',').trim_matches('"');
                let dep = dep.split_whitespace().next().unwrap_or("");
                last.2.push(dep.to_owned());
            }
        } else if t == "[[package]]" {
            pkgs.push((String::new(), String::new(), Vec::new()));
        } else if let Some(last) = pkgs.last_mut() {
            if let Some(v) = t.strip_prefix("name = ") {
                last.0 = v.trim_matches('"').to_owned();
            } else if let Some(v) = t.strip_prefix("version = ") {
                last.1 = v.trim_matches('"').to_owned();
            } else if t == "dependencies = [" {
                in_deps = true;
            }
        }
    }
    if !pkgs.iter().any(|(n, _, _)| n == "secretary-rust-core") {
        return Err("lockfile scan found no root package".to_owned());
    }
    for (n, v, _) in &pkgs {
        if FORBIDDEN_EXACT.contains(&n.as_str()) || FORBIDDEN_PART.iter().any(|p| n.contains(p)) {
            return Err(format!("forbidden package {n} {v} in Cargo.lock"));
        }
    }
    for (parent, _, deps) in &pkgs {
        for dep in deps {
            if let Some((_, allowed)) = TLS_EDGES.iter().find(|(c, _)| c == dep)
                && !allowed.contains(&parent.as_str())
            {
                return Err(format!(
                    "{parent} depends on TLS-stack crate {dep}; only {allowed:?} may"
                ));
            }
        }
    }
    for (crate_name, prefix) in [("ureq", "3.6."), ("rustls", "0.23.")] {
        let versions: Vec<&str> = pkgs
            .iter()
            .filter(|(n, _, _)| n == crate_name)
            .map(|(_, v, _)| v.as_str())
            .collect();
        if versions.len() != 1 || !versions[0].starts_with(prefix) {
            return Err(format!(
                "Cargo.lock must resolve exactly one {crate_name} {prefix}x, found {versions:?}"
            ));
        }
    }
    Ok(())
}

/// Derive idents attached to the item starting at `header` (attributes between the
/// previous item end and the header, `cfg_attr(…, derive(…))` included).
fn derives_before(code: &str, header: &str) -> Option<Vec<String>> {
    let idx = code.find(header)?;
    let prefix = &code[..idx];
    let start = prefix.rfind(['}', ';']).map_or(0, |i| i + 1);
    let mut rest = &prefix[start..];
    let mut out = Vec::new();
    while let Some(p) = rest.find("derive(") {
        let after = &rest[p + "derive(".len()..];
        let close = after.find(')')?;
        for d in after[..close].split(',') {
            let d = d.trim();
            if !d.is_empty() {
                out.push(d.rsplit("::").next().unwrap_or(d).trim().to_owned());
            }
        }
        rest = &after[close..];
    }
    Some(out)
}

/// Finds `impl <Trait> for <Type>` anywhere in `files` where Type (last path segment)
/// is in `types` and the impl header names a banned trait.
fn banned_trait_impls(files: &[(String, String)], banned: &[(&str, &[&str])]) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, text) in files {
        let code = strip_comments_and_strings(text);
        let bytes = code.as_bytes();
        let mut i = 0;
        while let Some(pos) = code[i..].find("impl") {
            let abs = i + pos;
            i = abs + 4;
            let left_ok =
                abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
            let right_ok = code[abs + 4..].starts_with(|c: char| c.is_whitespace() || c == '<');
            if !left_ok || !right_ok {
                continue;
            }
            let Some(open) = code[abs..].find(['{', ';']) else {
                continue;
            };
            let header = normalize_sig(&code[abs..abs + open]);
            let Some((traits, target)) = header.rsplit_once(" for ") else {
                continue;
            };
            let target = target.split(['<', ' ']).next().unwrap_or("");
            let target = target.rsplit("::").next().unwrap_or(target);
            for (ty, traits_banned) in banned {
                if target == *ty
                    && let Some(t) = traits_banned.iter().find(|t| contains_ident(traits, t))
                {
                    out.push(format!("{rel}: impl {t} for {ty}"));
                }
            }
        }
    }
    out
}

/// Requires a strictly private `mod <name>;` / `mod <name> {` declaration.
fn check_private_mod(code: &str, name: &str) -> Result<(), String> {
    let pat = format!("mod {name}");
    let bytes = code.as_bytes();
    let mut found = false;
    let mut start = 0;
    while let Some(pos) = code[start..].find(&pat) {
        let abs = start + pos;
        start = abs + 1;
        let end = abs + pat.len();
        let left_ok =
            abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
        let next = code[end..].trim_start().chars().next();
        let right_ok = !code[end..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && matches!(next, Some(';' | '{'));
        if !left_ok || !right_ok {
            continue;
        }
        found = true;
        let before = code[..abs].trim_end();
        if before.ends_with("pub") || before.ends_with(')') {
            return Err(format!("mod {name} must stay private"));
        }
    }
    if found {
        Ok(())
    } else {
        Err(format!("missing private mod {name}"))
    }
}

/// The only production `Endpoint` variant is `OpenCode`; any other variant must be
/// gated by exactly `#[cfg(test)]` (the loopback controlled peer).
fn check_endpoint_variants(code: &str) -> Result<(), String> {
    let body = extract_braced_block(code, "pub enum Endpoint")
        .ok_or_else(|| "missing pub enum Endpoint".to_owned())?;
    let mut production = Vec::new();
    for item in body.split(',') {
        let mut s = item.trim();
        let mut attrs = Vec::new();
        while s.starts_with("#[") {
            let end = s
                .find(']')
                .ok_or_else(|| format!("unclosed attr in {s:?}"))?;
            attrs.push(normalize_sig(&s[..=end]));
            s = s[end + 1..].trim();
        }
        if s.is_empty() {
            continue;
        }
        if attrs.iter().any(|a| a == "#[cfg(test)]") {
            continue;
        }
        production.push(normalize_sig(s));
    }
    if production != ["OpenCode"] {
        return Err(format!(
            "production Endpoint variants must be exactly [\"OpenCode\"], found {production:?}"
        ));
    }
    Ok(())
}

/// WP05 Call boundary over `src/call.rs` plus all production files (for trait impls).
fn audit_call_boundary(call_raw: &str, files: &[(String, String)]) -> Result<(), String> {
    const PERMIT_BANNED: &[&str] = &["Clone", "Copy", "Serialize", "Deserialize", "Debug"];
    const MOVE_ONLY_BANNED: &[&str] = &["Clone", "Copy", "Serialize", "Deserialize"];
    let code = strip_comments_and_strings(call_raw);
    check_private_struct_fields(
        &code,
        "pub struct SendPermit",
        &["dispatch", "credential", "active"],
    )
    .map_err(|e| format!("SendPermit: {e}"))?;
    check_private_struct_fields(
        &code,
        "pub struct Transmission",
        &["slot", "attempt_id", "raw", "outcome", "facts", "timing"],
    )
    .map_err(|e| format!("Transmission: {e}"))?;
    for (header, banned) in [
        ("pub struct SendPermit", PERMIT_BANNED),
        ("pub(crate) struct Dispatch", MOVE_ONLY_BANNED),
        ("pub struct Transmission", MOVE_ONLY_BANNED),
    ] {
        let derives = derives_before(&code, header).ok_or_else(|| format!("missing {header:?}"))?;
        if let Some(d) = derives.iter().find(|d| banned.contains(&d.as_str())) {
            return Err(format!("{header} must not derive {d}"));
        }
    }
    let impls = banned_trait_impls(
        files,
        &[
            ("SendPermit", PERMIT_BANNED),
            ("Dispatch", MOVE_ONLY_BANNED),
            ("Transmission", MOVE_ONLY_BANNED),
        ],
    );
    if !impls.is_empty() {
        return Err(format!("banned trait impls {impls:?}"));
    }
    check_private_mod(&code, "transport")?;
    check_private_mod(&code, "host")?;
    check_endpoint_variants(&code)?;
    Ok(())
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
    // 3b) UTF-8 multibyte controls (Chinese char literals & emoji): catch forbidden
    //     public re-exports without panicking, and ignore comments/strings.
    let utf8_leak = strip_comments_and_strings(
        r#"const CN: char = '中'; const EMOJI: char = '🙂';
// 中文注释 🙂
const S: &str = "中文字符串 🙂";
pub use crate::domain::ChangeSet;
pub mod sqlite;
"#,
    );
    let utf8_hits = find_public_reexports(&utf8_leak, &["ChangeSet"], &["sqlite"]);
    assert_eq!(
        utf8_hits.len(),
        2,
        "{V}: scanner must catch pub use/pub mod after Chinese char and emoji literals: {utf8_hits:?}"
    );
    let utf8_safe = strip_comments_and_strings(
        r##"const CN: char = '？'; const EMOJI: char = '🙂';
// 中文注释 🙂 pub use crate::domain::ChangeSet;
/* 块注释 中文 🙂 pub mod sqlite; */
const S: &str = "中文字符串 🙂 pub use crate::domain::ChangeSet;";
const R: &str = r#"原始字符串 中文 🙂 pub mod sqlite;"#;
pub(crate) use crate::domain::ChangeSet;
"##,
    );
    assert!(
        find_public_reexports(&utf8_safe, &["ChangeSet"], &["sqlite"]).is_empty(),
        "{V}: scanner must not false-positive on comments/strings or panic on multibyte chars"
    );
    assert_eq!(
        find_struct_constructors(
            &strip_comments_and_strings(
                "const C: char = '中'; const E: char = '🙂'; pub(crate) fn forge() -> ChangeSet { ChangeSet { text } }"
            ),
            "ChangeSet",
        ),
        vec!["forge"],
        "{V}: find_struct_constructors must handle multibyte Chinese char and emoji literals"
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
    assert!(
        has_normalized_sig(
            "pub(crate) trait UnitOfWork:\n    crate::log::LogPort + crate::call::CallPort + crate::main_turn::TurnPort\n{",
            "pub(crate) trait UnitOfWork: crate::log::LogPort + crate::call::CallPort + crate::main_turn::TurnPort",
        ),
        "{V}: UnitOfWork bound check must tolerate rustfmt multiline wrap"
    );
    assert!(
        !has_normalized_sig(
            "pub(crate) trait UnitOfWork:\n    crate::log::LogPort + crate::call::CallPort\n{",
            "pub(crate) trait UnitOfWork: crate::log::LogPort + crate::call::CallPort + crate::main_turn::TurnPort",
        ),
        "{V}: UnitOfWork bound check must reject missing TurnPort supertrait"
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
        "CallPort",
        "TurnPort",
        "transport",
        "host",
    ];
    let forbidden_mods = [
        "sqlite",
        "domain",
        "files",
        "application",
        "marker",
        "backup",
        "transport",
        "host",
        "main_turn",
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

    // 3. Application layer defines inward port UnitOfWork: LogPort + CallPort + TurnPort
    //    and routes every ChangeSet installation through UnitOfWork::commit(&ChangeSet).
    let app = strip_comments_and_strings(&read_src("src/application.rs"));
    assert!(
        has_normalized_sig(
            &app,
            "pub(crate) trait UnitOfWork: crate::log::LogPort + crate::call::CallPort + crate::main_turn::TurnPort"
        ),
        "{V}: application must define inward port UnitOfWork extending LogPort + CallPort + TurnPort"
    );
    let uow = extract_braced_block(&app, "pub(crate) trait UnitOfWork:")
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

    let main_turn_code = strip_comments_and_strings(&read_src(MAIN_TURN_FILE));
    let turn_port = extract_braced_block(&main_turn_code, "pub(crate) trait TurnPort")
        .unwrap_or_else(|| panic!("{V}: missing trait TurnPort block in {MAIN_TURN_FILE}"));
    for sig in [
        "fn load_turn(&self, p: &Principal, owner: &SourceId) -> Result<Turn>;",
        "fn turn_input(&self, p: &Principal, owner: &SourceId) -> Result<InputRef>;",
    ] {
        assert!(
            has_normalized_sig(turn_port, sig),
            "{V}: TurnPort missing expected signature: {sig}"
        );
    }
    let turn_sql = strip_comments_and_strings(&read_src(TURN_SQL_FILE));
    assert!(
        has_normalized_sig(&turn_sql, "impl TurnPort for Local"),
        "{V}: {TURN_SQL_FILE} must implement TurnPort for Local"
    );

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

    // 6. WP05 Call boundary: SendPermit is move-only and unserializable (single
    //    handover, credential never in evidence), Dispatch cannot be duplicated into a
    //    second permit, Transmission cannot be forged by deserialization or cloned,
    //    transport/host stay private, and the only production target is OpenCode.
    const LEGAL_CALL_SAMPLE: &str = r#"
mod host;
pub mod provider;
mod transport;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Endpoint {
    OpenCode,
    #[cfg(test)]
    Loopback(u16),
}

/// Move-only.
pub struct SendPermit {
    dispatch: Dispatch,
    credential: String,
    active: Box<dyn Fn() -> bool + Send>,
}

impl SendPermit {
    pub fn attempt_id(&self) -> &str {
        &self.dispatch.attempt_id
    }
}

pub struct Transmission {
    slot: CallSlot,
    attempt_id: String,
    raw: Vec<u8>,
    outcome: Outcome,
    facts: Option<TransferFacts>,
    #[cfg(test)]
    timing: TransferTiming,
}

pub(crate) struct Dispatch {
    pub slot: CallSlot,
    pub attempt_id: String,
}
"#;
    let audit = |call: &str, extra: &[(&str, &str)]| {
        let mut files = vec![("src/call.rs".to_owned(), call.to_owned())];
        files.extend(
            extra
                .iter()
                .map(|(r, t)| ((*r).to_owned(), (*t).to_owned())),
        );
        audit_call_boundary(call, &files)
    };
    audit(LEGAL_CALL_SAMPLE, &[])
        .unwrap_or_else(|e| panic!("{V}: positive Call boundary control must pass: {e}"));
    let in_call_negatives = [
        (
            "derive_clone_permit",
            LEGAL_CALL_SAMPLE.replace(
                "pub struct SendPermit",
                "#[derive(Clone)]\npub struct SendPermit",
            ),
        ),
        (
            "cfg_attr_debug_permit",
            LEGAL_CALL_SAMPLE.replace(
                "pub struct SendPermit",
                "#[cfg_attr(test, derive(Debug))]\npub struct SendPermit",
            ),
        ),
        (
            "pub_credential",
            LEGAL_CALL_SAMPLE.replace("    credential: String,", "    pub credential: String,"),
        ),
        (
            "pub_crate_dispatch_field",
            LEGAL_CALL_SAMPLE.replace(
                "    dispatch: Dispatch,",
                "    pub(crate) dispatch: Dispatch,",
            ),
        ),
        (
            "derive_clone_dispatch",
            LEGAL_CALL_SAMPLE.replace(
                "pub(crate) struct Dispatch",
                "#[derive(Clone)]\npub(crate) struct Dispatch",
            ),
        ),
        (
            "derive_deserialize_transmission",
            LEGAL_CALL_SAMPLE.replace(
                "pub struct Transmission",
                "#[derive(serde::Deserialize)]\npub struct Transmission",
            ),
        ),
        (
            "pub_facts",
            LEGAL_CALL_SAMPLE.replace(
                "    facts: Option<TransferFacts>,",
                "    pub facts: Option<TransferFacts>,",
            ),
        ),
        (
            "pub_timing",
            LEGAL_CALL_SAMPLE.replace(
                "    timing: TransferTiming,",
                "    pub timing: TransferTiming,",
            ),
        ),
        (
            "pub_mod_transport",
            LEGAL_CALL_SAMPLE.replace("\nmod transport;", "\npub mod transport;"),
        ),
        (
            "pub_crate_mod_host",
            LEGAL_CALL_SAMPLE.replace("\nmod host;", "\npub(crate) mod host;"),
        ),
        (
            "loopback_in_production",
            LEGAL_CALL_SAMPLE.replace("    #[cfg(test)]\n    Loopback(u16),", "    Loopback(u16),"),
        ),
        (
            "loopback_wider_cfg",
            LEGAL_CALL_SAMPLE.replace("#[cfg(test)]", "#[cfg(any(test, feature = \"loop\"))]"),
        ),
        (
            "extra_production_endpoint",
            LEGAL_CALL_SAMPLE.replace("    OpenCode,", "    OpenCode,\n    Custom(String),"),
        ),
    ];
    for (case, sample) in &in_call_negatives {
        assert_ne!(
            sample.as_str(),
            LEGAL_CALL_SAMPLE,
            "{V}: negative {case} must mutate the sample"
        );
        assert!(
            audit(sample.as_str(), &[]).is_err(),
            "{V}: Call boundary negative control {case} must be rejected"
        );
    }
    let cross_file_negatives = [
        (
            "impl_clone_permit_elsewhere",
            "src/call/host.rs",
            "impl Clone for crate::call::SendPermit { fn clone(&self) -> Self { todo!() } }",
        ),
        (
            "impl_deserialize_transmission_elsewhere",
            "src/queue.rs",
            "impl<'de> serde::Deserialize<'de> for Transmission { }",
        ),
        (
            "impl_serialize_dispatch_elsewhere",
            "src/call/transport.rs",
            "impl serde::Serialize for super::Dispatch { }",
        ),
    ];
    for (case, rel, text) in cross_file_negatives {
        assert!(
            audit(LEGAL_CALL_SAMPLE, &[(rel, text)]).is_err(),
            "{V}: Call boundary negative control {case} must be rejected"
        );
    }
    audit_call_boundary(&read_src("src/call.rs"), &prod_rs_files())
        .unwrap_or_else(|e| panic!("{V}: src/call.rs violated the Call boundary: {e}"));
}

#[test]
fn t01_04_tx_cut_d04_build_domain_sql_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d04_build_domain_sql_none_c_normal_wp04";
    // Keep substring checks for SQL/FFI prefixes (so e.g. `sqlite3_open` is caught);
    // apply exact identifier boundaries solely to `Connection` to avoid false positives
    // on transport error variants such as `ConnectionFailed`.
    let forbidden_substr = [
        "rusqlite",
        "crate::sqlite",
        "Transaction",
        "OpenFlags",
        "sqlite3",
        "PRAGMA",
    ];
    let forbidden_idents = ["Connection"];
    let scan_sql = |code: &str| {
        let mut hits = find_forbidden(code, &forbidden_substr);
        hits.extend(find_forbidden_idents(code, &forbidden_idents));
        hits
    };
    let check_sql_clean = |rel: &str| {
        let raw = read_src(rel);
        let code = strip_comments_and_strings(&raw);
        let hits = scan_sql(&code);
        assert!(
            hits.is_empty(),
            "{V}: forbidden SQL reference {hits:?} found in {rel}"
        );
    };
    // Positive controls: transport error variants sharing the `Connection` prefix,
    // comments, and string literals must pass.
    for ok_sample in [
        "ConnectionFailed | ConnectionRefused | ConnectionAborted | ConnectionReset",
        "// use rusqlite::Connection;",
        "let msg = \"sqlite3_open\";",
    ] {
        let stripped = strip_comments_and_strings(ok_sample);
        assert!(
            scan_sql(&stripped).is_empty(),
            "{V}: SQL boundary scan must allow {ok_sample:?}"
        );
    }
    // Negative controls: real SQL identifiers and `sqlite3_*` FFI calls must be rejected.
    for bad_sample in [
        "use rusqlite::Connection;",
        "use crate::sqlite::open;",
        "let tx: Transaction;",
        "let db: Connection;",
        "extern \"C\" { fn sqlite3_open(p: *const u8); }",
        "sqlite3_exec(db, sql);",
    ] {
        let stripped = strip_comments_and_strings(bad_sample);
        assert!(
            !scan_sql(&stripped).is_empty(),
            "{V}: SQL boundary scan must reject {bad_sample:?}"
        );
    }
    for rel in [
        "src/domain.rs",
        "src/log.rs",
        "src/log/original.rs",
        "src/log/paging.rs",
        "src/log/sync.rs",
        "src/log/wal.rs",
        RUNTIME_FILE,
        MAIN_TURN_FILE,
    ] {
        check_sql_clean(rel);
    }
    // WP05: the Call core (including recovery and provider submodules) decides through
    // CallPort only; the transport thread holds no SQL or write connection.
    for rel in CALL_CORE_FILES {
        check_sql_clean(rel);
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

    // 1. Manifest: the WP04 ban list still applies to the whole Cargo.toml, except the
    //    single frozen transport line, which is validated field by field.
    const UREQ: &str =
        r#"ureq = { version = "3.6", default-features = false, features = ["rustls"] }"#;
    let legal_manifest = format!(
        "[package]\nname = \"secretary-rust-core\"\nedition = \"2024\"\n\n[dependencies]\nhmac = \"0.12\"\nserde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = {{ version = \"1\", features = [\"raw_value\"] }}\n{UREQ}\n\n[dev-dependencies]\ntempfile = \"3\"\n"
    );
    audit_cargo_manifest(&legal_manifest)
        .unwrap_or_else(|e| panic!("{V}: positive manifest control must pass: {e}"));
    let line = |base: &str, from: &str, to: &str| {
        let mutated = base.replace(from, to);
        assert_ne!(mutated, base, "{V}: manifest mutation {from:?} must apply");
        legal_manifest.replace(base, &mutated)
    };
    let add = |anchor: &str, extra: &str| {
        let mutated = legal_manifest.replace(anchor, &format!("{anchor}\n{extra}"));
        assert_ne!(
            mutated, legal_manifest,
            "{V}: manifest anchor {anchor:?} must exist"
        );
        mutated
    };
    let manifest_negatives = [
        (
            "ureq_default_features_on",
            line(UREQ, "default-features = false", "default-features = true"),
        ),
        (
            "ureq_default_features_omitted",
            line(UREQ, "default-features = false, ", ""),
        ),
        (
            "ureq_native_tls",
            line(UREQ, "\"rustls\"", "\"native-tls\""),
        ),
        (
            "ureq_extra_native_tls",
            line(UREQ, "\"rustls\"]", "\"rustls\", \"native-tls\"]"),
        ),
        (
            "ureq_extra_platform_verifier",
            line(UREQ, "\"rustls\"]", "\"rustls\", \"platform-verifier\"]"),
        ),
        (
            "ureq_extra_native_roots",
            line(UREQ, "\"rustls\"]", "\"rustls\", \"native-roots\"]"),
        ),
        (
            "ureq_extra_json",
            line(UREQ, "\"rustls\"]", "\"rustls\", \"json\"]"),
        ),
        (
            "ureq_no_provider_swap",
            line(UREQ, "\"rustls\"", "\"rustls-no-provider\""),
        ),
        (
            "ureq_duplicate_feature",
            line(UREQ, "\"rustls\"]", "\"rustls\", \"rustls\"]"),
        ),
        (
            "ureq_no_features",
            line(UREQ, ", features = [\"rustls\"]", ""),
        ),
        ("ureq_wrong_version", line(UREQ, "\"3.6\"", "\"2.12\"")),
        (
            "ureq_git_source",
            line(
                UREQ,
                "version = \"3.6\"",
                "git = \"https://example.invalid/u\", version = \"3.6\"",
            ),
        ),
        (
            "rustls_direct_dependency",
            add(
                "hmac = \"0.12\"",
                "rustls = { version = \"0.23\", default-features = false, features = [\"ring\"] }",
            ),
        ),
        (
            "aws_lc_direct_dependency",
            add("hmac = \"0.12\"", "aws-lc-rs = \"1\""),
        ),
        (
            "ring_direct_dependency",
            add("hmac = \"0.12\"", "ring = \"0.17\""),
        ),
        (
            "ring_table_form",
            add(
                "tempfile = \"3\"",
                "[dependencies.ring]\nversion = \"0.17\"",
            ),
        ),
        (
            "ring_renamed_dependency",
            add(
                "hmac = \"0.12\"",
                "crypto = { package = \"ring\", version = \"0.17\" }",
            ),
        ),
        (
            "webpki_roots_direct_dependency",
            add("hmac = \"0.12\"", "webpki-roots = \"1\""),
        ),
        ("ureq_in_dev_dependencies", add("tempfile = \"3\"", UREQ)),
        (
            "ureq_in_target_section",
            add(
                "tempfile = \"3\"",
                "[target.'cfg(unix)'.dependencies]\nureq = \"3.6\"",
            ),
        ),
        (
            "ureq_renamed",
            add(
                "hmac = \"0.12\"",
                "client = { package = \"ureq\", version = \"3.6\" }",
            ),
        ),
        (
            "reqwest_added",
            add("hmac = \"0.12\"", "reqwest = \"0.12\""),
        ),
        ("tokio_added", add("hmac = \"0.12\"", "tokio = \"1\"")),
        (
            "model_sdk_added",
            add("hmac = \"0.12\"", "async-openai = \"0.28\""),
        ),
        (
            "ureq_table_form",
            legal_manifest.replace(UREQ, "[dependencies.ureq]\nversion = \"3.6\""),
        ),
    ];
    for (case, sample) in &manifest_negatives {
        assert!(
            audit_cargo_manifest(sample).is_err(),
            "{V}: manifest negative control {case} must be rejected"
        );
    }
    audit_cargo_manifest(&read_src("Cargo.toml"))
        .unwrap_or_else(|e| panic!("{V}: Cargo.toml violated the dependency boundary: {e}"));

    // 2. Lockfile: the TLS stack (rustls with its aws-lc-rs/ring providers and
    //    webpki-roots) is reached only via root → ureq → rustls; no other HTTP/TLS
    //    stack, native/platform trust store or model SDK. The legal sample mirrors the
    //    edges of the frozen graph.
    let legal_lock = concat!(
        "version = 4\n\n",
        "[[package]]\nname = \"aws-lc-rs\"\nversion = \"1.20.0\"\ndependencies = [\n \"aws-lc-sys\",\n \"zeroize\",\n]\n\n",
        "[[package]]\nname = \"aws-lc-sys\"\nversion = \"0.48.0\"\ndependencies = [\n \"cc\",\n]\n\n",
        "[[package]]\nname = \"ring\"\nversion = \"0.17.14\"\ndependencies = [\n \"cc\",\n \"windows-sys 0.52.0\",\n]\n\n",
        "[[package]]\nname = \"rustls\"\nversion = \"0.23.49\"\ndependencies = [\n \"aws-lc-rs\",\n \"rustls-webpki\",\n]\n\n",
        "[[package]]\nname = \"rustls-webpki\"\nversion = \"0.103.17\"\ndependencies = [\n \"aws-lc-rs\",\n \"ring\",\n]\n\n",
        "[[package]]\nname = \"secretary-rust-core\"\nversion = \"0.1.0\"\ndependencies = [\n \"serde_json\",\n \"ureq\",\n]\n\n",
        "[[package]]\nname = \"ureq\"\nversion = \"3.6.0\"\ndependencies = [\n \"rustls\",\n \"webpki-roots\",\n]\n\n",
        "[[package]]\nname = \"webpki-roots\"\nversion = \"1.0.12\"\n",
    );
    audit_cargo_lock(legal_lock)
        .unwrap_or_else(|e| panic!("{V}: positive lockfile control must pass: {e}"));
    let pkg = |n: &str, v: &str, deps: &[&str]| {
        let deps: String = deps.iter().map(|d| format!(" \"{d}\",\n")).collect();
        format!(
            "{legal_lock}\n[[package]]\nname = \"{n}\"\nversion = \"{v}\"\ndependencies = [\n{deps}]\n"
        )
    };
    let root_deps = "dependencies = [\n \"serde_json\",\n \"ureq\",\n]";
    let lock_negatives = [
        ("tokio", pkg("tokio", "1.0.0", &[])),
        ("hyper", pkg("hyper", "1.0.0", &[])),
        ("openssl", pkg("openssl", "0.10.0", &[])),
        ("native_certs", pkg("rustls-native-certs", "0.8.0", &[])),
        (
            "platform_verifier",
            pkg("rustls-platform-verifier", "0.5.0", &[]),
        ),
        ("model_sdk", pkg("async-openai", "0.28.0", &[])),
        ("second_ureq", pkg("ureq", "3.6.1", &[])),
        (
            "other_crate_pulls_rustls",
            pkg("tls-helper", "0.1.0", &["rustls"]),
        ),
        (
            "other_crate_pulls_aws_lc",
            pkg("crypto-helper", "0.1.0", &["aws-lc-rs"]),
        ),
        (
            "other_crate_pulls_ring",
            pkg("crypto-helper", "0.1.0", &["ring"]),
        ),
        (
            "other_crate_pulls_aws_lc_sys",
            pkg("crypto-helper", "0.1.0", &["aws-lc-sys"]),
        ),
        (
            "other_crate_pulls_webpki_roots",
            pkg("roots-helper", "0.1.0", &["webpki-roots"]),
        ),
        (
            "root_direct_rustls",
            legal_lock.replace(
                root_deps,
                "dependencies = [\n \"rustls\",\n \"serde_json\",\n \"ureq\",\n]",
            ),
        ),
        (
            "root_direct_aws_lc",
            legal_lock.replace(
                root_deps,
                "dependencies = [\n \"aws-lc-rs 1.20.0\",\n \"serde_json\",\n \"ureq\",\n]",
            ),
        ),
        (
            "ureq_major_2",
            legal_lock.replace("\"3.6.0\"", "\"2.12.1\""),
        ),
        (
            "rustls_0_22",
            legal_lock.replace("\"0.23.49\"", "\"0.22.4\""),
        ),
        (
            "no_root_package",
            legal_lock.replace("\"secretary-rust-core\"", "\"other\""),
        ),
    ];
    for (case, sample) in &lock_negatives {
        assert_ne!(
            sample.as_str(),
            legal_lock,
            "{V}: lock negative {case} must mutate"
        );
        assert!(
            audit_cargo_lock(sample).is_err(),
            "{V}: lockfile negative control {case} must be rejected"
        );
    }
    audit_cargo_lock(&read_src("Cargo.lock"))
        .unwrap_or_else(|e| panic!("{V}: Cargo.lock violated the dependency boundary: {e}"));

    // 3. Code: network only in the transport; process spawning and URL tokens nowhere.
    assert_scanner_catches("use std::process::Command;", ALL_FILES_FORBIDDEN, V);
    let files_of = |items: &[(&str, &str)]| {
        items
            .iter()
            .map(|(r, t)| ((*r).to_owned(), (*t).to_owned()))
            .collect::<Vec<_>>()
    };
    assert!(
        network_violations(&files_of(&[(
            TRANSPORT_FILE,
            "use ureq::Agent; use rustls::ClientConfig; use std::net::SocketAddr; const U: &str = \"https://opencode.ai/inference/openai/v1\";"
        )]))
        .is_empty(),
        "{V}: positive control: transport may use ureq/rustls/std::net and URL strings"
    );
    assert!(
        network_violations(&files_of(&[(
            "src/call/provider.rs",
            "// the transport uses ureq\nlet s = \"rustls\"; let r = r#\"use ureq::Agent \"x\"\"#;"
        )]))
        .is_empty(),
        "{V}: comments, strings and raw strings must not count as code"
    );
    let network_negatives = [
        (
            "provider_imports_ureq",
            "src/call/provider.rs",
            "use ureq::Agent;",
        ),
        (
            "host_imports_rustls",
            "src/call/host.rs",
            "use rustls::ClientConfig;",
        ),
        (
            "transport_submodule_not_exempt",
            "src/call/transport/tls.rs",
            "use rustls::ClientConfig;",
        ),
        (
            "storage_adapter_socket",
            "src/sqlite/call.rs",
            "use std::net::TcpStream;",
        ),
        ("queue_http_types", "src/queue.rs", "use http::Request;"),
        (
            "hidden_after_quote_char",
            "src/call/provider.rs",
            "let q = '\"'; use ureq::Agent;",
        ),
        (
            "transport_reqwest",
            TRANSPORT_FILE,
            "use reqwest::blocking::Client;",
        ),
        (
            "transport_tokio",
            TRANSPORT_FILE,
            "use tokio::net::TcpStream;",
        ),
        (
            "transport_model_sdk",
            TRANSPORT_FILE,
            "use async_openai::Client;",
        ),
        (
            "transport_disables_tls_verify",
            TRANSPORT_FILE,
            "let c = config.dangerous().set_certificate_verifier(v);",
        ),
        (
            "transport_ureq_no_verify",
            TRANSPORT_FILE,
            "let tls = TlsConfig::builder().disable_verification(true);",
        ),
        (
            "transport_spawns_process",
            TRANSPORT_FILE,
            "std::process::Command::new(\"curl\");",
        ),
    ];
    for (case, rel, text) in network_negatives {
        assert!(
            !network_violations(&files_of(&[(rel, text)])).is_empty(),
            "{V}: network negative control {case} must be rejected"
        );
    }
    let files = prod_rs_files();
    for required in CALL_CORE_FILES {
        assert!(
            files.iter().any(|(rel, _)| rel == required),
            "{V}: scanner must enumerate {required}"
        );
    }
    for required in ["src/sqlite/call.rs", "src/sqlite/call/recovery.rs"] {
        assert!(
            files.iter().any(|(rel, _)| rel == required),
            "{V}: scanner must enumerate {required}"
        );
    }
    let violations = network_violations(&files);
    assert!(
        violations.is_empty(),
        "{V}: forbidden model/network/process call {violations:?}"
    );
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
            if depth > 0 {
                i = len;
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
    // 1. Only the storage adapters (sqlite.rs, log_sql.rs, backup.rs, from WP05
    //    sqlite/call.rs and from WP06 sqlite/turn.rs) may touch rusqlite; the two
    //    sub-adapters must reuse the store's single writer connection instead of
    //    opening their own.
    let forbidden = [
        "rusqlite",
        "Connection::open",
        "execute_batch",
        "pragma_update",
    ];
    assert_scanner_catches("rusqlite::Connection::open(p)", &forbidden, V);
    let files_of = |items: &[(&str, &str)]| {
        items
            .iter()
            .map(|(r, t)| ((*r).to_owned(), (*t).to_owned()))
            .collect::<Vec<_>>()
    };
    assert!(
        sql_violations(&files_of(&[
            ("src/sqlite.rs", "use rusqlite::Connection; db.execute_batch(s)?;"),
            (
                CALL_SQL_FILE,
                "use rusqlite::{Transaction, TransactionBehavior}; let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;"
            ),
            (
                TURN_SQL_FILE,
                "use rusqlite::{Connection, Transaction, params}; fn f(db: &Connection, tx: &Transaction<'_>) { db.prepare_cached(\"SELECT 1\"); tx.execute(\"INSERT INTO turn_events VALUES(1)\", params![]); }"
            ),
            ("src/call/host.rs", "// rusqlite is reached only through CallPort"),
            ("src/runtime.rs", "// rusqlite is reached only through the role port"),
        ]))
        .is_empty(),
        "{V}: positive control: storage adapters may use rusqlite on the store connection"
    );
    let sql_negatives = [
        (
            "transport_rusqlite",
            TRANSPORT_FILE,
            "use rusqlite::Connection;",
        ),
        (
            "host_opens_db",
            "src/call/host.rs",
            "let db = Connection::open(p)?;",
        ),
        (
            "provider_pragma",
            "src/call/provider.rs",
            "db.pragma_update(None, \"x\", 1)?;",
        ),
        (
            "sibling_not_exempt",
            "src/sqlite/other.rs",
            "use rusqlite::Connection;",
        ),
        (
            "nested_not_exempt",
            "src/sqlite/call/extra.rs",
            "use rusqlite::Connection;",
        ),
        (
            "call_sql_own_connection",
            CALL_SQL_FILE,
            "let db = rusqlite::Connection::open(p)?;",
        ),
        (
            "call_sql_own_flags_connection",
            CALL_SQL_FILE,
            "let db = rusqlite::Connection::open_with_flags(p, f)?;",
        ),
        // WP06: the Turn adapter has the same writer-only rule, and the new
        // Runtime, Main owner and step-provider paths stay SQL-free.
        (
            "turn_sql_own_connection",
            TURN_SQL_FILE,
            "let db = rusqlite::Connection::open(p)?;",
        ),
        (
            "turn_sql_own_flags_connection",
            TURN_SQL_FILE,
            "let db = Connection::open_with_flags(p, f)?;",
        ),
        (
            "turn_nested_not_exempt",
            "src/sqlite/turn/extra.rs",
            "use rusqlite::Connection;",
        ),
        (
            "runtime_rusqlite",
            "src/runtime.rs",
            "use rusqlite::Connection;",
        ),
        (
            "main_owner_rusqlite",
            "src/main_turn.rs",
            "use rusqlite::params;",
        ),
        (
            "step_provider_pragma",
            "src/call/provider/step.rs",
            "db.pragma_update(None, \"x\", 1)?;",
        ),
    ];
    for (case, rel, text) in sql_negatives {
        assert!(
            !sql_violations(&files_of(&[(rel, text)])).is_empty(),
            "{V}: SQL negative control {case} must be rejected"
        );
    }
    let files = prod_rs_files();
    // Every allowlisted adapter, sqlite/call.rs (landed in WP05) and sqlite/turn.rs
    // included, must exist so the allowlist never names a dead path.
    for adapter in SQL_ADAPTERS {
        assert!(
            files.iter().any(|(rel, _)| rel == adapter),
            "{V}: allowlisted storage adapter {adapter} missing from scan"
        );
    }
    for required in CALL_CORE_FILES {
        assert!(
            files.iter().any(|(rel, _)| rel == required),
            "{V}: SQL scanner must enumerate {required}"
        );
    }
    for required in [
        "src/sqlite/call/recovery.rs",
        "src/runtime.rs",
        "src/main_turn.rs",
    ] {
        assert!(
            files.iter().any(|(rel, _)| rel == required),
            "{V}: SQL scanner must enumerate {required}"
        );
    }
    let violations = sql_violations(&files);
    assert!(
        violations.is_empty(),
        "{V}: direct SQL/table access outside storage adapter {violations:?}"
    );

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

// ---------------------------------------------------------------------------
// WP06 L6 Runtime boundary registry and pure static scanners.
// ---------------------------------------------------------------------------

const RUNTIME_FILE: &str = "src/runtime.rs";
const MAIN_TURN_FILE: &str = "src/main_turn.rs";
/// Only top-level crate items/modules Runtime may reference.
const RUNTIME_ALLOWED_CRATE_ROOTS: &[&str] =
    &["call", "log", "queue", "types", "Error", "SourceId"];
/// Only Call-ledger Queue methods Runtime may invoke.
const RUNTIME_ALLOWED_QUEUE_METHODS: &[&str] = &[
    "call_snapshot",
    "prepare_step",
    "begin_step",
    "finish_call",
    "saved_output",
];
/// Registered `(file, type)` owners allowed to implement `runtime::Role`.
const REGISTERED_ROLE_OWNERS: &[(&str, &str)] = &[(MAIN_TURN_FILE, "MainRole")];
/// Single-writer ownership for WP05/WP06 Turn and Call tables.
const TABLE_WRITERS: &[(&str, &str)] = &[
    ("turn_events", TURN_SQL_FILE),
    ("call_receipts", CALL_SQL_FILE),
    ("call_refs", CALL_SQL_FILE),
    ("call_sources", CALL_SQL_FILE),
];

/// Collects every top-level `crate::<ident>` (and `crate::{a, b}`) segment in `code`.
fn runtime_crate_roots(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while let Some(pos) = code[i..].find("crate::") {
        let abs = i + pos;
        i = abs + "crate::".len();
        let left_ok =
            abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
        if !left_ok {
            continue;
        }
        let rest = code[i..].trim_start();
        if let Some(after_brace) = rest.strip_prefix('{') {
            if let Some(close) = after_brace.find('}') {
                for item in after_brace[..close].split(',') {
                    let seg: String = item
                        .trim()
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if !seg.is_empty() {
                        out.push(seg);
                    }
                }
            }
        } else {
            let seg: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !seg.is_empty() {
                out.push(seg);
            }
        }
    }
    out
}

/// Collects method names invoked on `queue`, any local alias initialized from
/// `.queue()`, or chained directly after `.queue().`.
fn find_queue_method_calls(code: &str) -> Vec<String> {
    let mut receivers = vec!["queue".to_owned()];
    for stmt in code.split(';') {
        let norm = normalize_sig(stmt);
        if let Some((lhs, rhs)) = norm.split_once('=')
            && rhs.contains(".queue()")
            && let Some(pos) = lhs.rfind("let ")
        {
            let after_let = lhs[pos + 4..].trim_start();
            let after_mut = after_let.strip_prefix("mut ").unwrap_or(after_let);
            let ident: String = after_mut
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() && !receivers.contains(&ident) {
                receivers.push(ident);
            }
        }
    }
    let mut methods = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while let Some(pos) = code[i..].find(".queue()") {
        let abs = i + pos + ".queue()".len();
        i = abs;
        let rest = code[abs..].trim_start();
        if let Some(after_dot) = rest.strip_prefix('.') {
            let after_dot = after_dot.trim_start();
            let name: String = after_dot
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let tail = after_dot[name.len()..].trim_start();
            if !name.is_empty() && (tail.starts_with('(') || tail.starts_with("::<")) {
                methods.push(name);
            }
        }
    }
    for recv in &receivers {
        let mut j = 0;
        while let Some(pos) = code[j..].find(recv.as_str()) {
            let abs = j + pos;
            let end = abs + recv.len();
            j = end;
            let left_ok = abs == 0
                || !(bytes[abs - 1].is_ascii_alphanumeric()
                    || bytes[abs - 1] == b'_'
                    || bytes[abs - 1] == b'.');
            let right_ok =
                end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
            if !left_ok || !right_ok {
                continue;
            }
            let rest = code[end..].trim_start();
            if let Some(after_dot) = rest.strip_prefix('.') {
                let after_dot = after_dot.trim_start();
                let name: String = after_dot
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                let tail = after_dot[name.len()..].trim_start();
                if !name.is_empty() && (tail.starts_with('(') || tail.starts_with("::<")) {
                    methods.push(name);
                }
            }
        }
    }
    methods
}

/// Finds all `(rel_path, target_type)` pairs implementing trait `Role` across `files`.
fn role_trait_impls(files: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (rel, text) in files {
        let code = strip_comments_and_strings(text);
        let bytes = code.as_bytes();
        let mut i = 0;
        while let Some(pos) = code[i..].find("impl") {
            let abs = i + pos;
            i = abs + 4;
            let left_ok =
                abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
            let right_ok = code[abs + 4..].starts_with(|c: char| c.is_whitespace() || c == '<');
            if !left_ok || !right_ok {
                continue;
            }
            let Some(open) = code[abs..].find(['{', ';']) else {
                continue;
            };
            let header = normalize_sig(&code[abs..abs + open]);
            let Some((lhs, rhs)) = header.rsplit_once(" for ") else {
                continue;
            };
            let trait_tok = lhs.split_whitespace().last().unwrap_or("");
            let trait_path = trait_tok.split('<').next().unwrap_or("");
            let trait_name = trait_path.rsplit("::").next().unwrap_or(trait_path);
            if trait_name == "Role" {
                let target = rhs.split(['<', ' ']).next().unwrap_or("");
                let target = target.rsplit("::").next().unwrap_or(target);
                out.push((rel.clone(), target.to_owned()));
            }
        }
    }
    out
}

fn sql_mutates_table(upper_norm: &str, table_upper: &str) -> bool {
    let has_target = |prefix: &str| {
        let mut start = 0;
        while let Some(pos) = upper_norm[start..].find(prefix) {
            let after = &upper_norm[start + pos + prefix.len()..];
            if matches!(after.chars().next(), None | Some(' ' | '(' | ';')) {
                return true;
            }
            start += pos + 1;
        }
        false
    };
    if has_target(&format!("INTO {table_upper}"))
        && (upper_norm.contains("INSERT ") || upper_norm.contains("REPLACE "))
    {
        return true;
    }
    if has_target(&format!("UPDATE {table_upper}"))
        || has_target(&format!("DELETE FROM {table_upper}"))
    {
        return true;
    }
    if upper_norm.contains("UPDATE OR ") {
        for policy in ["ABORT", "FAIL", "IGNORE", "REPLACE", "ROLLBACK"] {
            if has_target(&format!("UPDATE OR {policy} {table_upper}")) {
                return true;
            }
        }
    }
    false
}

/// Audits single-writer ownership of `turn_events` and `call_{receipts,refs,sources}`.
/// Read-only `SELECT` queries across adapters are permitted; mutating SQL outside
/// the owning adapter is rejected.
fn table_write_violations(files: &[(String, String)]) -> Result<(), String> {
    let mut seen_owner_writes = vec![false; TABLE_WRITERS.len()];
    let mut violations = Vec::new();
    for (rel, text) in files {
        let preserved = strip_comments_preserve_strings(text);
        for lit in extract_string_literals(&preserved) {
            let upper_norm = lit
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_uppercase();
            for (idx, (table, owner)) in TABLE_WRITERS.iter().enumerate() {
                if sql_mutates_table(&upper_norm, &table.to_uppercase()) {
                    if rel == owner {
                        seen_owner_writes[idx] = true;
                    } else {
                        violations.push(format!("{rel} mutates {table} (owner: {owner})"));
                    }
                }
            }
        }
    }
    if !violations.is_empty() {
        return Err(format!("single-writer table violations: {violations:?}"));
    }
    for (idx, (table, owner)) in TABLE_WRITERS.iter().enumerate() {
        if !seen_owner_writes[idx] {
            return Err(format!(
                "expected owning adapter {owner} to contain mutating SQL for {table}"
            ));
        }
    }
    Ok(())
}

/// Audits the WP06 L6 Runtime boundary over `(runtime_raw, all_files)`.
fn audit_runtime_boundary(runtime_raw: &str, files: &[(String, String)]) -> Result<(), String> {
    const RUNTIME_FORBIDDEN: &[&str] = &[
        // Main policy / Turn owner
        "main_turn",
        "MainRole",
        "TurnPort",
        "main_accept",
        "main_claim",
        "guide_turn",
        "cancel_turn",
        "renew_turn",
        "turn_events",
        // Scheduler / higher semantic modules
        "scheduler",
        "planner",
        "conscious",
        "notification",
        "approval",
        "super::",
        // Direct storage / filesystem / Queue construction
        "rusqlite",
        "UnitOfWork",
        "CallPort",
        "LogPort",
        "std::fs",
        "OpenOptions",
        "File::",
        "Queue::",
    ];
    const RUNTIME_FORBIDDEN_IDENTS: &[&str] = &["Store", "Handle", "Op"];

    let code = strip_comments_and_strings(runtime_raw);
    // 1. No forbidden Main, scheduler, higher semantic, or storage imports/tokens.
    for root in runtime_crate_roots(&code) {
        if !RUNTIME_ALLOWED_CRATE_ROOTS.contains(&root.as_str()) {
            return Err(format!(
                "{RUNTIME_FILE} references unauthorized crate::{root}"
            ));
        }
    }
    let mut hits = find_forbidden(&code, RUNTIME_FORBIDDEN);
    hits.extend(find_forbidden_idents(&code, RUNTIME_FORBIDDEN_IDENTS));
    if !hits.is_empty() {
        return Err(format!("{RUNTIME_FILE} forbidden tokens: {hits:?}"));
    }

    // 2. Runtime reaches Queue only through Call-ledger methods.
    let q_calls = find_queue_method_calls(&code);
    if q_calls.is_empty() {
        return Err(format!("{RUNTIME_FILE} made no recognized Queue calls"));
    }
    let bad_q: Vec<&String> = q_calls
        .iter()
        .filter(|m| !RUNTIME_ALLOWED_QUEUE_METHODS.contains(&m.as_str()))
        .collect();
    if !bad_q.is_empty() {
        return Err(format!(
            "{RUNTIME_FILE} calls non-Call-ledger Queue methods: {bad_q:?}"
        ));
    }

    // 3. Runtime holds no durable state of its own; Role stays crate-private.
    let rt_body = extract_braced_block(&code, "pub struct Runtime<'a>")
        .ok_or_else(|| format!("missing pub struct Runtime<'a> in {RUNTIME_FILE}"))?;
    let rt_fields: Vec<String> = rt_body
        .split(',')
        .map(normalize_sig)
        .filter(|s| !s.is_empty())
        .collect();
    if rt_fields != ["pub(crate) role: Box<dyn Role + 'a>"] {
        return Err(format!(
            "Runtime must hold only `pub(crate) role: Box<dyn Role + 'a>`, found {rt_fields:?}"
        ));
    }
    if !has_normalized_sig(&code, "pub(crate) trait Role")
        || has_normalized_sig(&code, "pub trait Role")
    {
        return Err(format!("{RUNTIME_FILE} must keep `pub(crate) trait Role`"));
    }

    // 4. `Role` is implemented only by registered owners.
    let impls = role_trait_impls(files);
    for (rel, ty) in &impls {
        if !REGISTERED_ROLE_OWNERS
            .iter()
            .any(|(f, t)| rel == f && ty == t)
        {
            return Err(format!(
                "unregistered Role impl `{ty}` in {rel}; registered: {REGISTERED_ROLE_OWNERS:?}"
            ));
        }
    }
    for (owner_file, owner_ty) in REGISTERED_ROLE_OWNERS {
        if !impls.iter().any(|(f, t)| f == owner_file && t == owner_ty) {
            return Err(format!(
                "missing registered Role impl `{owner_ty}` in {owner_file}"
            ));
        }
    }

    // 5. Turn and Call rows are written only by their single storage adapter.
    table_write_violations(files)?;
    Ok(())
}

#[test]
fn t02_05_tool_group_order_a51_advance_runtime_boundary_none_c_normal_wp06() {
    const V: &str = "t02_05_tool_group_order_a51_advance_runtime_boundary_none_c_normal_wp06";

    // Positive control: legal Runtime + registered MainRole + single-writer adapters
    // (including cross-adapter SELECT reads, which are permitted).
    const LEGAL_RUNTIME: &str = r#"
use crate::call::{Budget, CallSlot, RequestPlan};
use crate::log::Span;
use crate::queue::Queue;
use crate::types::{Result, digest};
use crate::{Error, SourceId};

pub(crate) trait Role {
    fn queue(&self) -> &Queue;
    fn token(&self) -> &str;
}

pub struct Runtime<'a> {
    pub(crate) role: Box<dyn Role + 'a>,
}

impl Runtime<'_> {
    fn run(&self, token: &str, plan: RequestPlan, slot: &CallSlot) -> Result<()> {
        let queue = self.role.queue();
        let _ = queue.call_snapshot(token, slot)?;
        let _ = queue.prepare_step(token, "p", plan.clone());
        let _ = queue.begin_step(token, "b", plan, "c")?;
        let _ = queue.finish_call(token, "f", todo!())?;
        let _ = self.role.queue().saved_output(self.role.token(), slot)?;
        Ok(())
    }
}
"#;
    const LEGAL_MAIN_TURN: &str =
        "impl Role for MainRole<'_> { fn queue(&self) -> &Queue { self.queue } }";
    const LEGAL_TURN_SQL: &str = r#"
fn f(tx: &Transaction<'_>) {
    tx.execute("INSERT INTO turn_events(tx_seq,owner) VALUES(?1,?2)", []);
    let _ = "SELECT 1 FROM call_receipts WHERE source_id=?1";
}
"#;
    const LEGAL_CALL_SQL: &str = r#"
fn f(tx: &Transaction<'_>) {
    let _ = "SELECT 1 FROM turn_events WHERE owner=?1";
    tx.execute("INSERT INTO call_receipts(tx_seq) VALUES(?1)", []);
    tx.execute("INSERT INTO call_refs(tx_seq) VALUES(?1)", []);
    tx.execute("INSERT INTO call_sources(tx_seq) VALUES(?1)", []);
}
"#;
    let audit = |rt: &str, extra: &[(&str, &str)]| {
        let mut files = vec![
            (RUNTIME_FILE.to_owned(), rt.to_owned()),
            (MAIN_TURN_FILE.to_owned(), LEGAL_MAIN_TURN.to_owned()),
            (TURN_SQL_FILE.to_owned(), LEGAL_TURN_SQL.to_owned()),
            (CALL_SQL_FILE.to_owned(), LEGAL_CALL_SQL.to_owned()),
        ];
        for (rel, text) in extra {
            if let Some(slot) = files.iter_mut().find(|(r, _)| r == rel) {
                slot.1 = (*text).to_owned();
            } else {
                files.push(((*rel).to_owned(), (*text).to_owned()));
            }
        }
        audit_runtime_boundary(rt, &files)
    };
    audit(LEGAL_RUNTIME, &[])
        .unwrap_or_else(|e| panic!("{V}: positive Runtime boundary control must pass: {e}"));

    // Single-factor negative controls inside src/runtime.rs.
    let runtime_negatives = [
        (
            "imports_main_turn",
            format!("use crate::main_turn::Turn;\n{LEGAL_RUNTIME}"),
        ),
        (
            "imports_scheduler",
            format!("use crate::scheduler::Plan;\n{LEGAL_RUNTIME}"),
        ),
        (
            "imports_semantic_module",
            format!("use crate::memory::Recall;\n{LEGAL_RUNTIME}"),
        ),
        (
            "imports_sqlite",
            format!("use crate::sqlite::Local;\n{LEGAL_RUNTIME}"),
        ),
        (
            "uses_super_bypass",
            format!("use super::main_turn;\n{LEGAL_RUNTIME}"),
        ),
        (
            "uses_std_fs",
            LEGAL_RUNTIME.replace("Ok(())", "let _ = std::fs::read(\"x\"); Ok(())"),
        ),
        (
            "calls_queue_main_accept",
            LEGAL_RUNTIME.replace(
                "let _ = queue.call_snapshot(token, slot)?;",
                "let _ = queue.main_accept(token, \"k\", \"t\")?;",
            ),
        ),
        (
            "calls_queue_via_alias",
            LEGAL_RUNTIME.replace(
                "let queue = self.role.queue();",
                "let queue = self.role.queue();\n        let q = self.role.queue();\n        let _ = q.submit(token);",
            ),
        ),
        (
            "calls_chained_queue_submit",
            LEGAL_RUNTIME.replace(
                "saved_output(self.role.token(), slot)",
                "submit(self.role.token())",
            ),
        ),
        (
            "opens_queue_directly",
            LEGAL_RUNTIME.replace("Ok(())", "let _ = Queue::open(todo!(), todo!()); Ok(())"),
        ),
        (
            "adds_durable_state_field",
            LEGAL_RUNTIME.replace(
                "pub(crate) role: Box<dyn Role + 'a>,",
                "pub(crate) role: Box<dyn Role + 'a>,\n    history: Vec<String>,",
            ),
        ),
        (
            "pub_trait_role",
            LEGAL_RUNTIME.replace("pub(crate) trait Role", "pub trait Role"),
        ),
        (
            "mentions_store_handle",
            LEGAL_RUNTIME.replace("Ok(())", "let _s: Option<&Store> = None; Ok(())"),
        ),
    ];
    for (case, sample) in &runtime_negatives {
        assert_ne!(
            sample.as_str(),
            LEGAL_RUNTIME,
            "{V}: negative {case} must mutate LEGAL_RUNTIME"
        );
        assert!(
            audit(sample.as_str(), &[]).is_err(),
            "{V}: Runtime boundary negative control {case} must be rejected"
        );
    }

    // Single-factor cross-file negative controls: Role ownership and single-writer tables.
    let cross_file_negatives = [
        (
            "unregistered_role_impl_other_file",
            "src/queue.rs",
            "impl crate::runtime::Role for RogueRole { fn queue(&self) -> &Queue { todo!() } }",
        ),
        (
            "unregistered_role_impl_in_main_turn",
            MAIN_TURN_FILE,
            "impl Role for MainRole<'_> {} impl Role for ShadowRole {}",
        ),
        (
            "call_adapter_writes_turn_events",
            CALL_SQL_FILE,
            "fn f(tx: &Transaction<'_>) { tx.execute(\"INSERT INTO turn_events(tx_seq) VALUES(1)\", []); tx.execute(\"INSERT INTO call_receipts(tx_seq) VALUES(1)\", []); tx.execute(\"INSERT INTO call_refs(tx_seq) VALUES(1)\", []); tx.execute(\"INSERT INTO call_sources(tx_seq) VALUES(1)\", []); }",
        ),
        (
            "turn_adapter_writes_call_receipts",
            TURN_SQL_FILE,
            "fn f(tx: &Transaction<'_>) { tx.execute(\"INSERT INTO turn_events(tx_seq) VALUES(1)\", []); tx.execute(\"UPDATE call_receipts SET action='x'\", []); }",
        ),
        (
            "sqlite_writes_call_refs",
            "src/sqlite.rs",
            "fn f(tx: &Transaction<'_>) { tx.execute(\"DELETE FROM call_refs WHERE tx_seq=1\", []); }",
        ),
        (
            "backup_writes_call_sources",
            "src/backup.rs",
            "fn f(tx: &Transaction<'_>) { tx.execute(\"REPLACE INTO call_sources(tx_seq) VALUES(1)\", []); }",
        ),
    ];
    for (case, rel, text) in cross_file_negatives {
        assert!(
            audit(LEGAL_RUNTIME, &[(rel, text)]).is_err(),
            "{V}: Runtime boundary negative control {case} must be rejected"
        );
    }

    // Audit the real production source tree.
    let files = prod_rs_files();
    for required in [RUNTIME_FILE, MAIN_TURN_FILE, TURN_SQL_FILE, CALL_SQL_FILE] {
        assert!(
            files.iter().any(|(rel, _)| rel == required),
            "{V}: scanner must enumerate {required}"
        );
    }
    audit_runtime_boundary(&read_src(RUNTIME_FILE), &files)
        .unwrap_or_else(|e| panic!("{V}: real crate violated WP06 L6 Runtime boundary: {e}"));
}
