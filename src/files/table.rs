//! CSV and TSV as a table. An edit changes the bytes of its cells and nothing
//! else: quotes, line endings and the byte order mark stay as they are.

use std::fs;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::guard::Root;
use super::text::{self, Saved};
use super::{FilesError, Result, io, refuse};

/// From this size on a table is only for reading.
const MAX_EDIT: u64 = 1024 * 1024;
/// Bigger ones aren't opened.
const MAX_TABLE: u64 = 200 * 1024 * 1024;
/// Most rows in one answer.
const MAX_ROWS: usize = 5000;
/// Rows looked at to recognize the delimiter.
const SAMPLE: usize = 20;
const BOM: &str = "\u{feff}";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TablePage {
    pub stamp: String,
    pub delimiter: char,
    pub rows: Vec<Vec<String>>,
    /// The number of the first one.
    pub from: usize,
    /// How many there are.
    pub total: usize,
    /// In the widest row.
    pub columns: usize,
    /// Why it can't be edited.
    pub read_only: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Edit {
    Cell {
        row: usize,
        column: usize,
        value: String,
    },
    /// Before `row`; at the end when it's the number of rows.
    InsertRow {
        row: usize,
    },
    DeleteRow {
        row: usize,
    },
    InsertColumn {
        column: usize,
    },
    DeleteColumn {
        column: usize,
    },
}

/// Where a row is in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    /// Each cell, quotes included.
    cells: Vec<Range<usize>>,
    /// Its line ending; empty for a last row without one.
    end: Range<usize>,
}

/// `count` rows from `from` on. `delimiter`: `None` to recognize it.
pub fn read_table(
    root: &Root,
    path: &str,
    delimiter: Option<char>,
    from: usize,
    count: usize,
) -> Result<TablePage> {
    let table = load(root, path)?;
    let delimiter = match delimiter {
        Some(delimiter) => check_delimiter(delimiter)?,
        None => recognize(&table.text, path),
    };
    let rows = parse(&table.text, delimiter);
    Ok(TablePage {
        stamp: table.stamp,
        delimiter: char::from(delimiter),
        rows: rows
            .iter()
            .skip(from)
            .take(count.min(MAX_ROWS))
            .map(|row| {
                let cells = row.cells.iter();
                cells.map(|at| value(&table.text[at.clone()])).collect()
            })
            .collect(),
        from,
        total: rows.len(),
        columns: columns(&rows),
        read_only: table.read_only,
    })
}

/// Change the table, if the file still has the stamp `expected`. The edits
/// follow one another, and are written together or not at all.
pub fn edit_table(
    root: &Root,
    path: &str,
    delimiter: char,
    expected: &str,
    edits: &[Edit],
) -> Result<Saved> {
    let full = root.writable(path)?;
    let delimiter = check_delimiter(delimiter)?;
    let table = load(root, path)?;
    if table.stamp != expected {
        return Ok(Saved {
            saved: false,
            stamp: Some(table.stamp),
        });
    }
    if let Some(why) = table.read_only {
        return refuse(why);
    }
    let mut text = table.text;
    for edit in edits {
        let rows = parse(&text, delimiter);
        text = apply(&text, changes(&text, &rows, delimiter, edit)?);
    }
    if table.bom {
        text.insert_str(0, BOM);
    }
    text::write_if(&full, path, text.as_bytes(), Some(expected))
}

fn apply(text: &str, mut changes: Vec<(Range<usize>, String)>) -> String {
    changes.sort_by_key(|(at, _)| at.start);
    let mut new = String::with_capacity(text.len() + 64);
    let mut done = 0;
    for (at, put) in changes {
        new.push_str(&text[done..at.start]);
        new.push_str(&put);
        done = at.end;
    }
    new.push_str(&text[done..]);
    new
}

struct Table {
    text: String,
    bom: bool,
    stamp: String,
    read_only: Option<String>,
}

