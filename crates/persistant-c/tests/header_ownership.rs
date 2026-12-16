// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ownership rules of `include/persistant.h` as something a wrapper can check (DESIGN-BINDINGS 7.2): every
//! function that hands the caller something to free names its owner in one table, the table's release functions
//! exist with the right signature, and the header's rules comment lists them. A Go or .NET wrapper copies these
//! rules by reading the header; this test fails when the header grows an allocating out-parameter nobody has said
//! how to free, or loses a release function.
//!
//! What counts as handing something over: an out-parameter of type `char **` (freed with `persistant_string_free`),
//! `persistant_buf *` (`persistant_buf_free`) or `persistant_T **` (the release function of `T`). Anything else
//! written through a pointer (`bool *`, `uint64_t *`, `persistant_value *`) is the caller's own memory or borrows
//! from a handle, and is not checked here. The header is read as text; no C compiler is needed.
//!
//! `ownership_problems` is the check; the tests run it on the real header (it must find nothing, after it has
//! found the out-parameters it should) and on copies with one deliberate fault each (it must name the fault).

use std::collections::BTreeMap;

const HEADER: &str = include_str!("../include/persistant.h");

/// `(C type without `**`, release function, the release function's one parameter, as C spells it with the
/// spaces removed)`.
const OWNERS: [(&str, &str, &str); 6] = [
    ("persistant_kv", "persistant_kv_close", "persistant_kv*"),
    (
        "persistant_blob",
        "persistant_blob_close",
        "persistant_blob*",
    ),
    (
        "persistant_blob_writer",
        "persistant_blob_writer_free",
        "persistant_blob_writer*",
    ),
    ("persistant_rel", "persistant_rel_close", "persistant_rel*"),
    ("persistant_tx", "persistant_tx_free", "persistant_tx*"),
    (
        "persistant_rows",
        "persistant_rows_free",
        "persistant_rows*",
    ),
];
/// The two release functions that are not a handle's: the error and string out-parameters, and `persistant_buf`.
const STRING_FREE: (&str, &str) = ("persistant_string_free", "char*");
const BUF_FREE: (&str, &str) = ("persistant_buf_free", "persistant_buf");

