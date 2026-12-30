--!strict
-- SPDX-License-Identifier: MIT
-- gate.luau: two leaves on their hinges.
local steel = ka.material("steel", { tint = "#30383f", roughness = 0.5, metallic = 1 })
return ka.model({
	version = 1,
	make = function()
		return ka.part("gate", {
			ka.part("leaf_left", { ka.box(1, 2, 0.05):move(0.5, 1, 0):paint(steel) }):move(-1, 0, 0),
			ka.part("leaf_right", { ka.box(1, 2, 0.05):move(-0.5, 1, 0):paint(steel) }):move(1, 0, 0),
		})
	end,
})
