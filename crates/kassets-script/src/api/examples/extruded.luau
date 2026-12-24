--!strict
-- A bracket for a shelf: the outline of an L, made thick, then stood up.

local grey = ka.material("grey", { tint = "#7d8084", roughness = 0.4, metallic = 1 })
local WIDE = 0.03

return ka.model({
	version = 1,

	settings = {
		ka.length("arm", 0.18, { min = 0.10, max = 0.30 }),
		ka.length("post", 0.14, { min = 0.10, max = 0.30 }),
	},

	make = function(s)
		-- It is drawn on the ground, all at one height, and it goes up.
		local outline = {
			{ 0, 0, 0 },
			{ s.arm, 0, 0 },
			{ s.arm, 0, WIDE },
			{ WIDE, 0, WIDE },
			{ WIDE, 0, s.post },
			{ 0, 0, s.post },
		}
		local bracket = ka.extruded(outline, 0.02, { round = 0.002 })
		return ka.part("bracket", { bracket:turn("x", 90):move(0, s.post, 0):paint(grey) })
	end,
})
