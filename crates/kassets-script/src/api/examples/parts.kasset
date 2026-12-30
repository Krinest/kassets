--!strict
-- A cupboard with two doors. A part is found by its name, a point is a place to attach something, and a
-- volume is a box that is carried and not drawn.

local white = ka.material("white", { tint = "#e6e4df", roughness = 0.5 })
local THICK = 0.018

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.60, { min = 0.40, max = 1.00 }),
		ka.length("height", 0.70, { min = 0.40, max = 1.20 }),
	},

	make = function(s)
		local body = ka.box(s.width, s.height, 0.30, { round = 0.002 }):move(0, s.height / 2, 0):paint(white)

		local half = s.width / 2
		local panel = ka.box(half - 0.004, s.height - 0.004, THICK, { round = 0.002 })
		local right = ka.part("door_right", {
			panel:move(half / 2, s.height / 2, 0.15 + THICK / 2):paint(white),
			ka.point("handle"):move(0.04, s.height / 2, 0.15 + THICK),
		})
		-- Nothing is changed by what is done to it: the right door is still there.
		local left = right:mirror("x"):named("door_left")

		local inside = ka.volume("inside", s.width - 0.04, s.height - 0.04, 0.26):move(0, s.height / 2, 0)
		return ka.part("cupboard", { ka.part("body", { body }), right, left, inside })
	end,
})
