//! `ka inspect`: what a model contains.

use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use kassets_core::changes::{Changes, Known, Places};
use kassets_core::facts::{
    self, Facts, MaterialFacts, Memory, PartFacts, SourceFacts, TextureFacts,
};
use kassets_core::folder::FolderError;
use kassets_core::project;
use kassets_core::scripts::is_script;
use kassets_core::sizes::Correction;
use kassets_core::solids::{Detail, grouped};
use kassets_core::{Finding, Folder, Limits, Reading, read_model};
use kassets_render::memory;
use kassets_script::{Chosen, Sleeping};
use serde::{Serialize, Serializer};

use crate::asked::{Asked, Making};
use crate::export;
use crate::named::Named;
use crate::output::{self, Code, Failure, bytes, length, shown};
use crate::script::{self, Row, Script, SettingFacts};
use crate::variants::{self, Entry, Unread};

#[derive(Args)]
pub struct Options {
    /// The model: FBX, GLB or glTF, or the script that makes it, which is run
    model: PathBuf,
    /// The folder files may be read from, when the textures are not beside the model
    /// [default: the folder of the model]
    #[arg(long)]
    folder: Option<PathBuf>,
    #[command(flatten)]
    making: Making,
    /// With a variant of the model, by its name or by its file
    #[arg(long, value_name = "NAME OR FILE", allow_hyphen_values = true)]
    variant: Option<String>,
}

#[derive(Serialize)]
struct Inspection {
    /// From the opened folder.
    model: String,
    /// What corrected its size.
    correction: Option<Correction>,
    /// Those of a script, with the values it was run with. None for a file.
    #[serde(serialize_with = "as_facts")]
    settings: Option<Vec<Chosen>>,
    /// `fine` or `light`. None for a file.
    detail: Option<&'static str>,
    /// The one that was asked for.
    variant: Option<Named>,
    #[serde(flatten)]
    facts: Facts,
    /// On a graphics card.
    memory_bytes: Memory,
    /// By name.
    variants: Vec<Entry>,
    unread_variants: Vec<Unread>,
}

fn as_facts<S: Serializer>(all: &Option<Vec<Chosen>>, serializer: S) -> Result<S::Ok, S::Error> {
    let all = all.as_ref();
    let facts = all.map(|all| all.iter().map(SettingFacts::from).collect::<Vec<_>>());
    facts.serialize(serializer)
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    let model = &options.model;
    let inspection = inspect(&Asked {
        model,
        folder: options.folder.as_deref(),
        making: &options.making,
        variant: options.variant.as_deref(),
        trial: false,
    })?;
    let findings = &inspection.facts.findings;
    let code = if findings.iter().any(|finding| finding.kind.is_error()) {
        Code::ModelErrors
    } else {
        Code::Done
    };
    let file = model.to_string_lossy();
    for unread in &inspection.unread_variants {
        let message = &unread.message;
        output::message_line("warning", Some(&unread.file), Some("variant"), message);
    }
    if !json {
        return Ok(output::print(&text(&inspection), code));
    }
    for finding in findings {
        let message = counted(finding);
        output::message_line("warning", Some(&file), Some(&finding.place), &message);
    }
    Ok(output::print_document(&inspection, code))
}

fn inspect(asked: &Asked) -> Result<Inspection, Failure> {
    let model = asked.model;
    let script = is_script(model).then(|| Script::named(model, asked.folder));
    let script = script.transpose()?;
    let opened = match &script {
        Some(script) => asked.open_script(script)?,
        None => asked.open(&Limits::default())?,
    };
    // Those of the model before its changes: what a variant hides is not gone.
    let places = Places::of(&opened.reading.model);
    let is_changed = opened.variant.is_some();
    let seen = is_changed.then(|| export::seen(asked, &opened, &places));
    let seen = seen.transpose()?;
    let (mut reading, mut made_of) = (opened.reading, opened.made_of);
    if let Some(seen) = seen {
        export::say(model, &[], &seen.lost);
        reading.model = seen.model;
        made_of = made_of.left(&seen.parts);
    }
    let facts = match &script {
        Some(script) => {
            // Those of the model as the script gives it: a variant that hides a part moves the others.
            let lines = opened.lines.as_ref().filter(|_| !is_changed);
            script.facts_of(&reading, &made_of, lines)?
        }
        None => Facts::of(model, &reading, &opened.folder)?,
    };
    let mut sleeping = Sleeping::default();
    let known = |changes: &Changes| match &script {
        Some(script) => script.known(&mut sleeping, &places, changes),
        None => Known::default(),
    };
    let of_model = variants::of_model(&opened.folder, &opened.real, &places, known);
    Ok(Inspection {
        model: facts::relative(&opened.folder, &opened.real),
        correction: opened.correction,
        settings: script.is_some().then_some(opened.settings),
        detail: script.is_some().then(|| match asked.making.detail() {
            Detail::Fine => "fine",
            Detail::Light => "light",
        }),
        variant: opened.variant.map(Named::from),
        facts,
        memory_bytes: memory(&opened.folder, &reading.model, &Limits::default()),
        variants: of_model.variants,
        unread_variants: of_model.unread,
    })
}

