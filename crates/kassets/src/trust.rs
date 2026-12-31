//! `ka trust`: the projects whose scripts may run, and what a command does of those of a folder.

use std::env;
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::Folder;
use kassets_core::solids::grouped;
use kassets_core::trust::{Answer, Question, Trust, TrustError, Trusted};
use serde::Serialize;

use crate::named::typed;
use crate::output::{self, Code, Failure, shown};

#[derive(Args)]
pub struct Options {
    /// A folder of the project [default: the current one]
    folder: Option<PathBuf>,
    /// Take the project back from the list. Its folder may be gone
    #[arg(long)]
    remove: bool,
}

#[derive(Serialize)]
struct Report {
    /// `trusted`, `removed` or `unchanged`.
    action: &'static str,
    /// The roots of the projects that this is about, whole paths.
    projects: Vec<String>,
    /// The list of the user.
    file: String,
}

/// From the environment. None without a home: nothing can be trusted.
fn list() -> Option<Trust> {
    Trust::of(
        env::var_os("XDG_STATE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    )
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let trust = list().ok_or_else(|| Failure::usage(NO_LIST))?;
    let folder = options.folder.as_deref().unwrap_or(Path::new("."));
    let (action, projects) = if options.remove {
        let gone = trust.remove(folder);
        let gone = gone.map_err(|error| refused(folder, &error))?;
        let action = if gone.is_empty() {
            "unchanged"
        } else {
            "removed"
        };
        (action, gone)
    } else {
        let opened = Folder::open(folder);
        let opened = opened.map_err(|error| Failure::unreadable(folder, error.to_string()))?;
        match trust.ask(&opened) {
            Answer::Trusted(trusted) => ("unchanged", vec![trusted.root().to_owned()]),
            Answer::Not(question) => {
                let trusted = trust.trust(&question);
                let trusted = trusted.map_err(|error| refused(question.root(), &error))?;
                if let Some(why) = question.why() {
                    // What it held is asked again.
                    let what = format!("{why}. It is set aside, and a new one is started");
                    output::message_line("warning", None, None, &what);
                }
                ("trusted", vec![trusted.root().to_owned()])
            }
        }
    };
    let projects: Vec<String> = projects.iter().map(|it| it.display().to_string()).collect();
    if json {
        let file = trust.file().display().to_string();
        let report = Report {
            action,
            projects,
            file,
        };
        return Ok(output::print_document(&report, Code::Done));
    }
    let of = shown(&projects.join(", "));
    let line = match (action, options.remove) {
        ("trusted", _) => {
            format!("trusted: {of}. Its scripts run when a command or the window asks\n")
        }
        ("removed", _) => format!("not trusted any more: {of}\n"),
        (_, true) => "nothing to take back: this project was not trusted\n".to_owned(),
        (_, false) => format!("trusted already: {of}\n"),
    };
    Ok(output::print(&line, Code::Done))
}

const NO_LIST: &str = "there is no HOME: no list of the trusted projects can be kept";

fn refused(root: &Path, error: &TrustError) -> Failure {
    let code = match error {
        // Another folder is to be given.
        TrustError::TooWide
        | TrustError::Shared
        | TrustError::NotUtf8
        | TrustError::ListInProject => Code::Usage,
        _ => Code::Unreadable,
    };
    Failure::of_kind(code, "not_trusted", Some(root), error.to_string())
}

/// Why the scripts of a folder are not run.
pub struct NotTrusted {
    pub root: PathBuf,
    /// Beyond that nobody was asked.
    pub why: Option<String>,
    /// Whether `ka trust` would do something.
    can_be: bool,
}

/// The project of a folder when its scripts may run: it is in the list of the user, or `--trust` is
/// given for this time.
pub fn of_folder(folder: &Folder, for_this_run: bool) -> Result<Trusted, NotTrusted> {
    let not = |why: String| NotTrusted {
        root: kassets_core::project::root_of(folder).to_owned(),
        why: Some(why),
        can_be: false,
    };
    if for_this_run {
        return Trusted::for_this_run(folder).map_err(|error| not(error.to_string()));
    }
    match list().ok_or_else(|| not(NO_LIST.to_owned()))?.ask(folder) {
        Answer::Trusted(trusted) => Ok(trusted),
        Answer::Not(question) => Err(NotTrusted::of(&question)),
    }
}

impl NotTrusted {
    fn of(question: &Question) -> Self {
        Self {
            root: question.root().to_owned(),
            why: question.why().map(ToString::to_string),
            can_be: matches!(question.why(), None | Some(TrustError::Damaged(_))),
        }
    }

    /// What is said when a script is written there. None when `ka trust` would change nothing.
    pub fn line_for_a_new_script(&self) -> Option<String> {
        let root = self.root.display().to_string();
        self.can_be.then(|| {
            format!(
                "the project {root} is not trusted: a command on a folder does not run it until \
                 `ka trust {}`",
                typed(&root)
            )
        })
    }

    /// What is said of so many scripts, and what can be done.
    pub fn words(&self, scripts: usize) -> String {
        let (scripts, them) = match scripts {
            1 => ("1 script".to_owned(), "it"),
            count => (format!("{} scripts", grouped(count as u64)), "them"),
        };
        let root = self.root.display().to_string();
        let mut words = format!("{scripts}, as the project {root} is not trusted");
        if let Some(why) = &self.why {
            words.push_str(&format!(" ({why})"));
        }
        words.push_str(". ");
        if self.can_be {
            words.push_str(&format!("`ka trust {}` trusts it, ", typed(&root)));
        }
        words.push_str(&format!("`--trust` runs {them} this time"));
        words
    }
}
