//! `ka api`, through the real binary.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;
use tempfile::TempDir;

use common::{demo, document, run, text};

fn api(args: &[&str]) -> std::process::Output {
    let args: Vec<_> = ["api"].iter().chain(args).collect();
    run(TempDir::new().unwrap().path(), &args)
}

fn functions() -> Vec<Value> {
    let output = api(&["--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let document = document(&output);
    assert_eq!(document["error"], Value::Null);
    document["functions"].as_array().unwrap().clone()
}

/// Two scripts say what they find: a part for each function of `ka`, and an error for what a thing
/// does not have.
#[test]
fn api_says_every_function_that_exists() {
    let home = TempDir::new().unwrap();
    let functions = functions();
    let said = |on: &str| -> BTreeSet<String> {
        let own = functions.iter().filter(|it| match on {
            "ka" => it["on"].as_array().unwrap().is_empty(),
            on => it["on"].as_array().unwrap().iter().any(|it| it == on),
        });
        own.map(|it| it["name"].as_str().unwrap().to_owned())
            .collect()
    };

    let script = "return ka.model({ version = 1, make = function(s)
        local things = { ka.box(1, 1, 1) }
        for name in pairs(ka) do table.insert(things, ka.point(name)) end
        return ka.part('ka', things)
    end })";
    fs::write(home.path().join("all.kasset"), script).unwrap();
    let output = run(home.path(), &["inspect", "all.kasset", "--json"]);
    let parts = document(&output)["parts"].as_array().unwrap().clone();
    let found = parts.iter().filter(|it| !it["parent"].is_null());
    let found: BTreeSet<_> = found
        .map(|it| it["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(found, said("ka"));

    for (on, thing) in [
        ("shape", "ka.box(1, 1, 1)"),
        ("part", "ka.point('a')"),
        (
            "model",
            "ka.model({ version = 1, make = function(s) return ka.point('a') end })",
        ),
    ] {
        // A function of `ka` alone: a name that no function has would say `ka update` instead.
        let script = format!("local _ = {thing}.extruded\nreturn ka.model({{}})");
        fs::write(home.path().join("wrong.kasset"), script).unwrap();
        let error = text(&run(home.path(), &["inspect", "wrong.kasset"]).stderr);
        let names = error.split("there are ").nth(1);
        let names = names
            .unwrap_or_else(|| panic!("{error}"))
            .trim()
            .split(", ");
        let found: BTreeSet<_> = names.map(|it| it.trim_matches('"').to_owned()).collect();
        assert_eq!(found, said(on), "{on}");
    }

    let output = api(&[]);
    assert_eq!(output.status.code(), Some(0));
    let page = text(&output.stdout);
    // How it reads is for the eye to judge.
    println!("{page}");
    for function in &functions {
        let written = function["written"].as_str().unwrap();
        let lines = page
            .lines()
            .filter(|line| line.trim_start().starts_with(written));
        assert_eq!(lines.count(), 1, "{written}:\n{page}");
    }
}

#[test]
fn api_gives_one_function_with_an_example_that_runs() {
    for function in functions() {
        let called = function["called"].as_str().unwrap();
        let output = api(&[called]);
        assert_eq!(output.status.code(), Some(0), "{called}");
        let said = text(&output.stdout);
        println!("{said}");
        assert!(said.starts_with(&format!("{called}(")), "{said}");

        // From its first line to the end, it is a script as it is.
        let start = said.find("--!strict").expect("an example");
        let example = &said[start..];
        assert!(example.contains(&format!("{called}(")), "{example}");
        assert_eq!(function["example"], example, "{called}");
        let home = TempDir::new().unwrap();
        fs::write(home.path().join("example.kasset"), example).unwrap();
        // The example of ka.matter asks for pieces.
        let on = "[modules]\ndestruction = true\n";
        fs::write(home.path().join("kassets.toml"), on).unwrap();
        // The file that the example of ka.file places.
        fs::copy(
            demo().join("chair_simple.glb"),
            home.path().join("bench.glb"),
        )
        .unwrap();
        // The image that the example of :sign lays, made here.
        let number = image::RgbImage::from_pixel(32, 16, image::Rgb([200, 40, 40]));
        number.save(home.path().join("number.png")).unwrap();
        let output = run(home.path(), &["validate", "example.kasset", "--json"]);
        let model = &document(&output)["models"][0];
        assert_eq!(output.status.code(), Some(0), "{called}: {model:#}");
        assert_eq!(model["findings"].as_array().unwrap().len(), 0, "{model:#}");
        assert_eq!(model["broken"].as_array().unwrap().len(), 0, "{model:#}");
    }

    // The page starts from one that runs too.
    let page = text(&api(&[]).stdout);
    let model = functions().remove(0);
    assert_eq!(model["called"], "ka.model");
    for line in model["example"].as_str().unwrap().lines() {
        assert!(page.contains(line), "{line}");
    }
}

#[test]
fn api_json_has_the_limits_and_the_units() {
    let of = |name: &str, entry: &str| -> Value {
        let output = api(&[name, "--json"]);
        let functions = document(&output)["functions"].clone();
        assert_eq!(functions.as_array().unwrap().len(), 1);
        let all = ["takes", "options"].map(|list| functions[0][list].as_array().unwrap().clone());
        let all = all.concat();
        let found = all.into_iter().find(|it| it["name"] == entry);
        found.unwrap_or_else(|| panic!("{name}: {entry}"))
    };
    let pattern = of("material", "pattern");
    assert_eq!(pattern["kind"], "number");
    assert_eq!(pattern["unit"], "m");
    assert_eq!(pattern["min"], 0.001);
    assert_eq!(pattern["max"], 1000.0);
    assert_eq!(pattern["default"], 1.0);
    assert_eq!(pattern["needed"], false);
    assert_eq!(of("turn", "degrees")["unit"], "degrees");
    assert_eq!(
        of("turn", "axis")["words"],
        serde_json::json!(["x", "y", "z"])
    );
    let sides = of("turned", "sides");
    assert_eq!((&sides["min"], &sides["max"]), (&3.into(), &10_000.into()));
    assert_eq!(sides["unit"], Value::Null);
    assert_eq!(sides["default"], Value::Null);
    let points = of("turned", "points");
    assert_eq!(points["unit"], "m");
    assert_eq!(
        points["point"],
        "{ radius, height } or { radius, height, round }"
    );

    // Every number has its limits, and no field is left out.
    for function in functions() {
        for entry in ["takes", "options"].map(|it| function[it].as_array().unwrap()) {
            for entry in entry {
                let is_number = ["number", "numbers", "whole", "shape or size"]
                    .iter()
                    .any(|it| entry["kind"] == *it);
                assert_eq!(entry["min"].is_number(), is_number, "{entry:#}");
                assert_eq!(entry["max"].is_number(), is_number, "{entry:#}");
                assert_eq!(entry.as_object().unwrap().len(), 11, "{entry:#}");
            }
        }
    }
}

#[test]
fn the_api_says_which_way_a_point_faces() {
    let said = text(&api(&["ka.point"]).stdout);
    assert!(
        said.contains("faces +Z, as the front of a model does"),
        "{said}"
    );
    let output = api(&["ka.point", "--json"]);
    let says = document(&output)["functions"][0]["says"].clone();
    assert!(says.as_str().unwrap().contains("faces +Z"), "{says}");
}

#[test]
fn a_function_that_does_not_exist_is_a_wrong_command() {
    for (args, why) in [
        (&["bxo"][..], "there is no function \"bxo\": \"box\"?"),
        (&["round"], "ka.box, ka.swept and ka.extruded"),
        (&["box", "--luau"], "--luau"),
        (&["--luau", "--json"], "--luau"),
    ] {
        let output = api(args);
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {said}");
        assert!(said.contains(why), "{args:?}: {said}");
    }
}

#[test]
fn api_writes_the_types_of_luau() {
    let output = api(&["--luau"]);
    assert_eq!(output.status.code(), Some(0));
    let types = text(&output.stdout);
    println!("{types}");
    for line in [
        "declare ka: {",
        "export type Colour = string",
        "\tbox: (width: number, height: number, depth: number, options: { round: number?, [string]: nil }?) -> Shape,",
        "\tfunction named(self, name: string, options: { label: string?, id: string?, [string]: nil }?): Part",
    ] {
        assert!(types.lines().any(|it| it == line), "{line}\n{types}");
    }
}
