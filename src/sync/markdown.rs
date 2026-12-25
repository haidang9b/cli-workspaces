//! The shared part of a CLI's instructions file: the lines between our two
//! markers. Everything else in the file is the user's and stays byte for byte.

use std::ops::Range;

const BEGIN: &str = "<!-- cliws:begin -->";
const END: &str = "<!-- cliws:end -->";
const BOM: &str = "\u{feff}";

/// `file` with `instructions` as its shared part.
pub(super) fn put(file: &str, instructions: &str) -> Result<String, &'static str> {
    let eol = eol_of(file).or(eol_of(instructions)).unwrap_or("\n");
    let lines: Vec<&str> = [BEGIN]
        .into_iter()
        .chain(instructions.trim_end().lines())
        .chain([END])
        .collect();
    let part = lines.join(eol);
    if let Some(at) = shared_part(file)? {
        // Other line endings alone are no reason to write.
        let same = file[at.clone()].lines().eq(lines);
        let part = if same { &file[at.clone()] } else { &part };
        return Ok([&file[..at.start], part, &file[at.end..]].concat());
    }
    // Above the user's own text, so what is only for this CLI has the last word.
    let (bom, own) = match file.strip_prefix(BOM) {
        Some(own) => (BOM, own),
        None => ("", file),
    };
    let gap = if own.is_empty() { "" } else { eol };
    Ok([bom, &part, eol, gap, own].concat())
}

/// `file` without its shared part, and without the empty line [`put`] adds.
pub(super) fn take_out(file: &str) -> Result<String, &'static str> {
    let Some(at) = shared_part(file)? else {
        return Ok(file.to_owned());
    };
    let line_end = |text: &str| match text.strip_prefix("\r\n") {
        Some(_) => 2,
        None => usize::from(text.starts_with('\n')),
    };
    let blank = [' ', '\t'];
    let before = file[..at.start].trim_end_matches(blank);
    let after = file[at.end..].trim_start_matches(blank);
    let mut after = &after[line_end(after)..];
    // Only at the top: elsewhere the empty line is the user's.
    if ["", BOM].contains(&before) {
        after = &after[line_end(after)..];
    }
    Ok([before, after].concat())
}

/// The first line of `text` that is one of the markers, counted from 1.
pub(super) fn marker_line(text: &str) -> Option<usize> {
    let is_marker = |line: &str| [BEGIN, END].contains(&bare(line));
    text.lines().position(is_marker).map(|at| at + 1)
}

/// The lines of the shared part of `file`, with its markers.
pub(super) fn shared_lines(file: &str) -> Result<Vec<&str>, &'static str> {
    let part = shared_part(file)?.map_or("", |at| &file[at]);
    Ok(part.lines().collect())
}

/// Where the shared part is, from marker to marker, without the end of its
/// last line. A marker counts only when it is alone on its line.
fn shared_part(file: &str) -> Result<Option<Range<usize>>, &'static str> {
    let mut begins = Vec::new();
    let mut ends = Vec::new();
    let mut at = 0;
    for line in file.split_inclusive('\n') {
        let text = bare(line);
        let start = at + line.find(text).unwrap_or(0);
        if text == BEGIN {
            begins.push(start);
        } else if text == END {
            ends.push(start + text.len());
        }
        at += line.len();
    }
    match (&begins[..], &ends[..]) {
        ([], []) => Ok(None),
        ([begin], [end]) if begin < end => Ok(Some(*begin..*end)),
        _ => Err(
            "it needs one line `<!-- cliws:begin -->` with one line `<!-- cliws:end -->` \
                  below it, and has something else",
        ),
    }
}

fn bare(line: &str) -> &str {
    line.trim_start_matches(BOM).trim()
}

