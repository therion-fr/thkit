# The publication of the outputs

The commands `therion-update` and `check-pr` compile projects and publish or check their outputs.
The specification is `docs/specs/spec-publication.md` (rules `P-nn`, in French). The user guide
is [`thkit therion-update` and `thkit check-pr`](../user/publish.md).

## The modules

| Module | Role | Rules |
|---|---|---|
| `thkit-visit::compile` | compiles a project in a clean copy, adds the `.3d` model, lists the files written | P-04 to P-09 |
| `thkit-visit::model` | reads the header of a `.3d` model: version, title, coordinate system | P-10c |
| `thkit-ngkarst::documents` | multipart deposit, reading of a folder, deletion of a document | P-13, P-15 |
| `thkit-cli::publish::outputs` | decides the fate of each output: type, log, limit, order, relief | P-10 to P-12 |
| `thkit-cli::publish::engine` | pass of `therion-update`: touched projects, deposit then deletion, commit published, log | P-01 to P-20, P-29 to P-31 |
| `thkit-cli::publish::check` | pass of `check-pr`: compilation, stale `.xvi`, warnings, report | P-21 to P-26 |
| `thkit-cli::publish::comment` | single comment, written again at each pass | P-16, P-25 |

The engine knows neither Therion nor the network. It receives three traits: `Forge` (the issue and
the comments), `Store` (ngkarst) and `Build` (the compilation). The tests of `engine` and of
`check` replace them with in-memory doubles, defined in `publish/testing.rs`.

```mermaid
flowchart LR
    engine["publish::engine<br>publish::check"]
    engine --> forgeTrait["trait Forge"]
    engine --> store["trait Store"]
    engine --> build["trait Build"]
    forgeTrait --> gitea["thkit_forge::Gitea"]
    store --> client["thkit_ngkarst::Client"]
    build --> therion["TherionBuild<br>thkit-visit::compile"]
    forgeTrait -. "tests" .-> doubles["publish/testing.rs<br>doubles in memory"]
    store -. "tests" .-> doubles
    build -. "tests" .-> doubles
```

## Points to keep

- The column `Last run` of the tracking issue belongs to `link-update` (rule L-23):
  `therion-update` never writes it. It only moves the last commit published, through
  `tracking::sync_with`. It gives it all the rows of the table with their state, the rows of the
  projects that are gone from Git included: `merge` marks `absent` each row that the list does not
  hold, and this work belongs to `link-update`.
- `outputs::plan` is a pure function: it receives the number of warnings. `inspect` reads the log
  and the model, then calls `plan`. The engine and `check` go through `inspect`.
- The deposited log (`Deposit::journal`) does not count in the deposits: a pass that deposits only
  the log fails with `nothing to deposit` (rule P-13).
- Therion writes the coordinate system of the model in lower case (`epsg:32631`). ngkarst accepts
  both cases (`packages/shared/src/relief.ts` of CDS74/ngkarst): `has_relief_cs` does too. The
  tests `the_model_*` of `thkit-visit/tests/therion.rs` check it with Therion.
- The log and the comment share the line of a project: `Outcome::success` writes it once. A detail
  that goes only to the log goes through `Outcome::details` (rule P-31).
- The deposit comes before the deletion (rule P-13). Never change the order: a folder never stays
  empty after a failure.
- A write on ngkarst is not done again after a transport error. The code 429 is an exception:
  ngkarst refuses the call before it acts.
- `Compiled` erases the copy when the value is dropped. Keep the value while you read the outputs:
  `Built::_guard` does it.
- Two compilations of one project give `.xvi` files identical to the byte (verified with Therion
  6.4.1 on the sample `basics`). The `.3d` and the PDF files change: never compare them.

## Local trials

The task `cargo xtask compile-check` compiles all the projects of a repository, with the local
image, and lists those that do not compile. It needs neither the forge nor ngkarst. The chapter
[Local integration tests](integration.md) gives the procedure against a preview of ngkarst.
