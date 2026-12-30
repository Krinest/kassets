--!strict
-- A small round table. "top" is where something is put on it.

local oak = ka.material("oak", { tint = "#b08d5f", roughness = 0.55 })
local iron = ka.material("iron", { tint = "#33363a", roughness = 0.45, metallic = 1 })

return ka.model({
	version = 1,

	settings = {
		ka.length("width", 0.42, { min = 0.30, max = 0.60 }),
		ka.length("height", 0.50, { min = 0.35, max = 0.70 }),
	},

	make = function(s)
		local half, under = s.width / 2, s.height - 0.024
		local top = ka.turned({ { 0, under }, { half - 0.012, under }, { half, under + 0.010, 0.004 }, { half, s.height, 0.004 }, { 0, s.height } })
		local leg = ka.swept({
			{ 0.040, under + 0.005, 0 },
			{ 0.030, 0.55 * s.height, 0, 0.08 },
			{ 0.80 * half, 0.007, 0 },
		}, { side = { 0, 0, 1 }, width = 0.014, height = 0.014, round = 0.007, ends = 0.004 }):paint(iron)
		local things: { Thing } = { top:paint(oak), ka.point("top"):move(0, s.height, 0) }
		for i = 0, 2 do
			table.insert(things, leg:turn("y", 90 + 120 * i))
		end
		return ka.part("side_table", things)
	end,
})
