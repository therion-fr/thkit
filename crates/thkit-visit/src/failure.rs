//! The text of a failed Therion run: the first error that MetaPost or TeX wrote, then the end of
//! the log (`docs/specs/spec-publication.md`, rule P-09).
//!
//! Therion ends with `metapost exit code -- 512` when MetaPost finds an error. That line says
//! nothing of the cause: the cause is a block that starts with `! ` earlier in the log. These
//! functions are pure: they read a log and give text.

/// The last lines of the log that follow the block of the first error.
const TAIL_LINES: usize = 20;
/// The most lines of the block of the first error.
const BLOCK_LINES: usize = 10;
/// The most characters of a line of the block.
const LINE_CHARS: usize = 200;

/// The errors that MetaPost or TeX wrote in a log: lines that start with `! `.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaPostErrors {
    /// The program that wrote the first error: `MetaPost`, or `TeX` when the log says that it
    /// is in the section of `pdfTeX`.
    pub program: &'static str,
    /// How many errors the log holds.
    pub count: usize,
    /// The first error: its line `! …` and the lines of context that follow, up to the first
    /// empty line, `BLOCK_LINES` lines at most, each of `LINE_CHARS` characters at most.
    pub first: Vec<String>,
}

impl MetaPostErrors {
    /// The line that introduces the first block: `6 MetaPost errors, the first one:`.
    #[must_use]
    pub fn header(&self) -> String {
        let plural = if self.count == 1 { "" } else { "s" };
        format!(
            "{} {} error{plural}, the first one:",
            self.count, self.program
        )
    }

    /// The line `! …` of the first error, without the context.
    #[must_use]
    pub fn first_line(&self) -> &str {
        self.first.first().map_or("", String::as_str)
    }
}

fn cut(line: &str) -> String {
    line.chars().take(LINE_CHARS).collect()
}

/// The block that follows `start`: up to the first empty line, `BLOCK_LINES` lines at most.
fn block(lines: &[&str], start: usize) -> Vec<String> {
    lines[start..]
        .iter()
        .take(BLOCK_LINES)
        .take_while(|line| !line.trim().is_empty())
        .map(|line| cut(line))
        .collect()
}

/// The fields of a header that [`MetaPostErrors::header`] wrote: `6 MetaPost errors, the first
/// one:`.
fn parse_header(line: &str) -> Option<(usize, &'static str)> {
    let rest = line
        .strip_suffix(" errors, the first one:")
        .or_else(|| line.strip_suffix(" error, the first one:"))?;
    let (count, program) = rest.split_once(' ')?;
    let program = match program {
        "MetaPost" => "MetaPost",
        "TeX" => "TeX",
        _ => return None,
    };
    Some((count.parse().ok()?, program))
}

/// The errors of a log, or `None` if no line starts with `! `.
///
/// The log is the `therion.log` of the run, which holds the log of MetaPost and of pdfTeX in
/// sections, or the console of Therion, which has no section. The text of [`failure_log`] is a
/// log too: its header gives the count, which the lines that follow it no longer show.
#[must_use]
pub fn metapost_errors(log: &str) -> Option<MetaPostErrors> {
    let lines: Vec<&str> = log.lines().collect();
    if let Some((index, (count, program))) = lines
        .iter()
        .enumerate()
        .find_map(|(index, line)| parse_header(line).map(|found| (index, found)))
    {
        return Some(MetaPostErrors {
            program,
            count,
            first: block(&lines, index + 1),
        });
    }
    let mut section = "";
    let mut first_at = None;
    let mut program = "MetaPost";
    let mut count = 0;
    for (index, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("####") && lower.contains(" log file ") {
            section = if lower.contains("end of") {
                ""
            } else if lower.contains("metapost") {
                "metapost"
            } else {
                "tex"
            };
        }
        if line.starts_with("! ") {
            count += 1;
            if first_at.is_none() {
                first_at = Some(index);
                if section == "tex" {
                    program = "TeX";
                }
            }
        }
    }
    let start = first_at?;
    Some(MetaPostErrors {
        program,
        count,
        first: block(&lines, start),
    })
}

/// The text of a failed run: the first error of MetaPost or TeX if the log holds one, then the
/// last 20 lines of the log.
#[must_use]
pub fn failure_log(log: &str) -> String {
    let lines: Vec<&str> = log.lines().collect();
    let tail = lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n");
    match metapost_errors(log) {
        Some(errors) => format!("{}\n{}\n\n{tail}", errors.header(), errors.first.join("\n")),
        None => tail,
    }
}

/// The one line that tells what failed: the line `! …` of the first error of MetaPost or TeX,
/// else the first line that names an error, else the last line. At most 200 characters.
#[must_use]
pub fn summary_line(text: &str) -> String {
    if let Some(errors) = metapost_errors(text) {
        return cut(errors.first_line());
    }
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines
        .iter()
        .find(|line| line.to_ascii_lowercase().contains("error"))
        .or_else(|| lines.last())
        .map_or_else(String::new, |line| cut(line))
}

#[cfg(test)]
mod tests {
    use super::{failure_log, metapost_errors, summary_line};
    use std::fmt::Write as _;

