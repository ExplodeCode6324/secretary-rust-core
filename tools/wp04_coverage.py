#!/usr/bin/env python3
"""WP04 post-run coverage reconciliation. Test tooling only, never product.

Reconciles, in both directions, the frozen WP04 contracts (A/B/C/D, fields and
condition pairs) against what a run actually proved. Nothing is credited from
names, source text or a parent test alone.

Usage (all paths explicit; --out must be a new or empty directory outside the repo):

  python3 tools/wp04_coverage.py --candidate <sha> --out <dir> \
      --cargo-output <cargo-test.txt> [--cargo-output <more.txt> ...] \
      [--repo <checkout>] [--run <run-id>] \
      [--evidence-root <WP04_EVIDENCE_DIR>] [--manifest <variants.jsonl> ...] \
      [--condition-evidence <observations.csv|.jsonl>] [--extra-pairs <pairs.csv>] \
      [--legal-edges <edges.csv>] [--llvm-json <llvm-cov-export.json>]

Input contracts:

* --cargo-output: plain libtest output of `cargo test` (without --nocapture).
  Every "running N tests" block must close with a consistent "test result" line.
* --evidence-root: the directory given to tests as WP04_EVIDENCE_DIR. Only files
  named index.json are read (labels only: test_name, attempt, disposition,
  candidate, run, evidence file list). The parent libtest test is the unique one
  whose last path segment equals test_name.
* --manifest (JSONL, one object per line) for grouped data-driven tests:
    {"variant": "<exact CSV or concrete name>", "disposition": "PASS|FAIL|UNKNOWN|
     NOT_TESTED|DEFERRED|INAPPLICABLE", "candidate": "<sha>", "parent": "<full
     libtest name, e.g. tests::a04::group>", "attempt": 1, "run": "<run>",
     "template": "<CSV name, only for a concrete suffixed variant>",
     "owner": "<#issue|WPnn|Tnn-nn, required for DEFERRED>",
     "reason": "<label, required for DEFERRED/INAPPLICABLE>"}
  PASS needs a parent that is `ok` in the cargo output and an attempt number.
  With --run, evidence and manifest records must name the same run.
  a13 concretes are fixed: <template>_{route,target,revision,body,set}.
* --condition-evidence: one row per atomic condition observation with exactly the
  WP04-conditions columns: candidate, source_path, function, statement
  (line or line:col), decision, condition, pair_id, test_name, attempt, setup,
  changed_input, evaluated (1/0), truth (1/0/–), branch, before, after,
  unrelated_progress, recovery, evidence, result. result is PASS/FAIL/UNKNOWN/
  NOT_TESTED for observations, or CONSTRAINT (evidence + nearest legal pair in
  changed_input), DEFERRED (owner in evidence) or STATIC (d04 evidence).
* --extra-pairs: pairs for new decisions, WP04-conditions.csv columns, new ids.
* --legal-edges: CSV with columns decision,before,after (documented legal states).
* --llvm-json: `cargo llvm-cov --json` export (branch data needs --branch).
  Use the build checkout as --repo. Only its absolute paths and exact
  repository-relative source paths match. Missing branch counts are null.

Outputs (0600 files): report.json, summary.md, variants.csv, pairs.csv, sites.csv.
Only labels, counts, repo-relative paths, line numbers and evidence locators
<candidate>/<run>/<test_name>/<attempt>/ are written; free text is never copied.
Exit 0: reconciled without input errors. 1: input or contract errors (first error
kept in report.json). 2: usage. Exit 0 does not mean coverage is complete.
"""

from __future__ import annotations

import argparse
import bisect
import csv
import hashlib
import io
import json
import os
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

DEC = Path("docs/architecture/acceptance/decisions")
REG_FILES = {"A": "WP04-A.csv", "B": "WP04-B.csv", "C": "WP04-C.csv", "D": "WP04-D.csv"}
FIELDS_FILE, PAIRS_FILE = "WP04-fields.csv", "WP04-conditions.csv"
HEAD9 = ["case_id", "stem", "row", "entry", "variant", "cut", "lane", "profile", "wp"]
HEAD_REG = HEAD9 + ["result"]
HEAD_FIELDS = HEAD_REG + ["object", "field", "logical_type", "context", "expected"]
HEAD_PAIRS = ["pair_id", "control_predicate", "design", "control_test", "if_true",
              "changed_test", "if_false", "result"]
FROZEN = {"business_rows": 1235, "groups": 119, "field_rows": 1228, "field_positions": 144,
          "variants": 2463, "pair_rows": 567, "pair_targets": 482, "pair_groups": 105}
FROZEN_DESIGN = {"target": 208, "isolate": 185, "evidence": 43, "state": 33,
                 "optional": 7, "static": 6}
FROZEN_REGISTER = {"a": (109, 109), "b": (253, 259), "c": (102, 181), "d": (18, 18)}
RUNTIME_DESIGNS = ("target", "isolate", "evidence", "state")
A13_PAIR_SUFFIX = {"a13.1": "route", "a13.2": "target", "a13.3": "revision", "a13.4": "body"}
A13_EXPAND = {"same_intent": ("route", "target", "revision", "body", "set"),
              "changed_route": ("route",), "changed_target": ("target",),
              "changed_revision": ("revision",), "changed_body": ("body",),
              "target_set_changed": ("set",)}
EVIDENCE_COLS = ["candidate", "source_path", "function", "statement", "decision", "condition",
                 "pair_id", "test_name", "attempt", "setup", "changed_input", "evaluated",
                 "truth", "branch", "before", "after", "unrelated_progress", "recovery",
                 "evidence", "result"]
DISPOSITIONS = {"PASS", "FAIL", "UNKNOWN", "NOT_TESTED", "DEFERRED", "INAPPLICABLE"}
OBS_RESULTS = {"PASS", "FAIL", "UNKNOWN", "NOT_TESTED"}
EV_RESULTS = OBS_RESULTS | {"CONSTRAINT", "DEFERRED", "STATIC"}
OWNER_RE = re.compile(r"#\d+|\bWP\d{2}[a-z]?\b|\bT\d{2}-\d{2}\b")
LABEL_RE = re.compile(r"[A-Za-z0-9_.:/\-–=]{1,120}")
STATUS_ORDER = ["FAIL", "UNKNOWN", "VERIFIED", "DEFERRED", "INAPPLICABLE", "NOT_TESTED",
                "UNCREDITED", "NAME_ONLY", "ABSENT"]
WEAKEST_FIRST = ["ABSENT", "NAME_ONLY", "UNCREDITED", "NOT_TESTED", "INAPPLICABLE", "DEFERRED"]
LIMITATIONS = [
    "Condition truth, branch and decision values are self-reported by test instrumentation; "
    "the tool checks consistency, verified tests and attempts, not actual evaluation.",
    "Lexical source inventory is approximate (no Rust parser, macro_rules bodies skipped, "
    "closures and hidden branches such as unwrap_or or then are not decisions). It never "
    "credits coverage. Without branch records an LLVM export gives no condition denominator.",
    "LLVM lines stand in for statements; branch records in macro expansions are skipped; "
    "Rust branch coverage omits match arms and `?`; aggregated LLVM data maps no tests.",
    "The tool does not check the source tree is the candidate; compare git blob hashes in "
    "report.json with `git ls-tree -r <candidate>`.",
    "FX-07–09 records are not read; only index.json labels are read from evidence.",
    "When several pair targets prove the same site, the first by sort order keeps the flip.",
    "Legal state transitions come only from --legal-edges; without it there is no denominator.",
    "SIGKILL process cuts only; no physical power loss or real host resource exhaustion.",
]


class Run:
    def __init__(self):
        self.errors: list[dict] = []

    def error(self, kind: str, msg: str):
        self.errors.append({"kind": kind, "msg": msg})


