--!strict
-- A plank broken in two by chance. Each piece is the plank, cut by the same plane from either side, and
-- shows the wood inside where it broke.

local oak = ka.material("oak", { tint = "#a77b4a", roughness = 0.65 })
local inside = ka.material("oak_inside", { tint = "#d2b48a", roughness = 0.8 })

return ka.model({
	version = 1,

	settings = {
		ka.whole("seed", 1, { min = 0, max = 1000 }),
	},

	make = function(s)
		local plank = ka.box(0.80, 0.02, 0.20):paint(oak)
		local at = ka.random(s.seed, "where", -0.2, 0.2)
		local slant = ka.random(s.seed, "slant", -0.5, 0.5)
		local pieces = {}
		local left = plank:cut({ at, 0, 0 }, { 1, 0, slant }, { inside = inside })
		if left then
			table.insert(pieces, left:move(-0.01, 0, 0))
		end
		local right = plank:cut({ at, 0, 0 }, { -1, 0, -slant }, { inside = inside })
		if right then
			table.insert(pieces, right:move(0.01, 0, 0))
		end
		return ka.part("plank", pieces)
	end,
})
