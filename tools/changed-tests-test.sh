#!/usr/bin/env bash
# The scenarios of tools/changed-tests.py, in a repository of a few files and with a listing that is
# not the real one.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/tools" "$tmp/crates/kassets/src/window/tests" "$tmp/crates/kassets/tests" \
  "$tmp/crates/kassets-render/tests/images" "$tmp/crates/kassets/tests/common"
cp "$here/changed-tests.py" "$tmp/tools/"
printf '%s\n' '# the rules' crates/kassets/tests/skill.rs every_icon \
  'crates/kassets/src/room.rs: layers glide::it_comes_back' >"$tmp/tools/everywhere.txt"
cd "$tmp/crates"
touch kassets/src/main.rs kassets/src/update.rs kassets/src/window/glide.rs kassets/src/window/tests/glide.rs \
  kassets/tests/skill.rs kassets-render/tests/images/main.rs kassets-render/tests/images/solids.rs \
  kassets/src/wide.rs kassets/tests/common/mod.rs kassets/src/room.rs
printf 'mod common;\n' >kassets/tests/shared.rs
echo 'const ICON: &str = include_str!("../../../assets/icon/kassets.svg");' >kassets/src/desktop.rs
echo 'let made = made.join("../../adapters/unity/Tests/Editor/Data~/broken");' >kassets/tests/broken.rs
cd "$tmp"
tr '|' '\t' >listing <<'END'
crates/kassets/src/main.rs|window::tests::glide::a_model_glides
crates/kassets/src/main.rs|window::tests::glide::it_comes_back
crates/kassets/src/main.rs|window::tests::layers::a_layer
crates/kassets/src/main.rs|update::tests::a_channel
crates/kassets/src/main.rs|desktop::tests::the_icon
crates/kassets/src/main.rs|window::bar::tests::every_icon
crates/kassets/tests/skill.rs|the_commands_exist
crates/kassets/tests/broken.rs|a_part_breaks
crates/kassets-render/tests/images/main.rs|solids::a_solid
crates/kassets-render/tests/images/main.rs|model::a_model
END
printf 'crates/kassets/tests/shared.rs\twith_the_helper\n' >>listing
# A module that holds most of the program.
printf 'crates/kassets/src/main.rs\twide::tests::its_own\n' >>listing
seq 201 | sed 's/^/crates\/kassets\/src\/main.rs\twide::narrow::tests::n/' >>listing
rules=(the_commands_exist window::bar::tests::every_icon)

failed=0
expect() { # <scenario> <the chosen names, apart from the rules, or "refused: <words>"> [asked]...
  local scenario=$1 want=$2 got
  shift 2
  if got=$(python3 -I tools/changed-tests.py listing "$@" 2>"$tmp/why"); then
    for rule in "${rules[@]}"; do grep -qx "$rule" <<<"$got" || got="no $rule"; done
    got=$(grep -vxF -e "${rules[0]}" -e "${rules[1]}" <<<"$got" | sort | paste -sd ' ' || true)
  else
    got="refused: $(grep -F '::error::' "$tmp/why")"
  fi
  # A refusal is known by its first words.
  if [ "$got" = "$want" ] || [[ $want == refused:* && $got == "$want"* ]]; then echo "ok   $scenario"; else echo "FAIL $scenario: $got"; failed=1; fi
}

# a_pull_request_runs_the_tests_of_the_files_that_it_changes
expect 'a file takes the tests of its module' update::tests::a_channel crates/kassets/src/update.rs
expect 'a file without tests takes those of a module of its name' \
  'window::tests::glide::a_model_glides window::tests::glide::it_comes_back' crates/kassets/src/window/glide.rs
expect 'a file whose modules are most of the program takes its own tests' wide::tests::its_own crates/kassets/src/wide.rs
expect 'the root of the program does not take it all' '' crates/kassets/src/main.rs
expect 'a file that the tests share takes those that declare it' with_the_helper crates/kassets/tests/common/mod.rs
expect 'a file of tests takes its binary' a_part_breaks crates/kassets/tests/broken.rs
expect 'a file of tests in a folder takes its module there' solids::a_solid crates/kassets-render/tests/images/solids.rs
expect 'another file takes the tests of the files that name it' desktop::tests::the_icon assets/icon/kassets.svg
expect 'a file takes the tests of the files that name one of its folders' a_part_breaks \
  'adapters/unity/Tests/Editor/Data~/broken/build/index.json'
expect 'a file that no test reads takes none' '' docs/design.md
expect 'a file takes the names that its line of the rules gives it' \
  'window::tests::glide::it_comes_back window::tests::layers::a_layer' crates/kassets/src/room.rs
# a_line_of_tests_in_the_description_adds_them
expect 'a name of a module takes its tests' window::tests::layers::a_layer layers
expect 'a name takes whole parts only' 'refused: ::error::changed-tests: no test is named glid' glid
expect 'a name of a test takes it' window::tests::glide::it_comes_back glide::it_comes_back
expect 'a name that finds nothing is refused' 'refused: ::error::changed-tests: no test is named nothing' nothing
expect 'an option is refused' 'refused: ::error::changed-tests: "--include-ignored" is neither' --include-ignored
expect 'a name with a space is refused' 'refused: ::error::changed-tests: "a b" is neither' 'a b'
# the_rules_over_the_whole_repository_run_on_every_pull_request
expect 'the rules run when nothing is asked' ''
echo 'docs/design.md: missing_name' >>tools/everywhere.txt
expect 'a name of a line of the rules that finds nothing is refused, its file unasked' \
  'refused: ::error::changed-tests: missing_name of docs/design.md'
sed -i '$d' tools/everywhere.txt
echo missing_rule >>tools/everywhere.txt
expect 'a rule that finds nothing is refused' 'refused: ::error::changed-tests: no test is named missing_rule'
exit $failed
