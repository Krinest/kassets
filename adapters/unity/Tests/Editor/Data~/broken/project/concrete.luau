--!strict
-- SPDX-License-Identifier: MIT
-- concrete.luau: what the walls are made of, and what a break of them shows.
local raw = ka.material("raw", { tint = "#8c8379", roughness = 1 })
return ka.matter("concrete", { pieces = 0.5, inside = raw })
