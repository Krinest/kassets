--!strict
-- A pebble: rings that grow, then shrink, with a skin over them.

local stone = ka.material("stone", { tint = "#8b8a85", roughness = 0.8 })

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.12, { min = 0.05, max = 0.30 }),
		ka.number("flat", 0.4, { min = 0.2, max = 1, note = "Its height, as a share of its width" }),
	},

	make = function(s)
		local rings = {}
		for i = 0, 10 do
			local up = math.rad(-85 + 17 * i)
			local wide = s.width * math.cos(up)
			local y = s.width * s.flat * (1 + math.sin(up)) / 2
			table.insert(rings, ka.ring(wide, wide * 0.7, y, { soft = 2.6, taper = 0.15 }))
		end
		return ka.part("pebble", { ka.skin(rings):paint(stone) })
	end,
})
