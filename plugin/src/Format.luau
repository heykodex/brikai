--!strict
local Format = {}

function Format.elapsed(ms: number): string
	local total = math.max(0, math.floor(ms / 1000))
	local h = total // 3600
	local m = (total % 3600) // 60
	local s = total % 60
	return string.format("%02d:%02d:%02d", h, m, s)
end

function Format.latency(ms: number?): string
	if ms == nil then
		return "-"
	end
	if ms < 1 then
		return "<1 ms"
	end
	return string.format("%d ms", math.floor(ms + 0.5))
end

function Format.files(n: number): string
	if n == 1 then
		return "1 file"
	end
	return string.format("%d files", n)
end

function Format.app(kind: string?, version: string?): string
	local name = if kind == "web" then "Web app" else "Desktop app"
	if version and version ~= "" then
		return name .. " " .. version
	end
	return name
end

return Format