/// Reads one model in the size the project says, and what corrected it. `real` is its real path.
pub(crate) fn read(
    folder: &Folder,
    model: &Path,
    real: &Path,
    limits: &Limits,
) -> Result<(Reading, Option<Correction>), Failure> {
    let reading = read_model(folder, model, limits)?;
    Ok(reading.corrected(project::size_of(folder, real)))
}

/// What the command says.
#[cfg(test)]
pub(crate) fn said(model: &Path) -> String {
    let asked = Asked {
        model,
        folder: None,
        making: &Making::default(),
        variant: None,
        trial: false,
    };
    text(&inspect(&asked).unwrap())
}

/// The folder to open for a model, and the real path of the model in it.
pub(crate) fn open(
    model: &Path,
    folder: Option<&Path>,
) -> Result<(Folder, std::path::PathBuf), Failure> {
    let unreadable = |file: &Path, error: FolderError| Failure::unreadable(file, error.to_string());
    let real = fs::canonicalize(model).map_err(|e| unreadable(model, e.into()))?;
    // The folder of a file always exists: only the root of the disk has none.
    let root = folder.or_else(|| real.parent()).unwrap_or(&real);
    let opened = Folder::open(root).map_err(|e| unreadable(root, e.into()))?;
    let folder = match folder {
        Some(_) => opened.known_as_project(),
        None => opened,
    };
    match folder.locate(&real) {
        Ok(real) => Ok((folder, real)),
        Err(FolderError::Outside) => Err(Failure::usage_of(
            model,
            "the model is not in the folder given by --folder",
        )),
        Err(error) => Err(unreadable(model, error)),
    }
}

pub(crate) fn counted(finding: &Finding) -> String {
    match finding.count {
        1 => finding.what.clone(),
        count => format!("{} (in {count} places)", finding.what),
    }
}

/// Those that are drawn, then those that are held: one number when nothing is shared.
pub(crate) fn triangles(facts: &Facts) -> String {
    let drawn = grouped(facts.triangles as u64);
    let meshes = match facts.meshes {
        1 => "1 mesh".to_owned(),
        count => format!("{} meshes", grouped(count as u64)),
    };
    if facts.unique_triangles == facts.triangles {
        return format!("{drawn}, in {meshes}");
    }
    let unique = grouped(facts.unique_triangles as u64);
    format!("{drawn} drawn, {unique} unique, in {meshes}")
}

/// The text form. No colour: it reads the same in a terminal and in a file.
fn text(inspection: &Inspection) -> String {
    let facts = &inspection.facts;
    let mut lines = vec![shown(&inspection.model)];
    if let Some(Named { name, file }) = &inspection.variant {
        lines.push(format!("variant    {} ({})", shown(name), shown(file)));
    }
    if inspection.detail == Some("light") {
        lines.push("detail     light".to_owned());
    }
    let size = match facts.size_m {
        Some(size) => format!(
            "{} × {} × {} (width × depth × height)",
            length(size.width),
            length(size.depth),
            length(size.height)
        ),
        None => "nothing is shown".into(),
    };
    lines.push(format!("size       {size}"));
    if let Some(Correction { factor, place }) = &inspection.correction {
        let by = shown(place);
        lines.push(format!(
            "corrected  × {factor}, by {by} in {}",
            project::FILE
        ));
    }
    lines.push(format!("triangles  {}", triangles(facts)));
    let memory = &inspection.memory_bytes;
    lines.push(format!(
        "memory     {} on the card: shapes {}, textures {}",
        bytes(memory.shapes + memory.textures),
        bytes(memory.shapes),
        bytes(memory.textures)
    ));

    // What is wrong comes before the lists, which may be long.
    if !facts.findings.is_empty() {
        let rows = facts.findings.iter().map(|finding| {
            let place = match finding.place.as_str() {
                "" => String::new(),
                place => format!("{}: ", shown(place)),
            };
            format!("  {place}{}", shown(&counted(finding)))
        });
        let mut rows: Vec<_> = rows.collect();
        let more = cut(&mut rows);
        section(&mut lines, "warnings", facts.findings.len(), rows);
        lines.extend(more);
    }

    if let Some(settings) = &inspection.settings {
        settings_of(&mut lines, settings);
    }
    made_of(&mut lines, facts.sources.as_deref().unwrap_or_default());
    section(&mut lines, "parts", facts.parts.len(), tree(&facts.parts));
    // Every material of an FBX is double sided: it is only worth a word when some are not.
    let materials = &facts.materials;
    let sides_differ = materials
        .iter()
        .any(|m| m.double_sided != materials[0].double_sided);
    let rows = materials.iter().map(|m| material(m, sides_differ));
    let mut rows: Vec<_> = rows.collect();
    let more = cut(&mut rows);
    section(&mut lines, "materials", materials.len(), table(rows));
    lines.extend(more);
    textures(&mut lines, &facts.textures);
    variants_of(&mut lines, &inspection.variants);
    lines.push(String::new());
    lines.join("\n")
}

