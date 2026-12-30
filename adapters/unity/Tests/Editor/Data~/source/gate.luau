--!strict
-- SPDX-License-Identifier: MIT
-- gate.luau: two leaves on their hinges, that open, a stop between them and the sweep of the leaves.
local steel = ka.material("steel", { tint = "#30383f", roughness = 0.5, metallic = 1 })
return ka.model({
	version = 1,
	settings = { ka.angle("open", 0, { min = 0, max = 90 }) },
	motions = { ka.motion("open", "open", 0, 90, { seconds = 1 }) },
	clips = "file",
	make = function(s)
		return ka.part("gate", {
			ka.part("leaf_left", { ka.box(1, 2, 0.05):move(0.5, 1, 0):paint(steel) }):turn("y", -s.open):move(-1, 0, 0),
			ka.part("leaf_right", { ka.box(1, 2, 0.05):move(-0.5, 1, 0):paint(steel) }):turn("y", s.open):move(1, 0, 0),
			ka.volume("stop", 0.2, 0.2, 0.2):move(0, 0.1, 0),
			ka.volume("sweep", ka.box(2, 2, 1):move(0, 1, 0.5)),
			ka.volume("reach", 3, 2, 3):move(0, 1, 0),
			ka.point("bell"):move(0, 2, 0),
		})
	end,
})
