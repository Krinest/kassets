--!strict
-- A bench of two materials. One with pictures, which are beside the script, is written so:
--   ka.material("oak", { texture = { color = "./textures/oak.png", normal = "./textures/oak_normal.png" }, pattern = 0.4 })

local oak = ka.material("oak", { tint = "#a77b4a", roughness = 0.65 })
local iron = ka.material("iron", { tint = "#3a3c3f", roughness = 0.45, metallic = 1 })

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 1.20, { min = 0.60, max = 2.00 }),
	},

	make = function(s)
		local seat = ka.box(s.width, 0.04, 0.35, { round = 0.004 }):move(0, 0.43, 0)
		local leg = ka.box(0.04, 0.41, 0.30):move(s.width / 2 - 0.10, 0.205, 0):paint(iron)
		return ka.part("bench", {
			ka.part("seat", { seat:paint(oak) }),
			ka.part("legs", { leg, leg:mirror("x") }),
		})
	end,
})