/// Each setting under the title of its group.
fn settings_of(lines: &mut Vec<String>, settings: &[Chosen]) {
    let count = settings.len();
    let mut settings = settings.iter().collect::<Vec<_>>();
    let more = cut(&mut settings);
    let mut titles = Vec::new();
    let mut cells = Vec::new();
    for row in script::rows(&settings) {
        match row {
            Row::Group(title) => titles.push((cells.len(), title)),
            Row::Setting(row) => cells.push(row),
        }
    }
    let mut titles = titles.into_iter().peekable();
    let mut rows = Vec::new();
    for (at, row) in table(cells).into_iter().enumerate() {
        if let Some((_, title)) = titles.next_if(|(before, _)| *before == at) {
            rows.push(format!("  {title}"));
        }
        rows.push(row);
    }
    section(lines, "settings", count, rows);
    lines.extend(more);
}

/// What a script is made of. Nothing when it is of itself alone.
fn made_of(lines: &mut Vec<String>, sources: &[SourceFacts]) {
    if sources.len() < 2 {
        return;
    }
    let titles = ["source", "times", "asked by", "settings"];
    let mut rows = vec![titles.map(str::to_owned).to_vec()];
    rows.extend(sources.iter().take(MOST_ROWS).map(|source| {
        let by = source.by.map(|by| shown(&sources[by].name()));
        let settings = source.settings.iter();
        let settings = settings.map(|(name, value)| format!("{name} = {}", script::typed(value)));
        let settings = settings.collect::<Vec<_>>().join(", ");
        vec![
            shown(&source.name()),
            source.occurrences.to_string(),
            by.unwrap_or_default(),
            shown(&settings),
        ]
    }));
    section(lines, "made of", sources.len(), table(rows));
    lines.extend(left_out(sources.len()));
}

/// Each variant, and under it the parts it lost. Nothing for a model without any.
fn variants_of(lines: &mut Vec<String>, variants: &[Entry]) {
    if variants.is_empty() {
        return;
    }
    let mut rows = variants::lines(variants);
    let more = cut(&mut rows);
    lines.push(String::new());
    lines.push(format!("variants ({})", variants.len()));
    for (row, variant) in table(rows).into_iter().zip(variants) {
        lines.push(row);
        let gone = variant.lost.iter().take(MOST_ROWS);
        lines.extend(gone.map(|gone| format!("    {}", variants::line(gone))));
        let left = variant.lost.len().saturating_sub(MOST_ROWS);
        if left > 0 {
            lines.push(format!("    … {left} more, all listed with --json"));
        }
    }
    lines.extend(more);
}

/// The most rows of a list: beyond, only their number is said.
const MOST_ROWS: usize = 40;

/// Cuts a list that is too long, and gives the line that says how much of it is left out.
fn cut<T>(rows: &mut Vec<T>) -> Option<String> {
    let more = left_out(rows.len());
    rows.truncate(MOST_ROWS);
    more
}

/// The line that says how much of a list of so many rows is left out.
fn left_out(count: usize) -> Option<String> {
    let left = count.saturating_sub(MOST_ROWS);
    (left > 0).then(|| format!("  … {left} more, all listed with --json"))
}

fn section(lines: &mut Vec<String>, title: &str, count: usize, rows: Vec<String>) {
    lines.push(String::new());
    lines.push(format!("{title} ({count})"));
    lines.extend(rows);
}

/// Indented rows, their columns aligned.
pub(crate) fn table(rows: Vec<Vec<String>>) -> Vec<String> {
    // A very long name does not push every other line away.
    const WIDEST: usize = 48;
    let mut widths: Vec<usize> = Vec::new();
    for row in &rows {
        widths.resize(widths.len().max(row.len()), 0);
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count().min(WIDEST));
        }
    }
    let line = |row: Vec<String>| {
        let mut line = String::new();
        for (cell, &width) in row.iter().zip(&widths) {
            line.push_str(&format!("  {cell:<width$}"));
        }
        line.trim_end().to_owned()
    };
    rows.into_iter().map(line).collect()
}

