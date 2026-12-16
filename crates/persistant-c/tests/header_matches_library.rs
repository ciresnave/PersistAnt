// SPDX-License-Identifier: MIT OR Apache-2.0
//! `include/persistant.h` and `src/` say the same thing: every `extern "C"` function, with the same parameter and
//! return types; every field of the structs that cross the boundary; every `persistant_status` number; and the ABI
//! version (`PERSISTANT_ABI_VERSION` and `ABI_VERSION`). The header is hand-written (DESIGN-BINDINGS 7.2); this is
//! what a Go or .NET binding relies on.
//!
//! It reads the two files as text and links nothing, so it needs no C compiler and runs everywhere. The comparison
//! is `mismatches`; the tests below run it on the real files (it must find nothing, after it has found the
//! functions it should) and on copies with one deliberate fault each (it must name the fault).
//!
//! Types are compared as C spells them with the spaces removed, so `const char *key` and `*const c_char` are both
//! `constchar*`. A Rust type this file does not know is reported, not guessed.

use std::collections::BTreeMap;

const HEADER: &str = include_str!("../include/persistant.h");
const LIB_RS: &str = include_str!("../src/lib.rs");
const REL_RS: &str = include_str!("../src/rel.rs");

/// `(parameter types, return type)` by function name, in C spelling without spaces.
type Sigs = BTreeMap<String, (Vec<String>, String)>;

fn strip_c_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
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

