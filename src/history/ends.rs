//! The start and the end of a file. Saved sessions get as big as 170 MB, and
//! what tells them apart is in the first and last lines.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// How much is read at each end.
const END: u64 = 64 * 1024;

pub struct Ends {
    start: Vec<u8>,
    /// `None` when `start` is the whole file.
    end: Option<Vec<u8>>,
    /// The file's own date, in seconds since the Unix epoch.
    pub modified: u64,
}

impl Ends {
    /// Read-only, and without keeping the tool that owns the file from writing to it.
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let info = file.metadata()?;
        let len = info.len();
        let modified = info
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let mut start = Vec::new();
        if len <= 2 * END {
            file.take(2 * END).read_to_end(&mut start)?;
            return Ok(Self {
                start,
                end: None,
                modified,
            });
        }
        (&mut file).take(END).read_to_end(&mut start)?;
        // The cut is in the middle of a line, and maybe of a character.
        start.truncate(last_newline(&start));
        file.seek(SeekFrom::Start(len - END))?;
        let mut end = Vec::new();
        file.take(END).read_to_end(&mut end)?;
        let whole_lines = end.iter().position(|byte| *byte == b'\n');
        end.drain(..whole_lines.map_or(end.len(), |at| at + 1));
        Ok(Self {
            start,
            end: Some(end),
            modified,
        })
    }

    /// Whether nothing was left out.
    pub fn whole(&self) -> bool {
        self.end.is_none()
    }

    /// The lines at the start, the first one first.
    pub fn first_lines(&self) -> impl Iterator<Item = &[u8]> {
        self.start.split(is_newline)
    }

    /// The lines at the end, the last one first.
    pub fn last_lines(&self) -> impl Iterator<Item = &[u8]> {
        self.end.as_ref().unwrap_or(&self.start).rsplit(is_newline)
    }
}

fn is_newline(byte: &u8) -> bool {
    *byte == b'\n'
}

fn last_newline(bytes: &[u8]) -> usize {
    bytes.iter().rposition(is_newline).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first and the last lines of a file with `text` in it, and whether that's all.
    fn ends(text: &str) -> (Vec<String>, Vec<String>, bool) {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.jsonl");
        std::fs::write(&file, text).unwrap();
        let ends = Ends::read(&file).unwrap();
        let text = |line: &[u8]| String::from_utf8(line.to_vec()).unwrap();
        let (first, last) = (ends.first_lines().map(text), ends.last_lines().map(text));
        (first.collect(), last.collect(), ends.whole())
    }

    #[test]
    fn a_file_as_big_as_both_ends_is_read_whole() {
        let half = "é".repeat(END as usize / 2 - 1);
        let (first, last, whole) = ends(&format!("{half}\n\n{half}\n\n"));
        assert!(whole);
        assert_eq!(first, [&half, "", &half, "", ""]);
        assert_eq!(last, ["", "", &half, "", &half]);
    }

    #[test]
    fn lines_that_were_cut_are_left_out() {
        let long = "é".repeat(END as usize / 2);
        let (first, last, whole) = ends(&format!("a\nb\n{long}\n{long}\nc\nd"));
        assert!(!whole);
        assert_eq!(first, ["a", "b"]);
        assert_eq!(last, ["d", "c"]);
        // One line at an end that is longer than what is read of it.
        let (first, last, _) = ends(&format!("{long}{long}\n{long}{long}"));
        assert_eq!((first, last), (vec![String::new()], vec![String::new()]));
    }
}
