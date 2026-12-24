--!strict
-- A signpost: one arm, turned as many times as asked.

local wood = ka.material("wood", { tint = "#94714a" })

return ka.model({
	version = 1,

	settings = {
		ka.whole("arms", 3, { min = 1, max = 5 }),
		ka.angle("between", 75, { min = 20, max = 120 }),
	},

	make = function(s)
		-- Moved first, then turned around the post. The other way round, it would turn on itself.
		local arm = ka.box(0.60, 0.12, 0.02, { round = 0.004 }):move(0.28, 0, 0)
		local things = { ka.part("post", { ka.box(0.08, 2.1, 0.08):move(0, 1.05, 0):paint(wood) }) }
		for i = 1, s.arms do
			local placed = arm:turn("y", (i - 1) * s.between):move(0, 2.1 - 0.15 * i, 0)
			table.insert(things, ka.part("arm_" .. i, { placed:paint(wood) }))
		end
		return ka.part("signpost", things)
	end,
})
