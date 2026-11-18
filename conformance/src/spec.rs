//! Reader for the Cairn wire specification's tables.
//!
//! The specification file is the only source of sizes, labels and failure IDs
//! for conformance tests. This reader returns a table or panics naming what was
//! asked for: an unknown title, a missing table, a Bytes cell that is not a
//! number, an absent `Total:` line. It never returns an empty or partial table
//! in place of an error. Panics are correct here because this is test support.
//!
//! The table and section grammar follows `scripts/check_spec.py`: a line is a
//! table line when it starts with `|` after whitespace; cells are the text
//! between pipes, trimmed; the separator row is only the row directly under the
//! header, so a dash-only row anywhere else is data; a heading of level 1 or 2
//! ends a section (for a `###` section, any heading of its own level or higher
//! does, as in `scripts/gen_checklist.py`); a frame table is followed, after
//! blank lines, by a line `Total: N`.
//!
//! Section arguments are written as in the file, without the section sign:
//! `"6.4"` for `### §6.4`. State tables are counted from 0.

/// Every label starts with this (grammar of the registry, as in `scripts/check_spec.py`).
const LABEL_PREFIX: &str = "cairn/v1/";
/// The header of a state table (§6.4, §9.2, §10.3), as `scripts/gen_checklist.py` knows it.
const STATE_HEADER: [&str; 5] = ["State", "Event", "Guard", "Action", "Next state"];

const SPEC_TEXT: &str = include_str!("../../docs/spec/cairn-wire-v0.3.md");

/// One table row: the 1-based line of the file it is on, and its trimmed cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

/// A specification text split into lines. [`Spec::frozen`] is the real file;
/// [`Spec::parse`] exists so the reader's own failure behaviour can be tested.
pub struct Spec<'a> {
    lines: Vec<&'a str>,
}

fn is_table_line(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

fn split_cells(line: &str) -> Vec<String> {
    let mut body = line.trim();
    body = body.strip_prefix('|').unwrap_or(body);
    body = body.strip_suffix('|').unwrap_or(body);
    body.split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn is_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let core = cell.strip_prefix(':').unwrap_or(cell);
            let core = core.strip_suffix(':').unwrap_or(core);
            !core.is_empty() && core.chars().all(|c| c == '-')
        })
}

/// `(level, text)` of a Markdown heading of level 1 to 6, else `None`.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|&c| c == '#').count();
    let rest = &line[level..];
    if (1..=6).contains(&level) && rest.starts_with(char::is_whitespace) {
        Some((level, rest.trim()))
    } else {
        None
    }
}

fn is_number(text: &str) -> bool {
    (1..=9).contains(&text.len()) && text.chars().all(|c| c.is_ascii_digit())
}

/// The section number a heading text starts with: `§6.4 State machines` gives `6.4`.
fn section_of(text: &str) -> Option<String> {
    let rest = text.strip_prefix('§')?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let mut end = digits;
    let tail = &rest[digits..];
    if let Some(after_dot) = tail.strip_prefix('.') {
        let more = after_dot.chars().take_while(char::is_ascii_digit).count();
        if more > 0 {
            end += 1 + more;
        }
    }
    Some(rest[..end].to_string())
}

/// `N, N, ... bytes` at the start of `cell`, as the integers. `None` for any other form.
fn parse_sizes(cell: &str) -> Option<Vec<usize>> {
    let (list, rest) = cell.split_once(" bytes")?;
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    list.split(", ")
        .map(|n| if is_number(n) { n.parse().ok() } else { None })
        .collect()
}

impl Spec<'static> {
    /// The frozen specification file, embedded at compile time.
    pub fn frozen() -> Spec<'static> {
        Spec::parse(SPEC_TEXT)
    }
}

