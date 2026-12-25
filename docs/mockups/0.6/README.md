# Mockup of 0.6: what is wrong, limits, checks, references

Open [`index.html`](index.html) from the disk: one file, no network, no library. The strip at the top is
not part of the window: the states by what they are about, the theme, the size and the keys.
`index.html#state=line6&theme=light&size=small` opens a state directly. The window starts as it is today,
[models made by a script](../scripts/README.md) included; the states of that mockup are under `Before 0.6`.

**Everything can be tried by hand.** Close the skin of the armrests in `chair.luau`, and one thing less is to
know. Type a limit. Stop a check. Drop a picture of yours on the view, choose `Over`, hold `R` and drag.

## What is false

| | |
|---|---|
| The numbers of the files | Made up, the same each time. Those of the chair follow `Feet` and `Arms` |
| The findings of the files | Made up too, but for the lamp whose textures are missing. The parts said inside out are really drawn so |
| The armrests | The mistake is a real one, an [open skin that goes under its rim](../../scripts.md#the-outside-of-an-open-skin). The page knows it by the text of the script, not by the shape |
| The check | It reads nothing: it counts. `3 changed since` is written, not found |
| The pictures of reference | Drawn by the page, from the same chair with a higher back. A picture that is dropped, chosen or pasted is really read, in the page only |
| `kassets.toml` and the references | Nothing is written. Another tool that changes the limits is a state, not a file |

## What a model has to know (#44)

- **One line at the top of the panel, over both of its sides.** From there it stays in sight while one goes from
  a finding to its line, and the picture stays free. With nothing to know there is no line.
- **It is closed until it is opened, then stays as it was left**, from a model to the next: who puts things right
  wants the list, who looks at models does not.
- **A finding is a sentence, then what can be done.** Never the word that is in the JSON.
- **The same thing on several parts is one line that opens.** 189 books inside out are one mistake of one export.
- **Red is over a limit, amber is the rest.** Two degrees are enough to know where to start.
- **A click chooses the part and moves the camera near it**, and for a script opens the lines that made it.
  `Centre` goes back. The arrows go through the list.
- **One gesture at most, on the line that is chosen**: `Try it` for a setting, `Its limit`, `Choose a texture`.
- The parts have the sign in the tree, and a folded one has it paler for what it holds.
- When the panel is closed its button says how many. Nothing else is added over the picture.
- **Memory is with the numbers of `Whole model`**, as a fact. It is never a finding without a limit.
- An error of a script stays the red line of today: the model shown is then the last good one.

## Limits (#45)

- **A page of the panel, beside a model.** A limit is chosen by looking at what a model has, so both are on the
  same line, red when it is too much.
- **One page for the project and for each category**, chosen at its top. It opens from the menu of `All` or of a
  category, from a finding, or from the foot of the checks.
- In a category, the limit of the project is written in grey where there is none of its own.
- **What is typed is a trial.** A dot on the line, `Not saved`, `Leave` and `Save`, `Ctrl S`. Nothing is judged
  with it, but for one line: how many models would go over. It opens on their names.
- **That line speaks of the models known so far**, those that were already read. The rest are not read to answer it.
- Going back with something typed gives it up, with `Undo`. A question would stop who only came to look.
- **For a script each setting is tried**, and the first value that goes over is said: `With Feet at 6`.
- Changed by another tool: taken at once and lit a moment, and what is being typed stays.
- `kassets.toml` not understood: said here with its line, the fields closed, and no limit counts.

## Check the project (#46)

- **`Checks` is a row over the categories**, and its list takes the place of the models. The picture and the panel
  stay beside: a finding is read where it is seen, without a page to come back from.
- **By model, worst first**: cannot be read, over a limit, to look at. Then those with the most.
- A click opens the model there, on its part or its line. A double click gives it a tab.
- **`Stop` keeps what was found**, and `Go on` starts from there.
- `Check again` reads what changed, and says how many. When something changed, the button is the main one.
- **Scripts that nobody allowed are one line with one button.** They are not findings: nothing is wrong with them.
- The search is that of the window. It also looks in the sentences.
- `Copy as JSON` gives what the command line writes. It says when the check was not finished.

## A picture of reference (#47)

- **`Beside` first**, half of the view each: it is right with any picture. `Over` asks for the same camera.
- **`R` is held to move it**, one of the letters the window leaves free. The mouse turns the model otherwise, so a
  hand on the picture has to be a choice. The button with the arrows does the same without holding.
- While it is held: drag, the wheel, the arrows, `+` and `-`. The picture has a frame, and a line says what to do.
- `Shift R` opens the list, as `Shift E` does for the views that are kept.
- **A trial until `Keep`**, which asks for a name and takes the camera with it. `Leave` has its `Undo`.
- **Turning the model is not a change.** `Its camera` appears, and goes back.
- What moved since is `Not saved`, with the round arrow and `Save`. `Take this camera` is in the menu of the list.
- A comparison and a reference put each other away: both are the view cut in two.
- A trial waits with its model, as others do. A picture that is not read is refused in words.

## What the kit lacks

- A fold with a sign and a number, and a list whose lines have a second line and open.
- A field with its unit, and one that shows the value it would have in grey.
- A line of progress at the foot of a head.
- A picture in a view, with a frame, that is moved and enlarged.

## Not sure

- Whether the camera should move at each click in the list. It does; seen on a real folder, it may tire.
- Whether 40 % of the panel at most is right for the list when it is open in a window of 700 px.
- Whether the numbers of `Whole model` should also be seen with nothing chosen.

## Who builds what

| Issue | What it takes from here |
|---|---|
| #44 | The states of `What is wrong`, the sign in the tree, the number on the button of the panel, the numbers of `Whole model` |
| #45 | The states of `Limits`, the entries of the menus, `Its limit` |
| #46 | The states of `Check the project`. `Limits…` at its foot comes with #45 |
| #47 | The states of `Reference`, the button of the bar, `R` and `Shift R` |