/// The parts, each one under its parent.
fn tree(parts: &[PartFacts]) -> Vec<String> {
    // Deeper than this, the indentation stops growing.
    const DEEPEST: usize = 16;
    let index: std::collections::HashMap<&str, usize> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| (part.path.as_str(), index))
        .collect();
    let mut children = vec![Vec::new(); parts.len()];
    let mut next = Vec::new();
    for (at, part) in parts.iter().enumerate().rev() {
        match part.parent.as_deref().and_then(|path| index.get(path)) {
            Some(&parent) => children[parent].push(at),
            None => next.push((at, 0)),
        }
    }
    let some_have_the_same = parts.iter().any(|part| part.same_corners != Some(0));
    // Without recursion: a file may nest its parts very deep.
    let mut rows = Vec::with_capacity(parts.len());
    while let Some((at, depth)) = next.pop() {
        let part = &parts[at];
        // The last step of the path tells apart those of the same name.
        let step = part.path.rsplit('/').next().unwrap_or_default();
        let step = step
            .replace("~2", "#")
            .replace("~1", "/")
            .replace("~0", "~");
        let materials: Vec<_> = part.materials.iter().map(|key| shown(key)).collect();
        let mut row = vec![
            format!("{}{}", "  ".repeat(depth.min(DEEPEST)), shown(&step)),
            part.triangles.to_string(),
            materials.join(", "),
        ];
        if some_have_the_same {
            let same = match part.same_corners {
                Some(0) => String::new(),
                Some(count) => count.to_string(),
                None => "not counted".to_owned(),
            };
            row.insert(2, same);
        }
        rows.push(row);
        next.extend(children[at].iter().map(|&child| (child, depth + 1)));
    }
    if rows.is_empty() {
        return Vec::new();
    }
    let more = cut(&mut rows);
    let mut titles = vec!["part", "triangles", "materials"];
    if some_have_the_same {
        titles.insert(2, "same corners");
    }
    rows.insert(0, titles.into_iter().map(str::to_owned).collect());
    let mut lines = table(rows);
    lines.extend(more);
    lines
}

fn material(material: &MaterialFacts, sides_differ: bool) -> Vec<String> {
    let textures = material.textures;
    let roles = [
        ("colour", textures.base_color),
        ("metallic", textures.metallic),
        ("roughness", textures.roughness),
        ("normal", textures.normal),
        ("occlusion", textures.occlusion),
        ("opacity", textures.opacity),
        ("emissive", textures.emissive),
    ];
    let mapped: Vec<_> = roles
        .iter()
        .filter_map(|(role, texture)| texture.map(|_| *role))
        .collect();
    let mut has = vec![match mapped.len() {
        0 => "no texture".to_owned(),
        _ => format!("textures: {}", mapped.join(", ")),
    }];
    // A value that a texture gives says nothing on its own.
    if textures.metallic.is_none() {
        has.push(format!("metallic {:.2}", material.metallic));
    }
    if textures.roughness.is_none() {
        has.push(format!("roughness {:.2}", material.roughness));
    }
    if material.transparency != "opaque" {
        has.push(material.transparency.to_owned());
    }
    if material.transmission > 0.0 {
        has.push(format!("transmission {:.2}", material.transmission));
    }
    if material.emissive != [0.0; 3] {
        has.push("emits light".to_owned());
    }
    if sides_differ && material.double_sided {
        has.push("double sided".to_owned());
    }
    vec![shown(&material.key), has.join("; ")]
}

/// The missing ones first, then the files by their path, then those the model holds, which have
/// no path: they go by their name.
fn textures(lines: &mut Vec<String>, textures: &[TextureFacts]) {
    let of = |source| textures.iter().filter(move |t| t.source == source);
    let missing = of("missing").count();
    lines.push(String::new());
    lines.push(format!(
        "textures: {} found, {missing} missing",
        textures.len() - missing
    ));

    let lost = of("missing").map(|texture| {
        let named = match &texture.named {
            Some(named) => shown(named),
            None => format!("{} (no file is named)", shown(&texture.name)),
        };
        vec![format!("! missing: {named}")]
    });
    let files = of("file").map(|texture| {
        let path = shown(texture.path.as_deref().unwrap_or_default());
        // Where the model says is what is expected: only the other ways are said.
        match texture.found {
            Some(way @ ("name" | "role")) => vec![path, format!("(found by {way})")],
            _ => vec![path],
        }
    });
    let mut rows: Vec<_> = lost.chain(files).collect();
    let listed = rows.len();
    rows.extend(of("embedded").map(|texture| vec![format!("  {}", shown(&texture.name))]));

    let more = cut(&mut rows);
    let embedded = rows.split_off(listed.min(rows.len()));
    lines.extend(table(rows));
    if !embedded.is_empty() {
        lines.push("  in the model".into());
        lines.extend(table(embedded));
    }
    lines.extend(more);
}
