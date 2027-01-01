mod against;
mod apart;
mod api;
mod asked;
mod categories;
mod clips;
mod desktop;
mod ending;
mod engine;
mod export;
mod giving;
mod inspect;
mod kept_motions;
mod kept_pieces;
mod limits;
mod looks;
mod named;
mod new;
mod output;
mod picture;
mod place;
mod planned;
mod references;
mod remove;
mod render;
mod resting;
mod script;
mod search;
mod size;
mod times;
mod tried;
mod tries;
mod trust;
mod unbroken;
mod update;
mod validate;
mod variants;
mod views;
mod wanted;
mod window;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use kassets_core::settings::Channel;

use crate::output::{Code, Failure};

/// Find, look at and vary 3D assets. Without a command, the window opens.
#[derive(Parser)]
#[command(name = "kassets")]
#[command(after_help = "\
Exit codes: 0 done, 1 the model has errors, or an export is out of date, 2 the command is wrong, 3 a file cannot be read or written,\n4 no picture can be drawn, or no window opened.")]
struct Cli {
    /// Write one JSON document on the standard output, and nothing else
    #[arg(long, global = true)]
    json: bool,
    /// Print the version
    #[arg(long)]
    version: bool,
    /// Open the window on this folder. Without it, on the list of the recent ones
    // Its own id: under the one of a global `--folder` of a command, clap would fill it with it.
    #[arg(id = "opened", value_name = "FOLDER")]
    folder: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Say the functions a script makes a model with: all of them in one page, or one
    Api(api::Options),
    /// Start a script that makes a model: one that runs, to change
    New(new::Options),
    /// Say what a model contains: size, parts, materials, textures, triangles, settings
    Inspect(inspect::Options),
    /// Say whether a model, or every model of a folder, can be used
    Validate {
        /// A model (FBX, GLB or glTF), a script, which is run with each setting at its limits, or a
        /// folder of models
        #[arg(value_name = "MODEL OR FOLDER")]
        path: PathBuf,
        /// With a model, the folder files may be read from [default: the folder of the model]
        #[arg(long)]
        folder: Option<PathBuf>,
        /// With a folder, run its scripts this time, whether its project is trusted or not
        #[arg(long)]
        trust: bool,
    },
    /// Find the models of a folder by their name and their folders, whatever the accents and case
    Search {
        /// What to find: each word, in any order
        #[arg(required = true)]
        words: Vec<String>,
        /// The folder to search [default: the current one]
        #[arg(long)]
        folder: Option<PathBuf>,
    },
    /// List the categories of the models of a folder, or change them
    Categories(categories::Options),
    /// List the sizes that are corrected, or correct the one of a model whose file says a wrong unit
    Size(size::Options),
    /// List the limits of the project, or set one: what its models may be, which `validate` judges
    Limits(limits::Options),
    /// List the views of the project, or keep, rename and delete one: where any model is seen from
    Views(views::Options),
    /// List the looks of the project, or rename and delete one: what a part looks like, to be put on others
    Looks(looks::Options),
    /// List the variants of the models of the project, or rename, duplicate, delete and give them, or keep or
    /// reset what is tried on a model
    #[command(visible_alias = "variant")]
    Variants(variants::Options),
    /// List the reference pictures of a model, each with where the model is looked at from, or change
    /// them
    References(references::Options),
    /// Move, turn, add, repeat or take away pieces of an assembly, or keep the settings of one, in the
    /// text of its places given by hand
    Place(place::Options),
    /// Make a picture of a model, without a window
    Render(Box<render::Options>),
    /// Write the model of a script in a GLB, and say which exports of a project are out of date
    Export(Box<export::Options>),
    /// Say what an engine gets of a model or of a variant: always, on demand or never
    Engine(wanted::Options),
    /// Let the scripts of a project run from now on, or no more
    Trust(trust::Options),
    /// Install the latest version of the channel in use (needs `curl`)
    Update {
        /// Change the channel, and keep it: stable, beta or next
        #[arg(long, value_parser = channel)]
        channel: Option<Channel>,
        /// Only say what would be installed
        #[arg(long)]
        check: bool,
        /// Go to that version, an older one too
        #[arg(long = "version", value_name = "X", conflicts_with = "channel")]
        to: Option<String>,
        /// Go to an older version without asking
        #[arg(long)]
        yes: bool,
        /// Only write the entry of this program in the menu of the desktop, as what installs it asks
        // An option, not a command: an older version would open a folder of that name.
        #[arg(long, hide = true, conflicts_with_all = ["channel", "check", "to", "yes"])]
        desktop_entry: bool,
    },
    /// Take Kassets away from this machine, once what goes and what stays is said
    Remove(remove::Options),
}

