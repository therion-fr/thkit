//! `cargo xtask reader-check <repository>`: local integration test of the project loading, outside
//! the CI. Nothing of the checked repository is kept in thkit.
//!
//! 1. The reader scans the repository: projects, fragments.
//! 2. Every file with a `source` command, backup copies aside, must belong to a project: else a
//!    `thconfig` is forgotten.
//! 3. Therion 6.4.1 reads each project in the Docker image, under `strace`. The files that it
//!    opens must be the files that the reader reaches.
//!
//! The container works on a tree of symbolic links to the repository (mounted read-only), in
//! which the configuration files lose their `export` lines: Therion then reads the data and
//! writes nothing.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use thkit_parser::paths::{normalize, relative_to};
use thkit_parser::{FileRole, Repository, declares_a_source, is_backup_name, scan_repository};

/// Image built for the check: the image of thkit, with `strace`.
const CHECK_IMAGE: &str = "thkit-reader-check:local";

/// Extensions of the files that Therion opens without reading them as Therion text: sketches,
/// pictures. They are left out of the comparison.
const IGNORED_EXTENSIONS: [&str; 12] = [
    "xvi", "png", "jpg", "jpeg", "gif", "pdf", "svg", "tif", "tiff", "bmp", "pnm", "ppm",
];

/// Extensions of program and document files: a line that starts with `source` there is not a
/// Therion command. They are left out of the search for forgotten configurations.
const NOT_THERION_EXTENSIONS: [&str; 14] = [
    "py", "md", "js", "ts", "html", "htm", "json", "toml", "yml", "yaml", "sh", "lock", "tex", "c",
];

/// Options of the task.
pub(crate) struct Options {
    pub(crate) repository: PathBuf,
    pub(crate) exclude: Vec<PathBuf>,
    pub(crate) image: String,
    pub(crate) jobs: usize,
}

impl Options {
    pub(crate) fn parse(args: &[&str]) -> Result<Self, String> {
        let mut repository = None;
        let mut exclude = Vec::new();
        let mut image = "thkit:local".to_owned();
        let mut jobs = std::thread::available_parallelism().map_or(2, usize::from);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .map(|value| (*value).to_owned())
                    .ok_or_else(|| format!("{arg} expects a value"))
            };
            match *arg {
                "--exclude" => exclude.push(PathBuf::from(value()?)),
                "--image" => image = value()?,
                "--jobs" => {
                    jobs = value()?
                        .parse()
                        .map_err(|error| format!("--jobs: {error}"))?;
                }
                _ if repository.is_none() && !arg.starts_with('-') => {
                    repository = Some(PathBuf::from(arg));
                }
                _ => return Err(format!("unexpected argument {arg}")),
            }
        }
        let repository = repository.ok_or("a repository is expected")?;
        let repository = std::path::absolute(&repository)
            .map_err(|error| format!("{}: {error}", repository.display()))?;
        Ok(Self {
            repository: normalize(&repository),
            exclude,
            image,
            jobs,
        })
    }
}

pub(crate) fn run(options: &Options) -> Result<String, String> {
    let repository = scan_repository(&options.repository, &options.exclude)
        .map_err(|error| error.to_string())?;
    let mut report = format!(
        "{}: {} projects, {} fragments\n",
        repository.root.display(),
        repository.projects.len(),
        repository.fragments.len()
    );
    let forgotten = forgotten_configurations(&repository, &options.exclude)?;
    let _ = writeln!(report, "forgotten thconfig: {}", forgotten.len());
    for file in &forgotten {
        let _ = writeln!(report, "  {}", relative_to(file, &repository.root));
    }
    let opened = run_therion(&repository, options)?;
    let comparison = compare(&repository, &opened);
    report.push_str(&comparison.report);
    if forgotten.is_empty() && comparison.differences == 0 {
        Ok(report)
    } else {
        Err(report)
    }
}

