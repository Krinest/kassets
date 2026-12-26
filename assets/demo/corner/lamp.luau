--!strict
-- A lamp that stands on the floor and leans over the one who reads.

local iron = ka.material("iron", { tint = "#33363a", roughness = 0.45, metallic = 1 })
local linen = ka.material("linen", { tint = "#e9dcc0", roughness = 0.9 })
local glass = ka.material("bulb", { tint = "#fff3d6", roughness = 0.3 })

return ka.model({
	version = 1,

	settings = {
		ka.length("height", 1.55, { min = 1.10, max = 1.90 }),
		ka.length("reach", 0.34, { min = 0.20, max = 0.50, note = "How far the head is from the foot" }),
		ka.angle("tilt", 12, { min = 0, max = 45, note = "How far the head is turned up" }),
	},

	make = function(s)
		local foot = ka.turned({ { 0, 0 }, { 0.15, 0, 0.004 }, { 0.15, 0.018, 0.006 }, { 0.016, 0.026, 0.006 }, { 0.016, 0.060, 0.004 }, { 0, 0.060 } })
		local stem = ka.swept({
			{ 0, 0.010, 0 },
			{ 0, s.height, 0, 0.16 },
			{ 0, s.height - 0.05, s.reach },
		}, { side = { 1, 0, 0 }, width = 0.018, height = 0.018, round = 0.009, ends = 0.004 })

		-- The shade has a thickness: its line comes back to where it starts.
		local shade = ka.turned({ { 0.150, -0.190 }, { 0.090, 0 }, { 0.087, 0 }, { 0.147, -0.190 }, { 0.150, -0.190 } })
		local holder = ka.turned({ { 0, 0.024 }, { 0.022, 0.018, 0.004 }, { 0.022, -0.050, 0.003 }, { 0, -0.050 } })
		local bulb = ka.turned({ { 0, -0.125 }, { 0.030, -0.125, 0.028 }, { 0.030, -0.070, 0.020 }, { 0.014, -0.045 }, { 0, -0.045 } })
		-- Three thin bars carry the shade.
		local bar = ka.box(0.080, 0.003, 0.006):move(0.0492, -0.004, 0):paint(iron)
		local head: { Thing } = { shade:paint(linen), holder:paint(iron), bulb:paint(glass), ka.point("light"):move(0, -0.100, 0) }
		for i = 0, 2 do
			table.insert(head, bar:turn("y", 120 * i))
		end

		return ka.part("lamp", {
			foot:paint(iron),
			stem:paint(iron),
			-- It turns around where it hangs.
			ka.part("head", head):turn("x", -s.tilt):move(0, s.height - 0.05, s.reach),
		})
	end,
})
