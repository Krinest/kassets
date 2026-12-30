--!strict
-- SPDX-License-Identifier: MIT
-- lamp.luau: a post, a head, and a point where the light is. Metres, Y up, the front towards +Z.
local steel = ka.material("steel", { tint = "#30383f", roughness = 0.5, metallic = 1 })
local glass = ka.material("glass", { tint = "#f0e8c0", roughness = 0.1 })
return ka.model({
	version = 1,
	make = function()
		return ka.part("lamp", {
			ka.part("post", { ka.box(0.1, 3, 0.1):move(0, 1.5, 0):paint(steel) }),
			ka.part("head", { ka.box(0.3, 0.2, 0.3):paint(glass) }):move(0, 3.1, 0),
			ka.point("light"):move(0, 3.0, 0),
		})
	end,
})
