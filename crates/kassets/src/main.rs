use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!(
            "{}",
            version_line(
                option_env!("KASSETS_VERSION"),
                option_env!("KASSETS_CHANNEL"),
                option_env!("KASSETS_COMMIT"),
            )
        );
        return ExitCode::SUCCESS;
    }
    eprintln!("usage: kassets --version");
    ExitCode::from(2)
}

/// CI passes the three at build time. An empty one counts as absent: a workflow sets a variable
/// to nothing rather than leave it out.
fn version_line(version: Option<&str>, channel: Option<&str>, commit: Option<&str>) -> String {
    let set = |value: &&str| !value.is_empty();
    let version = version.filter(set).unwrap_or(env!("CARGO_PKG_VERSION"));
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
    use super::version_line;

    #[test]
    fn a_ci_build_says_its_version_channel_and_commit() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            version_line(Some("0.1.0-beta.7"), Some("beta"), Some(commit)),
            "kassets 0.1.0-beta.7 (beta, 0123456789ab)"
        );
    }

    #[test]
    fn a_build_that_is_not_from_ci_says_local() {
        let line = format!("kassets {} (local)", env!("CARGO_PKG_VERSION"));
        assert_eq!(version_line(None, None, None), line);
        assert_eq!(version_line(Some(""), Some(""), Some("")), line);
    }
}
