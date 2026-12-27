--!strict
-- SPDX-License-Identifier: MIT
-- street.luau: what the tests of the package for Unity import. Two rows of five lamps, face to face,
-- and a bench whose wood has pictures. Metres, Y up, the front towards +Z.
local iron = ka.material("iron", { tint = "#3a3d40", roughness = 0.5, metallic = 1 })
local paint = ka.material("paint", { tint = "#b03020", roughness = 0.8 })
local wood = ka.material("wood", { texture = { color = "./textures/wood_color.png", normal = "./textures/wood_normal.png" } })

local lamp = ka.model({
	version = 1,
	make = function()
		return ka.part("lamp", {
			ka.turned({ { 0, 0 }, { 0.06, 0 }, { 0.04, 4 }, { 0, 4 } }):paint(iron),
			ka.part("head", { ka.box(0.16, 0.08, 0.40):move(0, 0, 0.18):paint(iron) }):move(0, 4, 0),
			ka.point("light"):move(0, 3.95, 0.30),
		})
	end,
})

local bench = ka.model({
	version = 1,
	make = function()
		return ka.part("bench", {
			ka.box(1.6, 0.05, 0.4):move(0, 0.45, 0):paint(wood),
			ka.box(0.05, 0.45, 0.36):move(-0.7, 0.225, 0):paint(iron),
			ka.box(0.05, 0.45, 0.36):move(0.7, 0.225, 0):paint(iron),
		})
	end,
})

local row = ka.model({
	version = 1,
	make = function()
		local one = lamp:make()
		local things = { ka.part("kerb", { ka.box(60, 0.15, 0.3):move(24, 0.075, -0.4):paint(paint) }) }
		for i = 1, 5 do
			table.insert(things, one:move(12 * (i - 1), 0, 0):named("lamp_" .. i))
		end
		return ka.part("row", things)
	end,
})

return ka.model({
	version = 1,
	make = function()
		local one = row:make()
		return ka.part("street", {
			one:move(0, 0, -5):named("north"),
			one:turn("y", 30):move(48, 0, 5):named("south"),
			bench:make():turn("x", 10):move(6, 0, 1):named("bench"),
		})
	end,
})