fn strip_comments(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        match rest[i..].find("*/") {
            Some(j) => rest = &rest[i + j + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// `name -> (return type, parameter types)`, spaces removed, for every function declaration in the header.
fn functions(h: &str) -> BTreeMap<String, (String, Vec<String>)> {
    let flat: String = strip_comments(h)
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = BTreeMap::new();
    for stmt in flat.split(';') {
        let s = stmt.trim();
        if s.starts_with("typedef") || s.contains('{') || !s.contains('(') {
            continue;
        }
        let (open, close) = (s.find('(').unwrap(), s.rfind(')').unwrap());
        let head = s[..open].replace('*', " * ");
        let mut toks: Vec<&str> = head.split_whitespace().collect();
        let Some(name) = toks.pop() else { continue };
        let ret = squash(&toks.join(" "));
        let params = s[open + 1..close]
            .split(',')
            .map(str::trim)
            .filter(|p| *p != "void" && !p.is_empty())
            .map(|p| {
                // Drop the parameter's name, keep its type.
                let spaced = p.replace('*', " * ");
                let t: Vec<&str> = spaced.split_whitespace().collect();
                let is_name = |w: &str| w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if t.len() >= 2 && is_name(t[t.len() - 1]) && t[t.len() - 1] != "const" {
                    squash(&t[..t.len() - 1].join(" "))
                } else {
                    squash(&t.join(" "))
                }
            })
            .collect();
        out.insert(name.to_string(), (ret, params));
    }
    out
}

/// The owning out-parameters of the header: `(function, parameter type)`.
fn owning_outs(fns: &BTreeMap<String, (String, Vec<String>)>) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for (name, (_, params)) in fns {
        for p in params {
            if p == "char**"
                || p == "persistant_buf*"
                || (p.ends_with("**") && !p.starts_with("const"))
            {
                v.push((name.clone(), p.clone()));
            }
        }
    }
    v
}

/// The text before the first preprocessor line: the header's rules, which list the release functions.
fn rules_comment(h: &str) -> &str {
    &h[..h.find("#ifndef").unwrap_or(h.len())]
}

/// Every way the ownership rules are broken, one line each. Empty when they hold.
fn ownership_problems(h: &str) -> Vec<String> {
    let fns = functions(h);
    let mut m = Vec::new();
    let mut releases: Vec<(&str, &str)> = OWNERS.iter().map(|(_, f, p)| (*f, *p)).collect();
    releases.push(STRING_FREE);
    releases.push(BUF_FREE);
    for (f, param) in &releases {
        match fns.get(*f) {
            None => m.push(format!("{f}: the release function is not declared")),
            Some((ret, params)) => {
                if ret != "void" || params.as_slice() != [param.to_string()] {
                    m.push(format!(
                        "{f}: must be `void {f}({param})`, the header has {ret} {params:?}"
                    ));
                }
            }
        }
        if !rules_comment(h).contains(f) {
            m.push(format!("{f}: not named in the header's rules comment"));
        }
    }
    for (func, ty) in owning_outs(&fns) {
        let known = ty == "char**"
            || ty == "persistant_buf*"
            || OWNERS
                .iter()
                .any(|(t, _, _)| ty.strip_suffix("**") == Some(t));
        if !known {
            m.push(format!(
                "{func}: hands out `{ty}` and no release function is known for it (add it to OWNERS and declare one)"
            ));
        }
    }
    m
}

#[test]
fn the_real_header_has_an_owner_for_everything_it_hands_out() {
    let fns = functions(HEADER);
    let outs = owning_outs(&fns);
    // The check read what it should: all three kinds of out-parameter, and every handle type, were found.
    assert!(fns.len() >= 40, "only {} functions read", fns.len());
    assert!(outs.iter().any(|(_, t)| t == "char**"));
    assert!(outs.iter().any(|(_, t)| t == "persistant_buf*"));
    for (ty, _, _) in OWNERS {
        assert!(
            outs.iter().any(|(_, t)| t == &format!("{ty}**")),
            "no function hands out a {ty}"
        );
    }
    let found = ownership_problems(HEADER);
    assert!(
        found.is_empty(),
        "ownership rules broken:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_fault_in_the_ownership_rules_is_named() {
    let change = |from: &str, to: &str| {
        assert_eq!(
            HEADER.matches(from).count(),
            1,
            "anchor `{from}` must occur once"
        );
        HEADER.replace(from, to)
    };
    assert!(ownership_problems(HEADER).is_empty(), "control");
    // A new handle with no release function.
    let m = ownership_problems(&change(
        "persistant_status persistant_kv_delete(",
        "persistant_status persistant_widget_open(const char *o, persistant_widget **out, char **error);\npersistant_status persistant_kv_delete(",
    ));
    assert!(
        m.iter()
            .any(|l| l.starts_with("persistant_widget_open:") && l.contains("persistant_widget**")),
        "{m:?}"
    );
    // A release function removed.
    let m = ownership_problems(&change("void persistant_tx_free(persistant_tx *tx);", ""));
    assert!(
        m.iter()
            .any(|l| l.starts_with("persistant_tx_free:") && l.contains("not declared")),
        "{m:?}"
    );
    // A release function that reports a status instead of returning nothing.
    let m = ownership_problems(&change(
        "void persistant_string_free(char *s);",
        "int persistant_string_free(char *s);",
    ));
    assert!(
        m.iter().any(|l| l.starts_with("persistant_string_free:")),
        "{m:?}"
    );
    // A release function missing from the rules comment.
    let m = ownership_problems(&change(
        "persistant_rows_free, persistant_buf_free,",
        "persistant_buf_free,",
    ));
    assert!(
        m.iter()
            .any(|l| l.starts_with("persistant_rows_free:") && l.contains("rules comment")),
        "{m:?}"
    );
}
