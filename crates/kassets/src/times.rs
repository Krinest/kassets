//! What a command says of its time with `KASSETS_TIMES`: a line for each piece of work, in the order it was
//! done, then the whole. Milliseconds come first, so that the lines sort.

use std::cmp::Reverse;
use std::env;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use kassets_core::times::{self, Spent};

use crate::output::shown;

/// How many kinds of work the last line says.
const LARGEST: usize = 5;

/// The time that no piece of work took: when it is large, something is not noted.
const REST: &str = "the rest";

/// Notes the work of the command, when the variable asks for it: gives when it began.
pub fn start() -> Option<Instant> {
    env::var_os("KASSETS_TIMES")?;
    times::start();
    Some(Instant::now())
}

/// Writes on the error output where the time went since `began`.
pub fn say(began: Instant) {
    let whole = began.elapsed();
    let (spent, on_threads) = times::taken();
    eprint!("{}", said(&spent, whole, on_threads));
}

fn said(spent: &[Spent], whole: Duration, on_threads: bool) -> String {
    let kinds = spent.iter().map(|it| it.kind.len());
    let width = kinds.chain([REST.len()]).max().unwrap_or_default();
    let mut text = String::new();
    let mut sums: Vec<(&str, Duration)> = Vec::new();
    let mut line = |took: Duration, kind: &'static str, what: String| {
        let line = format!("{} {kind:<width$}  {what}", ms(took));
        let _ = writeln!(text, "{}", line.trim_end());
        match sums.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, sum)) => *sum += took,
            None => sums.push((kind, took)),
        }
    };
    for it in spent {
        let what = match it.more.is_empty() {
            true => shown(&it.of),
            false => format!("{}: {}", shown(&it.of), shown(&it.more)),
        };
        line(it.took, it.kind, what);
    }
    let noted: Duration = spent.iter().map(|it| it.took).sum();
    line(whole.saturating_sub(noted), REST, String::new());
    // Stable: of two equal sums, the one done first comes first.
    sums.sort_by_key(|(_, took)| Reverse(*took));
    let largest = sums.iter().take(LARGEST);
    let largest = largest.map(|(kind, took)| format!("{kind} {:.1}", millis(*took)));
    let largest = largest.collect::<Vec<_>>().join(", ");
    let threads = match on_threads {
        true => {
            "; some work went on several threads at once: the kinds add up to more than the whole"
        }
        false => "",
    };
    let _ = writeln!(
        text,
        "{} in all; the largest: {largest}{threads}",
        ms(whole)
    );
    text
}

fn millis(took: Duration) -> f64 {
    took.as_secs_f64() * 1000.0
}

fn ms(took: Duration) -> String {
    format!("{:>10.1} ms", millis(took))
}
