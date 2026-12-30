--!strict
-- A stool: a seat, and as many legs as asked.

local wood = ka.material("wood", { tint = "#b08a5b", roughness = 0.6 })

return ka.model({
	version = 1,
	kind = "asset",

	settings = {
		ka.length("width", 0.34, { min = 0.25, max = 0.50, note = "How wide the seat is" }),
		ka.length("height", 0.45, { min = 0.30, max = 0.75 }),
		ka.whole("legs", 3, { min = 3, max = 6 }),
	},

	make = function(s)
		local radius, under = s.width / 2, s.height - 0.03
		local seat = ka.turned({ { 0, under }, { radius, under, 0.005 }, { radius, s.height, 0.01 }, { 0, s.height } })
		local leg = ka.swept(
			{ { radius * 0.6, under + 0.01, 0 }, { radius * 0.9, 0, 0 } },
			{ side = { 0, 0, 1 }, width = 0.03, height = 0.03, round = 0.008 }
		)

		local things = { ka.part("seat", { seat:paint(wood) }) }
		for i = 1, s.legs do
			table.insert(things, ka.part("leg_" .. i, { leg:turn("y", i * 360 / s.legs):paint(wood) }))
		end
		return ka.part("stool", things)
	end,
})
