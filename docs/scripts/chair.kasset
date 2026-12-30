--!strict
-- The demo chair. Metres, Y up, the front towards +Z. Left and right are those of who sits.

local caster = require("./caster")

local function covered(name: string, pattern: number, metallic: number?)
	local file = "./textures/" .. name
	return ka.material(name, {
		texture = {
			color = file .. "_basecolor.png",
			normal = file .. "_normal.png",
			roughness = file .. "_roughness.png",
		},
		pattern = pattern,
		metallic = metallic,
	})
end

local fabric = covered("fabric", 0.128)
local plastic = covered("plastic", 0.06)
local paint = covered("painted_metal", 0.12)
local steel = covered("brushed_metal", 0.08, 1)
local rubber = ka.material("rubber", { tint = "#313235", roughness = 0.62 })

local REACH = 0.305 -- from the middle of the star to its casters

-- An upholstered pad that lies flat: a domed panel with a sewn line, a piping, a side band, and
-- the shell that holds it. `bend` gives each of its points its place.
type Pad = { width: number, depth: number, soft: number, thick: number, lip: number, under: number, fine: boolean }
local function cushion(pad: Pad, bend: (number, number, number) -> (number, number, number))
	local function ring(inside: number, y: number)
		return ka.ring(pad.width - 2 * inside, pad.depth - 2 * inside, y, { soft = pad.soft, taper = 0.05 })
	end

	local seam = 0.052
	local panel = {}
	local insides: { number } = if pad.fine
		then { 0, 0.0015, 0.004, 0.009, 0.018, 0.031, 0.043, 0.048, 0.050, 0.052, 0.054, 0.056, 0.060, 0.067, 0.078, 0.110, 0.150, 0.190 }
		else { 0, 0.012, 0.052, 0.110, 0.180 }
	for _, inside in insides do
		-- A small pad has no room for the last ones.
		if 2 * inside < math.min(pad.width, pad.depth) - 0.01 then
			local y = pad.thick + 0.020 * (1 - math.exp(-(inside / 0.017) ^ 0.8))
			if pad.fine then
				y -= 0.0085 * math.exp(-((inside - seam) / 0.0032) ^ 2) + 0.0035 * math.exp(-((inside - seam) / 0.012) ^ 2)
			end
			table.insert(panel, ring(inside, y))
		end
	end

	local band = {}
	for i = 0, 5 do
		local t = i / 5
		table.insert(band, ring(0.004 * (1 - t) - 0.0055 * math.sin(math.pi * t), pad.thick * t))
	end

	local shell = {}
	for _, at in { { 0.075, -1 }, { 0.040, -1 }, { 0.020, -0.93 }, { 0.008, -0.72 }, { 0.0025, -0.50 }, { 0.0005, -0.36 } } do
		table.insert(shell, ring(at[1], at[2] * pad.under))
	end
	table.insert(shell, ring(-0.0015, pad.lip * 0.8))
	table.insert(shell, ring(0.006, pad.lip))

	local things: { Thing } = {
		ka.skin(panel, { open = "start" }):warp(bend):paint(fabric),
		ka.skin(band, { open = "both" }):warp(bend):paint(fabric),
		ka.skin(shell, { open = "end" }):warp(bend):paint(plastic),
	}
	if pad.fine then
		local piping = {}
		for i = 0, 6 do
			local a = math.rad(60 * i)
			table.insert(piping, ring(0.0034 * (math.cos(a) - 0.35), pad.thick - 0.0034 * math.sin(a)))
		end
		table.insert(things, ka.skin(piping, { open = "both" }):warp(bend):paint(fabric))
	end
	return things
end

local function seat(s: Settings)
	local wide, deep = s.width / 2, s.depth / 2
	local pad = { width = s.width, depth = s.depth, soft = 4.6, thick = 0.042, lip = 0.006, under = 0.017, fine = s.detail == "fine" }
	return ka.part("seat", cushion(pad, function(x, y, z)
		local front = math.max(z / deep - 0.3, 0) / 0.7
		local rear = math.max(-z / deep, 0)
		local sat = math.exp(-(x / (0.6 * wide)) ^ 2 - ((z + 0.05) / 0.13) ^ 2)
		-- The hollow is in the pad, not in the shell under it.
		local soft = math.clamp(y / 0.04, 0, 1)
		y += 0.012 * rear ^ 3 - 0.034 * front ^ 2 + soft * (0.010 * (math.abs(x) / wide) ^ 3 - 0.011 * sat)
		return x, y, z
	end))
end

