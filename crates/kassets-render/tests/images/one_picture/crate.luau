--!strict
-- A crate, whole or broken: two shapes for one picture. Written for the trial of one picture.

local pine = ka.material("pine", {
	texture = {
		color = "./textures/plastic_basecolor.png",
		normal = "./textures/plastic_normal.png",
		roughness = "./textures/plastic_roughness.png",
	},
	pattern = 0.25,
})
local raw = ka.material("raw", { tint = "#c8a070", roughness = 0.8 })

local W, H, D, T = 0.60, 0.40, 0.40, 0.02

local function board(w: number, h: number, d: number, x: number, y: number, z: number)
	return ka.box(w, h, d, { round = 0.002 }):move(x, y, z):paint(pine)
end

return ka.model({
	version = 1,
	settings = { ka.choice("state", "whole", { "whole", "broken" }) },
	make = function(s)
		local things = {
			ka.part("bottom", { board(W, T, D, 0, T / 2, 0) }),
			ka.part("left", { board(T, H, D, -W / 2 + T / 2, H / 2, 0) }),
			ka.part("right", { board(T, H, D, W / 2 - T / 2, H / 2, 0) }),
			ka.part("back", { board(W - 2 * T, H, T, 0, H / 2, -D / 2 + T / 2) }),
		}
		local front = board(W - 2 * T, H, T, 0, H / 2, D / 2 - T / 2)
		if s.state == "broken" then
			-- What is left of the front once a corner of it was knocked off.
			local left = front:cut({ 0.05, 0.30, 0 }, { 1, 0.8, 0 }, { inside = raw })
			if left then
				table.insert(things, ka.part("front", { left }))
			end
			local piece = front:cut({ 0.05, 0.30, 0 }, { -1, -0.8, 0 }, { inside = raw })
			if piece then
				local fallen = piece:cut({ 0.20, 0.30, 0 }, { 1, 0, 0 }, { inside = raw })
				if fallen then
					table.insert(things, ka.part("piece", { fallen:move(-0.15, -0.33, -0.19):turn("z", -80):move(0.45, 0.03, 0.35) }))
				end
			end
		else
			table.insert(things, ka.part("front", { front }))
		end
		return ka.part("crate", things)
	end,
})
