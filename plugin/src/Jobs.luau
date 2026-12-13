--!nonstrict
-- Takes jobs from the app (read a script, make an approved edit) and sends back what happened.
-- The app asks, Studio answers. The plugin never starts a job itself.
local Config = require("./Config")

local Jobs = {}
Jobs.__index = Jobs

function Jobs.new(deps)
	return setmetatable({ deps = deps }, Jobs)
end

-- Does one unit of work and returns how many seconds to wait before the next one.
function Jobs:step()
	local session = self.deps.client:session()
	if not session then
		return 1
	end
	local request = self.deps.request
	local base = string.format("http://127.0.0.1:%d", session.port)
	local r = request("GET", base .. "/v1/commands?wait=" .. Config.JobWaitSeconds, nil, session.token)
	if not r.ok then
		return if r.status == 401 then 1 else 2
	end
	local cmd = type(r.data) == "table" and r.data.command or nil
	if type(cmd) ~= "table" or type(cmd.id) ~= "string" then
		return 0.05
	end
	local ok, value = self.deps.tools.run(cmd.name, cmd.args)
	local body = if ok then { ok = true, value = value } else { ok = false, error = value }
	request("POST", base .. "/v1/results/" .. cmd.id, body, session.token)
	return 0
end

return Jobs