/// Files outside every project that hold a `source` command at the start of a line.
fn forgotten_configurations(
    repository: &Repository,
    exclude: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let known: BTreeSet<&Path> = repository
        .projects
        .iter()
        .flat_map(|project| {
            project
                .files
                .iter()
                .filter(|file| file.role == FileRole::Config)
                .map(|file| file.path.as_path())
        })
        .chain(repository.fragments.iter().map(PathBuf::as_path))
        .collect();
    let exclude: Vec<PathBuf> = exclude
        .iter()
        .map(|folder| normalize(&repository.root.join(folder)))
        .collect();
    let mut forgotten = Vec::new();
    let mut folders = vec![repository.root.clone()];
    while let Some(folder) = folders.pop() {
        let entries =
            std::fs::read_dir(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if entry.file_name() != ".git" && !exclude.contains(&path) {
                    folders.push(path);
                }
            } else if kind.is_file()
                && !known.contains(path.as_path())
                && !is_backup_name(&entry.file_name().to_string_lossy())
                && !path.extension().is_some_and(|extension| {
                    NOT_THERION_EXTENSIONS
                        .contains(&extension.to_string_lossy().to_ascii_lowercase().as_str())
                })
                && entry
                    .metadata()
                    .is_ok_and(|metadata| metadata.len() < 1 << 20)
                && declares_a_source(&path)
            {
                forgotten.push(path);
            }
        }
    }
    forgotten.sort();
    Ok(forgotten)
}

/// One run of Therion on a project.
struct TherionRun {
    thconfig: String,
    /// Exit code of Therion.
    code: i32,
    /// `true` if Therion read all the sources (`reading source files ... done`).
    read: bool,
    /// Files opened for reading, relative to the root.
    opened: BTreeSet<String>,
}

/// Runs Therion on each project under `strace`; gives, for each `thconfig`, the exit code of
/// Therion and the files it opened for reading, relative to the root.
fn run_therion(repository: &Repository, options: &Options) -> Result<Vec<TherionRun>, String> {
    let dockerfile = format!(
        "FROM {}\nRUN apt-get update && apt-get install -y --no-install-recommends strace \
         && rm -rf /var/lib/apt/lists/*\n",
        options.image
    );
    let status = Command::new("docker")
        .args(["build", "-q", "-t", CHECK_IMAGE, "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write as _;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(dockerfile.as_bytes())?;
            }
            child.wait()
        })
        .map_err(|error| format!("docker build: {error}"))?;
    if !status.success() {
        return Err(format!("docker build of {CHECK_IMAGE} failed"));
    }

    let work = std::env::temp_dir().join(format!("thkit-reader-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("results")).map_err(|error| error.to_string())?;
    let _guard = WorkFolder(work.clone());
    let root = &repository.root;
    let projects: Vec<String> = repository
        .projects
        .iter()
        .map(|project| relative_to(&project.thconfig, root))
        .collect();
    let configs: BTreeSet<String> = repository
        .projects
        .iter()
        .flat_map(|project| {
            project
                .files
                .iter()
                .filter(|file| file.role == FileRole::Config)
                .map(|file| relative_to(&file.path, root))
        })
        .filter(|path| !path.starts_with('/'))
        .collect();
    write_lines(&work.join("projects"), projects.iter())?;
    write_lines(&work.join("configs"), configs.iter())?;
    std::fs::write(work.join("project.sh"), PROJECT_SCRIPT).map_err(|error| error.to_string())?;
    std::fs::write(work.join("run.sh"), RUN_SCRIPT).map_err(|error| error.to_string())?;

    let status = Command::new("docker")
        .args(["run", "--rm", "-v"])
        .arg(format!("{}:/w:ro", root.display()))
        .arg("-v")
        .arg(format!("{}:/out", work.display()))
        .args([
            "-e",
            &format!("JOBS={}", options.jobs),
            CHECK_IMAGE,
            "sh",
            "/out/run.sh",
        ])
        .status()
        .map_err(|error| format!("docker run: {error}"))?;
    if !status.success() {
        return Err("the run of Therion in the container failed".to_owned());
    }

    let mut results = Vec::with_capacity(projects.len());
    for (index, thconfig) in projects.iter().enumerate() {
        let text = std::fs::read_to_string(work.join("results").join(index.to_string()))
            .map_err(|error| format!("result of {thconfig}: {error}"))?;
        let mut lines = text.lines();
        let mut head = lines.next().unwrap_or_default().split_whitespace();
        let code: i32 = head.next().and_then(|code| code.parse().ok()).unwrap_or(-1);
        let read = head.next() == Some("1");
        let folder = Path::new("/tmp/w")
            .join(thconfig)
            .parent()
            .map_or_else(PathBuf::new, Path::to_path_buf);
        // A file that Therion writes then reads (`fonttest.tex`) is not in the repository.
        let opened = lines
            .filter_map(|line| opened_for_reading(line, &folder))
            .filter(|file| root.join(file).is_file())
            .collect();
        results.push(TherionRun {
            thconfig: thconfig.clone(),
            code,
            read,
            opened,
        });
    }
    Ok(results)
}

/// Removes the work folder when it goes out of scope, on every path out of `run_therion`: the
/// folder holds paths of the checked repository.
struct WorkFolder(PathBuf);

impl Drop for WorkFolder {
    fn drop(&mut self) {
        // A folder that stays in the temporary directory is not an error of the task.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_lines<'a>(path: &Path, lines: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// The file of a successful `openat` for reading, relative to the root, if it is in the tree.
fn opened_for_reading(line: &str, folder: &Path) -> Option<String> {
    let start = line.find("openat(")?;
    let call = &line[start..];
    let (_, after) = call.split_once('"')?;
    let (path, flags) = split_quoted(after)?;
    if !flags.contains("O_RDONLY") || flags.contains("O_DIRECTORY") {
        return None;
    }
    let result = call.rsplit_once("= ")?.1;
    if !result.starts_with(|character: char| character.is_ascii_digit()) {
        return None;
    }
    let path = normalize(&folder.join(path));
    let relative = path.strip_prefix("/tmp/w").ok()?;
    let relative = relative_to(relative, Path::new(""));
    let extension = Path::new(&relative)
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    if relative.starts_with(".git/")
        || extension.is_some_and(|extension| IGNORED_EXTENSIONS.contains(&extension.as_str()))
    {
        return None;
    }
    Some(relative)
}

/// Splits `path", flags…` at the closing quote, and decodes the escapes of `strace` in the path
/// (`\"`, `\\`, octal bytes such as `\303\257`).
fn split_quoted(text: &str) -> Option<(String, &str)> {
    let bytes = text.as_bytes();
    let mut path = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                return Some((
                    String::from_utf8_lossy(&path).into_owned(),
                    &text[index + 1..],
                ));
            }
            b'\\' => {
                let digits: Vec<u8> = bytes[index + 1..]
                    .iter()
                    .take(3)
                    .take_while(|byte| (b'0'..=b'7').contains(byte))
                    .copied()
                    .collect();
                if digits.is_empty() {
                    let escaped = *bytes.get(index + 1)?;
                    path.push(match escaped {
                        b'n' => b'\n',
                        b't' => b'\t',
                        other => other,
                    });
                    index += 2;
                } else {
                    let value = digits
                        .iter()
                        .fold(0_u32, |value, digit| value * 8 + u32::from(digit - b'0'));
                    path.push(u8::try_from(value).ok()?);
                    index += 1 + digits.len();
                }
            }
            byte => {
                path.push(byte);
                index += 1;
            }
        }
    }
    None
}