fn load(root: &Root, path: &str) -> Result<Table> {
    let full = root.readable(path)?;
    let stamp = text::stamp(root, path)
        .ok_or_else(|| FilesError::Refused(format!("{path} isn't there anymore")))?;
    let size = fs::metadata(&full).map_err(io(path))?.len();
    if size > MAX_TABLE {
        return refuse(format!("{path} is too big to show"));
    }
    let bytes = fs::read(&full).map_err(io(path))?;
    let Some(decoded) = text::decode(&bytes) else {
        return refuse(format!("{path} isn't text"));
    };
    let too_big = (size >= MAX_EDIT)
        .then(|| "tables from 1 MB on can only be read here; edit it as text".to_owned());
    Ok(Table {
        text: decoded.text,
        bom: decoded.bom,
        stamp,
        read_only: root.read_only(&full).or(decoded.problem).or(too_big),
    })
}

fn check_delimiter(delimiter: char) -> Result<u8> {
    match delimiter {
        ',' => Ok(b','),
        ';' => Ok(b';'),
        '\t' => Ok(b'\t'),
        other => refuse(format!("{other:?} doesn't separate cells")),
    }
}

/// The delimiter that cuts the first rows into the same number of cells, more
/// than one. A comma if none does.
fn recognize(text: &str, path: &str) -> u8 {
    let mut sample = text.len();
    if let Some((at, _)) = text.match_indices('\n').nth(SAMPLE * 4) {
        sample = at + 1;
    }
    let extension = path.rsplit('.').next().unwrap_or("").to_lowercase();
    let order = match extension.as_str() {
        "tsv" | "tab" => *b"\t,;",
        _ => *b",;\t",
    };
    let mut best = (0, order[0]);
    for delimiter in order {
        let rows = parse(&text[..sample], delimiter);
        let counts: Vec<usize> = rows
            .iter()
            .filter(|row| !is_blank(row))
            .take(SAMPLE)
            .map(|row| row.cells.len())
            .collect();
        let first = counts.first().copied().unwrap_or(0);
        if first < 2 {
            continue;
        }
        let same = counts.iter().filter(|count| **count == first).count();
        let score = same * 1000 / counts.len();
        if score > best.0 {
            best = (score, delimiter);
        }
    }
    best.1
}

fn columns(rows: &[Row]) -> usize {
    rows.iter().map(|row| row.cells.len()).max().unwrap_or(0)
}

/// An empty line.
fn is_blank(row: &Row) -> bool {
    matches!(&row.cells[..], [only] if only.is_empty())
}

fn parse(text: &str, delimiter: u8) -> Vec<Row> {
    let bytes = text.as_bytes();
    let mut rows = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let mut cells = Vec::new();
        loop {
            let start = at;
            if bytes.get(at) == Some(&b'"') {
                at += 1;
                while at < bytes.len() {
                    if bytes[at] != b'"' {
                        at += 1;
                    } else if bytes.get(at + 1) == Some(&b'"') {
                        at += 2;
                    } else {
                        at += 1;
                        break;
                    }
                }
            }
            while at < bytes.len() && !matches!(bytes[at], b'\r' | b'\n') && bytes[at] != delimiter
            {
                at += 1;
            }
            cells.push(start..at);
            if bytes.get(at) != Some(&delimiter) {
                break;
            }
            at += 1;
        }
        let end = at;
        if bytes[at..].starts_with(b"\r\n") {
            at += 2;
        } else if at < bytes.len() {
            at += 1;
        }
        rows.push(Row {
            cells,
            end: end..at,
        });
    }
    rows
}

/// What a cell says, without its quotes.
fn value(raw: &str) -> String {
    match raw.strip_prefix('"').and_then(|raw| raw.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => raw.to_owned(),
    }
}

