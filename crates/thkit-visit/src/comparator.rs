//! The comparator: Therion compiles a project before and after a batch, and the outputs are
//! compared (rules V-21 to V-24 of `docs/specs/spec-visiteurs.md`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use thkit_parser::paths::normalize;

use crate::corpus::Corpus;
use crate::edit::{Plan, quote, resolves_under};
use crate::relocate::relative_path;
use crate::rename::rename_in_path;

/// The configuration that wraps the `thconfig` (rule V-21).
pub const ENVELOPE: &str = "thkit-compare.thconfig";
/// The export of the centreline that the envelope adds.
pub const DATABASE: &str = "thkit-compare.csv";

/// How to run Therion (rule V-22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Therion {
    /// A program on this machine.
    Program(PathBuf),
    /// The `therion` of a Docker image, run by `docker`: the image of the repository carries the
    /// version that the parser follows.
    Docker {
        /// The image, for example `thkit:local`.
        image: String,
    },
}

impl Therion {
    /// The version that `therion --version` prints, for example `6.4.1`; `None` if the program
    /// does not run or prints no version. `work` is an existing folder: Therion writes a
    /// `therion.log` in the folder where it runs.
    #[must_use]
    pub fn version(&self, work: &Path) -> Option<String> {
        let arguments = &["--version"];
        let command = match self {
            Self::Program(program) => program_command(program, work, arguments),
            Self::Docker { image } => {
                docker_command(image, work, Path::new(""), owner(work), arguments).ok()?
            }
        };
        let run = run_limited(command, &work.join("thkit-version.out")).ok()?;
        if !run.success {
            return None;
        }
        run.console
            .lines()
            .find_map(|line| line.strip_prefix("therion ")?.split_whitespace().next())
            .map(str::to_owned)
    }
}

/// Error of the comparator.
#[derive(Debug, thiserror::Error)]
pub enum CompareError {
    /// A copy or a file cannot be written or read.
    #[error("{action}: {source}")]
    Io {
        /// What failed.
        action: String,
        /// The error of the file system.
        source: std::io::Error,
    },
    /// The `thconfig` is not in the corpus.
    #[error("{0} is not under the root of the corpus")]
    Outside(String),
    /// A link of the repository leads out of it: Therion could write through it in a copy.
    #[error("the link {0} leads out of the repository: no comparison")]
    Link(String),
    /// An output of the project lies outside the repository: Therion would write it there.
    #[error("the output {0} lies outside the repository: no comparison")]
    Output(String),
    /// No project of the corpus has this `thconfig`.
    #[error("{0} is not the thconfig of a project of the repository")]
    NoProject(String),
    /// The project does not read any file that the batch changes.
    #[error("{0} reads none of the files that the change touches: no comparison")]
    NotCovered(String),
    /// The project names a file by an absolute path into the repository: in a copy, Therion
    /// would read or write the file of the repository, not the file of the copy.
    #[error("{0} names a file of the repository by an absolute path: no comparison")]
    Absolute(String),
    /// The Docker image is not a name of an image.
    #[error("the Docker image `{0}` is not a name of an image")]
    Image(String),
    /// The project gives no shot: equal centrelines would prove nothing.
    #[error("{0} gives no shot: no comparison")]
    NoShot(String),
    /// Therion ends without error but exports no model: it warns that the data are not
    /// georeferenced (no `cs`, no `fix`), so there is no position to export.
    #[error("the project is not georeferenced: Therion cannot export a position")]
    NotGeoreferenced,
    /// A file that the compilation reads is a Git LFS pointer, and `git lfs` cannot give the
    /// file (rule P-34).
    #[error(
        "{file} is a Git LFS pointer, not the file itself: {reason}. Install git-lfs, then run \
         `git lfs pull` in the repository"
    )]
    Lfs {
        /// The file, relative to the root of the repository.
        file: String,
        /// Why `git lfs` cannot give the file.
        reason: String,
    },
    /// A configuration or data file of Therion is a Git LFS pointer: its inclusions cannot be
    /// read (rule P-35).
    #[error(
        "{0} is a Git LFS pointer, not the file itself: a Therion file must stay in Git. Take it \
         out of Git LFS (`git lfs untrack`), or run `git lfs pull` in the repository"
    )]
    LfsSource(String),
    /// Therion fails.
    #[error("Therion fails on the {side} copy:\n{log}")]
    Therion {
        /// `before` or `after`.
        side: &'static str,
        /// The first error of MetaPost or TeX in its log, if any, and the end of the log.
        log: String,
    },
}