-- From the flat pad (across, out of it, down) to the bent and leaning back.
local function bent(s: Settings)
	local half, lean = s.back_height / 2, math.rad(s.lean)
	return function(x: number, out: number, down: number)
		local up = -down
		local loin = math.exp(-((up / half + 0.48) / 0.44) ^ 2)
		local head = math.max(up / half - 0.3, 0) / 0.78
		out += 0.95 * x ^ 2 + 0.024 * loin - 0.030 * head ^ 2
		return x, up * math.cos(lean) + out * math.sin(lean), out * math.cos(lean) - up * math.sin(lean)
	end
end

local function backAt(s: Settings)
	return 0, s.height + 0.097 + s.back_height / 2, -s.depth / 2 - 0.034
end

local function back(s: Settings)
	local pad = { width = s.width * 0.88, depth = s.back_height, soft = 4.4, thick = 0.026, lip = 0.005, under = 0.013, fine = s.detail == "fine" }
	return ka.part("back", cushion(pad, bent(s))):move(backAt(s))
end

-- What holds the seat and the back, whatever stands under it.
local function mechanism(s: Settings)
	local under = s.height
	local things: { Thing } = {
		ka.box(0.145, 0.046, 0.230, { round = 0.014 }):move(0, under - 0.048, 0):paint(paint),
		ka.extruded(ka.ring(0.210, 0.256, 0, { soft = 9 }), 0.009, { round = 0.003 }):move(0, under - 0.025, 0):paint(paint),
	}

	-- One flat bar goes back, turns, and carries the back.
	local bend = bent(s)
	local _, aty, atz = backAt(s)
	local _, lowy, lowz = bend(0, -0.013, 0.100)
	local _, topy, topz = bend(0, -0.013, 0.020)
	local bar = ka.swept({
		{ 0, under - 0.049, -0.070 },
		{ 0, under - 0.058, atz - 0.063, 0.080 },
		{ 0, aty + lowy, atz + lowz - 0.010, 0.120 },
		{ 0, aty + topy, atz + topz - 0.010 },
	}, { side = { 1, 0, 0 }, width = { 0.090, 0.090, 0.078, 0.068 }, height = { 0.020, 0.017, 0.014, 0.013 }, round = 0.006, ends = 0.006 })
	table.insert(things, bar:paint(paint))

	-- What the hand uses: the knob of the tilt, the lever of the lift.
	local knob = ka.turned({ { 0.010, 0 }, { 0.023, 0, 0.003 }, { 0.0255, 0.030, 0.005 }, { 0.010, 0.030 } })
	table.insert(things, knob:turn("x", 90):move(0, under - 0.044, 0.110):paint(plastic))
	if s.detail == "fine" then
		local rod = ka.swept({ { -0.060, 0, 0 }, { -0.150, 0, 0, 0.05 }, { -0.205, -0.010, 0 } }, { side = { 0, 0, 1 }, width = 0.008, height = 0.008, round = 0.004 })
		local paddle = ka.swept({ { -0.200, -0.009, 0 }, { -0.225, -0.0135, 0 }, { -0.252, -0.0175, 0 } }, { side = { 0, 0, 1 }, width = { 0.020, 0.034, 0.038 }, height = { 0.013, 0.010, 0.008 }, round = 0.0038, ends = 0.0038 })
		table.insert(things, rod:move(0, under - 0.046, 0.045):paint(steel))
		table.insert(things, paddle:move(0, under - 0.046, 0.045):paint(plastic))
	end
	return things
end

local function star(s: Settings, things: { Thing })
	local hub = ka.turned({ { 0.030, 0.070 }, { 0.049, 0.070, 0.004 }, { 0.052, 0.118, 0.012 }, { 0.037, 0.141, 0.006 }, { 0.0265, 0.141 } })
	table.insert(things, hub:paint(paint))

	local path = {}
	for i = 0, 6 do
		local t = i / 6
		table.insert(path, { 0.02 + (REACH - 0.022) * t, 0.105 - 0.017 * t ^ 1.6, 0 })
	end
	local arm = ka.swept(path, { side = { 0, 0, 1 }, width = { 0.058, 0.047, 0.040, 0.036 }, height = { 0.046, 0.038, 0.030, 0.023 }, round = 0.0095, ends = 0.009 })
	local cup = ka.turned({ { 0.0125, 0.068 }, { 0.0185, 0.068, 0.002 }, { 0.0185, 0.1035, 0.004 }, { 0.008, 0.1035 } }):move(REACH, 0, 0)

	-- Each caster stopped where it rolled to.
	local rolled = { 29, 126, -40, 80, -115, 55, 160 }
	local wheels = caster:make({ wheel = s.wheel, detail = s.detail })
	for i = 1, s.feet do
		local around = -90 + (i - 1) * 360 / s.feet
		table.insert(things, arm:turn("y", around):paint(paint))
		table.insert(things, cup:turn("y", around):paint(paint))
		table.insert(things, wheels:named("caster_" .. i):turn("y", rolled[i]):move(REACH, 0.077, 0):turn("y", around))
	end

	local top = s.height - 0.066
	local tube = ka.turned({ { 0.018, 0.060 }, { 0.0255, 0.060, 0.003 }, { 0.0255, 0.232 }, { 0.0285, 0.234 }, { 0.0285, 0.252, 0.004 }, { 0.0160, 0.254 } })
	local piston = ka.turned({ { 0.0155, 0.245 }, { 0.0155, top } })
	table.insert(things, ka.part("gas_lift", { tube:paint(plastic), piston:paint(steel) }))
