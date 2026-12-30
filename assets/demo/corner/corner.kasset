--!strict
-- A corner to read in: an object made of others, each of which is a model by itself.
-- Metres, Y up, the front towards +Z. The chair is the one of the folder above.

local chair = require("../chair")
local bookcase = require("./bookcase")
local book = require("./book")
local lamp = require("./lamp")
local side_table = require("./side_table")

local wool = ka.material("wool", {
	texture = { normal = "../textures/fabric_normal.png", roughness = "../textures/fabric_roughness.png" },
	tint = "#7d8b86",
	pattern = 0.20,
})

local RUG = 0.012 -- how thick it is: what stands on it stands so high
local TABLE = 0.50

return ka.model({
	version = 1,

	settings = {
		ka.whole("shelves", 4, { min = 1, max = 6, group = "Bookcase" }),
		ka.whole("seed", 1, { min = 0, max = 9999, group = "Bookcase", note = "Another number, other books" }),
		ka.switch("lamp", true, { group = "Around the chair" }),
		ka.angle("turned", 20, { min = -40, max = 40, group = "Around the chair", note = "How far the chair looks away" }),
	},

	make = function(s)
		local seat = chair:make({ base = "legs", width = 0.56, lean = 14 })
		local things: { Thing } = {
			ka.part("rug", { ka.extruded(ka.ring(1.70, 1.25, 0, { soft = 14 }), RUG, { round = 0.004 }):paint(wool) }):move(0.20, 0, 0.30),
			bookcase:make({ shelves = s.shelves, seed = s.seed }):move(-0.62, 0, -0.62):named("bookcase"),
			seat:turn("y", s.turned):move(0.10, RUG, 0.25):named("chair", { label = "Reading chair" }),
			side_table:make({ height = TABLE }):move(0.76, RUG, 0.32):named("side_table"),
			-- On its side. Its name says what it is for, not which one it is.
			book:make({ cover = "green" })
				:turn("z", 90)
				:move(0.115, 0.018, 0) -- Its middle over the origin, to be turned around it.
				:turn("y", -65)
				:move(0.77, RUG + TABLE, 0.33)
				:named("book_of_the_day", { label = "The book being read" }),
		}
		if s.lamp then
			table.insert(things, lamp:make():turn("y", -30):move(0.72, 0, -0.50):named("lamp"))
		end
		return ka.part("corner", things)
	end,
})