/// A survey renamed by the batch: the comparator renames it in the centreline before the batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurveyRename {
    /// The full name, outermost survey first.
    pub target: Vec<String>,
    /// The new name.
    pub new: String,
}

impl SurveyRename {
    /// The rename of the survey of full name `full` (`b.part.cave`) to `new`.
    #[must_use]
    pub fn new(full: &str, new: &str) -> Self {
        let mut target: Vec<String> = full.split('.').map(str::to_owned).collect();
        target.reverse();
        Self {
            target,
            new: new.to_owned(),
        }
    }
}

/// The verdict of a comparison (rule V-24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Same centreline, same outputs.
    Identical,
    /// Same centreline; some outputs change, for example the names in a model.
    SameCentreline,
    /// The centreline changes.
    Different,
}

impl Verdict {
    /// The word of the verdict.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Identical => "identical",
            Self::SameCentreline => "same centreline",
            Self::Different => "different",
        }
    }
}

/// The result of a comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// The verdict.
    pub verdict: Verdict,
    /// The number of shots before the batch.
    pub shots: usize,
    /// The shots that the batch removes.
    pub removed: Vec<String>,
    /// The shots that the batch adds.
    pub added: Vec<String>,
    /// The outputs: path relative to the root, CRC before, CRC after.
    pub outputs: Vec<(String, String, String)>,
}

impl Comparison {
    /// The report: the verdict, then each output and each shot that changes.
    #[must_use]
    pub fn report(&self) -> String {
        let mut out = format!("{}: {} shots\n", self.verdict.word(), self.shots);
        for (path, before, after) in &self.outputs {
            let mark = if before == after { "same" } else { "changed" };
            let _ = writeln!(out, "  {mark} {path} {before} {after}");
        }
        for shot in &self.removed {
            let _ = writeln!(out, "  - {shot}");
        }
        for shot in &self.added {
            let _ = writeln!(out, "  + {shot}");
        }
        out
    }
}

