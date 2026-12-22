-- fonctions, Funktionen, funciones, функции
local M = { ["prénom"] = "Zoë" }

local function premiere(a)
	local b = a
	b += 1
	return b
end

function M.zweite(a)
	local b = a
	b += 1
	return b
end

function M:tercera(a)
	local b = a
	b += 1
	return b
end

M.quatrieme = function(a)
	local b = a
	b += 1
	return b
end

const function fuenfte(a)
	local b = a
	b += 1
	return b
end

local t = {
	sexta = function(a)
		local b = a
		b += 1
		return b
	end,
}

return M, premiere, fuenfte, t