fn channel(name: &str) -> Result<Channel, &'static str> {
    Channel::parse(name).ok_or("a channel is stable, beta or next")
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(error) => return refused(&error, &args).into(),
    };
    if cli.version {
        return output::print(&format!("{}\n", own_version()), Code::Done).into();
    }
    let timed = match &cli.command {
        Some(
            Command::Inspect(_)
            | Command::Validate { .. }
            | Command::Render(_)
            | Command::Export(_),
        ) if cli.folder.is_none() => times::start(),
        _ => None,
    };
    let done = match cli.command {
        Some(_) if cli.folder.is_some() => {
            Err(Failure::usage("a folder to open goes without a command"))
        }
        Some(Command::Api(options)) => api::run(&options, cli.json),
        Some(Command::New(options)) => new::run(&options, cli.json),
        Some(Command::Inspect(options)) => inspect::run(&options, cli.json),
        Some(Command::Validate {
            path,
            folder,
            trust,
        }) => validate::run(&path, folder.as_deref(), trust, cli.json),
        Some(Command::Search { words, folder }) => search::run(&words, folder.as_deref(), cli.json),
        Some(Command::Categories(options)) => categories::run(&options, cli.json),
        Some(Command::Size(options)) => size::run(&options, cli.json),
        Some(Command::Limits(options)) => limits::run(&options, cli.json),
        Some(Command::Views(options)) => views::run(&options, cli.json),
        Some(Command::Looks(options)) => looks::run(&options, cli.json),
        Some(Command::Variants(options)) => variants::run(&options, cli.json),
        Some(Command::References(options)) => references::run(&options, cli.json),
        Some(Command::Place(options)) => place::run(&options, cli.json),
        Some(Command::Render(options)) => render::run(&options, cli.json),
        Some(Command::Export(options)) => export::run(&options, cli.json),
        Some(Command::Engine(options)) => wanted::run(&options, cli.json),
        Some(Command::Trust(options)) => trust::run(&options, cli.json),
        Some(Command::Update {
            desktop_entry: true,
            ..
        }) => desktop::run(),
        Some(Command::Update {
            channel,
            check,
            to,
            yes,
            ..
        }) => update::run(
            &update::Options {
                channel,
                check,
                to,
                yes,
            },
            cli.json,
        ),
        Some(Command::Remove(options)) => remove::run(&options, cli.json),
        None if cli.json => Err(Failure::usage("`--json` goes with a command")),
        None => window::run(cli.folder.as_deref()),
    };
    let code: ExitCode = match done {
        Ok(code) => code.into(),
        Err(failure) => failure.report(cli.json).into(),
    };
    // Last: what the command said of its models comes before.
    if let Some(began) = timed {
        times::say(began);
    }
    code
}

/// What clap does not accept, or the help it was asked for.
fn refused(error: &clap::Error, args: &[OsString]) -> Code {
    // The arguments were not understood: `--json` is looked for in them as they are.
    let mut before_the_end = args.iter().skip(1).take_while(|arg| *arg != "--");
    if error.use_stderr() && before_the_end.any(|arg| arg == "--json") {
        let message = error.render().to_string();
        let message = message.strip_prefix("error: ").unwrap_or(&message);
        return Failure::usage(message.trim_end()).report(true);
    }
    // A closed pipe is not an error.
    let _ = error.print();
    if error.use_stderr() {
        Code::Usage
    } else {
        Code::Done
    }
}

/// What `--version` says of this build.
fn own_version() -> String {
    version_line(
        option_env!("KASSETS_VERSION"),
        option_env!("KASSETS_CHANNEL"),
        option_env!("KASSETS_COMMIT"),
    )
}

/// The version of this build, as `--version` says it and as what it writes does.
fn version() -> &'static str {
    version_or_local(option_env!("KASSETS_VERSION"))
}

fn version_or_local(version: Option<&str>) -> &str {
    let version = version.filter(|it| !it.is_empty());
    version.unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// CI passes the three at build time. An empty one counts as absent: a workflow sets a variable
/// to nothing rather than leave it out.
fn version_line(version: Option<&str>, channel: Option<&str>, commit: Option<&str>) -> String {
    let set = |value: &&str| !value.is_empty();
    let version = version_or_local(version);
    match (channel.filter(set), commit.filter(set)) {
        (Some(channel), Some(commit)) => {
            let commit = commit.get(..12).unwrap_or(commit);
            format!("kassets {version} ({channel}, {commit})")
        }
        _ => format!("kassets {version} (local)"),
    }
}

#[cfg(test)]
mod tests {
    use super::{version_line, version_or_local};

    #[test]
    fn a_ci_build_says_its_version_channel_and_commit() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            version_line(Some("0.1.0-beta.7"), Some("beta"), Some(commit)),
            "kassets 0.1.0-beta.7 (beta, 0123456789ab)"
        );
    }

    #[test]
    fn what_a_published_kassets_writes_says_its_version() {
        assert_eq!(version_or_local(Some("1.8.0")), "1.8.0");
        assert_eq!(version_or_local(None), env!("CARGO_PKG_VERSION"));
        assert_eq!(version_or_local(Some("")), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_build_that_is_not_from_ci_says_local() {
        let line = format!("kassets {} (local)", env!("CARGO_PKG_VERSION"));
        assert_eq!(version_line(None, None, None), line);
        assert_eq!(version_line(Some(""), Some(""), Some("")), line);
    }
}