/// `value` as it's written in the file. `quoted`: the cell had quotes before.
fn written(value: &str, delimiter: u8, quoted: bool) -> String {
    let needs = value.contains(['"', '\r', '\n', char::from(delimiter)]);
    if needs || quoted {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// The pieces of `text` to replace, and with what.
fn changes(
    text: &str,
    rows: &[Row],
    delimiter: u8,
    edit: &Edit,
) -> Result<Vec<(Range<usize>, String)>> {
    let columns = columns(rows);
    let between = char::from(delimiter).to_string();
    let missing = || refuse("the table doesn't have that row or column anymore");
    Ok(match edit {
        Edit::Cell { row, column, value } => {
            let Some(row) = rows.get(*row) else {
                return missing();
            };
            if *column >= columns {
                return missing();
            }
            match row.cells.get(*column) {
                Some(at) => {
                    let quoted = text[at.clone()].starts_with('"');
                    vec![(at.clone(), written(value, delimiter, quoted))]
                }
                None => {
                    let gap = between.repeat(column + 1 - row.cells.len());
                    let new = gap + &written(value, delimiter, false);
                    vec![(row.end.start..row.end.start, new)]
                }
            }
        }
        Edit::InsertRow { row } => {
            let eol = rows
                .iter()
                .find(|row| !row.end.is_empty())
                .map_or(if cfg!(windows) { "\r\n" } else { "\n" }, |row| {
                    &text[row.end.clone()]
                });
            let blank = between.repeat(columns.saturating_sub(1));
            match rows.get(*row) {
                Some(next) => vec![(next.cells[0].start..next.cells[0].start, blank + eol)],
                None if *row == rows.len() => {
                    let open_end = rows.last().is_some_and(|last| last.end.is_empty());
                    let new = match (open_end, blank.is_empty()) {
                        (true, false) => format!("{eol}{blank}"),
                        // An empty last line would be no row at all.
                        (true, true) => format!("{eol}{eol}"),
                        (false, _) => format!("{blank}{eol}"),
                    };
                    vec![(text.len()..text.len(), new)]
                }
                None => return missing(),
            }
        }
        Edit::DeleteRow { row } => {
            let Some(gone) = rows.get(*row) else {
                return missing();
            };
            let mut at = gone.cells[0].start..gone.end.end;
            if gone.end.is_empty()
                && let Some(before) = row.checked_sub(1).and_then(|n| rows.get(n))
            {
                // The file ended without a line ending: it still does.
                at.start = before.end.start;
            }
            vec![(at, String::new())]
        }
        Edit::InsertColumn { column } => {
            if *column > columns {
                return missing();
            }
            rows.iter()
                .filter(|row| !is_blank(row) || columns == 1)
                .filter_map(|row| {
                    let at = match row.cells.get(*column) {
                        Some(cell) => cell.start,
                        None if *column == row.cells.len() => row.end.start,
                        None => return None,
                    };
                    Some((at..at, between.clone()))
                })
                .collect()
        }
        Edit::DeleteColumn { column } => {
            if *column >= columns {
                return missing();
            }
            if columns == 1 {
                return refuse("a table needs at least one column");
            }
            rows.iter()
                .filter_map(|row| {
                    let cell = row.cells.get(*column)?;
                    let at = match row.cells.get(column + 1) {
                        Some(next) => cell.start..next.start,
                        None if *column > 0 => row.cells[column - 1].end..cell.end,
                        None => cell.clone(),
                    };
                    Some((at, String::new()))
                })
                .collect()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::testing::Dir;
    use super::*;

    /// `text` after `edit`, through the file.
    fn after(text: &str, edit: Edit) -> String {
        let dir = Dir::new();
        dir.write("t.csv", text);
        let root = dir.root();
        let page = read_table(&root, "t.csv", None, 0, 10).unwrap();
        let saved = edit_table(&root, "t.csv", page.delimiter, &page.stamp, &[edit]).unwrap();
        assert!(saved.saved);
        String::from_utf8(dir.bytes("t.csv")).unwrap()
    }

    /// The same for several, or why not.
    fn after_all(text: &str, edits: &[Edit]) -> Result<String> {
        let dir = Dir::new();
        dir.write("t.csv", text);
        let root = dir.root();
        let page = read_table(&root, "t.csv", None, 0, 10).unwrap();
        let result = edit_table(&root, "t.csv", page.delimiter, &page.stamp, edits);
        let now = String::from_utf8(dir.bytes("t.csv")).unwrap();
        match result {
            Ok(saved) => assert!(saved.saved),
            Err(err) => {
                assert_eq!(now, text, "some of it was written");
                return Err(err);
            }
        }
        Ok(now)
    }

    fn cell(row: usize, column: usize, value: &str) -> Edit {
        Edit::Cell {
            row,
            column,
            value: value.to_owned(),
        }
    }

    #[test]
    fn cells_are_read_with_quotes_breaks_and_uneven_rows() {
        let dir = Dir::new();
        dir.write(
            "t.csv",
            "\u{feff}name,note\r\n\"Lê, An\",\"said \"\"hi\"\"\r\ntwice\"\r\nshort\r\n\r\na,b,c",
        );
        let page = read_table(&dir.root(), "t.csv", None, 0, 10).unwrap();
        assert_eq!(
            page.rows,
            [
                vec!["name", "note"],
                vec!["Lê, An", "said \"hi\"\r\ntwice"],
                vec!["short"],
                vec![""],
                vec!["a", "b", "c"],
            ]
        );
        assert_eq!((page.total, page.columns, page.from), (5, 3, 0));
        assert_eq!((page.delimiter, page.read_only), (',', None));
    }

    #[test]
    fn the_delimiter_is_recognized_or_picked() {
        let dir = Dir::new();
        dir.write("semi.csv", "a;b;c\n1,5;2,5;3\n");
        dir.write("tab.tsv", "a\tb\n1, 2\t3\n");
        dir.write("one.csv", "just\nwords\n");
        dir.write("quoted.csv", "\"a;b;c;d\",x\n\"1;2\",y\n");
        let root = dir.root();
        let found = |name, delimiter| {
            let page = read_table(&root, name, delimiter, 0, 10).unwrap();
            (page.delimiter, page.columns)
        };
        assert_eq!(found("semi.csv", None), (';', 3));
        assert_eq!(found("tab.tsv", None), ('\t', 2));
        assert_eq!(found("one.csv", None), (',', 1));
        assert_eq!(found("quoted.csv", None), (',', 2));
        assert_eq!(found("semi.csv", Some(',')), (',', 3));
        assert!(read_table(&root, "one.csv", Some('x'), 0, 10).is_err());
    }

    #[test]
    fn many_edits_are_one_write_that_happens_or_doesnt() {
        let text = "a,b,c\r\n\"1\",,\r\nx\r\nlast,row,here";
        let edits = [
            cell(1, 1, "one"),
            cell(0, 2, "C"),
            cell(1, 1, "two"), // the same cell again: the last one counts
            cell(2, 1, "y"),   // a short row, longer and longer
            cell(2, 2, "z"),
            cell(1, 2, ""),
            cell(1, 0, ""),
        ];
        let expected = "a,b,C\r\n\"\",two,\r\nx,y,z\r\nlast,row,here";
        assert_eq!(after_all(text, &edits).unwrap(), expected);
        // Rows go from the bottom up, also when the last one has no line ending.
        let rows = [3, 2, 0].map(|row| Edit::DeleteRow { row });
        assert_eq!(after_all(text, &rows).unwrap(), "\"1\",,");
        // Each edit counts on the ones before it.
        let mixed = [
            Edit::InsertRow { row: 0 },
            cell(0, 0, "new"),
            Edit::DeleteRow { row: 1 },
            cell(1, 1, "z"),
        ];
        let expected = "new,,\r\n\"1\",z,\r\nx\r\nlast,row,here";
        assert_eq!(after_all(text, &mixed).unwrap(), expected);
        // One that can't be done: none of them is.
        assert!(after_all(text, &[cell(0, 0, "A"), cell(9, 0, "?")]).is_err());
    }

    #[test]
    fn editing_a_cell_changes_only_that_cell() {
        let text = "\u{feff}a,\"b\",c\r\n1, 2 ,\"x,y\"\r\n\r\n4,5,6";
        for (edit, expected) in [
            (
                cell(1, 0, "9"),
                "\u{feff}a,\"b\",c\r\n9, 2 ,\"x,y\"\r\n\r\n4,5,6",
            ),
            // A quoted cell stays quoted; one that needs quotes gets them.
            (
                cell(0, 1, "B"),
                "\u{feff}a,\"B\",c\r\n1, 2 ,\"x,y\"\r\n\r\n4,5,6",
            ),
            (
                cell(3, 2, "say \"hi\", you"),
                "\u{feff}a,\"b\",c\r\n1, 2 ,\"x,y\"\r\n\r\n4,5,\"say \"\"hi\"\", you\"",
            ),
            (
                cell(3, 0, "l1\nl2"),
                "\u{feff}a,\"b\",c\r\n1, 2 ,\"x,y\"\r\n\r\n\"l1\nl2\",5,6",
            ),
            // A cell the row doesn't have yet.
            (
                cell(2, 2, "z"),
                "\u{feff}a,\"b\",c\r\n1, 2 ,\"x,y\"\r\n,,z\r\n4,5,6",
            ),
            (
                cell(1, 1, ""),
                "\u{feff}a,\"b\",c\r\n1,,\"x,y\"\r\n\r\n4,5,6",
            ),
        ] {
            assert_eq!(after(text, edit), expected);
        }
    }

    #[test]
    fn rows_are_added_and_removed_with_the_files_own_line_endings() {
        let insert = |row| Edit::InsertRow { row };
        let delete = |row| Edit::DeleteRow { row };
        assert_eq!(after("a,b\r\n1,2\r\n", insert(1)), "a,b\r\n,\r\n1,2\r\n");
        assert_eq!(after("a,b\r\n1,2\r\n", insert(2)), "a,b\r\n1,2\r\n,\r\n");
        assert_eq!(after("a,b\n1,2", insert(2)), "a,b\n1,2\n,");
        assert_eq!(after("a,b\n1,2\n3,4", delete(1)), "a,b\n3,4");
        assert_eq!(after("a,b\n1,2\n3,4", delete(2)), "a,b\n1,2");
        assert_eq!(after("a,b\n1,2\n", delete(1)), "a,b\n");
        assert_eq!(after("a,b\n", delete(0)), "");
    }

    #[test]
    fn columns_are_added_and_removed() {
        let insert = |column| Edit::InsertColumn { column };
        let delete = |column| Edit::DeleteColumn { column };
        assert_eq!(after("a,\"b\"\n1,2\n", insert(0)), ",a,\"b\"\n,1,2\n");
        assert_eq!(after("a,\"b\"\n1,2", insert(1)), "a,,\"b\"\n1,,2");
        assert_eq!(after("a,b\n1,2\n", insert(2)), "a,b,\n1,2,\n");
        assert_eq!(after("a,\"b\",c\n1,2,3\n4\n", delete(1)), "a,c\n1,3\n4\n");
        assert_eq!(after("a,b\n1,2\n", delete(0)), "b\n2\n");
        assert_eq!(after("a,b\n1,2\n", delete(1)), "a\n1\n");
    }

    #[test]
    fn an_edit_of_a_changed_file_or_a_cell_that_isnt_there_writes_nothing() {
        let dir = Dir::new();
        dir.write("t.csv", "a,b\n1,2\n");
        let root = dir.root();
        let page = read_table(&root, "t.csv", None, 0, 10).unwrap();
        for edit in [
            cell(2, 0, "x"),
            Edit::DeleteRow { row: 2 },
            Edit::InsertRow { row: 4 },
            Edit::DeleteColumn { column: 2 },
            Edit::InsertColumn { column: 9 },
        ] {
            assert!(edit_table(&root, "t.csv", ',', &page.stamp, &[edit]).is_err());
        }
        assert_eq!(dir.bytes("t.csv"), b"a,b\n1,2\n");
        dir.write("t.csv", "a,b\n1,2\n3,4\n");
        let refused = edit_table(&root, "t.csv", ',', &page.stamp, &[cell(1, 0, "x")]).unwrap();
        assert!(!refused.saved);
        assert_eq!(dir.bytes("t.csv"), b"a,b\n1,2\n3,4\n");
    }

    #[test]
    fn a_big_table_is_paged_and_read_only() {
        let dir = Dir::new();
        let rows = usize::try_from(MAX_EDIT).unwrap() / 10 + 1;
        let text: String = (0..rows).map(|n| format!("{n:08},\n")).collect();
        dir.write("big.csv", &text);
        dir.write("latin.csv", b"caf\xe9,1\n");
        let root = dir.root();
        let page = read_table(&root, "big.csv", None, 100, 2).unwrap();
        assert_eq!(page.rows, [["00000100", ""], ["00000101", ""]]);
        assert_eq!((page.from, page.total), (100, rows));
        assert!(page.read_only.unwrap().contains("1 MB"));
        assert!(edit_table(&root, "big.csv", ',', &page.stamp, &[cell(0, 0, "x")]).is_err());
        let last = read_table(&root, "big.csv", None, rows - 1, 50).unwrap();
        assert_eq!(last.rows.len(), 1);
        let latin = read_table(&root, "latin.csv", None, 0, 9).unwrap();
        assert!(latin.read_only.unwrap().contains("UTF-8"));
    }
}