fn strip_rust_line_comments(s: &str) -> String {
    s.lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Split at commas that are not inside `<>` or `()`.
fn split_top(s: &str) -> Vec<String> {
    let (mut out, mut depth, mut cur) = (Vec::new(), 0i32, String::new());
    for c in s.chars() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out.into_iter().map(|p| p.trim().to_string()).collect()
}

fn snake(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A Rust FFI type in C spelling, spaces removed. `Err` names a type this file does not know.
fn rust_type_to_c(t: &str) -> Result<String, String> {
    let t = t.trim();
    if let Some(inner) = t.strip_prefix("*const ") {
        let c = rust_type_to_c(inner)?;
        return Ok(if inner.trim().starts_with('*') {
            format!("{c}const*")
        } else {
            format!("const{c}*")
        });
    }
    if let Some(inner) = t.strip_prefix("*mut ") {
        return Ok(format!("{}*", rust_type_to_c(inner)?));
    }
    Ok(match t {
        "c_char" => "char".into(),
        "c_int" => "int".into(),
        "c_void" => "void".into(),
        "bool" | "f64" | "f32" => t.replace("f64", "double").replace("f32", "float"),
        "u8" | "u16" | "u32" | "u64" | "i8" | "i16" | "i32" | "i64" => format!(
            "{}int{}_t",
            if t.starts_with('u') { "u" } else { "" },
            &t[1..]
        ),
        "usize" => "size_t".into(),
        "isize" => "ptrdiff_t".into(),
        // A struct or enum of this crate: `Kv` is `persistant_kv`.
        n if n.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && n.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            format!("persistant_{}", snake(n))
        }
        other => return Err(format!("a Rust type the test does not know: `{other}`")),
    })
}

fn rust_sigs(src: &str, problems: &mut Vec<String>) -> Sigs {
    let src = strip_rust_line_comments(src);
    let mut out = Sigs::new();
    let marker = "extern \"C\" fn ";
    let mut at = 0;
    while let Some(i) = src[at..].find(marker) {
        let start = at + i + marker.len();
        at = start;
        let Some(open) = src[start..].find('(') else {
            break;
        };
        let name = src[start..start + open].trim().to_string();
        // The matching close paren.
        let (mut depth, mut close) = (0i32, None);
        for (k, c) in src[start + open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(start + open + k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        let params_src = &src[start + open + 1..close];
        let after = &src[close + 1..];
        let body = after.find('{').unwrap_or(after.len());
        let ret_src = after[..body].trim();
        let ret_src = ret_src.strip_prefix("->").map(str::trim).unwrap_or("");
        let mut params = Vec::new();
        for p in split_top(params_src) {
            let ty = p.split_once(':').map(|(_, t)| t).unwrap_or(&p);
            match rust_type_to_c(ty) {
                Ok(c) => params.push(c),
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        let ret = if ret_src.is_empty() {
            "void".to_string()
        } else {
            match rust_type_to_c(ret_src) {
                Ok(c) => c,
                Err(e) => {
                    problems.push(format!("{name}: {e}"));
                    String::new()
                }
            }
        };
        out.insert(name, (params, ret));
    }
    out
}

/// A C declaration `type name` as `(type without spaces, name)`; a lone type (`void`, `bool`) has no name.
fn c_type_and_name(decl: &str) -> (String, String) {
    let spaced = decl.replace('*', " * ");
    let toks: Vec<&str> = spaced.split_whitespace().collect();
    let is_ident = |t: &str| t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if toks.len() >= 2 && is_ident(toks[toks.len() - 1]) {
        let name = toks[toks.len() - 1].to_string();
        (squash(&toks[..toks.len() - 1].join(" ")), name)
    } else {
        (squash(&toks.join(" ")), String::new())
    }
}

fn header_sigs(h: &str) -> Sigs {
    let h = strip_c_comments(h);
    let mut flat = String::new();
    let mut depth = 0;
    for line in h.lines() {
        let t = line.trim();
        // The preprocessor lines, and the C++ guard `extern "C" {` ... `}` that would swallow the file.
        if t.starts_with('#') || t == "extern \"C\" {" || (t == "}" && depth == 0) {
            continue;
        }
        for c in line.chars() {
            match c {
                '{' => {
                    depth += 1;
                    if depth == 1 {
                        flat.push_str("{}");
                    }
                }
                '}' => depth -= 1,
                _ if depth == 0 => flat.push(c),
                _ => {}
            }
        }
        flat.push('\n');
    }
    let mut out = Sigs::new();
    for stmt in flat.split(';') {
        let s = stmt.trim();
        if s.is_empty() || s.starts_with("typedef") || !s.contains('(') {
            continue;
        }
        let open = s.find('(').unwrap();
        let close = s.rfind(')').unwrap();
        let (ret, name) = c_type_and_name(&s[..open]);
        let mut params = Vec::new();
        for p in split_top(&s[open + 1..close]) {
            if p.trim() == "void" {
                continue;
            }
            params.push(c_type_and_name(&p).0);
        }
        out.insert(name, (params, ret));
    }
    out
}

/// `(name, C type)` fields of `struct_name` in the header (`typedef struct persistant_x { ... }`).
fn header_fields(h: &str, c_name: &str) -> Vec<(String, String)> {
    let h = strip_c_comments(h);
    let key = format!("typedef struct {c_name} {{");
    let Some(i) = h.find(&key) else { return vec![] };
    let body = &h[i + key.len()..];
    let body = &body[..body.find('}').unwrap_or(body.len())];
    body.split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| {
            let (t, n) = c_type_and_name(d);
            (n, t)
        })
        .collect()
}

fn rust_fields(src: &str, rust_name: &str, problems: &mut Vec<String>) -> Vec<(String, String)> {
    let src = strip_rust_line_comments(src);
    let key = format!("pub struct {rust_name} {{");
    let Some(i) = src.find(&key) else {
        return vec![];
    };
    let body = &src[i + key.len()..];
    let body = &body[..body.find('}').unwrap_or(body.len())];
    split_top(body)
        .into_iter()
        .filter_map(|f| {
            let (n, t) = f.split_once(':')?;
            let n = n.trim().trim_start_matches("pub ").trim().to_string();
            match rust_type_to_c(t) {
                Ok(c) => Some((n, c)),
                Err(e) => {
                    problems.push(format!("struct {rust_name}.{n}: {e}"));
                    None
                }
            }
        })
        .collect()
}

fn upper_snake(camel: &str) -> String {
    snake(camel).to_ascii_uppercase()
}

/// `(NAME, number)` of an enum in the header, with the `prefix` kept.
fn header_enum(h: &str, c_name: &str) -> Vec<(String, i64)> {
    let h = strip_c_comments(h);
    let key = format!("typedef enum {c_name} {{");
    let Some(i) = h.find(&key) else { return vec![] };
    let body = &h[i + key.len()..];
    let body = &body[..body.find('}').unwrap_or(body.len())];
    body.split(',')
        .filter_map(|e| {
            let (n, v) = e.split_once('=')?;
            Some((n.trim().to_string(), v.trim().parse().ok()?))
        })
        .collect()
}

fn rust_enum(src: &str, rust_name: &str) -> Vec<(String, i64)> {
    let src = strip_rust_line_comments(src);
    let key = format!("pub enum {rust_name} {{");
    let Some(i) = src.find(&key) else {
        return vec![];
    };
    let body = &src[i + key.len()..];
    let body = &body[..body.find('}').unwrap_or(body.len())];
    body.split(',')
        .filter_map(|e| {
            let (n, v) = e.split_once('=')?;
            Some((
                format!("PERSISTANT_{}", upper_snake(n.trim())),
                v.trim().parse().ok()?,
            ))
        })
        .collect()
}

fn number_after(src: &str, key: &str) -> Option<u32> {
    let i = src.find(key)? + key.len();
    src[i..]
        .trim_start()
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// Every way the header and the two Rust files disagree, one line each. Empty when they agree.
fn mismatches(header: &str, lib_rs: &str, rel_rs: &str) -> Vec<String> {
    let mut m = Vec::new();
    let mut rust = rust_sigs(lib_rs, &mut m);
    rust.extend(rust_sigs(rel_rs, &mut m));
    let head = header_sigs(header);
    for (name, sig) in &rust {
        match head.get(name) {
            None => m.push(format!("{name}: in the library, not in the header")),
            Some(h) if h != sig => m.push(format!("{name}: header {h:?}, library {sig:?}")),
            _ => {}
        }
    }
    for name in head.keys() {
        if !rust.contains_key(name) {
            m.push(format!("{name}: in the header, not in the library"));
        }
    }
    for (c, r, file) in [
        ("persistant_buf", "Buf", lib_rs),
        ("persistant_value", "Value", rel_rs),
    ] {
        let (h, mut probs) = (header_fields(header, c), Vec::new());
        let l = rust_fields(file, r, &mut probs);
        m.extend(probs);
        if h.is_empty() || h != l {
            m.push(format!("struct {c}: header {h:?}, library {l:?}"));
        }
    }
    let (h, l) = (
        header_enum(header, "persistant_status"),
        rust_enum(lib_rs, "Status"),
    );
    if h.is_empty() || h != l {
        m.push(format!("persistant_status: header {h:?}, library {l:?}"));
    }
    let hv = number_after(header, "#define PERSISTANT_ABI_VERSION");
    let lv = number_after(lib_rs, "pub const ABI_VERSION: u32 =");
    if hv.is_none() || hv != lv {
        m.push(format!("ABI version: header {hv:?}, library {lv:?}"));
    }
    m
}

#[test]
fn the_header_and_the_library_agree() {
    let found = mismatches(HEADER, LIB_RS, REL_RS);
    assert!(
        found.is_empty(),
        "header and library differ:\n{}",
        found.join("\n")
    );
}

/// The comparison looked at what it should: it saw the functions, the structs, the statuses and the version.
#[test]
fn the_comparison_reads_what_it_should() {
    let mut p = Vec::new();
    let mut rust = rust_sigs(LIB_RS, &mut p);
    rust.extend(rust_sigs(REL_RS, &mut p));
    assert!(p.is_empty(), "{p:?}");
    let head = header_sigs(HEADER);
    assert!(
        rust.len() >= 40,
        "only {} library functions read",
        rust.len()
    );
    assert_eq!(
        rust.len(),
        head.len(),
        "the two sides count their functions differently"
    );
    // One known signature in full, so a parser that read everything as empty would not pass.
    let put = &head["persistant_kv_put"];
    assert_eq!(
        put,
        &(
            [
                "constpersistant_kv*",
                "constchar*",
                "constuint8_t*",
                "size_t",
                "int64_t",
                "char**"
            ]
            .map(String::from)
            .to_vec(),
            "persistant_status".to_string()
        )
    );
    assert_eq!(
        head["persistant_abi_version"],
        (vec![], "uint32_t".to_string())
    );
    assert_eq!(head["persistant_kv_close"].1, "void");
    assert!(header_enum(HEADER, "persistant_status").len() >= 20);
    assert_eq!(header_fields(HEADER, "persistant_buf").len(), 2);
}

/// Known-bad controls: one fault each, and `mismatches` names it. A comparison that said nothing about
/// these would pass the real files for no reason.
#[test]
fn a_fault_in_the_header_is_named() {
    let ok = |h: &str| mismatches(h, LIB_RS, REL_RS);
    assert!(ok(HEADER).is_empty(), "control: the real header must agree");
    let change = |from: &str, to: &str| {
        assert_eq!(
            HEADER.matches(from).count(),
            1,
            "anchor `{from}` must occur once"
        );
        HEADER.replace(from, to)
    };
    // A parameter type.
    let m = ok(&change(
        "size_t len, int64_t ttl_ms, char **error);",
        "uint32_t len, int64_t ttl_ms, char **error);",
    ));
    assert!(
        m.iter().any(|l| l.starts_with("persistant_kv_put:")),
        "{m:?}"
    );
    // A return type.
    let m = ok(&change(
        "void persistant_kv_close(",
        "int persistant_kv_close(",
    ));
    assert!(
        m.iter().any(|l| l.starts_with("persistant_kv_close:")),
        "{m:?}"
    );
    // A function the library has and the header lacks.
    let m = ok(&change(
        "persistant_status persistant_kv_delete(",
        "persistant_status persistant_kv_remove(",
    ));
    assert!(
        m.iter()
            .any(|l| l.contains("persistant_kv_delete") && l.contains("not in the header")),
        "{m:?}"
    );
    assert!(
        m.iter()
            .any(|l| l.contains("persistant_kv_remove") && l.contains("not in the library")),
        "{m:?}"
    );
    // A status number.
    let m = ok(&change(
        "PERSISTANT_TIMED_OUT = 23",
        "PERSISTANT_TIMED_OUT = 99",
    ));
    assert!(
        m.iter().any(|l| l.starts_with("persistant_status:")),
        "{m:?}"
    );
    // A struct field.
    let m = ok(&change(
        "size_t len;\n} persistant_buf;",
        "int len;\n} persistant_buf;",
    ));
    assert!(
        m.iter().any(|l| l.starts_with("struct persistant_buf:")),
        "{m:?}"
    );
    // The version number.
    let m = ok(&change(
        "#define PERSISTANT_ABI_VERSION 1",
        "#define PERSISTANT_ABI_VERSION 2",
    ));
    assert!(m.iter().any(|l| l.starts_with("ABI version:")), "{m:?}");
}

#[test]
fn a_fault_in_the_library_is_named() {
    let ok = |l: &str| mismatches(HEADER, l, REL_RS);
    assert!(
        ok(LIB_RS).is_empty(),
        "control: the real library must agree"
    );
    let change = |from: &str, to: &str| {
        assert_eq!(
            LIB_RS.matches(from).count(),
            1,
            "anchor `{from}` must occur once"
        );
        LIB_RS.replace(from, to)
    };
    let m = ok(&change(
        "pub const ABI_VERSION: u32 = 1;",
        "pub const ABI_VERSION: u32 = 2;",
    ));
    assert!(m.iter().any(|l| l.starts_with("ABI version:")), "{m:?}");
    let m = ok(&change("    TimedOut = 23,", "    TimedOut = 24,"));
    assert!(
        m.iter().any(|l| l.starts_with("persistant_status:")),
        "{m:?}"
    );
    let m = ok(&change("    len: usize,\n}", "    len: u32,\n}"));
    assert!(
        m.iter().any(|l| l.starts_with("struct persistant_buf:")),
        "{m:?}"
    );
    let m = ok(&change(
        "pub extern \"C\" fn persistant_abi_version() -> u32 {",
        "pub extern \"C\" fn persistant_abi_version() -> u64 {",
    ));
    assert!(
        m.iter().any(|l| l.starts_with("persistant_abi_version:")),
        "{m:?}"
    );
}
