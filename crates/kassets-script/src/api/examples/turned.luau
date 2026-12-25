--!strict
-- A bottle, and its cap of eight sides. The line goes from the bottom to the top.

local green = ka.material("green", { tint = "#3f6b4d", roughness = 0.15 })
local tin = ka.material("tin", { tint = "#b9bcbf", roughness = 0.35, metallic = 1 })

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.08, { min = 0.06, max = 0.12 }),
		ka.length("height", 0.28, { min = 0.22, max = 0.36 }),
	},

	make = function(s)
		local radius = s.width / 2
		local bottle = ka.turned({
			{ 0, 0 },
			{ radius, 0, 0.004 },
			{ radius, s.height - 0.12, 0.02 },
			{ 0.014, s.height - 0.06, 0.02 },
			{ 0.014, s.height },
		})
		local cap = ka.turned({ { 0.017, s.height - 0.012 }, { 0.017, s.height + 0.004 } }, { sides = 8 })
		return ka.part("bottle", {
			ka.part("glass", { bottle:paint(green) }),
			ka.part("cap", { cap:paint(tin) }),
		})
	end,
})
