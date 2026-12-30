--!strict
-- A shelf: two sides, and as many boards as asked.

local birch = ka.material("birch", { tint = "#cdb48a", roughness = 0.6 })
local THICK, LOW = 0.022, 0.06

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.80, { min = 0.40, max = 1.20 }),
		ka.length("height", 1.20, { min = 0.40, max = 2.20 }),
		ka.length("depth", 0.28, { min = 0.18, max = 0.45 }),
		ka.whole("boards", 4, { min = 2, max = 8 }),
	},

	make = function(s)
		local side = ka.box(THICK, s.height, s.depth, { round = 0.002 }):move(s.width / 2, s.height / 2, 0):paint(birch)
		local board = ka.box(s.width - THICK, THICK, s.depth - 0.01, { round = 0.002 }):paint(birch)

		local things = { ka.part("side_left", { side }), ka.part("side_right", { side:mirror("x") }) }
		for i = 1, s.boards do
			local y = LOW + (i - 1) * (s.height - LOW - THICK) / (s.boards - 1)
			table.insert(things, ka.part("board_" .. i, { board:move(0, y, 0) }))
		end
		return ka.part("shelf", things)
	end,
})
