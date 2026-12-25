--!strict
-- A crate: a floor, two sides and two ends.

local pine = ka.material("pine", { tint = "#d9b98a" })
local THICK, DEPTH, HEIGHT = 0.012, 0.30, 0.20

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.40, { min = 0.20, max = 0.80 }),
	},

	make = function(s)
		-- A box is around its middle: it goes up by half of its height to stand on the ground.
		local floor = ka.box(s.width - 2 * THICK, THICK, DEPTH - 2 * THICK):move(0, THICK / 2, 0):paint(pine)
		local side = ka.box(s.width, HEIGHT, THICK, { round = 0.002 }):move(0, HEIGHT / 2, (DEPTH - THICK) / 2):paint(pine)
		local plank = ka.box(THICK, HEIGHT, DEPTH - 2 * THICK, { round = 0.002 })
		local right = plank:move((s.width - THICK) / 2, HEIGHT / 2, 0):paint(pine)
		return ka.part("crate", { floor, side, side:mirror("z"), right, right:mirror("x") })
	end,
})