def label(s) -> str:
    s = "" if s is None else str(s).strip()
    if not s:
        return ""
    if LABEL_RE.fullmatch(s) and not s.startswith(("/", "~")) and "://" not in s and ".." not in s:
        return s
    return "<redacted>"


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def git_blob(b: bytes) -> str:
    return hashlib.sha1(b"blob %d\0" % len(b) + b).hexdigest()


def show(path: Path, repo: Path) -> str:
    try:
        return path.resolve().relative_to(repo).as_posix()
    except ValueError:
        return "<external>/" + path.name


# ----------------------------------------------------------------- contracts

def read_csv(path: Path, header: list[str], run: Run, repo: Path) -> list[tuple[int, dict]]:
    with open(path, newline="", encoding="utf-8") as f:
        rows = list(csv.reader(f))
    if not rows or rows[0] != header:
        run.error("contract", f"{show(path, repo)}: header differs from frozen contract")
        return []
    out = []
    for ln, r in enumerate(rows[1:], start=2):
        if len(r) != len(header):
            run.error("contract", f"{show(path, repo)}:{ln}: {len(r)} columns")
            continue
        out.append((ln, dict(zip(header, r))))
    return out


def csv_name(r: dict) -> str:
    return "_".join(r[c] for c in HEAD9).lower().replace("-", "_")


def load_pairs(path: Path, run: Run, repo: Path, variants: dict, added: bool) -> list[dict]:
    pairs = []
    for ln, r in read_csv(path, HEAD_PAIRS, run, repo):
        p = {"pair_id": r["pair_id"], "line": ln, "design": r["design"],
             "control": r["control_test"], "changed": r["changed_test"],
             "predicate": r["control_predicate"], "added": added,
             "source": show(path, repo)}
        for end in ("control", "changed"):
            v = variants.get(p[end])
            if not v or v["kind"] != "business":
                run.error("contract", f"{p['source']}:{ln}: {end} endpoint is not a CSV test name")
        if p["design"] not in FROZEN_DESIGN:
            run.error("contract", f"{p['source']}:{ln}: unknown design {label(p['design'])}")
        pairs.append(p)
    return pairs


def load_contract(repo: Path, run: Run, extra_pairs: Path | None):
    variants: dict[str, dict] = {}
    groups, positions = set(), set()
    business = fields = 0
    for reg, fname in REG_FILES.items():
        for ln, r in read_csv(repo / DEC / fname, HEAD_REG, run, repo):
            n = csv_name(r)
            if n in variants:
                run.error("contract", f"{fname}:{ln}: duplicate test name")
            variants[n] = {"kind": "business", "register": reg, "group": r["row"],
                           "variant": r["variant"], "expected": ""}
            groups.add(r["row"])
            business += 1
    for ln, r in read_csv(repo / DEC / FIELDS_FILE, HEAD_FIELDS, run, repo):
        n = csv_name(r)
        if n in variants:
            run.error("contract", f"{FIELDS_FILE}:{ln}: duplicate test name")
        variants[n] = {"kind": "field", "register": "F", "group": r["row"],
                       "variant": r["variant"], "expected": r["expected"],
                       "object": r["object"], "field": r["field"], "context": r["context"]}
        positions.add(r["row"])
        fields += 1
    got = {"business_rows": business, "groups": len(groups), "field_rows": fields,
           "field_positions": len(positions), "variants": len(variants)}
    pairs = load_pairs(repo / DEC / PAIRS_FILE, run, repo, variants, False)
    design_of: dict[str, str] = {}
    for p in pairs:
        if design_of.setdefault(p["pair_id"], p["design"]) != p["design"]:
            run.error("contract", f"{PAIRS_FILE}:{p['line']}: design differs within {p['pair_id']}")
    got.update(pair_rows=len(pairs), pair_targets=len(design_of),
               pair_groups=len({pid.split(".")[0] for pid in design_of}))
    for k, want in FROZEN.items():
        if got.get(k) != want:
            run.error("contract", f"frozen count {k}: expected {want}, found {got.get(k)}")
    dcount = Counter(design_of.values())
    for d, want in FROZEN_DESIGN.items():
        if dcount.get(d, 0) != want:
            run.error("contract", f"design {d}: expected {want} targets, found {dcount.get(d, 0)}")
    for reg, (t_want, r_want) in FROZEN_REGISTER.items():
        t = sum(1 for pid in design_of if pid.startswith(reg))
        r = sum(1 for p in pairs if p["pair_id"].startswith(reg))
        if (t, r) != (t_want, r_want):
            run.error("contract", f"register {reg}: expected {t_want}/{r_want} targets/rows, found {t}/{r}")
    if extra_pairs:
        for p in load_pairs(extra_pairs, run, repo, variants, True):
            if p["pair_id"] in design_of:
                run.error("input", f"{p['source']}:{p['line']}: extra pair reuses frozen id")
                continue
            pairs.append(p)
    required: dict[str, set] = defaultdict(set)
    concrete_of: dict[str, str] = {}
    a13 = [n for n, v in variants.items() if v["group"] == "a13"]
    if sorted(variants[n]["variant"] for n in a13) != sorted(A13_EXPAND):
        run.error("contract", "a13 template variants differ from the frozen suffix rule")
    for n in a13:
        for sfx in A13_EXPAND.get(variants[n]["variant"], ()):
            concrete_of[f"{n}_{sfx}"] = n
            required[n].add(f"{n}_{sfx}")
    return variants, pairs, required, concrete_of


# ------------------------------------------------------------- cargo output

TEST_RE = re.compile(r"^test (.+?) \.\.\. (ok|FAILED|ignored)\b")
RUNNING_RE = re.compile(r"^running (\d+) tests?$")
RESULT_RE = re.compile(r"^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured")
STDOUT_RE = re.compile(r"^---- (.+?) stdout ----$")
PANIC_RE = re.compile(r"panicked at ([^\s:]+):(\d+):(\d+)")
COMPILE_RE = re.compile(r"^error(\[E\d{4}\]: |: could not compile)")
ANSI_RE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")


def parse_cargo(paths: list[Path], run: Run, repo: Path):
    seen: dict[str, list[str]] = defaultdict(list)
    panic_at: dict[str, str] = {}
    first_failure = None
    for path in paths:
        name = show(path, repo)
        block = None
        section = None
        for ln, raw in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            line = ANSI_RE.sub("", raw).rstrip("\r")
            if m := COMPILE_RE.match(line):
                run.error("build", f"{name}:{ln}: compiler error {m.group(1).strip(': ')}")
            if m := RUNNING_RE.match(line):
                if block is not None:
                    run.error("cargo", f"{name}:{ln}: test block without result line")
                block = (int(m.group(1)), Counter())
                section = None
                continue
            if m := TEST_RE.match(line):
                seen[m.group(1)].append(m.group(2))
                if block is None:
                    run.error("cargo", f"{name}:{ln}: test line outside a running block")
                else:
                    block[1][m.group(2)] += 1
                if m.group(2) == "FAILED" and first_failure is None:
                    first_failure = m.group(1)
                continue
            if m := RESULT_RE.match(line):
                reported = tuple(map(int, m.groups()))
                if (block is None or block[0] != sum(reported) or
                        tuple(block[1][s] for s in ("ok", "FAILED", "ignored", "measured")) != reported):
                    run.error("cargo", f"{name}:{ln}: running/parsed/result counts disagree "
                                       "(truncated or interleaved output)")
                block = None
                continue
            if m := STDOUT_RE.match(line):
                section = m.group(1)
                continue
            if section and (m := PANIC_RE.search(line)) and section not in panic_at:
                path_s = m.group(1)
                path_s = path_s if not path_s.startswith("/") else Path(path_s).name
                panic_at[section] = f"{label(path_s)}:{m.group(2)}"
        if block is not None:
            run.error("cargo", f"{name}: final test block has no result line")
    if not seen:
        run.error("cargo", "no libtest result lines found in cargo output")
    final, flaky = {}, []
    for t, outs in seen.items():
        if "FAILED" in outs:
            final[t] = "FAILED"
            if "ok" in outs:
                flaky.append(t)
        elif "ok" in outs:
            final[t] = "ok"
        else:
            final[t] = "ignored"
    return final, flaky, panic_at, first_failure