    /// What MetaPost writes for the plan of FLT12, in the section of `therion.log`.
    fn flt12() -> String {
        let block = ">> k\n\
            ! Unknown relation will be considered false.\n\
            <to be read again> \n\
                               :\n\
            <for((0.63,0.75,0,0))> ...)*vs;else:if.prevpos>=0:\n\
                                                              p:=(0,prevpos)--(hs,prevpo...\n\
            \n\
            s_altitudebar->...l:=i;prevpos:=k;fi;j:=j+1;endfor\n\
                                                              ;ii:=0;for.i=(TEXT4):ii:=i...\n\
            l.7014 ...n,(0.00000,0.75000,0.75000,0.00000))(\"\")\n\
                                                              ;\n";
        let mut log = String::from(
            "reading ... done\n#################### metapost log file ####################\n",
        );
        for _ in 0..6 {
            log.push_str(block);
            log.push('\n');
        }
        log.push_str(
            "(./mptextmp.mp) [16] )\n\
             #################### end of metapost log file ####################\n\
             \n\
             therion: error -- metapost exit code -- 512\n",
        );
        log
    }

    #[test]
    fn the_first_block_of_flt12_comes_before_the_end_of_the_log() {
        let text = failure_log(&flt12());
        // The head: the header and the block up to its first empty line, then the tail.
        let (head, tail) = text.split_once("\n\n").unwrap();
        let head: Vec<&str> = head.lines().collect();
        assert_eq!(head.len(), 6, "{head:?}");
        assert_eq!(head[0], "6 MetaPost errors, the first one:");
        assert_eq!(head[1], "! Unknown relation will be considered false.");
        assert!(head[2].starts_with("<to be read again>"), "{head:?}");
        assert!(head[5].contains("p:=(0,prevpos)"), "{head:?}");
        assert_eq!(tail.lines().count(), 20);
        assert!(
            tail.ends_with("therion: error -- metapost exit code -- 512"),
            "{tail}"
        );
    }

    #[test]
    fn the_summary_line_of_flt12_is_the_first_metapost_error() {
        assert_eq!(
            summary_line(&failure_log(&flt12())),
            "! Unknown relation will be considered false."
        );
    }

    #[test]
    fn the_count_and_the_program_come_from_the_log() {
        let errors = metapost_errors(&flt12()).unwrap();
        assert_eq!((errors.count, errors.program), (6, "MetaPost"));
        let tex = "#################### pdftex log file ####################\n\
                   ! Undefined control sequence.\n\
                   l.3 \\foo\n";
        let errors = metapost_errors(tex).unwrap();
        assert_eq!((errors.count, errors.program), (1, "TeX"));
        assert_eq!(errors.header(), "1 TeX error, the first one:");
    }

    #[test]
    fn the_text_of_a_failure_keeps_its_count_when_it_is_read_again() {
        let text = failure_log(&flt12());
        let again = metapost_errors(&text).unwrap();
        assert_eq!((again.count, again.program), (6, "MetaPost"));
        assert_eq!(again.first, metapost_errors(&flt12()).unwrap().first);
        // A line that looks like a header, but names another program, is no header.
        assert!(metapost_errors("3 Perl errors, the first one:\nx").is_none());
    }

    #[test]
    fn a_log_without_a_metapost_error_keeps_its_last_lines() {
        let log = (1..=30)
            .map(|number| format!("line {number}"))
            .collect::<Vec<_>>()
            .join("\n");
        let text = failure_log(&log);
        assert_eq!(text.lines().count(), 20);
        assert!(
            text.starts_with("line 11\n") && text.ends_with("line 30"),
            "{text}"
        );
        assert!(metapost_errors(&log).is_none());
    }

    #[test]
    fn an_empty_log_gives_an_empty_text() {
        assert_eq!(failure_log(""), "");
        assert_eq!(summary_line(""), "");
        assert!(metapost_errors("").is_none());
    }

    #[test]
    fn a_long_line_of_the_block_is_cut() {
        let log = format!("! {}\ncontext {}\n", "x".repeat(500), "y".repeat(500));
        let errors = metapost_errors(&log).unwrap();
        assert!(errors.first.iter().all(|line| line.chars().count() == 200));
        assert_eq!(summary_line(&log).chars().count(), 200);
    }

    #[test]
    fn the_block_has_ten_lines_at_most() {
        let log = format!("! error\n{}", "context\n".repeat(40));
        assert_eq!(metapost_errors(&log).unwrap().first.len(), 10);
    }

    #[test]
    fn noise_between_the_first_block_and_the_end_does_not_hide_the_block() {
        let mut log = String::from("! Missing symbol inserted.\nl.12 draw a\n\n");
        for number in 0..50 {
            let _ = writeln!(log, "noise {number}");
        }
        log.push_str("therion: error -- metapost exit code -- 512\n");
        let text = failure_log(&log);
        assert!(
            text.starts_with("1 MetaPost error, the first one:\n! Missing symbol"),
            "{text}"
        );
        assert!(
            !text.contains("noise 10\n"),
            "the tail has 20 lines only: {text}"
        );
        assert!(text.contains("noise 40"), "{text}");
        assert!(text.ends_with("metapost exit code -- 512"), "{text}");
    }
}