/// How the first line of `text` ends.
fn eol_of(text: &str) -> Option<&'static str> {
    let line = &text[..=text.find('\n')?];
    Some(if line.ends_with("\r\n") { "\r\n" } else { "\n" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_shared_part_goes_above_the_users_own_text() {
        for (file, expected) in [
            // A new file.
            ("", "<!-- cliws:begin -->\nBe brief.\n<!-- cliws:end -->\n"),
            (
                "# Mine\n\nUse tabs.",
                "<!-- cliws:begin -->\nBe brief.\n<!-- cliws:end -->\n\n# Mine\n\nUse tabs.",
            ),
            (
                "# Mine\r\nUse tabs.\r\n",
                "<!-- cliws:begin -->\r\nBe brief.\r\n<!-- cliws:end -->\r\n\r\n# Mine\r\nUse tabs.\r\n",
            ),
            (
                "\u{feff}# Mine\n",
                "\u{feff}<!-- cliws:begin -->\nBe brief.\n<!-- cliws:end -->\n\n# Mine\n",
            ),
        ] {
            assert_eq!(put(file, "Be brief.\n").as_deref(), Ok(expected));
        }
    }
    #[test]
    fn a_shared_part_that_is_there_changes_where_it_is() {
        let before =
            "# Mine\n\n<!-- cliws:begin -->\nOld.\nOlder.\n<!-- cliws:end -->\nAfter\r\n\tit  ";
        let after = "# Mine\n\n<!-- cliws:begin -->\nBe brief.\n\nUse tabs.\n<!-- cliws:end -->\nAfter\r\n\tit  ";
        assert_eq!(
            put(before, "Be brief.\r\n\r\nUse tabs.").as_deref(),
            Ok(after)
        );
        assert_eq!(
            put(after, "Be brief.\n\nUse tabs.\n\n").as_deref(),
            Ok(after)
        );

        // After a byte order mark, with spaces around the markers.
        let spaced = "\u{feff}  <!-- cliws:begin --> \r\nOld.\r\n\t<!-- cliws:end -->  \r\nMine";
        assert_eq!(
            put(spaced, "New.").as_deref(),
            Ok("\u{feff}  <!-- cliws:begin -->\r\nNew.\r\n<!-- cliws:end -->  \r\nMine")
        );

        // Only the line endings differ.
        let mixed = "Mine\n<!-- cliws:begin -->\r\nNew.\r\n<!-- cliws:end -->\r\n";
        assert_eq!(put(mixed, "New.").as_deref(), Ok(mixed));

        // The end marker is the last thing in the file.
        let open_end = "Mine\r\n<!-- cliws:begin -->\r\nOld.\r\n<!-- cliws:end -->";
        assert_eq!(
            put(open_end, "New.").as_deref(),
            Ok("Mine\r\n<!-- cliws:begin -->\r\nNew.\r\n<!-- cliws:end -->")
        );
    }

    #[test]
    fn taking_the_shared_part_out_leaves_the_file_as_it_was() {
        for file in [
            "",
            "# Mine",
            "# Mine\n\nUse tabs.\n",
            "\u{feff}# Mine\r\n",
            "\n\n# Mine\n",
        ] {
            let with = put(file, "Be brief.\n").unwrap();
            assert_ne!(with, file);
            assert_eq!(take_out(&with).as_deref(), Ok(file));
            assert_eq!(take_out(file).as_deref(), Ok(file));
        }
        // Moved by the user: what is around it stays.
        for (file, expected) in [
            (
                "Before\n<!-- cliws:begin -->\nX\n<!-- cliws:end -->\nAfter\n",
                "Before\nAfter\n",
            ),
            (
                "Before\n\n<!-- cliws:begin -->\nX\n<!-- cliws:end -->",
                "Before\n\n",
            ),
            (
                "- One\n<!-- cliws:begin -->\nX\n<!-- cliws:end -->\n\nAfter\n",
                "- One\n\nAfter\n",
            ),
            (
                "\n<!-- cliws:begin -->\nX\n<!-- cliws:end -->\n\nAfter\n",
                "\n\nAfter\n",
            ),
        ] {
            assert_eq!(take_out(file).as_deref(), Ok(expected));
        }
        assert!(take_out("<!-- cliws:begin -->\nX\n").is_err());
    }

    #[test]
    fn a_marker_in_the_middle_of_a_line_is_the_users_own_text() {
        let file = "Lines from `<!-- cliws:begin -->` to `<!-- cliws:end -->` are shared.\n";
        let after = put(file, "New.").unwrap();
        assert_eq!(
            after,
            format!("<!-- cliws:begin -->\nNew.\n<!-- cliws:end -->\n\n{file}")
        );
    }

    #[test]
    fn a_file_without_exactly_one_pair_of_markers_is_refused() {
        for file in [
            "<!-- cliws:begin -->\nOld.\n",
            "Old.\n<!-- cliws:end -->\n",
            "<!-- cliws:end -->\nOld.\n<!-- cliws:begin -->\n",
            "<!-- cliws:begin -->\n<!-- cliws:end -->\n<!-- cliws:begin -->\n<!-- cliws:end -->\n",
        ] {
            assert!(put(file, "New.").is_err(), "{file:?}");
        }
    }
}