/// Compiles the project of `thconfig` before and after `plan`, in two copies of the root of the
/// corpus under `work`, and compares the centreline and the outputs (rules V-21 to V-24).
///
/// # Errors
///
/// A [`CompareError`] if a copy fails or if Therion fails on a side.
pub fn compare(
    corpus: &Corpus,
    thconfig: &Path,
    plan: &Plan,
    renames: &[SurveyRename],
    therion: &Therion,
    work: &Path,
) -> Result<Comparison, CompareError> {
    let relative = thconfig
        .strip_prefix(&corpus.root)
        .map_err(|_| CompareError::Outside(thconfig.display().to_string()))?
        .to_path_buf();
    check_project(corpus, thconfig, plan)?;
    let before = work.join("before");
    let after = work.join("after");
    for side in [&before, &after] {
        if side.exists() {
            std::fs::remove_dir_all(side).map_err(io(format!("remove {}", side.display())))?;
        }
        copy_tree(&corpus.root, side, (&corpus.root, side), work)?;
    }
    // The batch first: it checks that the files still hold the bytes that it read, pointers of Git
    // LFS included.
    plan.write_under(&after)
        .map_err(io(format!("write the batch in {}", after.display())))?;
    crate::lfs::resolve(corpus, thconfig, &[&before, &after], Some(plan))?;
    // Therion does not create the folders of its outputs: all of them are under the root.
    let outputs: Vec<PathBuf> = corpus
        .projects
        .iter()
        .filter(|project| project.thconfig == thconfig)
        .flat_map(|project| project.exports.iter())
        .filter_map(|export| export.output.strip_prefix(&corpus.root).ok())
        .map(Path::to_path_buf)
        .collect();
    for root in [&before, &after] {
        for output in &outputs {
            let output = normalize(&root.join(output));
            if let Some(folder) = output.parent()
                && folder.starts_with(root)
            {
                std::fs::create_dir_all(folder)
                    .map_err(io(format!("create {}", folder.display())))?;
            }
        }
    }
    let mut shots = Vec::new();
    let mut crcs = Vec::new();
    for (side, root) in [("before", &before), ("after", &after)] {
        run(therion, root, &relative, side)?;
        let folder = root.join(&relative).parent().map(Path::to_path_buf);
        let folder = folder.unwrap_or_else(|| root.clone());
        let csv = std::fs::read_to_string(folder.join(DATABASE))
            .map_err(io(format!("read the centreline of the {side} copy")))?;
        shots.push(centreline(&csv));
        let mut found = Vec::new();
        list_crcs(root, root, &mut found)?;
        crcs.push(found);
    }
    let mut earlier: Vec<String> = shots[0]
        .iter()
        .map(|shot| rename_shot(shot, renames))
        .collect();
    earlier.sort();
    let mut later = shots[1].clone();
    later.sort();
    let removed = missing(&earlier, &later);
    let added = missing(&later, &earlier);
    let mut outputs = Vec::new();
    for (path, before) in &crcs[0] {
        if path.ends_with(&format!("{DATABASE}.crc")) {
            continue;
        }
        let after = crcs[1]
            .iter()
            .find(|(other, _)| other == path)
            .map_or_else(String::new, |(_, crc)| crc.clone());
        outputs.push((path.clone(), before.clone(), after));
    }
    // An output that only the copy "after" holds changes the outputs too.
    for (path, after) in &crcs[1] {
        if !path.ends_with(&format!("{DATABASE}.crc"))
            && !crcs[0].iter().any(|(other, _)| other == path)
        {
            outputs.push((path.clone(), String::new(), after.clone()));
        }
    }
    if earlier.is_empty() && later.is_empty() {
        return Err(CompareError::NoShot(corpus.shown(thconfig)));
    }
    let verdict = if !removed.is_empty() || !added.is_empty() {
        Verdict::Different
    } else if outputs.iter().any(|(_, before, after)| before != after) {
        Verdict::SameCentreline
    } else {
        Verdict::Identical
    };
    Ok(Comparison {
        verdict,
        shots: earlier.len(),
        removed,
        added,
        outputs,
    })
}

pub(crate) fn io(action: String) -> impl FnOnce(std::io::Error) -> CompareError {
    move |source| CompareError::Io { action, source }
}

/// Writes the envelope of the comparison and runs Therion in the folder of the `thconfig`.
fn run(
    therion: &Therion,
    root: &Path,
    thconfig: &Path,
    side: &'static str,
) -> Result<(), CompareError> {
    let envelope = Envelope {
        file: ENVELOPE,
        export: format!("export database -fmt csv -o {DATABASE}\n"),
        product: DATABASE,
        arguments: &ARGUMENTS,
    };
    run_envelope(therion, root, thconfig, side, &envelope)
}

/// The command that runs a Therion program in `folder`. The project is not trusted: Therion does
/// not need the tokens of the CI.
fn program_command(program: &Path, folder: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(folder)
        .args(arguments)
        .env_remove("NGKARST_TOKEN")
        .env_remove("GITEA_TOKEN");
    command
}

/// A configuration that wraps a `thconfig`, and what Therion runs on it.
pub(crate) struct Envelope<'a> {
    /// Name of the file of the envelope, in the folder of the `thconfig`.
    pub(crate) file: &'a str,
    /// The lines after `input`: the exports.
    pub(crate) export: String,
    /// The file that the run must produce, in the folder of the `thconfig`.
    pub(crate) product: &'a str,
    /// The arguments of Therion.
    pub(crate) arguments: &'a [&'a str],
}