struct Comparison {
    report: String,
    differences: usize,
}

fn compare(repository: &Repository, runs: &[TherionRun]) -> Comparison {
    let mut report = String::new();
    let mut same = 0;
    let mut differences = 0;
    let mut failed_as_expected = 0;
    let mut failed_after_reading = 0;
    let mut failed_unexpected = Vec::new();
    for (project, run) in repository.projects.iter().zip(runs) {
        let TherionRun {
            thconfig,
            code,
            read,
            opened: therion,
        } = run;
        let reader: BTreeSet<String> = project
            .files
            .iter()
            .map(|file| relative_to(&file.path, &repository.root))
            .collect();
        if *code != 0 && *read {
            // A data error after the reading of every source: the files compare in full.
            failed_after_reading += 1;
        }
        if *code != 0 && !*read {
            if project.missing.is_empty() && project.diagnostics.is_empty() {
                failed_unexpected.push(thconfig.clone());
            } else {
                failed_as_expected += 1;
            }
            // Therion stops at the first error: only the files it opened can be compared.
            if therion.is_subset(&reader) {
                continue;
            }
        } else if therion == &reader {
            same += 1;
            continue;
        }
        differences += 1;
        let _ = writeln!(
            report,
            "difference in {thconfig} (Therion exit code {code}):"
        );
        for file in therion.difference(&reader) {
            let _ = writeln!(report, "  only Therion: {file}");
        }
        if *code == 0 || *read {
            for file in reader.difference(therion) {
                let _ = writeln!(report, "  only reader: {file}");
            }
        }
    }
    let _ = writeln!(
        report,
        "same files as Therion: {same} (of which Therion failed on the data after reading: \
         {failed_after_reading}); differences: {differences}; Therion failed before the end of \
         the reading where the reader notes a problem: {failed_as_expected}, where it notes \
         nothing: {}",
        failed_unexpected.len()
    );
    for thconfig in &failed_unexpected {
        let _ = writeln!(report, "  Therion failed: {thconfig}");
    }
    let missing: usize = repository
        .projects
        .iter()
        .map(|project| project.missing.len())
        .sum();
    let _ = writeln!(report, "missing inclusions noted by the reader: {missing}");
    Comparison {
        report,
        differences,
    }
}