# ---------------------------------------------------------------- manifests

def load_records(manifests: list[Path], evidence_root: Path | None, run: Run, repo: Path):
    recs = []
    for path in manifests:
        for ln, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if not line.strip():
                continue
            where = f"{show(path, repo)}:{ln}"
            try:
                o = json.loads(line)
            except json.JSONDecodeError:
                run.error("manifest", f"{where}: not JSON")
                continue
            if not isinstance(o, dict):
                run.error("manifest", f"{where}: not an object")
                continue
            recs.append(make_record(o, where, "manifest", run))
    if evidence_root:
        for root, dirs, files in os.walk(evidence_root):
            dirs[:] = sorted(d for d in dirs if not os.path.islink(os.path.join(root, d)))
            p = Path(root) / "index.json"
            if "index.json" not in files or p.is_symlink():
                continue
            where = "<evidence>/" + p.relative_to(evidence_root).as_posix()
            try:
                o = json.loads(p.read_text(encoding="utf-8"))
            except (json.JSONDecodeError, UnicodeDecodeError):
                run.error("evidence", f"{where}: unreadable index")
                continue
            if not isinstance(o, dict) or not isinstance(o.get("evidence", []), list):
                run.error("evidence", f"{where}: malformed index")
                continue
            o = {"variant": o.get("test_name"), "disposition": o.get("disposition"),
                 "candidate": o.get("candidate"), "run": o.get("run"), "attempt": o.get("attempt"),
                 "first_error": "first_error.txt" in (o.get("evidence") or [])}
            recs.append(make_record(o, where, "index", run))
    return [r for r in recs if r]


def make_record(o: dict, where: str, origin: str, run: Run):
    v, d, c = o.get("variant"), o.get("disposition"), o.get("candidate")
    att = o.get("attempt")
    if (not isinstance(v, str) or not v or not isinstance(d, str) or d not in DISPOSITIONS
            or not isinstance(c, str) or not c):
        run.error(origin, f"{where}: needs variant, candidate and a known disposition")
        return None
    if att is not None and (type(att) is not int or att < 1):
        run.error(origin, f"{where}: attempt must be a positive integer")
        return None
    if d == "DEFERRED" and not (OWNER_RE.search(str(o.get("owner", ""))) and o.get("reason")):
        run.error(origin, f"{where}: DEFERRED needs an owner (#n, WPnn, Tnn-nn) and reason")
        return None
    if d == "INAPPLICABLE" and not o.get("reason"):
        run.error(origin, f"{where}: INAPPLICABLE needs a reason")
        return None
    parent = o.get("parent")
    return {"variant": v, "disposition": d, "candidate": c, "run": o.get("run"),
            "attempt": att, "parent": parent if isinstance(parent, str) and parent else None,
            "template": o.get("template"), "owner": OWNER_RE.findall(str(o.get("owner", ""))),
            "first_error": bool(o.get("first_error")), "where": where, "origin": origin}


def last_seg(name: str) -> str:
    return name.rsplit("::", 1)[-1]


def reconcile_variants(variants, required, concrete_of, records, cargo, args, run):
    final = cargo
    by_seg = defaultdict(list)
    for t in final:
        by_seg[last_seg(t)].append(t)
    ignored = Counter()
    recs = []
    for r in records:
        if r["candidate"] != args.candidate:
            ignored["other_candidate"] += 1
        elif args.run and r["run"] != args.run:
            ignored["other_run"] += 1
        else:
            recs.append(r)
    for r in recs:  # declared concretes first
        t = r["template"]
        if not t:
            continue
        if (not isinstance(t, str) or t not in variants or r["variant"] in variants
                or concrete_of.get(r["variant"], t) != t):
            run.error("manifest", f"{r['where']}: bad template mapping")
            r["template"] = None
        elif variants[t]["group"] == "a13" and r["variant"] not in required[t]:
            run.error("manifest", f"{r['where']}: a13 concrete must use a frozen suffix")
        else:
            concrete_of[r["variant"]] = t
            required[t].add(r["variant"])
    instances = {n for n in variants if n not in required} | set(concrete_of)
    known = instances | set(variants)
    by_inst, extra, template_claims = defaultdict(list), [], []
    for r in recs:
        if r["variant"] in required:
            template_claims.append(r["variant"])
        elif r["variant"] in instances:
            by_inst[r["variant"]].append(r)
        else:
            extra.append(label(r["variant"]))

    def judge(r):
        d = r["disposition"]
        if d in ("DEFERRED", "INAPPLICABLE"):
            return d, None
        parent = r["parent"]
        if parent is None:
            cands = by_seg.get(r["variant"], [])
            if len(cands) > 1:
                return ("UNCREDITED" if d == "PASS" else d), "ambiguous_parent"
            parent = cands[0] if cands else None
        r["resolved_parent"] = parent
        if parent is None or parent not in final:
            return ("UNCREDITED" if d == "PASS" else d), "parent_not_in_output"
        seg = last_seg(parent)
        if seg != r["variant"] and seg in known and concrete_of.get(r["variant"]) != seg:
            return ("UNCREDITED" if d == "PASS" else d), "cross_credit"
        if final[parent] == "FAILED":
            return "FAIL", "parent_failed"
        if final[parent] == "ignored":
            return "NOT_TESTED", "parent_ignored"
        if d == "PASS":
            return ("VERIFIED", None) if r["attempt"] else ("UNCREDITED", "no_attempt")
        return d, None

    inst = {}
    fanout = Counter()
    for n in sorted(instances):
        judged, reasons, attempts, locators, owners = [], set(), set(), [], set()
        first_error_kept = False
        for r in by_inst.get(n, []):
            s, why = judge(r)
            judged.append(s)
            if why:
                reasons.add(why)
            owners.update(r["owner"])
            first_error_kept |= r["first_error"]
            if s == "VERIFIED":
                attempts.add(r["attempt"])
                fanout[r.get("resolved_parent")] += 1
                locators.append(f"{label(args.candidate)}/{label(r['run'] or '-')}/{n}/{r['attempt']:03d}/")
        same_named = [final[t] for t in by_seg.get(n, [])]
        if "FAILED" in same_named:
            judged.append("FAIL")
            reasons.add("same_named_test_failed")
        if not judged:
            judged.append("NAME_ONLY" if "ok" in same_named else "ABSENT")
        status = next(s for s in STATUS_ORDER if s in judged)
        inst[n] = {"status": status, "reasons": sorted(reasons), "attempts": attempts,
                   "locators": locators, "owners": sorted(owners),
                   "first_error_kept": first_error_kept}
    linked = {r.get("resolved_parent") or r["parent"] for r in recs}
    unmapped = sorted(label(t) for t in final if t not in linked and last_seg(t) not in known)
    return inst, {"ignored_records": dict(ignored), "extra_records": sorted(set(extra)),
                  "template_claims": sorted(set(template_claims)), "unmapped_tests": unmapped,
                  "fanout": {label(k): v for k, v in fanout.most_common() if k}}


def combine(statuses: list[str]) -> str:
    if statuses and all(s == "VERIFIED" for s in statuses):
        return "VERIFIED"
    for s in ("FAIL", "UNKNOWN"):
        if s in statuses:
            return s
    if "VERIFIED" in statuses:
        return "PARTIAL"
    return next((s for s in WEAKEST_FIRST if s in statuses), "ABSENT")


