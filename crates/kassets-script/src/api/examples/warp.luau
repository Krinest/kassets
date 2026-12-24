--!strict
-- A twisted column. It is made of many rings, so that there are points to move along it.

local marble = ka.material("marble", { tint = "#dcd8d0", roughness = 0.3 })

return ka.model({
	version = 1,

	settings = {
		ka.length("height", 1.00, { min = 0.40, max = 2.50 }),
		ka.angle("twist", 180, { min = 0, max = 360 }),
	},

	make = function(s)
		local rings = {}
		for i = 0, 40 do
			table.insert(rings, ka.ring(0.16, 0.16, s.height * i / 40, { soft = 6 }))
		end
		local column = ka.skin(rings):warp(function(x, y, z)
			local around = math.rad(s.twist * y / s.height)
			local cos, sin = math.cos(around), math.sin(around)
			return x * cos - z * sin, y, x * sin + z * cos
		end)
		return ka.part("column", { column:paint(marble) })
	end,
})