/// Runs in the container: builds the tree of links, removes the exports, runs every project.
const RUN_SCRIPT: &str = r#"set -eu
cp -rs /w /tmp/w
cd /tmp/w
# Removes each export command, with the lines that a trailing backslash joins to it.
while IFS= read -r config; do
  [ -L "$config" ] || continue
  awk '{
    if (skip) { skip = ($0 ~ /\\[[:space:]]*$/); next }
    if ($0 ~ /^[[:space:]]*export([[:space:]]|$)/) { skip = ($0 ~ /\\[[:space:]]*$/); next }
    print
  }' "$config" > "$config.thkit" && rm "$config" && mv "$config.thkit" "$config"
done < /out/configs
awk '{print NR-1 "\t" $0}' /out/projects | xargs -P "$JOBS" -d '\n' -n 1 sh /out/project.sh
"#;

/// Runs one project: `<index>\t<thconfig>`.
const PROJECT_SCRIPT: &str = r#"index=${1%%	*}
thconfig=${1#*	}
dir=$(dirname "/tmp/w/$thconfig")
name=$(basename "$thconfig")
trace=/tmp/trace.$index
cd "$dir"
timeout 600 strace -f -qq -s 4096 -e trace=openat -o "$trace" \
  therion -l "/tmp/log.$index" "$name" > "/tmp/out.$index" 2>&1
code=$?
read=0
grep -q 'reading source files ... done' "/tmp/out.$index" && read=1
{ echo "$code $read"; grep 'openat(' "$trace" || true; } > "/out/results/$index"
rm -f "$trace" "/tmp/log.$index" "/tmp/out.$index"
"#;

#[cfg(test)]
mod tests {
    use super::{WorkFolder, opened_for_reading};
    use std::path::Path;

    #[test]
    fn work_folder_is_removed_on_drop() {
        let folder =
            std::env::temp_dir().join(format!("thkit-work-folder-test-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("results")).unwrap();
        drop(WorkFolder(folder.clone()));
        assert!(!folder.exists());
    }

    #[test]
    fn keeps_successful_reads_in_the_tree() {
        let folder = Path::new("/tmp/w/z/c");
        assert_eq!(
            opened_for_reading(r#"12 openat(AT_FDCWD, "cave.th", O_RDONLY) = 3"#, folder)
                .as_deref(),
            Some("z/c/cave.th")
        );
        assert_eq!(
            opened_for_reading(
                r#"12 openat(AT_FDCWD, "../../lay.thconfig", O_RDONLY|O_CLOEXEC) = 4"#,
                folder
            )
            .as_deref(),
            Some("lay.thconfig")
        );
        assert_eq!(
            opened_for_reading(
                r#"1 openat(AT_FDCWD, "Ch\303\242teau \"x\".th", O_RDONLY) = 3"#,
                folder
            )
            .as_deref(),
            Some("z/c/Château \"x\".th")
        );
        for line in [
            r#"12 openat(AT_FDCWD, "gone.th", O_RDONLY) = -1 ENOENT (No such file or directory)"#,
            r#"12 openat(AT_FDCWD, "therion.log", O_WRONLY|O_CREAT|O_TRUNC, 0666) = 3"#,
            r#"12 openat(AT_FDCWD, "/usr/local/etc/therion.ini", O_RDONLY) = 3"#,
            r#"12 openat(AT_FDCWD, "sketch.XVI", O_RDONLY) = 3"#,
            r#"12 openat(AT_FDCWD, ".", O_RDONLY|O_DIRECTORY) = 3"#,
        ] {
            assert_eq!(opened_for_reading(line, folder), None, "{line}");
        }
    }
}