def instances_of(name: str, required) -> list[str]:
    return sorted(required[name]) if name in required else [name]


# ------------------------------------------------------------ Rust sources

RAW_START = re.compile(r'b?r(#*)"')
CHAR_LIT = re.compile(r"'(?:\\(?:x[0-9A-Fa-f]{2}|u\{[0-9A-Fa-f_]{1,8}\}|.)|[^\\'\n])'")
TOKEN = re.compile(r"[A-Za-z_][A-Za-z0-9_]*|&&|\|\||=>|->|::|'[A-Za-z_][A-Za-z0-9_]*|[0-9][A-Za-z0-9_.]*|\S")
OPEN, CLOSE = {"{": "}", "(": ")", "[": "]"}, {"}", ")", "]"}


def strip_rust(src: str) -> str:
    out, n, i = list(src), len(src), 0

    def blank(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
        elif src.startswith("/*", i):
            depth, j = 0, i
            while j < n:
                if src.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif src.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                    if depth == 0:
                        break
                else:
                    j += 1
        else:
            word = i > 0 and (src[i - 1].isalnum() or src[i - 1] == "_")
            m = RAW_START.match(src, i) if c in "br" and not word else None
            if m:
                end = '"' + m.group(1)
                j = src.find(end, m.end())
                j = n if j < 0 else j + len(end)
            elif c == '"' or (c == "b" and not word and src.startswith('b"', i)):
                j = i + (2 if c == "b" else 1)
                while j < n and src[j] != '"':
                    j += 2 if src[j] == "\\" else 1
                j = min(j + 1, n)
            elif c == "'" and (m := CHAR_LIT.match(src, i)):
                j = m.end()
            else:
                i += 1
                continue
        blank(i, j)
        i = j
    return "".join(out)


def tokenize(clean: str):
    starts = [0] + [m.end() for m in re.finditer("\n", clean)]
    toks = []
    for m in TOKEN.finditer(clean):
        line = bisect.bisect_right(starts, m.start())
        toks.append((m.group(), line, m.start() - starts[line - 1] + 1))
    return toks


def matching(toks, i):
    o, c, depth = toks[i][0], OPEN[toks[i][0]], 0
    for j in range(i, len(toks)):
        if toks[j][0] == o:
            depth += 1
        elif toks[j][0] == c:
            depth -= 1
            if depth == 0:
                return j
    return len(toks) - 1


def item_end(toks, j):
    depth = 0
    while j < len(toks):
        t = toks[j][0]
        if t in OPEN:
            depth += 1
        elif t in CLOSE:
            if depth == 0:
                return j - 1
            depth -= 1
            if depth == 0 and t == "}":
                return j
        elif t in (";", ",") and depth == 0:
            return j
        j += 1
    return len(toks) - 1


def is_test_attr(body: str) -> bool:
    return body == "test" or (body.startswith("cfg(") and "not(" not in body
                              and re.search(r"\btest\b", body) is not None)


def exclusions(toks):
    excl, mods, whole, i, n = [False] * len(toks), [], False, 0, len(toks)
    while i < n:
        t = toks[i][0]
        if t == "#" and i + 1 < n and toks[i + 1][0] in ("[", "!"):
            inner = toks[i + 1][0] == "!"
            k = i + 2 if inner else i + 1
            if k < n and toks[k][0] == "[":
                e = matching(toks, k)
                if is_test_attr("".join(x[0] for x in toks[k + 1:e])):
                    if inner:
                        whole = True
                    j = e + 1
                    while j + 1 < n and toks[j][0] == "#" and toks[j + 1][0] == "[":
                        j = matching(toks, j + 1) + 1
                    end = item_end(toks, j)
                    span = [x[0] for x in toks[j:end + 1]]
                    if span and span[-1] == ";" and "mod" in span:
                        k2 = span.index("mod") + 1
                        if k2 < len(span):
                            mods.append(span[k2])
                    for m in range(i, end + 1):
                        excl[m] = True
                    i = end + 1
                    continue
                i = e + 1
                continue
        if t == "macro_rules" and i + 3 < n and toks[i + 1][0] == "!" and toks[i + 3][0] in OPEN:
            e = matching(toks, i + 3)
            for m in range(i, e + 1):
                excl[m] = True
            i = e + 1
            continue
        i += 1
    return excl, mods, whole


def scan_sites(rel: str, toks, excl):
    sites, n = [], len(toks)
    stats = Counter()
    brace = paren = 0
    fn_stack, pending_fn, prev = [], None, None
    consumed, stmt, last_chain, chain_dec, let_stmt = set(), 0, None, "", False

    def add(kind, k, atomic, decision):
        sites.append({"path": rel, "line": toks[k][1], "col": toks[k][2], "kind": kind,
                      "function": fn_stack[-1][0] if fn_stack else "", "atomic": atomic,
                      "decision": decision})

    for i in range(n):
        if excl[i]:
            continue
        t, line, col = toks[i]
        here = f"{line}:{col}"
        if t == "fn" and i + 1 < n:
            pending_fn = toks[i + 1][0]
            stats["functions"] += 1
        elif t == "{":
            if pending_fn and paren == 0:
                fn_stack.append((pending_fn, brace))
                pending_fn = None
            brace, stmt, let_stmt = brace + 1, stmt + 1, False
        elif t == "}":
            brace, stmt, let_stmt = brace - 1, stmt + 1, False
            if fn_stack and fn_stack[-1][1] == brace:
                fn_stack.pop()
        elif t in ("(", "["):
            paren += 1
        elif t in (")", "]"):
            paren -= 1
        elif t == ";":
            if paren == 0:
                stats["statements_approx"] += 1
                pending_fn = None
            stmt, let_stmt = stmt + 1, False
        elif t == "let" and prev in (None, ";", "{", "}"):
            let_stmt = True
        elif t in ("if", "while"):
            add(t + ("_let" if i + 1 < n and toks[i + 1][0] == "let" else ""), i, False, here)
            ops, j, d = [i + 1], i + 1, 0
            while j < n:
                tj = toks[j][0]
                if tj == "{" and d == 0 or tj == "=>" and d == 0:
                    break
                if tj in OPEN:
                    d += 1
                elif tj in CLOSE:
                    d -= 1
                    if d < 0:
                        break
                elif tj in ("&&", "||"):
                    consumed.add(j)
                    ops.append(j + 1)
                j += 1
            for k in ops:
                if k < n and not excl[k]:
                    add("cond", k, True, here)
        elif t == "for" and prev in (None, ";", "{", "}", "=>", ":"):
            add("for", i, False, here)
            stats["for_loops"] += 1
        elif t == "match":
            j, d = i + 1, 0
            while j < n and not (toks[j][0] == "{" and d == 0):
                d += toks[j][0] in OPEN
                d -= toks[j][0] in CLOSE
                j += 1
            if j < n:
                e, d, arms = matching(toks, j), 0, 0
                for k in range(j + 1, e):
                    tk = toks[k][0]
                    d += tk in OPEN
                    d -= tk in CLOSE
                    if tk == "=>" and d == 0 and not excl[k]:
                        add("arm", k, False, here)
                        arms += 1
                add("match", i, False, here)
                stats["match_arms"] += arms
        elif t == "?" and prev is not None and (prev in (")", "]", "}", "?") or re.fullmatch(r"\w+", prev)):
            add("try", i, True, here)
        elif t in ("&&", "||") and i not in consumed:
            if not (t == "||" and prev in (None, "(", ",", "=", "move", "{", ";", "=>", "return", "|")):
                if last_chain != (stmt, paren):
                    chain_dec = f"bool:{here}"
                    add("bool", i, True, chain_dec)
                last_chain = (stmt, paren)
                if i + 1 < n:
                    add("bool", i + 1, True, chain_dec)
        elif t == "else" and let_stmt and prev != "}":
            add("let_else", i, True, here)
        elif t in ("return", "break", "continue"):
            add("exit", i, False, here)
        prev = t
    return sites, stats


def scan_sources(repo: Path):
    src = repo / "src"
    files = sorted(p for p in src.rglob("*.rs") if p.is_file() and not p.is_symlink())
    scanned, excl_files, excl_dirs = {}, set(), []
    for p in files:
        data = p.read_bytes()
        toks = tokenize(strip_rust(data.decode("utf-8")))
        excl, mods, whole = exclusions(toks)
        base = p.parent if p.name in ("lib.rs", "main.rs", "mod.rs") else p.parent / p.stem
        for m in mods:
            excl_files.update({base / f"{m}.rs", base / m / "mod.rs"})
            excl_dirs.append(base / m)
        scanned[p] = (data, toks, excl, whole)
    product, tests = {}, {}
    for p, (data, toks, excl, whole) in scanned.items():
        rel = p.relative_to(repo).as_posix()
        meta = {"git_blob": git_blob(data), "sha256": sha256_bytes(data)}
        if whole or p in excl_files or any(d in p.parents for d in excl_dirs):
            tests[rel] = meta
            continue
        sites, stats = scan_sites(rel, toks, excl)
        product[rel] = {**meta, "sites": sites, "stats": stats,
                        "lines": data.count(b"\n") + (not data.endswith(b"\n") and bool(data))}
    return product, tests


def load_llvm(path: Path, product: dict, run: Run, repo: Path):
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError):
        run.error("llvm", f"{show(path, repo)}: not JSON")
        return None
    if not isinstance(data, dict) or not isinstance(data.get("data"), list):
        run.error("llvm", f"{show(path, repo)}: invalid coverage export")
        return None
    summ = defaultdict(lambda: [0, 0])
    branches: dict[tuple, list] = {}
    matched = set()
    skipped = 0
    for d in data["data"]:
        if not isinstance(d, dict) or not isinstance(d.get("files"), list):
            run.error("llvm", f"{show(path, repo)}: expected a file list")
            continue
        for f in d.get("files", []):
            if not isinstance(f, dict) or not isinstance(f.get("filename"), str):
                run.error("llvm", f"{show(path, repo)}: missing filename")
                continue
            # A dependency or an older build can have the same src/lib.rs.
            fn = Path(f["filename"].replace("\\", "/"))
            try:
                rel = fn.relative_to(repo).as_posix() if fn.is_absolute() else fn.as_posix()
            except ValueError:
                rel = None
            if rel not in product:
                skipped += 1
                continue
            if rel in matched:
                run.error("llvm", f"duplicate product file: {rel}")
                continue
            matched.add(rel)
            if not isinstance(f.get("summary"), dict) or not isinstance(f.get("branches", []), list):
                run.error("llvm", f"invalid file coverage: {rel}")
                continue
            for k, v in f["summary"].items():
                if (not isinstance(v, dict) or type(v.get("count")) is not int
                        or type(v.get("covered")) is not int or not 0 <= v["covered"] <= v["count"]):
                    run.error("llvm", f"invalid summary counts: {rel}")
                    continue
                summ[k][0] += v["count"]
                summ[k][1] += v["covered"]
            for b in f.get("branches", []):
                if not isinstance(b, list) or len(b) < 6 or not all(
                        type(x) is int and x >= 0 for x in b[:6]):
                    run.error("llvm", f"invalid branch record: {rel}")
                    continue
                key = (rel, int(b[0]), int(b[1]))
                cur = branches.setdefault(key, [0, 0])
                cur[0] += int(b[4])
                cur[1] += int(b[5])
    if not summ:
        run.error("llvm", f"{show(path, repo)}: no product files matched")
    summary = {k: {"count": c, "covered": v} for k, (c, v) in summ.items()
               if c or k not in ("branches", "mcdc")}
    return {"summary": summary, "branches": branches, "non_product_files": skipped,
            "matched_sources": sorted(matched)}