end

local function legs(s: Settings, things: { Thing })
	local x, z, top = s.width / 2 - 0.075, s.depth / 2 - 0.070, s.height - 0.010
	local leg = ka.swept({ { x, top, z }, { x + 0.045, 0.005, z + 0.035 } }, { side = { 1, 0, 0 }, width = { 0.036, 0.022 }, height = { 0.036, 0.022 }, round = 0.010, ends = 0.004 }):paint(paint)
	local rail = ka.box(2 * x, 0.022, 0.022, { round = 0.004 }):move(0, top - 0.018, z):paint(paint)
	table.insert(things, rail)
	table.insert(things, rail:mirror("z"))
	table.insert(things, ka.part("leg_front_left", { leg }))
	table.insert(things, ka.part("leg_front_right", { leg:mirror("x") }))
	table.insert(things, ka.part("leg_back_left", { leg:mirror("z") }))
	table.insert(things, ka.part("leg_back_right", { leg:mirror("x"):mirror("z") }))
end

local function armrest(s: Settings)
	local x = s.width / 2 + 0.049
	local y = s.height + s.arm_height
	local bar = ka.swept({
		{ 0.075, s.height - 0.030, -0.012 },
		{ x - 0.005, s.height - 0.034, -0.012, 0.060 },
		{ x + 0.003, y - 0.010, -0.004 },
	}, { side = { 0, 0, 1 }, width = { 0.056, 0.056, 0.048, 0.044 }, height = 0.013, round = 0.005, ends = 0.004 })
	local sleeve = ka.swept({ { x, y - 0.105, -0.006 }, { x + 0.003, y - 0.006, -0.004 } }, { side = { 0, 0, 1 }, width = { 0.058, 0.062 }, height = { 0.025, 0.027 }, round = 0.010, ends = 0.004 })

	-- The pad: a hard base, and a soft top that falls a little at the front.
	local function layers(steps: { { number } }, material: Material)
		local rings = {}
		for _, at in steps do
			table.insert(rings, ka.ring(0.086 - 2 * at[1], 0.256 - 2 * at[1], at[2], { soft = 3.2, taper = -0.10 }))
		end
		local fallen = ka.skin(rings):warp(function(px, py, pz)
			return px, py - 0.9 * math.max(pz - 0.03, 0) ^ 2, pz
		end)
		return fallen:move(x, y, 0.028):paint(material)
	end
	return ka.part("armrest_left", {
		bar:paint(paint),
		sleeve:paint(plastic),
		layers({ { 0.012, 0 }, { 0.006, 0.0008 }, { 0.004, 0.003 }, { 0.004, 0.010 } }, plastic),
		layers({ { 0.006, 0.0075 }, { 0.0015, 0.0085 }, { 0, 0.011 }, { 0, 0.018 }, { 0.0018, 0.024 }, { 0.0065, 0.029 }, { 0.016, 0.032 } }, rubber),
	})
end

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.50, { min = 0.42, max = 0.70, group = "Seat" }),
		ka.length("depth", 0.476, { min = 0.40, max = 0.56, group = "Seat" }),
		ka.length("height", 0.418, { min = 0.38, max = 0.54, group = "Seat", note = "From the ground to under the seat" }),
		ka.length("back_height", 0.54, { min = 0.34, max = 0.76, group = "Back", note = "How high the back is" }),
		ka.angle("lean", 9, { min = 0, max = 22, group = "Back" }),
		ka.switch("arms", true, { group = "Armrests" }),
		ka.length("arm_height", 0.222, { min = 0.16, max = 0.28, group = "Armrests" }),
		ka.choice("base", "star", { "star", "legs" }, { group = "Stand" }),
		ka.whole("feet", 5, { min = 4, max = 7, group = "Stand", note = "How many casters the star has" }),
		ka.length("wheel", 0.055, { min = 0.04, max = 0.07, group = "Stand" }),
	},

	make = function(s)
		local frame = mechanism(s)
		if s.base == "star" then
			star(s, frame)
		else
			legs(s, frame)
		end
		table.insert(frame, seat(s):move(0, s.height, 0))
		table.insert(frame, back(s))
		if s.arms then
			local left = armrest(s)
			table.insert(frame, left)
			table.insert(frame, left:mirror("x"):named("armrest_right"))
		end
		return ka.part("chair", { ka.part("frame", frame) })
	end,
})
