--!strict
-- A row of books. One more, or one less, leaves the thickness of the others.

local red = ka.material("cover_red", { tint = "#8c2f2b" })
local ROOM = 0.043

return ka.model({
	version = 1,

	settings = {
		ka.whole("books", 8, { min = 1, max = 20 }),
		ka.whole("seed", 1, { min = 0, max = 9999 }),
	},

	make = function(s)
		local things: { Thing } = {}
		for i = 1, s.books do
			local key = "book_" .. i
			-- The name says what the number is for: a second one for this book has another name.
			local thick = ka.random(s.seed, key .. " thick", 0.02, 0.04)
			local block = ka.box(thick, 0.21, 0.14, { round = 0.001 }):move(ROOM * (i - 1), 0.105, 0)
			table.insert(things, ka.part(key, { block:paint(red) }))
		end
		return ka.part("books", things)
	end,
})