# ------------------------------------------------------- condition evidence

def norm_bool(s: str):
    return {"1": 1, "true": 1, "yes": 1, "0": 0, "false": 0, "no": 0}.get(s.strip().lower())


def norm_truth(s: str):
    s = s.strip().lower()
    if s in ("1", "true"):
        return 1
    if s in ("0", "false"):
        return 0
    return None if s in ("", "-", "–", "skipped") else "bad"


def load_evidence(path: Path, run: Run, repo: Path):
    rows, where = [], show(path, repo)
    if path.suffix.lower() == ".csv":
        with open(path, newline="", encoding="utf-8") as f:
            rd = csv.DictReader(f)
            missing = [c for c in EVIDENCE_COLS if c not in (rd.fieldnames or [])]
            if missing:
                run.error("evidence", f"{where}: missing columns {','.join(missing)}")
                return []
            for ln, r in enumerate(rd, start=2):
                rows.append((f"{where}:{ln}", {c: (r.get(c) or "").strip() for c in EVIDENCE_COLS}))
    else:
        for ln, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if not line.strip():
                continue
            try:
                o = json.loads(line)
            except json.JSONDecodeError:
                run.error("evidence", f"{where}:{ln}: not JSON")
                continue
            if not isinstance(o, dict) or any(c not in o for c in EVIDENCE_COLS):
                run.error("evidence", f"{where}:{ln}: missing required columns")
                continue
            rows.append((f"{where}:{ln}", {c: "" if o[c] is None else str(o[c]).strip()
                                           for c in EVIDENCE_COLS}))
    return rows


def validate_evidence(rows, args, inst, pairs, required, product, decision_lines, run):
    pid_rows = defaultdict(list)
    for p in pairs:
        pid_rows[p["pair_id"]].append(p)
    pid_ends = {pid: {i for p in ps for e in ("control", "changed")
                      for i in endpoint_instances(p, e, required)} for pid, ps in pid_rows.items()}
    accepted, rejected = [], Counter()

    def reject(where, why):
        rejected[why] += 1
        if why not in ("candidate_mismatch",):
            run.error("evidence", f"{where}: {why}")

    for where, r in rows:
        res = r["result"].upper()
        if r["candidate"] != args.candidate:
            reject(where, "candidate_mismatch")
            continue
        if res not in EV_RESULTS:
            reject(where, "unknown_result")
            continue
        pid = r["pair_id"]
        if pid and pid not in pid_rows:
            reject(where, "unknown_pair")
            continue
        o = dict(r, result=res, where=where, line=None, col=None, evaluated=None, truth=None,
                 attempt_n=None)
        m = re.fullmatch(r"(\d+)(?::(\d+))?", r["statement"])
        path = r["source_path"].removeprefix("./")
        if r["source_path"] or r["statement"]:
            if path not in product:
                reject(where, "source_not_product")
                continue
            if not m or not (1 <= int(m.group(1)) <= product[path]["lines"]):
                reject(where, "bad_statement")
                continue
            o.update(source_path=path, line=int(m.group(1)),
                     col=int(m.group(2)) if m.group(2) else None)
            if (path, o["line"]) not in decision_lines:
                reject(where, "site_not_decision")
                continue
        if res in ("CONSTRAINT", "DEFERRED", "STATIC"):
            if not pid and o["line"] is None:
                reject(where, "justification_without_target")
            elif res == "CONSTRAINT" and not (r["evidence"] and r["changed_input"]):
                reject(where, "constraint_needs_evidence_and_nearest_pair")
            elif res == "DEFERRED" and not (OWNER_RE.search(r["evidence"]) and r["condition"]):
                reject(where, "deferred_needs_owner_and_condition")
            elif res == "STATIC" and not (r["evidence"] and pid and
                                          pid_rows[pid][0]["design"] == "static"):
                reject(where, "static_needs_static_pair_and_evidence")
            else:
                accepted.append(o)
            continue
        if o["line"] is None or not r["decision"] or not r["condition"]:
            reject(where, "observation_needs_site_decision_condition")
            continue
        ev, tr = norm_bool(r["evaluated"]), norm_truth(r["truth"])
        if ev is None or tr == "bad" or (ev == 1) != (tr is not None):
            reject(where, "invalid_evaluated_truth")
            continue
        t = r["test_name"]
        if t not in inst:
            reject(where, "unknown_test")
            continue
        if pid and t not in pid_ends[pid]:
            reject(where, "test_not_pair_endpoint")
            continue
        try:
            att = int(r["attempt"])
        except ValueError:
            reject(where, "bad_attempt")
            continue
        if res == "PASS" and (inst[t]["status"] != "VERIFIED" or att not in inst[t]["attempts"]):
            reject(where, "test_attempt_not_verified")
            continue
        o.update(evaluated=ev, truth=tr, attempt_n=att)
        accepted.append(o)
    return accepted, dict(rejected), pid_rows


