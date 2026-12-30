--!strict
-- A barrier: an arm that a setting raises, and at its end a sign that hangs level.

local white = ka.material("white", { tint = "#e8e6df", roughness = 0.5 })
local red = ka.material("red", { tint = "#b3302b", roughness = 0.45 })
local steel = ka.material("steel", { tint = "#8d9096", roughness = 0.35, metallic = 1 })
local HIGH, LONG = 0.95, 2.4

return ka.model({
	version = 1,

	settings = {
		ka.angle("open", 0, { min = 0, max = 90, note = "How far the arm is raised" }),
	},

	make = function(s)
		local post = ka.box(0.16, HIGH, 0.16, { round = 0.01 }):move(0, HIGH / 2, 0):paint(steel)
		-- Made around its pivot, where it hangs: turned back as much as the arm is turned, it stays level.
		local sign = ka.part("sign", { ka.box(0.36, 0.36, 0.02, { round = 0.005 }):move(0, -0.24, 0):paint(red) })
		-- Made around its pivot too, the hinge at the top of the post.
		local arm = ka.part("arm", {
			ka.box(LONG, 0.07, 0.07, { round = 0.005 }):move(LONG / 2, 0, 0):paint(white),
			sign:turn("z", -s.open):move(LONG - 0.05, 0, 0.06),
		})
		return ka.part("barrier", { ka.part("post", { post }), arm:turn("z", s.open):move(0, HIGH, 0) })
	end,
})