impl<'a> Spec<'a> {
    pub fn parse(text: &'a str) -> Spec<'a> {
        Spec {
            lines: text.lines().collect(),
        }
    }

    /// The table block starting at line index `start`, and the index after it.
    fn table_at(&self, start: usize) -> (Vec<Row>, usize) {
        let mut rows: Vec<Row> = Vec::new();
        let mut i = start;
        while i < self.lines.len() && is_table_line(self.lines[i]) {
            let cells = split_cells(self.lines[i]);
            if !(rows.len() == 1 && i == start + 1 && is_separator(&cells)) {
                rows.push(Row { line: i + 1, cells });
            }
            i += 1;
        }
        (rows, i)
    }

    /// Line index range `[start, end)` of section `section` (for example `"6.4"`).
    fn section_range(&self, section: &str) -> (usize, usize) {
        let wanted = section.strip_prefix('§').unwrap_or(section);
        let found: Vec<(usize, usize)> = self
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let (level, text) = heading(line)?;
                (level >= 2 && section_of(text).as_deref() == Some(wanted)).then_some((i, level))
            })
            .collect();
        if found.len() != 1 {
            panic!(
                "specification: section §{wanted} must appear as exactly one heading, found {}",
                found.len()
            );
        }
        let (start, level) = found[0];
        let end = (start + 1..self.lines.len())
            .find(|&i| heading(self.lines[i]).is_some_and(|(l, _)| l <= level))
            .unwrap_or(self.lines.len());
        (start, end)
    }

    fn tables_in(&self, start: usize, end: usize) -> Vec<Vec<Row>> {
        let mut tables = Vec::new();
        let mut i = start;
        while i < end {
            if is_table_line(self.lines[i]) {
                let (rows, after) = self.table_at(i);
                tables.push(rows);
                i = after;
            } else {
                i += 1;
            }
        }
        tables
    }

    /// The one table of `section`. The section must hold exactly that table, whose
    /// first header cell is `first_header`: a table the reader does not recognise
    /// is a panic, never silently dropped (a split table would otherwise truncate).
    fn only_table(&self, section: &str, first_header: &str) -> Vec<Row> {
        let (start, end) = self.section_range(section);
        let mut tables = self.tables_in(start, end);
        if tables.len() != 1 {
            panic!(
                "specification: §{section} must hold exactly one table (header starting with {first_header:?}), found {}",
                tables.len()
            );
        }
        let rows = tables.remove(0);
        if rows
            .first()
            .and_then(|h| h.cells.first())
            .map(String::as_str)
            != Some(first_header)
        {
            panic!(
                "specification: the table of §{section} (line {}) does not start with header {first_header:?}",
                rows.first().map_or(0, |h| h.line)
            );
        }
        if rows.len() < 2 {
            panic!("specification: the {first_header:?} table of §{section} has no data rows");
        }
        rows
    }

    /// Line index of the heading whose text is exactly `text`; panics unless unique.
    fn heading_index(&self, text: &str) -> usize {
        let hits: Vec<usize> = (0..self.lines.len())
            .filter(|&i| heading(self.lines[i]).is_some_and(|(_, t)| t == text))
            .collect();
        if hits.len() != 1 {
            panic!(
                "specification: heading {text:?} must appear exactly once, found {}",
                hits.len()
            );
        }
        hits[0]
    }

    /// Table (header first) under the heading at `index`, before any other heading.
    fn table_under(&self, index: usize, what: &str) -> Vec<Row> {
        let mut j = index + 1;
        while j < self.lines.len()
            && !is_table_line(self.lines[j])
            && heading(self.lines[j]).is_none()
        {
            j += 1;
        }
        if j >= self.lines.len() || !is_table_line(self.lines[j]) {
            panic!("specification: {what} has no table under its heading");
        }
        let (rows, _) = self.table_at(j);
        if rows.len() < 2 {
            panic!("specification: the table of {what} has no data rows");
        }
        rows
    }

    /// Titles of every `Frame: <title>` table, in file order.
    pub fn frame_titles(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|line| heading(line))
            .filter_map(|(_, text)| text.strip_prefix("Frame:").map(|t| t.trim().to_string()))
            .collect()
    }

    /// Field names and byte counts of the table headed `Frame: <title>`, and its `Total:`.
    fn frame(&self, title: &str) -> (Vec<(String, usize)>, usize) {
        let what = format!("Frame: {title}");
        let rows = self.table_under(self.heading_index(&what), &format!("frame {title:?}"));
        let after = rows.last().map_or(0, |r| r.line); // 1-based line of the last row = index after it
        let column = rows[0]
            .cells
            .iter()
            .position(|c| c == "Bytes")
            .unwrap_or_else(|| panic!("specification: frame {title:?} has no Bytes column"));
        let fields = rows[1..]
            .iter()
            .map(|row| {
                let cell = row.cells.get(column).map(String::as_str).unwrap_or("");
                if !is_number(cell) {
                    panic!("specification: frame {title:?}, line {}: Bytes cell {cell:?} is not an integer", row.line);
                }
                (row.cells[0].clone(), cell.parse::<usize>().expect("digits checked above"))
            })
            .collect();
        let mut k = after;
        while k < self.lines.len() && self.lines[k].trim().is_empty() {
            k += 1;
        }
        let total = self
            .lines
            .get(k)
            .and_then(|line| line.strip_prefix("Total:"))
            .map(str::trim)
            .filter(|digits| is_number(digits))
            .unwrap_or_else(|| {
                panic!("specification: frame {title:?} has no 'Total: N' line after its table")
            });
        (fields, total.parse().expect("digits checked above"))
    }

    pub fn frame_fields(&self, title: &str) -> Vec<(String, usize)> {
        self.frame(title).0
    }

    pub fn frame_total(&self, title: &str) -> usize {
        self.frame(title).1
    }

    /// The Value cell of the §2 row whose Constant cell is exactly `row`.
    pub fn suite_constant(&self, row: &str) -> String {
        let rows = self.only_table("2", "Constant");
        let column = rows[0]
            .cells
            .iter()
            .position(|c| c == "Value")
            .unwrap_or_else(|| panic!("specification: the §2 table has no Value column"));
        let hits: Vec<&Row> = rows[1..].iter().filter(|r| r.cells[0] == row).collect();
        if hits.len() != 1 {
            panic!(
                "specification: §2 must hold exactly one row with Constant {row:?}, found {}",
                hits.len()
            );
        }
        hits[0]
            .cells
            .get(column)
            .cloned()
            .unwrap_or_else(|| panic!("specification: §2 row {row:?} has no Value cell"))
    }

    /// The byte sizes the Value cell of §2 row `row` states, in order. The accepted
    /// form is a leading list of integers followed by `bytes`: `1216 bytes`,
    /// `32, 32 bytes`, `1120 bytes (ct_M 1088 then ct_X 32)` (only the leading
    /// list counts). Any other cell (a range, a count, prose, a name) is a panic.
    pub fn suite_sizes(&self, row: &str) -> Vec<usize> {
        let cell = self.suite_constant(row);
        parse_sizes(&cell).unwrap_or_else(|| {
            panic!("specification: §2 row {row:?}: the Value cell {cell:?} is not a list of byte sizes")
        })
    }

    /// The §3 registry, in file order. A label may be written in backticks and
    /// must have the registry's form: the prefix, then lower-case letters, digits,
    /// `/`, `_` or `-`.
    pub fn labels(&self) -> Vec<String> {
        self.only_table("3", "Label")[1..]
            .iter()
            .map(|row| {
                let label = row.cells[0].trim_matches('`');
                let tail = label.strip_prefix(LABEL_PREFIX).unwrap_or("");
                let ok = !tail.is_empty()
                    && tail
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "/_-".contains(c));
                if !ok {
                    panic!(
                        "specification: §3 line {}: {:?} is not a label of the registry's form",
                        row.line, row.cells[0]
                    );
                }
                label.to_string()
            })
            .collect()
    }

    /// The IDs of the §13 failure table, in file order.
    pub fn failure_ids(&self) -> Vec<String> {
        self.only_table("13", "ID")[1..]
            .iter()
            .map(|r| r.cells[0].clone())
            .collect()
    }

    /// Data rows of the `table`-th (from 0) state table of `section`. A state
    /// table is one whose header is the full state header, as for
    /// `scripts/gen_checklist.py`; a table starting with `State` under any other
    /// header is unexpected and a panic, not something to skip (it would shift
    /// the numbering away from the generator's).
    pub fn state_rows(&self, section: &str, table: usize) -> Vec<Row> {
        let (start, end) = self.section_range(section);
        let mut state_tables: Vec<Vec<Row>> = Vec::new();
        for rows in self.tables_in(start, end) {
            let header: Vec<&str> = rows[0].cells.iter().map(String::as_str).collect();
            if header == STATE_HEADER {
                state_tables.push(rows);
            } else if header.first() == Some(&STATE_HEADER[0]) {
                panic!(
                    "specification: §{section} line {}: a table starting with {:?} has the unexpected header {header:?}",
                    rows[0].line, STATE_HEADER[0]
                );
            }
        }
        if table >= state_tables.len() {
            panic!(
                "specification: §{section} holds {} state table(s), table {table} (counted from 0) was asked for",
                state_tables.len()
            );
        }
        let rows = state_tables.remove(table);
        if rows.len() < 2 {
            panic!("specification: state table {table} of §{section} has no data rows");
        }
        for row in &rows[1..] {
            if row.cells.len() != STATE_HEADER.len() {
                panic!(
                    "specification: §{section} state table {table}, line {}: {} cells, header has {}",
                    row.line,
                    row.cells.len(),
                    STATE_HEADER.len()
                );
            }
        }
        rows[1..].to_vec()
    }

    /// Index of the unique heading named `heading_name`: its whole text, or its
    /// text up to the first space (`§10.5` for `§10.5 Cadence and chunk budget ...`).
    fn named_heading(&self, heading_name: &str) -> usize {
        let hits: Vec<usize> = (0..self.lines.len())
            .filter(|&i| {
                heading(self.lines[i]).is_some_and(|(_, t)| {
                    t == heading_name || t.split(' ').next() == Some(heading_name)
                })
            })
            .collect();
        if hits.len() != 1 {
            panic!(
                "specification: heading {heading_name:?} must match exactly one heading, found {}",
                hits.len()
            );
        }
        hits[0]
    }

    /// Data rows of the first table under the named heading.
    pub fn table_after(&self, heading_name: &str) -> Vec<Row> {
        let mut rows = self.table_under(
            self.named_heading(heading_name),
            &format!("heading {heading_name:?}"),
        );
        rows.remove(0);
        rows
    }

    /// Header cells of the first table under the named heading.
    pub fn table_header_after(&self, heading_name: &str) -> Vec<String> {
        self.table_under(
            self.named_heading(heading_name),
            &format!("heading {heading_name:?}"),
        )
        .remove(0)
        .cells
    }
}

