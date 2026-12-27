--!strict
-- A sheet of metal, dented. A box has points at its edges only: once divided, it has some everywhere
-- for the warp to move.

local steel = ka.material("steel", { tint = "#9aa0a6", roughness = 0.35, metallic = 1 })

return ka.model({
	version = 1,

	settings = {
		ka.length("deep", 0.02, { min = 0, max = 0.05 }),
	},

	make = function(s)
		local sheet = ka.box(0.60, 0.002, 0.40):divided(0.02):warp(function(x, y, z)
			return x, y - s.deep * math.exp(-(x * x + z * z) / 0.01), z
		end)
		return ka.part("sheet", { sheet:paint(steel) })
	end,
})
