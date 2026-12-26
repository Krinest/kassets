--!strict
-- A bookcase and its books. Each book has a room of its own, and what is found by chance belongs to
-- its name: a shelf more, or a book less, moves no other.

local book = require("./book")

local oak = ka.material("oak", { tint = "#b08d5f", roughness = 0.55 })
local THICK, LOW = 0.022, 0.07 -- the boards, and the height of the lowest one
local ROOM, DEPTH = 0.33, 0.26 -- of a shelf
local SLOT = 0.043 -- of a book

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.80, { min = 0.40, max = 1.20 }),
		ka.whole("shelves", 4, { min = 1, max = 6, note = "How many hold books" }),
		ka.number("filled", 0.85, { min = 0, max = 1, group = "Books", note = "The share of the places that have a book" }),
		ka.whole("seed", 1, { min = 0, max = 9999, group = "Books", note = "Another number, other books" }),
	},

	make = function(s)
		local height, inside = LOW + s.shelves * ROOM + THICK, s.width - 2 * THICK
		local side = ka.box(THICK, height, DEPTH, { round = 0.002 }):move((s.width - THICK) / 2, height / 2, 0):paint(oak)
		local board = ka.box(inside + 0.004, THICK, DEPTH - 0.012, { round = 0.002 }):paint(oak)
		local back = ka.box(inside + 0.004, s.shelves * ROOM, 0.006):move(0, LOW + s.shelves * ROOM / 2, 0.016 - DEPTH / 2):paint(oak)
		local things: { Thing } = {
			ka.part("side_left", { side:mirror("x") }),
			ka.part("side_right", { side }),
			ka.part("back", { back }),
		}

		-- Made once each: all the books are copies of these.
		local kinds = {
			book:make({ thick = 0.036, height = 0.23, cover = "red" }),
			book:make({ thick = 0.041, height = 0.26, cover = "blue" }),
			book:make({ thick = 0.032, height = 0.21, cover = "sand" }),
			book:make({ thick = 0.039, height = 0.24, cover = "green" }),
			book:make({ thick = 0.034, height = 0.25, cover = "sand" }),
			book:make({ thick = 0.040, height = 0.20, cover = "blue" }),
		}
		local places = math.floor(inside / SLOT)
		for shelf = 1, s.shelves + 1 do
			local y = LOW + (shelf - 1) * ROOM
			table.insert(things, ka.part("board_" .. shelf, { board:move(0, y, 0) }))
			for place = 1, if shelf > s.shelves then 0 else places do
				local key = `book_{shelf}_{place}`
				if ka.random(s.seed, key .. " is there", 0, 1) < s.filled then
					local kind = kinds[math.floor(ka.random(s.seed, key .. " kind", 1, #kinds + 1))]
					local x = SLOT * (place - 0.5) - inside / 2
					local out = 0.020 + ka.random(s.seed, key .. " out", 0, 0.012)
					table.insert(things, kind:move(x, y + THICK / 2, out):named(key))
				end
			end
		end
		return ka.part("bookcase", things)
	end,
})
