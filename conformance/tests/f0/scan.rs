//! F0 units: source scans of `crates/cairn-core/src/` (plan 2026-11-21,
//! 1.4 D-1, B7, N13, 4.1 "Scans"). Comments and string literals are removed
//! before matching, so a doc comment that names a forbidden call is allowed.

use std::fs;
use std::path::{Path, PathBuf};

const STATE_TYPES: [&str; 5] = [
    "SendResync",
    "RecvResync",
    "RatchetCold",
    "BraidCold",
    "BraidHot",
];

fn src_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/cairn-core/src")
}

/// Every `.rs` file under `crates/cairn-core/src`, as (path relative to src, code).
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, strip(&fs::read_to_string(&path).unwrap())));
            }
        }
    }
    let root = src_root();
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    assert!(
        out.iter().any(|(p, _)| p == "session/commit.rs"),
        "the scan sees session/commit.rs"
    );
    out
}

/// Code with comments, string literals and char literals replaced by spaces
/// (newlines kept).
pub fn strip(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(b[i]));
                    i += 1;
                }
            }
        } else if c == 'r'
            && (next == Some('"') || next == Some('#'))
            && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_'))
        {
            let mut j = i + 1;
            let mut hashes = 0;
            while b.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if b.get(j) != Some(&'"') {
                out.push(c);
                i += 1;
                continue;
            }
            j += 1;
            loop {
                if j >= b.len() {
                    break;
                }
                if b[j] == '"' && (0..hashes).all(|h| b.get(j + 1 + h) == Some(&'#')) {
                    j += 1 + hashes;
                    break;
                }
                j += 1;
            }
            for k in i..j.min(b.len()) {
                out.push(blank(b[k]));
            }
            i = j;
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < b.len() && b[i] != '"' {
                if b[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                if i < b.len() {
                    out.push(blank(b[i]));
                    i += 1;
                }
            }
            out.push(' ');
            i += 1;
        } else if c == '\'' {
            // A char literal is 'x' or '\..'; a lifetime has no closing quote.
            let close = if next == Some('\\') {
                (i + 2..(i + 12).min(b.len())).find(|&k| b[k] == '\'')
            } else if b.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            match close {
                Some(end) => {
                    for _ in i..=end {
                        out.push(' ');
                    }
                    i = end + 1;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Whether `code` holds `word` as a whole identifier.
fn has_word(code: &str, word: &str) -> bool {
    let is_id = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + word.len()..].chars().next();
        !before.is_some_and(is_id) && !after.is_some_and(is_id)
    })
}

fn in_machines(path: &str) -> bool {
    ["resync/", "ratchet/", "braid/"]
        .iter()
        .any(|d| path.starts_with(d))
}

/// Unit `f0-store-touched-only-in-commit-and-node` (D-1, B7).
pub fn f0_store_touched_only_in_commit_and_node() {
    let calls = [
        ".commit_session(",
        ".create_session(",
        ".load_session(",
        ".medium(",
        ".medium_mut(",
        "Store::format",
        "Store::boot",
    ];
    let mut found = Vec::new();
    for (path, code) in sources() {
        let squeezed: String = code.split_whitespace().collect();
        if path != "session/commit.rs" && path != "node.rs" {
            for call in calls {
                // `.commit_session::<E>(` is the same call as `.commit_session(`.
                let turbofish = call.strip_suffix('(').map(|c| format!("{c}::<"));
                // The same call in UFCS form: `Store::commit_session(`, `Store::<M>::load_session(`.
                let ufcs = call.strip_prefix('.').map(|c| format!("::{c}"));
                let ufcs_turbofish = ufcs
                    .as_deref()
                    .and_then(|c| c.strip_suffix('('))
                    .map(|c| format!("{c}::<"));
                let hit = [Some(call.to_string()), turbofish, ufcs, ufcs_turbofish]
                    .into_iter()
                    .flatten()
                    .any(|form| squeezed.contains(&form));
                if hit {
                    found.push(format!("{path}: {call}"));
                }
            }
        }
        if path != "node.rs" && squeezed.contains("CheckedEntropy::new(") {
            found.push(format!("{path}: CheckedEntropy::new("));
        }
        if in_machines(&path) {
            for word in ["Store", "Medium"] {
                if has_word(&code, word) {
                    found.push(format!("{path}: {word}"));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "store or entropy outside commit.rs and node.rs:\n{}",
        found.join("\n")
    );
}

/// Text from the `(` after `start` to its matching `)`.
fn paren_group(code: &str, start: usize) -> &str {
    let open = start + code[start..].find('(').unwrap();
    let mut depth = 0;
    for (k, c) in code[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &code[open + 1..open + k];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced parameters");
}

/// The text of every `impl ... <ty> {` block of `code`.
fn impl_blocks<'a>(code: &'a str, ty: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    for (at, _) in code.match_indices("impl") {
        let head_end = match code[at..].find('{') {
            Some(e) => at + e,
            None => continue,
        };
        let head = &code[at..head_end];
        let target = head.rsplit(" for ").next().unwrap();
        let target = target.trim_start_matches("impl").trim();
        let target = target.split('<').next().unwrap().trim();
        if target != ty || head.contains(';') {
            continue;
        }
        let mut depth = 0;
        for (k, c) in code[head_end..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        out.push(&code[head_end..head_end + k]);
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Unit `f0-machines-are-pure` (B7).
pub fn f0_machines_are_pure() {
    let all = sources();
    let mut found = Vec::new();
    for (path, code) in &all {
        if in_machines(path) {
            let squeezed: String = code.split_whitespace().collect();
            for word in ["cairn_store", "Medium", "Store", "Instant", "SystemTime"] {
                if has_word(code, word) {
                    found.push(format!("{path}: {word}"));
                }
            }
            for text in ["CheckedEntropy::new(", "std::time", "core::time"] {
                if squeezed.contains(text) {
                    found.push(format!("{path}: {text}"));
                }
            }
        }
        for ty in STATE_TYPES {
            for block in impl_blocks(code, ty) {
                if block.contains("&mut self") {
                    found.push(format!("{path}: a &mut self method on {ty}"));
                }
            }
        }
    }
    let file = |name: &str| -> &String {
        &all.iter()
            .find(|(p, _)| p == name)
            .unwrap_or_else(|| panic!("{name} exists"))
            .1
    };
    for (name, f) in [
        ("resync.rs", "gate"),
        ("resync.rs", "decide"),
        ("resync.rs", "on_resync"),
        ("ratchet.rs", "on_event"),
        ("braid/mod.rs", "on_event"),
    ] {
        let code = file(name);
        let decl = format!("pub fn {f}");
        let hits: Vec<usize> = code
            .match_indices(&decl)
            .map(|(i, _)| i)
            .filter(|i| {
                let rest = &code[i + decl.len()..];
                rest.starts_with('(') || rest.starts_with('<')
            })
            .collect();
        assert_eq!(hits.len(), 1, "{name}: one `pub fn {f}`");
        let params = paren_group(code, hits[0]);
        for param in params.split(',') {
            let squeezed: String = param.split_whitespace().collect();
            if squeezed.contains("&mut") && !squeezed.contains("CheckedEntropy") {
                found.push(format!(
                    "{name}::{f}: parameter `{}` by mutable reference",
                    param.trim()
                ));
            }
        }
        let after = &code[hits[0]..];
        let sig_end = after.find('{').unwrap();
        if !after[..sig_end].contains("->") {
            found.push(format!("{name}::{f}: returns nothing"));
        }
    }
    assert!(found.is_empty(), "impure machines:\n{}", found.join("\n"));
}

/// The struct literal or assignment target that a `halted` write at `at` belongs to.
fn literal_type(code: &str, at: usize) -> Option<String> {
    let mut depth = 0i32;
    for (k, c) in code[..at].char_indices().rev() {
        match c {
            '}' => depth += 1,
            '{' => {
                if depth == 0 {
                    let head = code[..k].trim_end();
                    let name: String = head
                        .chars()
                        .rev()
                        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    return Some(name.rsplit("::").next().unwrap().to_string());
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// The name of the `fn` whose body holds byte `at`.
fn enclosing_fn(code: &str, at: usize) -> String {
    let before = &code[..at];
    let fn_at = before.rfind("fn ").expect("inside a function");
    before[fn_at + 3..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// Unit `f0-halted-never-cleared` (N13).
pub fn f0_halted_never_cleared() {
    let decoder = |p: &str| p == "codec.rs" || p.starts_with("codec/");
    let constructor =
        |f: &str| f.starts_with("establish") || ["new", "load", "reload"].contains(&f);
    let mut found = Vec::new();
    for (path, code) in sources() {
        let squeezed: String = code.split_whitespace().collect();
        // `Self { halted: false, .. }` in an impl of SessionCounters elsewhere
        // would escape the literal check below (Stage C N6).
        if path != "session/state.rs" && !impl_blocks(&code, "SessionCounters").is_empty() {
            found.push(format!(
                "{path}: an impl of SessionCounters outside session/state.rs"
            ));
        }
        let mut search = 0;
        while let Some(rel) = code[search..].find("halted") {
            let at = search + rel;
            search = at + 6;
            let rest: String = code[at + 6..]
                .chars()
                .take(16)
                .filter(|c| !c.is_whitespace())
                .collect();
            let allowed =
                decoder(&path) || (path == "session.rs" && constructor(&enclosing_fn(&code, at)));
            if rest.starts_with("=false") {
                if !allowed {
                    found.push(format!(
                        "{path}: `halted = false` in fn {}",
                        enclosing_fn(&code, at)
                    ));
                }
                continue;
            }
            if !rest.starts_with(":false") {
                continue;
            }
            let ty = literal_type(&code, at).unwrap_or_default();
            if ty != "SessionCounters" && ty != "SessionRam" {
                continue; // a view or report, not the session's state
            }
            if !allowed {
                found.push(format!(
                    "{path}: `{ty} {{ halted: false }}` in fn {}",
                    enclosing_fn(&code, at)
                ));
            }
        }
        for (at, _) in code.match_indices("..Default::default()") {
            if literal_type(&code, at).as_deref() == Some("SessionCounters") {
                found.push(format!("{path}: SessionCounters from ..Default::default()"));
            }
        }
        if squeezed.contains("implDefaultforSessionCounters") {
            found.push(format!("{path}: impl Default for SessionCounters"));
        }
    }
    let state = fs::read_to_string(src_root().join("session/state.rs")).unwrap();
    let code = strip(&state);
    let at = code
        .find("pub struct SessionCounters")
        .expect("SessionCounters in session/state.rs");
    let derive_at = code[..at]
        .rfind("#[derive(")
        .expect("a derive on SessionCounters");
    let derive = &code[derive_at..at];
    assert!(
        !derive[derive.find(']').unwrap()..].contains("#[derive("),
        "the derive found is SessionCounters' own"
    );
    if has_word(derive, "Default") {
        found.push("session/state.rs: SessionCounters derives Default".into());
    }
    assert!(
        found.is_empty(),
        "halted cleared or defaulted:\n{}",
        found.join("\n")
    );
}