/// Writes the envelope and runs Therion in the folder of the `thconfig`.
pub(crate) fn run_envelope(
    therion: &Therion,
    root: &Path,
    thconfig: &Path,
    side: &'static str,
    envelope: &Envelope<'_>,
) -> Result<(), CompareError> {
    let folder = thconfig.parent().unwrap_or_else(|| Path::new(""));
    let name = thconfig
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let text = format!("input {}\n{}", quote(&name), envelope.export);
    let local = root.join(folder);
    // A product left in the repository must not stand for the one of this run.
    match std::fs::remove_file(local.join(envelope.product)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(CompareError::Io {
                action: format!("remove the old {} of the {side} copy", envelope.product),
                source: error,
            });
        }
        _ => {}
    }
    std::fs::write(local.join(envelope.file), text)
        .map_err(io(format!("write the envelope of the {side} copy")))?;
    let command = match therion {
        Therion::Program(program) => program_command(program, &local, envelope.arguments),
        Therion::Docker { image } => {
            docker_command(image, root, folder, owner(root), envelope.arguments)?
        }
    };
    let run = run_limited(command, &root.join(format!("thkit-run-{side}.out")))
        .map_err(io(format!("run Therion on the {side} copy")))?;
    if run.success && local.join(envelope.product).is_file() {
        return Ok(());
    }
    if run.timed_out {
        // The log of a run that was stopped says nothing of the cause (rule P-07).
        return Err(CompareError::Therion {
            side,
            log: format!(
                "error: Therion ran more than {} minutes and was stopped",
                RUN_LIMIT.as_secs() / 60
            ),
        });
    }
    // The console is the output of this run: the log file may be one that the repository keeps.
    if run.success && run.console.contains(NOT_GEOREFERENCED) {
        return Err(CompareError::NotGeoreferenced);
    }
    let console = run.console;
    let log = std::fs::read_to_string(local.join("therion.log")).unwrap_or(console);
    Err(CompareError::Therion {
        side,
        log: crate::failure::failure_log(&log),
    })
}

/// What Therion 6.4.1 writes when a model cannot be exported for lack of a coordinate system
/// (`therion: warning -- data not georeferenced -- unable to export KML file`). It exits with 0
/// and writes no file.
const NOT_GEOREFERENCED: &str = "data not georeferenced";

/// The longest run of Therion (rule P-07). The program is killed a little later than the limit
/// that `docker_command` gives to the container.
pub(crate) const RUN_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

/// How a limited run ended.
struct Run {
    success: bool,
    /// The run went over the limit: the program was killed, or `timeout` stopped Therion in the
    /// container (exit code 124).
    timed_out: bool,
    console: String,
}

