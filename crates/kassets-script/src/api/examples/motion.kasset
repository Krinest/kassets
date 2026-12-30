--!strict
-- A cupboard whose door opens and closes: its movements go along one setting, and only turn the door.

local oak = ka.material("oak", { tint = "#b98f5d", roughness = 0.6 })

return ka.model({
	version = 1,

	settings = {
		ka.angle("open", 0, { min = 0, max = 110, note = "How far the door is open" }),
	},

	motions = {
		ka.motion("open", "open", 0, 110, { seconds = 1.5 }),
		ka.motion("close", "open", 110, 0, { seconds = 1 }),
	},

	make = function(s)
		local body = ka.box(0.6, 0.9, 0.4, { round = 0.004 }):move(0, 0.45, 0):paint(oak)
		-- Made around its hinge, at the left of the front: what turns is the part, and its shape stays.
		local door = ka.part("door", { ka.box(0.58, 0.88, 0.02, { round = 0.003 }):move(0.29, 0, 0.01):paint(oak) })
		return ka.part("cupboard", { ka.part("body", { body }), door:turn("y", -s.open):move(-0.29, 0.45, 0.2) })
	end,
})
