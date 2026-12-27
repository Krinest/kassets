--!strict
-- A table with a bench at each end. bench.glb is a file beside this script: its parts keep their names,
-- and its materials are named after it.

local oak = ka.material("oak", { tint = "#a9855a", roughness = 0.55 })
local bench = ka.file("./bench.glb")

return ka.model({
	version = 1,
	make = function()
		return ka.part("table", {
			ka.box(1.60, 0.04, 0.80, { round = 0.004 }):move(0, 0.74, 0):paint(oak),
			bench:make():move(0, 0, 0.9):named("bench_front"),
			bench:make():turn("y", 180):move(0, 0, -0.9):named("bench_back"),
		})
	end,
})
