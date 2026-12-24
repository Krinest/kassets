-- Runs before any script, with all that Luau has. It puts itself before the few functions that could
-- last for hours in one call, where no stop is seen, or that show an address of the memory.

local insert, pack, sort, unpack = table.insert, table.pack, table.sort, table.unpack
local find, format, gmatch, gsub, match, sub = string.find, string.format, string.gmatch, string.gsub, string.match, string.sub
local text_of = tostring

-- Each place of a text may be compared with all that is looked for.
local MOST_LOOKS = 2 ^ 28

local function bounded(text, pattern)
	if type(text) == "string" and type(pattern) == "string" and #text * #pattern > MOST_LOOKS then
		error("what is looked for is too long for a text of this length", 3)
	end
end

function string.find(text, pattern, from, plain)
	bounded(text, pattern)
	return find(text, pattern, from, plain)
end

function string.match(text, pattern, from)
	bounded(text, pattern)
	return match(text, pattern, from)
end

function string.gmatch(text, pattern)
	bounded(text, pattern)
	return gmatch(text, pattern)
end

function string.gsub(text, pattern, by, most)
	bounded(text, pattern)
	return gsub(text, pattern, by, most)
end

-- That of Luau makes all the pieces in one call.
function string.split(text, separator)
	if type(text) ~= "string" then
		error("split takes a text, not a " .. type(text), 2)
	end
	separator = if separator == nil then "," else separator
	bounded(text, separator)
	local pieces = {}
	if separator == "" then
		for at = 1, #text do
			pieces[at] = sub(text, at, at)
		end
		return pieces
	end
	local from = 1
	while true do
		local first, last = find(text, separator, from, true)
		if first == nil then
			insert(pieces, sub(text, from))
			return pieces
		end
		insert(pieces, sub(text, from, first - 1))
		from = last + 1
	end
end

-- Two long texts are compared to their end. Between two calls of a function, a stop is seen.
local function before(a, b)
	return a < b
end

function table.sort(list, comes_before)
	return sort(list, if comes_before == nil then before else comes_before)
end

-- "table: 0x00007f…" is another text each time.
local function named(...)
	local text = text_of(...)
	return if #text < 100 then match(text, "^([%w_]+): 0x%x+$") or text else text
end

tostring = named

local HAS_ADDRESS = { table = true, ["function"] = true, thread = true, buffer = true, userdata = true }

function string.format(form, ...)
	local given = pack(...)
	for at = 1, given.n do
		if HAS_ADDRESS[type(given[at])] then
			given[at] = named(given[at])
		end
	end
	return format(form, unpack(given, 1, given.n))
end
