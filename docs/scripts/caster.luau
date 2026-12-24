--!strict
-- Two wheels under one guard. The stem turns around the origin, which is the top of it.

local plastic = ka.material("plastic", {
	texture = {
		color = "./textures/plastic_basecolor.png",
		normal = "./textures/plastic_normal.png",
		roughness = "./textures/plastic_roughness.png",
	},
	pattern = 0.06,
})
local rubber = ka.material("rubber", { tint = "#313235", roughness = 0.62 })
local metal = ka.material("brushed_metal", {
	texture = {
		color = "./textures/brushed_metal_basecolor.png",
		normal = "./textures/brushed_metal_normal.png",
		roughness = "./textures/brushed_metal_roughness.png",
	},
	pattern = 0.08,
	metallic = 1,
})

local HEIGHT = 0.077 -- from the ground to where the stem turns

return ka.model({
	version = 1,

	settings = {
		ka.length("wheel", 0.055, { min = 0.04, max = 0.07, note = "How large the wheels are" }),
	},

	make = function(s)
		local radius = s.wheel / 2
		local axle, trail = radius - HEIGHT, -0.020

		local tyre = ka.turned({
			{ radius * 0.62, 0.0045 },
			{ radius, 0.0045, 0.0045 },
			{ radius, 0.0215, 0.0045 },
			{ radius * 0.62, 0.0215 },
		})
		local disc = ka.turned({
			{ 0.004, 0.0055 },
			{ radius * 0.66, 0.0055 },
			{ radius * 0.66, 0.0195 },
			{ 0.0125, 0.0195, 0.0015 },
			{ 0.0095, 0.0222, 0.0015 },
			{ 0.004, 0.0222 },
		})
		-- They are turned around the height: laid on their side, they roll.
		local wheel = { tyre:paint(rubber), disc:paint(plastic) }
		local things: { Thing } = {}
		for _, shape in wheel do
			local laid = shape:turn("z", -90)
			table.insert(things, laid:move(0, axle, trail))
			table.insert(things, laid:mirror("x"):move(0, axle, trail))
		end

		local over = {}
		for i = 0, 10 do
			local a = math.rad(-8 + 18 * i)
			local r = radius + 0.0033
			table.insert(over, { 0, axle + r * math.sin(a), trail + r * math.cos(a) })
		end
		local guard = ka.swept(over, {
			side = { 1, 0, 0 },
			width = { 0.030, 0.045, 0.047, 0.045, 0.030 },
			height = 0.0036,
			round = 0.0016,
		})
		table.insert(things, guard:paint(plastic))

		local stem = ka.turned({
			{ 0.0075, axle + 0.018 },
			{ 0.0125, axle + 0.018 },
			{ 0.0125, -0.012, 0.002 },
			{ 0.0075, -0.0105 },
			{ 0.0075, 0.004 },
		})
		table.insert(things, stem:paint(plastic))
		if s.detail == "fine" then
			table.insert(things, ka.turned({ { 0.0058, -0.014 }, { 0.0058, 0.006 } }):paint(metal))
		end
		return ka.part("caster", things)
	end,
})