def endpoint_instances(p: dict, end: str, required) -> list[str]:
    if p["pair_id"] in A13_PAIR_SUFFIX:
        return [f"{p[end]}_{A13_PAIR_SUFFIX[p['pair_id']]}"]
    return instances_of(p[end], required)


def obs_key(o):
    return (o["source_path"], o["line"], o["col"], o["condition"])


def prove_pairs(pairs, accepted, required, inst, site_of):
    passing = [o for o in accepted if o["result"] == "PASS" and o["evaluated"] == 1]
    by_dec = defaultdict(dict)
    for o in passing:
        by_dec[(o["test_name"], o["attempt_n"], o["source_path"], o["decision"])][o["condition"]] = o["truth"]
    by_pid = defaultdict(list)
    for o in passing:
        if o["pair_id"]:
            by_pid[o["pair_id"]].append(o)
    just = defaultdict(lambda: defaultdict(list))
    for o in accepted:
        if o["result"] in ("CONSTRAINT", "DEFERRED", "STATIC") and o["pair_id"]:
            just[o["pair_id"]][o["result"]].append(o)
    rank = {"PROVEN": 4, "COUPLED": 3, "NO_BRANCH_CHANGE": 2, "SAME_TRUTH": 1}

    def coupled(a, b):
        da = by_dec[(a["test_name"], a["attempt_n"], a["source_path"], a["decision"])]
        db = by_dec[(b["test_name"], b["attempt_n"], b["source_path"], b["decision"])]
        return any(c != a["condition"] and c in db and da[c] != db[c] for c in da)

    out = []
    for p in pairs:
        ctl = endpoint_instances(p, "control", required)
        chg = endpoint_instances(p, "changed", required)
        best, proof = None, None
        for a in by_pid.get(p["pair_id"], []):
            if a["test_name"] not in ctl:
                continue
            for b in by_pid[p["pair_id"]]:
                if (b["test_name"] not in chg or obs_key(a) != obs_key(b)
                        or a["decision"] != b["decision"]):
                    continue
                if a["truth"] == b["truth"]:
                    k = "SAME_TRUTH"
                elif not a["branch"] or not b["branch"] or a["branch"] == b["branch"]:
                    k = "NO_BRANCH_CHANGE"
                else:
                    k = "COUPLED" if coupled(a, b) else "PROVEN"
                if best is None or rank[k] > rank[best]:
                    best, proof = k, (a, b)
        site = None
        if best == "PROVEN":
            a = proof[0]
            s = site_of(a)
            site = s if s is not None else (a["source_path"], a["line"], a["col"])
        out.append({"pair": p, "ctl": ctl, "chg": chg,
                    "ctl_status": combine([inst.get(i, {"status": "ABSENT"})["status"] for i in ctl]),
                    "chg_status": combine([inst.get(i, {"status": "ABSENT"})["status"] for i in chg]),
                    "proof": best, "site": site,
                    "direction": ("normal" if proof[0]["truth"] == 1 else "inverse") if proof else "",
                    "just": just.get(p["pair_id"], {})})
    owner = {}
    for r in sorted(out, key=lambda r: (r["pair"]["pair_id"], r["pair"]["line"])):
        if r["proof"] == "PROVEN":
            first = owner.setdefault(r["site"], r["pair"]["pair_id"])
            r["shared"] = first != r["pair"]["pair_id"]
    for r in out:
        design, j = r["pair"]["design"], r["just"]
        if design == "static":
            cls = "STATIC_EVIDENCED" if j.get("STATIC") else "STATIC_GAP"
        elif r["proof"] == "PROVEN" and not r.get("shared"):
            cls = "FLIP"
        elif design == "optional":
            cls = "OPTIONAL_INAPPLICABLE" if "INAPPLICABLE" in (r["ctl_status"], r["chg_status"]) else "OPTIONAL_NOT_TESTED"
        elif r.get("shared"):
            cls = "SHARED_SITE"
        elif j.get("CONSTRAINT"):
            cls = "CONSTRAINT"
        elif j.get("DEFERRED"):
            cls = "DEFERRED"
        elif r["proof"] == "COUPLED":
            cls = "OBSERVED_COUPLED"
        elif r["ctl_status"] == r["chg_status"] == "VERIFIED":
            cls = "ENDPOINTS_ONLY"
        else:
            cls = "GAP"
        r["class"] = cls
    return out


def target_class(classes: list[str], design: str) -> str:
    if all(c == "FLIP" for c in classes):
        return "FLIP"
    if design in ("static", "optional"):
        return classes[0] if len(set(classes)) == 1 else f"{design.upper()}_PARTIAL"
    if all(c in ("FLIP", "CONSTRAINT") for c in classes):
        return "CONSTRAINT"
    if "FLIP" in classes or "CONSTRAINT" in classes:
        return "PARTIAL"
    for c in ("GAP", "ENDPOINTS_ONLY", "OBSERVED_COUPLED", "SHARED_SITE", "DEFERRED"):
        if c in classes:
            return c
    return "GAP"


# ------------------------------------------------------------------ output

def write_private(path: Path, text: str):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8", newline="") as f:
        f.write(text)


