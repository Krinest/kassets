--!strict
-- A crate with its number on its front, and a mark on its lid, turned a little. The images are files
-- of the project: each is laid pixel for pixel, at the width it is given.

local pine = ka.material("pine", { tint = "#c8a26e", roughness = 0.8 })

return ka.model({
	version = 1,

	make = function(s)
		local crate = ka.box(0.60, 0.40, 0.40):paint(pine)
		crate = crate:sign("./number.png", { 0, 0, 0.20 }, { 0, 0, 1 }, 0.20)
		crate = crate:sign("./number.png", { 0, 0.20, 0 }, { 0, 1, 0 }, 0.30, { turn = 15 })
		return ka.part("crate", { crate })
	end,
})