pub fn frame_titles() -> Vec<String> {
    Spec::frozen().frame_titles()
}

/// Field name and bytes of the `Frame: <title>` table.
pub fn frame_fields(title: &str) -> Vec<(String, usize)> {
    Spec::frozen().frame_fields(title)
}

/// The `Total:` line of the `Frame: <title>` table.
pub fn frame_total(title: &str) -> usize {
    Spec::frozen().frame_total(title)
}

/// The Value cell of the §2 row whose Constant cell is `row`.
pub fn suite_constant(row: &str) -> String {
    Spec::frozen().suite_constant(row)
}

/// The byte sizes of a §2 row's Value cell.
pub fn suite_sizes(row: &str) -> Vec<usize> {
    Spec::frozen().suite_sizes(row)
}

/// The §3 registry.
pub fn labels() -> Vec<String> {
    Spec::frozen().labels()
}

/// The §13 IDs in order.
pub fn failure_ids() -> Vec<String> {
    Spec::frozen().failure_ids()
}

/// The `table`-th (from 0) state table of `section` (§6.4, §9.2, §10.3).
pub fn state_rows(section: &str, table: usize) -> Vec<Row> {
    Spec::frozen().state_rows(section, table)
}

/// Data rows of the first table under a heading (§10.5, §12, controller message types).
pub fn table_after(heading_name: &str) -> Vec<Row> {
    Spec::frozen().table_after(heading_name)
}

/// Header cells of the first table under a heading.
pub fn table_header_after(heading_name: &str) -> Vec<String> {
    Spec::frozen().table_header_after(heading_name)
}
