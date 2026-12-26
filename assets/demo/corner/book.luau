--!strict
-- A book that stands, its spine towards +Z. Its origin is the middle of what it stands on.

local covers = {
	red = ka.material("cover_red", { tint = "#8c3a30", roughness = 0.6 }),
	blue = ka.material("cover_blue", { tint = "#34526b", roughness = 0.6 }),
	green = ka.material("cover_green", { tint = "#51694c", roughness = 0.6 }),
	sand = ka.material("cover_sand", { tint = "#c9a873", roughness = 0.6 }),
}
local paper = ka.material("paper", { tint = "#ece4d0", roughness = 0.9 })
local BOARD, EDGE = 0.0028, 0.004 -- the cover, and how far it goes past the pages

return ka.model({
	version = 1,

	settings = {
		ka.length("thick", 0.036, { min = 0.015, max = 0.080 }),
		ka.length("height", 0.23, { min = 0.12, max = 0.32 }),
		ka.choice("cover", "red", { "red", "blue", "green", "sand" }),
	},

	make = function(s)
		local half, deep = s.thick / 2, 0.36 * s.height
		-- One piece, open at the back.
		local outline = {
			{ -half, 0, -deep },
			{ -half, 0, deep },
			{ half, 0, deep },
			{ half, 0, -deep },
			{ half - BOARD, 0, -deep },
			{ half - BOARD, 0, deep - BOARD },
			{ BOARD - half, 0, deep - BOARD },
			{ BOARD - half, 0, -deep },
		}
		-- The pages go a little into the cover, on three sides.
		local pages = ka.box(s.thick - BOARD, s.height - 2 * EDGE, 2 * deep - BOARD / 2 - EDGE)
		return ka.part("book", {
			ka.extruded(outline, s.height, { round = if s.detail == "fine" then 0.0008 else 0 }):paint(covers[s.cover]),
			pages:move(0, s.height / 2, (EDGE - BOARD / 2) / 2):paint(paper),
		})
	end,
})
