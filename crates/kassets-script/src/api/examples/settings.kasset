--!strict
-- A lamp, with a setting of each kind. The script reads them by their names: s.width, s.lit.

local linen = ka.material("linen", { tint = "#e8dfcd", roughness = 0.9 })
local brass = ka.material("brass", { tint = "#b5893c", roughness = 0.3, metallic = 1 })
local glass = ka.material("glass", { tint = "#fff3c4", roughness = 0.2 })

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.26, { min = 0.18, max = 0.40, group = "Shade" }),
		ka.number("flare", 0.6, { min = 0.3, max = 1, group = "Shade", note = "The top, as a share of the width" }),
		ka.angle("tilt", 8, { min = 0, max = 25, group = "Shade" }),
		ka.choice("foot", "round", { "round", "square" }, { group = "Foot" }),
		ka.whole("rings", 2, { min = 0, max = 5, group = "Foot", note = "How many go round the stem" }),
		ka.switch("lit", true),
	},

	make = function(s)
		local radius = s.width / 2
		local shade = ka.turned({ { radius, 0 }, { radius * s.flare, 0.16 } })
		local things = {
			ka.part("shade", { shade:turn("x", s.tilt):move(0, 0.34, 0):paint(linen) }),
			ka.part("stem", { ka.box(0.012, 0.34, 0.012):move(0, 0.17, 0):paint(brass) }),
		}

		if s.foot == "round" then
			table.insert(things, ka.part("foot", { ka.turned({ { 0.08, 0 }, { 0.08, 0.015, 0.005 }, { 0, 0.015 } }):paint(brass) }))
		else
			table.insert(things, ka.part("foot", { ka.box(0.15, 0.015, 0.15, { round = 0.005 }):move(0, 0.0075, 0):paint(brass) }))
		end
		for i = 1, s.rings do
			local ring = ka.turned({ { 0.014, 0 }, { 0.014, 0.008 } }):move(0, 0.05 * i, 0)
			table.insert(things, ka.part("ring_" .. i, { ring:paint(brass) }))
		end
		if s.lit then
			local bulb = ka.turned({ { 0, 0 }, { 0.03, 0, 0.028 }, { 0.03, 0.06, 0.028 }, { 0, 0.06 } })
			table.insert(things, ka.part("bulb", { bulb:move(0, 0.27, 0):paint(glass) }))
		end
		return ka.part("lamp", things)
	end,
})
