--!strict
-- A cart on two sizes of wheels. The wheel is a model of its own, made four times.
-- In a file of its own, wheel.luau, it would be asked for by: local wheel = require("./wheel")

local steel = ka.material("steel", { tint = "#8d9196", roughness = 0.4, metallic = 1 })
local red = ka.material("red", { tint = "#a8322a" })

local wheel = ka.model({
	version = 1,
	settings = { ka.length("size", 0.20, { min = 0.05, max = 0.50 }) },
	make = function(s)
		local round = ka.turned({ { 0, -0.015 }, { s.size / 2, -0.015, 0.004 }, { s.size / 2, 0.015, 0.004 }, { 0, 0.015 } })
		-- It is turned around the height: laid on its side, it rolls.
		return ka.part("wheel", { round:turn("z", 90):paint(steel) })
	end,
})

return ka.model({
	version = 1,

	settings = {
		ka.length("length", 0.70, { min = 0.50, max = 1.20 }),
		ka.length("back_wheel", 0.24, { min = 0.16, max = 0.30 }),
	},

	make = function(s)
		local front = wheel:make({ size = 0.14 }):move(0.22, 0.07, s.length / 2 - 0.10)
		local back = wheel:make({ size = s.back_wheel }):move(0.22, s.back_wheel / 2, 0.12 - s.length / 2)
		return ka.part("cart", {
			ka.box(0.38, 0.10, s.length, { round = 0.01 }):move(0, 0.20, 0):paint(red),
			front:named("front_right"),
			front:mirror("x"):named("front_left"),
			back:named("back_right"),
			back:mirror("x"):named("back_left"),
		})
	end,
})
