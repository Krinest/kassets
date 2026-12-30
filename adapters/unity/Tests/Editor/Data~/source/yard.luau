--!strict
-- SPDX-License-Identifier: MIT
-- yard.luau: the slab of the yard, what its own model holds. The two lamps it places are not in it.
local stone = ka.material("stone", { texture = { color = "./textures/stone_color.png" }, roughness = 0.9 })
return ka.model({
	version = 1,
	make = function()
		return ka.part("yard", {
			ka.part("slab", { ka.box(8, 0.2, 4):move(0, 0.1, 0):paint(stone) }),
		})
	end,
})
