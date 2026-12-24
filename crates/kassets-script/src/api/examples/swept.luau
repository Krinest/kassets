--!strict
-- A coat hook on its plate: a bar that goes out of the wall, turns up, and gets thinner.

local black = ka.material("black", { tint = "#26272a", roughness = 0.5, metallic = 1 })

return ka.model({
	version = 1,

	settings = {
		ka.length("reach", 0.08, { min = 0.06, max = 0.14, note = "How far from the wall it goes" }),
	},

	make = function(s)
		local plate = ka.box(0.04, 0.12, 0.005, { round = 0.002 })
		-- The fourth number of a point rounds the corner. The width goes along X, which is across the line.
		local hook = ka.swept({
			{ 0, -0.02, 0 },
			{ 0, -0.03, s.reach, 0.025 },
			{ 0, 0.03, s.reach + 0.01 },
		}, { side = { 1, 0, 0 }, width = { 0.020, 0.014 }, height = { 0.010, 0.007 }, round = 0.003, ends = 0.003 })
		return ka.part("coat_hook", { plate:paint(black), hook:paint(black) })
	end,
})