def to_csv(header: list[str], rows: list[list]) -> str:
    buf = io.StringIO()
    w = csv.writer(buf, lineterminator="\n")
    w.writerow(header)
    w.writerows(rows)
    return buf.getvalue()


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--candidate", required=True)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--cargo-output", required=True, action="append", type=Path)
    ap.add_argument("--repo", type=Path, default=Path(__file__).resolve().parent.parent)
    ap.add_argument("--run")
    ap.add_argument("--evidence-root", type=Path)
    ap.add_argument("--manifest", action="append", type=Path, default=[])
    ap.add_argument("--condition-evidence", type=Path)
    ap.add_argument("--extra-pairs", type=Path)
    ap.add_argument("--legal-edges", type=Path)
    ap.add_argument("--llvm-json", type=Path)
    args = ap.parse_args(argv)
    repo = args.repo.resolve()
    out = args.out.expanduser().resolve()
    if out == repo or repo in out.parents:
        ap.error("--out must be outside the repository")
    if out.exists() and (not out.is_dir() or any(out.iterdir())):
        ap.error("--out must be a new or empty directory")
    inputs = [*args.cargo_output, *args.manifest, args.condition_evidence, args.extra_pairs,
              args.legal_edges, args.llvm_json]
    for p in filter(None, inputs):
        if not p.is_file():
            ap.error(f"input not found: {p.name}")
    if args.evidence_root and not args.evidence_root.is_dir():
        ap.error("--evidence-root must be a directory")
    if not all((repo / DEC / f).is_file() for f in [*REG_FILES.values(), FIELDS_FILE, PAIRS_FILE]):
        ap.error("--repo does not contain the six WP04 CSV contracts")
    out.mkdir(mode=0o700, parents=True, exist_ok=True)

    run = Run()
    variants, pairs, required, concrete_of = load_contract(repo, run, args.extra_pairs)
    cargo, flaky, panic_at, first_failure = parse_cargo(args.cargo_output, run, repo)
    records = load_records(args.manifest, args.evidence_root, run, repo)
    inst, recon = reconcile_variants(variants, required, concrete_of, records, cargo, args, run)
    product, test_files = scan_sources(repo)
    llvm = load_llvm(args.llvm_json, product, run, repo) if args.llvm_json else None

    # Variants and groups (templates, a13 expanded).
    vrows, vstatus = [], {}
    for n, v in variants.items():
        names = instances_of(n, required)
        st = combine([inst[i]["status"] for i in names])
        vstatus[n] = st
        vrows.append([n, v["kind"], v["register"], v["group"], v["variant"], v["expected"], st,
                      ";".join(f"{i}={inst[i]['status']}" for i in names) if n in required else "",
                      ";".join(sorted({x for i in names for x in inst[i]["reasons"]})),
                      ";".join(sorted({x for i in names for x in inst[i]["owners"]})),
                      ";".join(x for i in names for x in inst[i]["locators"])])
    groups = defaultdict(Counter)
    for n, v in variants.items():
        groups[(v["kind"], v["group"])][vstatus[n]] += 1
    group_rows = {f"{g}": dict(c) for (_, g), c in sorted(groups.items())}
    group_verified = sum(1 for c in groups.values() if set(c) == {"VERIFIED"})
    failed = sorted(i for i, s in inst.items() if s["status"] == "FAIL")
    if first_failure:
        run.error("test", f"first failing libtest test {label(first_failure)}")
    if failed:
        run.error("test", f"{len(failed)} failed variant instances, first {failed[0]}")

    # Sources and condition sites.
    lex_sites = [s for f in product.values() for s in f["sites"]]
    decision_lines = {(s["path"], s["line"]) for s in lex_sites}
    if args.llvm_json and not (llvm and llvm["branches"]):
        # Retain lexical inventory separately. No branch observations can be
        # inferred from an LLVM export containing only lines and regions.
        den = {}
        den_source = "unavailable"
    elif llvm:
        decision_lines |= {(k[0], k[1]) for k in llvm["branches"]}
        func_at = {(s["path"], s["line"]): s["function"] for s in lex_sites}
        den = {k: {"path": k[0], "line": k[1], "col": k[2], "kind": "llvm_branch",
                   "function": func_at.get((k[0], k[1]), ""), "llvm": v}
               for k, v in llvm["branches"].items()}
        den_source = "llvm_branches"
    else:
        den = {(s["path"], s["line"], s["col"]): {**s, "llvm": None} for s in lex_sites if s["atomic"]}
        den_source = "lexical_approximate"
    den_by_line = defaultdict(list)
    for k in den:
        den_by_line[(k[0], k[1])].append(k)

    def site_of(o):
        cands = den_by_line.get((o["source_path"], o["line"]), [])
        if o["col"] is not None:
            exact = [k for k in cands if k[2] == o["col"]]
            return exact[0] if len(exact) == 1 else None
        return cands[0] if len(cands) == 1 else None

    accepted, rejected, pid_rows = [], {}, defaultdict(list)
    if args.condition_evidence:
        rows = load_evidence(args.condition_evidence, run, repo)
        accepted, rejected, pid_rows = validate_evidence(rows, args, inst, pairs, required,
                                                         product, decision_lines, run)
    pair_results = prove_pairs(pairs, accepted, required, inst, site_of)

    # Site accounting: truth from verified PASS observations only.
    for s in den.values():
        s.update(true=False, false=False, reached=False, flip=False, constraint=False, owners=set())
    orphans = set()
    for o in accepted:
        if o["line"] is None:
            continue
        k = site_of(o)
        if k is None:
            orphans.add((o["source_path"], o["line"], o["col"]))
            continue
        s = den[k]
        if o["result"] in OBS_RESULTS and o["evaluated"] == 1:
            s["reached"] = True
            if o["result"] == "PASS":
                s["true" if o["truth"] == 1 else "false"] = True
        elif o["result"] == "CONSTRAINT":
            s["constraint"] = True
        elif o["result"] == "DEFERRED":
            s["owners"].update(OWNER_RE.findall(o["evidence"]))
    for r in pair_results:
        if r["proof"] == "PROVEN" and r["site"] in den:
            den[r["site"]]["flip"] = True
    N = len(den)
    available = den_source != "unavailable"
    flips = sum(1 for s in den.values() if s["flip"])
    constraints = sum(1 for s in den.values() if s["constraint"] and not s["flip"])
    both = sum(1 for s in den.values() if s["true"] and s["false"])
    llvm_both = sum(1 for s in den.values() if s["llvm"] and s["llvm"][0] > 0 and s["llvm"][1] > 0)

    # Pair targets.
    by_pid = defaultdict(list)
    for r in pair_results:
        by_pid[r["pair"]["pair_id"]].append(r)
    targets = {pid: (rs[0]["pair"]["design"], rs[0]["pair"]["added"],
                     target_class([r["class"] for r in rs], rs[0]["pair"]["design"]))
               for pid, rs in by_pid.items()}
    frozen_t = {k: v for k, v in targets.items() if not v[1]}
    runtime_t = [v[2] for v in frozen_t.values() if v[0] in RUNTIME_DESIGNS]
    t_flip, t_con = runtime_t.count("FLIP"), runtime_t.count("CONSTRAINT")
    by_design = defaultdict(Counter)
    for d, _, c in frozen_t.values():
        by_design[d][c] += 1
    endpoints = {i for r in pair_results if not r["pair"]["added"] for i in r["ctl"] + r["chg"]}
    ep_status = Counter(inst.get(i, {"status": "ABSENT"})["status"] for i in endpoints)

    # State edges.
    observed = {(label(o["decision"]), label(o["before"]), label(o["after"])) for o in accepted
                if o["result"] == "PASS" and o["before"] and o["after"]}
    edges = None
    if args.legal_edges:
        with open(args.legal_edges, newline="", encoding="utf-8") as f:
            rd = csv.DictReader(f)
            if not {"before", "after"} <= set(rd.fieldnames or []):
                run.error("edges", "legal edges need before and after columns")
                legal = set()
            else:
                legal = {(label(r.get("decision", "")), label(r["before"]), label(r["after"])) for r in rd}
        hit = {e for e in legal if e in observed or (e[0] == "" and any(x[1:] == e[1:] for x in observed))}
        edges = {"legal": len(legal), "observed_legal": len(hit),
                 "observed_undocumented": sorted("|".join(e) for e in observed
                                                 if e not in legal and ("", e[1], e[2]) not in legal)}

    vcount = Counter(vstatus.values())
    fcount = Counter(vstatus[n] for n, v in variants.items() if v["kind"] == "field")
    complete = (not run.errors and den_source == "llvm_branches"
                and vcount.get("VERIFIED", 0) == len(variants)
                and t_flip + t_con == len(runtime_t) and N > 0 and flips + constraints == N)
    report = {
        "tool": "tools/wp04_coverage.py", "candidate": label(args.candidate), "run": label(args.run),
        "coverage_complete": complete,
        "first_error": run.errors[0] if run.errors else None,
        "errors_total": len(run.errors), "errors": run.errors[:300],
        "inputs": {"contracts": {f: sha256_bytes((repo / DEC / f).read_bytes())
                                 for f in [*REG_FILES.values(), FIELDS_FILE, PAIRS_FILE]},
                   "others": {show(p, repo): sha256_bytes(p.read_bytes())
                              for p in filter(None, inputs)},
                   "product_sources": {k: {"git_blob": v["git_blob"], "sha256": v["sha256"]}
                                       for k, v in product.items()},
                   "test_sources": test_files},
        "variants": {"total": len(variants), "by_status": dict(vcount),
                     "fields_by_status": dict(fcount),
                     "concrete_instances": {"total": len(inst),
                                            "by_status": dict(Counter(s["status"] for s in inst.values()))},
                     "a13_concrete": {c: inst[c]["status"] for t in required
                                      if variants[t]["group"] == "a13" for c in sorted(required[t])},
                     "failed_instances": failed,
                     "failed_without_first_error": [i for i in failed if not inst[i]["first_error_kept"]],
                     "groups_total": len(groups), "groups_fully_verified": group_verified,
                     "groups": group_rows, **recon},
        "cargo": {"tests": len(cargo), "by_outcome": dict(Counter(cargo.values())),
                  "first_failure": label(first_failure), "flaky": [label(t) for t in flaky],
                  "panic_locations": {label(k): v for k, v in panic_at.items()}},
        "pairs": {"rows": sum(1 for r in pair_results if not r["pair"]["added"]),
                  "targets": len(frozen_t), "runtime_targets": len(runtime_t),
                  "runtime_flips": t_flip, "runtime_constraints": t_con,
                  "runtime_missing": len(runtime_t) - t_flip - t_con,
                  "runtime_missing_deferred": runtime_t.count("DEFERRED"),
                  "by_design": {d: dict(c) for d, c in sorted(by_design.items())},
                  "row_classes": dict(Counter(r["class"] for r in pair_results if not r["pair"]["added"])),
                  "endpoints": {"distinct": len(endpoints), "by_status": dict(ep_status)},
                  "added_pairs": {pid: v[2] for pid, v in targets.items() if v[1]},
                  "evidence_accepted": len(accepted), "evidence_rejected": rejected},
        "conditions": {"denominator": den_source, "N": N if available else None,
                       "truth_targets": 2 * N if available else None,
                       "both_observed": both if available else None,
                       "both_observed_llvm": llvm_both if den_source == "llvm_branches" else None,
                       "independent_flips": flips if available else None,
                       "constraints": constraints if available else None,
                       "missing": N - flips - constraints if available else None,
                       "missing_with_owner": sum(1 for s in den.values()
                                                 if s["owners"] and not s["flip"] and not s["constraint"])
                                             if available else None,
                       "orphan_evidence_sites": len(orphans)},
        "lexical": {"files": len(product), "sites": len(lex_sites),
                    "by_kind": dict(Counter(s["kind"] for s in lex_sites)),
                    "atomic_conditions": sum(1 for s in lex_sites if s["atomic"]),
                    "branch_edges_approx": 2 * sum(1 for s in lex_sites if s["atomic"])
                    + sum(f["stats"]["match_arms"] + 2 * f["stats"]["for_loops"] for f in product.values()),
                    "statements_approx": sum(f["stats"]["statements_approx"] for f in product.values()),
                    "functions": sum(f["stats"]["functions"] for f in product.values())},
        "llvm": None if not llvm else {
            "summary": llvm["summary"], "matched_sources": llvm["matched_sources"],
            "branch_conditions": N if available else None,
            "branch_edges": 2 * N if available else None,
            "taken_edges": sum((t > 0) + (f > 0) for t, f in llvm["branches"].values())
                           if available else None,
            "non_product_files": llvm["non_product_files"]},
        "state_edges": {"observed": len(observed), **(edges or {"legal": None})},
        "limitations": LIMITATIONS,
    }

    write_private(out / "report.json", json.dumps(report, indent=2, ensure_ascii=False, default=sorted))
    write_private(out / "variants.csv", to_csv(
        ["name", "kind", "register", "group", "variant", "expected", "status", "concrete",
         "reasons", "owners", "locators"], vrows))
    write_private(out / "pairs.csv", to_csv(
        ["pair_id", "line", "design", "added", "control_test", "changed_test", "control_instances",
         "changed_instances", "control_status", "changed_status", "proof", "direction", "site", "class",
         "target_class"],
        [[r["pair"]["pair_id"], r["pair"]["line"], r["pair"]["design"], r["pair"]["added"],
          r["pair"]["control"], r["pair"]["changed"], ";".join(r["ctl"]), ";".join(r["chg"]),
          r["ctl_status"], r["chg_status"], r["proof"] or "", r["direction"],
          ":".join(str(x) for x in r["site"] if x is not None) if r["site"] else "", r["class"],
          targets[r["pair"]["pair_id"]][2]] for r in pair_results]))
    write_private(out / "sites.csv", to_csv(
        ["path", "line", "col", "kind", "function", "true", "false", "reached", "flip", "constraint",
         "owners", "llvm_true", "llvm_false"],
        [[s["path"], s["line"], s["col"], s["kind"], label(s["function"]), int(s["true"]),
          int(s["false"]), int(s["reached"]), int(s["flip"]), int(s["constraint"]),
          ";".join(sorted(s["owners"])), s["llvm"][0] if s["llvm"] else "",
          s["llvm"][1] if s["llvm"] else ""] for _, s in sorted(den.items(), key=lambda kv: (kv[0][0], kv[0][1], kv[0][2] or 0))]))
    c, p = report["conditions"], report["pairs"]
    md = [f"# WP04 coverage reconciliation · {label(args.candidate)}", "",
          f"coverage_complete: **{complete}** · errors: {len(run.errors)}"
          + (f" · first: `{run.errors[0]['kind']}` {run.errors[0]['msg']}" if run.errors else ""), "",
          "| Measure | Value |", "|---|---|",
          f"| Variants verified / total | {vcount.get('VERIFIED', 0)} / {len(variants)} |",
          f"| Field variants verified / total | {fcount.get('VERIFIED', 0)} / {sum(fcount.values())} |",
          f"| Groups fully verified / total | {group_verified} / {len(groups)} |",
          f"| Variant statuses | {', '.join(f'{k} {v}' for k, v in sorted(vcount.items()))} |",
          f"| Pair endpoints | {p['endpoints']['distinct']} ({', '.join(f'{k} {v}' for k, v in sorted(ep_status.items()))}) |",
          f"| Runtime targets: flips / constraints / missing (deferred) | {t_flip} / {t_con} / {p['runtime_missing']} ({p['runtime_missing_deferred']}) of {len(runtime_t)} |",
          f"| Conditions ({den_source}): N / 2N / both observed | {N} / {2 * N} / {both} |"
          if available else "| Conditions | Unavailable (no LLVM branch records) |",
          f"| Conditions: flips / constraints / missing | {flips} / {constraints} / {c['missing']} |"
          if available else "| LLVM branch edges | Unavailable |",
          f"| Evidence rows accepted / rejected | {len(accepted)} / {sum(rejected.values())} |",
          f"| cargo tests | {', '.join(f'{k} {v}' for k, v in sorted(report['cargo']['by_outcome'].items()))} |"]
    if llvm:
        s = llvm["summary"]
        for k in ("lines", "regions", "branches", "mcdc"):
            if k in s:
                md.append(f"| LLVM {k} covered / count | {s[k]['covered']} / {s[k]['count']} |")
    if edges:
        md.append(f"| State edges observed legal / legal | {edges['observed_legal']} / {edges['legal']} |")
    md += ["", "Limitations:", *[f"- {x}" for x in LIMITATIONS], ""]
    write_private(out / "summary.md", "\n".join(md))
    counts = f"N={N} flips={flips}" if available else "unavailable"
    print(f"variants VERIFIED {vcount.get('VERIFIED', 0)}/{len(variants)}; runtime targets "
          f"flip {t_flip} constraint {t_con} of {len(runtime_t)}; conditions {counts}; "
          f"errors {len(run.errors)}; complete={complete}")
    if run.errors:
        print(f"first error: {run.errors[0]['kind']}: {run.errors[0]['msg']}", file=sys.stderr)
    return 1 if run.errors else 0


if __name__ == "__main__":
    sys.exit(main())