/// Runs `command`, with its output in `console`, and waits for it at most [`RUN_LIMIT`] and a
/// grace time. The command runs in its own process group, and the whole group is killed at the
/// limit: Therion starts `cavern`, `mpost` and `pdftex`.
fn run_limited(mut command: Command, console: &Path) -> std::io::Result<Run> {
    let file = std::fs::File::create(console)?;
    command
        .stdin(std::process::Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn()?;
    let deadline = std::time::Instant::now() + RUN_LIMIT + std::time::Duration::from_secs(30);
    let (success, timed_out) = loop {
        if let Some(status) = child.try_wait()? {
            break (status.success(), status.code() == Some(124));
        }
        if std::time::Instant::now() >= deadline {
            kill_group(child.id());
            let _ = child.kill();
            let _ = child.wait();
            break (false, true);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let text = std::fs::read(console).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let _ = std::fs::remove_file(console);
    Ok(Run {
        success,
        timed_out,
        console: text.unwrap_or_default(),
    })
}

/// Kills the process group that `process_group(0)` made for the child: its pid is the group id.
#[cfg(unix)]
fn kill_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", "--"])
        .arg(format!("-{pid}"))
        .status();
}

#[cfg(not(unix))]
fn kill_group(_: u32) {}

/// The user and group that own `path`, for the container to write as them.
#[cfg(unix)]
fn owner(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = std::fs::metadata(path).ok()?;
    Some(format!("{}:{}", metadata.uid(), metadata.gid()))
}

#[cfg(not(unix))]
fn owner(_: &Path) -> Option<String> {
    None
}

/// The shots of the export `database`: one line each, without the header.
fn centreline(csv: &str) -> Vec<String> {
    csv.lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

/// A shot `from,to,…` with the renamed surveys renamed in its two stations.
fn rename_shot(shot: &str, renames: &[SurveyRename]) -> String {
    let mut fields: Vec<String> = shot.split(',').map(str::to_owned).collect();
    for field in fields.iter_mut().take(2) {
        for rename in renames {
            if let Some((station, path)) = field.split_once('@')
                && let Some(path) = rename_in_path(path, &[], &rename.target, &rename.new)
            {
                *field = format!("{station}@{path}");
            }
        }
    }
    fields.join(",")
}

/// The lines of `sorted` that `other` (sorted) does not hold, counted with their repeats.
fn missing(sorted: &[String], other: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0;
    for line in sorted {
        while index < other.len() && other[index] < *line {
            index += 1;
        }
        if index < other.len() && other[index] == *line {
            index += 1;
        } else {
            out.push(line.clone());
        }
    }
    out
}

/// The arguments of Therion: reproducible outputs, with their CRC, from the envelope.
const ARGUMENTS: [&str; 3] = ["--reproducible-output", "--generate-output-crc", ENVELOPE];

/// The `docker run` that runs the Therion of `image` in the copy `root`, from its folder
/// `folder`: the copy is mounted at `/w`, without network, as the owner of the copy.
fn docker_command(
    image: &str,
    root: &Path,
    folder: &Path,
    user: Option<String>,
    arguments: &[&str],
) -> Result<Command, CompareError> {
    // `timeout` inside the container stops Therion itself: killing the client of Docker would
    // leave the container running.
    let limit = RUN_LIMIT.as_secs().to_string();
    if image.starts_with('-') {
        return Err(CompareError::Image(image.to_owned()));
    }
    let mut command = Command::new("docker");
    // Therion needs no network.
    command.args(["run", "--rm", "--network", "none"]);
    if let Some(user) = user {
        command.args(["-u", &user]);
    }
    command
        .arg("-v")
        .arg(format!("{}:/w", root.display()))
        .arg("-w")
        .arg(Path::new("/w").join(folder))
        .arg(image)
        .args(["timeout", &limit, "therion"])
        .args(arguments);
    Ok(command)
}

/// Refuses a comparison that would prove nothing, or let Therion write out of the copies.
fn check_project(corpus: &Corpus, thconfig: &Path, plan: &Plan) -> Result<(), CompareError> {
    if !corpus
        .projects
        .iter()
        .any(|project| project.thconfig == thconfig)
    {
        return Err(CompareError::NoProject(corpus.shown(thconfig)));
    }
    let project = corpus
        .projects
        .iter()
        .filter(|project| project.thconfig == thconfig);
    let covered = project
        .clone()
        .flat_map(|project| project.files.iter())
        .any(|file| plan.files.iter().any(|planned| planned.from == file.path));
    if !covered {
        return Err(CompareError::NotCovered(corpus.shown(thconfig)));
    }
    if let Some(export) = project
        .flat_map(|project| project.exports.iter())
        .find(|export| !resolves_under(&corpus.root, &normalize(&export.output)))
    {
        return Err(CompareError::Output(export.output.display().to_string()));
    }
    check_absolute(corpus, thconfig)?;
    Ok(())
}

/// Refuses a project that names a file of the repository by an absolute path: an inclusion, or
/// the output of an export.
pub(crate) fn check_absolute(corpus: &Corpus, thconfig: &Path) -> Result<(), CompareError> {
    let projects: Vec<_> = corpus
        .projects
        .iter()
        .filter(|project| project.thconfig == thconfig)
        .collect();
    let in_project = |path: &Path| {
        projects
            .iter()
            .any(|project| project.files.iter().any(|file| file.path == path))
    };
    for link in &corpus.links {
        if in_project(&link.file)
            && Path::new(&link.name).is_absolute()
            && link.target.starts_with(&corpus.root)
        {
            return Err(CompareError::Absolute(corpus.shown(&link.file)));
        }
    }
    for project in &projects {
        for file in &project.files {
            if file.role != thkit_parser::FileRole::Config {
                continue;
            }
            let tree = corpus.tree(&file.path).map_err(|error| CompareError::Io {
                action: format!("read {}", corpus.shown(&file.path)),
                source: std::io::Error::other(error.to_string()),
            })?;
            for (_, command) in tree.commands() {
                let absolute = command.name == "export"
                    && command.args.windows(2).any(|pair| {
                        matches!(pair[0].text.as_str(), "-o" | "-output")
                            && Path::new(&pair[1].text).is_absolute()
                    });
                if absolute {
                    return Err(CompareError::Absolute(corpus.shown(&file.path)));
                }
            }
        }
    }
    Ok(())
}

/// Copies `from` to `to`; `roots` are the root of the repository and the root of the copy.
pub(crate) fn copy_tree(
    from: &Path,
    to: &Path,
    roots: (&Path, &Path),
    work: &Path,
) -> Result<(), CompareError> {
    std::fs::create_dir_all(to).map_err(io(format!("create {}", to.display())))?;
    let entries = std::fs::read_dir(from).map_err(io(format!("list {}", from.display())))?;
    for entry in entries {
        let entry = entry.map_err(io(format!("list {}", from.display())))?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        // `therion.ini` can name the programs that Therion runs: a project of a pull request
        // must not choose them.
        if name.to_string_lossy().eq_ignore_ascii_case("therion.ini") {
            continue;
        }
        let source = entry.path();
        // A work folder inside the repository is not copied into itself.
        if source == work {
            continue;
        }
        let target = to.join(&name);
        let kind = entry
            .file_type()
            .map_err(io(format!("read {}", source.display())))?;
        if kind.is_dir() {
            copy_tree(&source, &target, roots, work)?;
        } else if kind.is_symlink() {
            copy_link(&source, &target, roots)?;
        } else if kind.is_file() {
            std::fs::copy(&source, &target).map_err(io(format!("copy {}", source.display())))?;
        }
        // A special file (FIFO, socket, device) is not copied: reading it could block.
    }
    Ok(())
}

/// Copies a link. An absolute link into the repository becomes a relative link in the copy: a
/// write in the copy never reaches the repository. A link that leads out of the repository is
/// refused: Therion could write through it.
#[cfg(unix)]
fn copy_link(source: &Path, target: &Path, roots: (&Path, &Path)) -> Result<(), CompareError> {
    let mut link = std::fs::read_link(source).map_err(io(format!("read {}", source.display())))?;
    let folder = source.parent().unwrap_or(roots.0);
    // The written target, then the target once every link is resolved (a link through a link).
    let inside = normalize(&folder.join(&link)).starts_with(roots.0)
        && match (source.canonicalize(), roots.0.canonicalize()) {
            (Ok(resolved), Ok(root)) => resolved.starts_with(root),
            // A dangling link: its written target is inside.
            _ => true,
        };
    if !inside {
        return Err(CompareError::Link(source.display().to_string()));
    }
    // Relative, the link resolves the same way on the host and in a Docker container.
    if link.is_absolute()
        && let Ok(inside) = link.strip_prefix(roots.0)
    {
        let here = target.parent().unwrap_or(roots.1);
        let relative = relative_path(here, &roots.1.join(inside));
        link = PathBuf::from(if relative.is_empty() { "." } else { &relative });
    }
    std::os::unix::fs::symlink(link, target).map_err(io(format!("link {}", target.display())))
}

#[cfg(not(unix))]
fn copy_link(source: &Path, target: &Path, _roots: (&Path, &Path)) -> Result<(), CompareError> {
    std::fs::copy(source, target)
        .map(|_| ())
        .map_err(io(format!("copy {}", source.display())))
}

fn list_crcs(
    root: &Path,
    folder: &Path,
    out: &mut Vec<(String, String)>,
) -> Result<(), CompareError> {
    let entries = std::fs::read_dir(folder).map_err(io(format!("list {}", folder.display())))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() && !path.is_symlink() {
            list_crcs(root, &path, out)?;
        } else if path.extension().is_some_and(|extension| extension == "crc") {
            let crc =
                std::fs::read_to_string(&path).map_err(io(format!("read {}", path.display())))?;
            let relative = thkit_parser::paths::relative_to(&path, root);
            out.push((relative, crc.trim().to_owned()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        CompareError, SurveyRename, docker_command, missing, program_command, rename_shot,
    };

    #[test]
    fn the_copy_leaves_out_therion_ini_and_git() {
        use thkit_testkit::TempTree;

        let tree = TempTree::new(
            "copy-ini",
            &[
                ("a/thconfig", b"source c.th\n"),
                ("a/Therion.INI", b"mpost-path /bin/sh\n"),
                ("therion.ini", b"cavern-path /bin/sh\n"),
            ],
        );
        let copy = TempTree::new("copy-ini-target", &[]);
        let target = copy.root().join("c");
        super::copy_tree(tree.root(), &target, (tree.root(), &target), copy.root()).unwrap();
        assert!(target.join("a/thconfig").exists());
        assert!(!target.join("a/Therion.INI").exists());
        assert!(!target.join("therion.ini").exists());
    }

    #[cfg(unix)]
    #[test]
    fn reads_the_version_that_therion_prints() {
        use std::os::unix::fs::PermissionsExt as _;

        use thkit_testkit::TempTree;

        let tree = TempTree::new("version", &[]);
        let version = |name: &str, body: &str| {
            tree.write(name, format!("#!/bin/sh\n{body}\n").as_bytes());
            let script = tree.path(name);
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            super::Therion::Program(script).version(tree.root())
        };
        let printed = "echo 'therion 6.4.1 (2026-01-02)'; echo '  - using Proj 9.6.0'";
        assert_eq!(version("good", printed).as_deref(), Some("6.4.1"));
        assert_eq!(version("other", "echo hello"), None);
        assert_eq!(version("fails", "echo 'therion 6.4.1'; exit 1"), None);
        let absent = super::Therion::Program(tree.path("absent"));
        assert_eq!(absent.version(tree.root()), None);
    }

    #[test]
    fn therion_does_not_get_the_tokens_of_the_ci() {
        let command = program_command(Path::new("therion"), Path::new("/w"), &["x"]);
        let mut removed: Vec<_> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        removed.sort();
        assert_eq!(removed, ["GITEA_TOKEN", "NGKARST_TOKEN"]);
    }

    #[test]
    fn runs_docker_without_network_as_the_owner() {
        let command = docker_command(
            "thkit:local",
            Path::new("/tmp/w/after"),
            Path::new("cave"),
            Some("1000:1000".to_owned()),
            &super::ARGUMENTS,
        )
        .unwrap();
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(command.get_program(), "docker");
        assert_eq!(
            args,
            [
                "run",
                "--rm",
                "--network",
                "none",
                "-u",
                "1000:1000",
                "-v",
                "/tmp/w/after:/w",
                "-w",
                "/w/cave",
                "thkit:local",
                "timeout",
                "600",
                "therion",
                "--reproducible-output",
                "--generate-output-crc",
                "thkit-compare.thconfig",
            ]
        );
        assert!(matches!(
            docker_command("-v/:/x", Path::new("/w"), Path::new(""), None, &[]),
            Err(CompareError::Image(_))
        ));
    }

    #[test]
    fn renames_the_stations_of_a_shot() {
        let renames = [SurveyRename::new("rabbit", "lapin")];
        assert_eq!(
            rename_shot("0@rabbit,1@x.rabbit,6.40,180.00,-4.50", &renames),
            "0@lapin,1@x.lapin,6.40,180.00,-4.50"
        );
    }

    #[test]
    fn counts_the_repeated_lines() {
        let lines = |list: &[&str]| {
            list.iter()
                .map(|line| (*line).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            missing(&lines(&["a", "a", "b"]), &lines(&["a", "c"])),
            ["a", "b"]
        );
        assert_eq!(
            missing(&lines(&["a"]), &lines(&["a"])),
            Vec::<String>::new()
        );
    }
}
