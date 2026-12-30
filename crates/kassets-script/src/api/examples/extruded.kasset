--!strict
-- A corner plate: the outline of an L, made thick, with a hole for a screw in each arm.

local grey = ka.material("grey", { tint = "#7d8084", roughness = 0.4, metallic = 1 })
local WIDE = 0.03

-- A ring of ka.ring is around Y: its points are moved to where the screw goes.
local function hole(x: number, z: number)
	local ring = {}
	for _, point in ka.ring(0.006, 0.006, 0, { sides = 16 }) do
		table.insert(ring, { point[1] + x, 0, point[3] + z })
	end
	return ring
end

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
		local holes = { hole(s.arm - WIDE / 2, WIDE / 2), hole(WIDE / 2, s.post - WIDE / 2) }
		local plate = ka.extruded(outline, 0.004, { holes = holes, round = 0.001 })
		return ka.part("plate", { plate:paint(grey) })
	end,
})
