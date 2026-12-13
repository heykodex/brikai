--!nonstrict
-- The connection to the Brik AI desktop app. It owns no Roblox objects: everything it needs is passed in,
-- so it can be tested outside Studio. The plugin only ever shows status and answers permission requests;
-- prompts to the agent come from the app.
local Config = require("./Config")

local Client = {}
Client.__index = Client

local IDLE_MESSAGE = "Not connected."

function Client.new(deps)
	local self = setmetatable({
		deps = deps,
		want = false,
		gen = 0,
		token = deps.storage.get("token"),
		port = deps.storage.get("port"),
		pairingId = nil,
		rev = 0,
		failures = 0,
		clockOffset = 0,
		onChange = nil,
		view = {
			phase = "idle",
			message = IDLE_MESSAGE,
			code = nil,
			port = nil,
			sessionId = nil,
			connectedMs = nil,
			appKind = nil,
			appVersion = nil,
			connectionType = nil,
			host = nil,
			agent = nil,
			permission = nil,
			latencyMs = nil,
		},
	}, Client)
	if type(self.token) == "string" and self.token ~= "" then
		-- Paired before: pick the connection back up without asking the person again.
		self.want = true
		self.view.phase = "reconnecting"
		self.view.message = "Reconnecting to the Brik AI app."
	else
		self.token = nil
	end
	return self
end

function Client:_changed()
	if self.onChange then
		self.onChange()
	end
end

function Client:_url(port, path)
	return string.format("http://127.0.0.1:%d%s", port, path)
end

function Client:_clearSession()
	local v = self.view
	v.code, v.sessionId, v.connectedMs, v.appKind, v.appVersion = nil, nil, nil, nil, nil
	v.connectionType, v.host, v.agent, v.permission, v.latencyMs, v.port = nil, nil, nil, nil, nil, nil
end

function Client:_stop(phase, message)
	self.want = false
	self.pairingId = nil
	self.token = nil
	self.rev = 0
	self.failures = 0
	self.deps.storage.set("token", nil)
	self:_clearSession()
	self.view.phase = phase
	self.view.message = message
	self:_changed()
end

-- Looks for the app on the ports it may listen on. Returns the port, or nil and the reason.
function Client:_discover()
	local candidates = {}
	if self.port then
		table.insert(candidates, self.port)
	end
	for p = Config.FirstPort, Config.LastPort do
		if p ~= self.port then
			table.insert(candidates, p)
		end
	end
	local blocked = false
	local mismatch = false
	for _, p in candidates do
		local r = self.deps.request("GET", self:_url(p, "/v1/hello"), nil, nil)
		if r.ok and type(r.data) == "table" and r.data.app == "brikai" then
			if r.data.protocol == Config.Protocol then
				self.port = p
				self.deps.storage.set("port", p)
				self.view.port = p
				return p, nil
			end
			mismatch = true
		elseif r.err then
			local e = string.lower(r.err)
			if string.find(e, "not enabled", 1, true) or string.find(e, "permission", 1, true) or string.find(e, "not allowed", 1, true) then
				blocked = true
			end
		end
	end
	if mismatch then
		return nil, "incompatible"
	end
	if blocked then
		return nil, "blocked"
	end
	return nil, "notfound"
end

local PROBLEMS = {
	incompatible = "This plugin and the Brik AI app use different versions of the connection. Update both.",
	blocked = "Studio blocked the connection. Allow HTTP requests for this plugin when Studio asks.",
	notfound = "The Brik AI app isn't running. Open it and Studio will find it.",
}

function Client:_findApp()
	local port, problem = self:_discover()
	if port then
		return true
	end
	self.port = nil
	self.view.phase = problem
	self.view.message = PROBLEMS[problem]
	self:_changed()
	return false
end

function Client:_pair(gen)
	local studio = self.deps.studio()
	local r = self.deps.request("POST", self:_url(self.port, "/v1/pair"), { pluginVersion = Config.Version, studio = studio }, nil)
	if gen ~= self.gen then
		return 0
	end
	if r.status == 429 then
		return 2
	end
	if not r.ok or type(r.data) ~= "table" then
		self.port = nil
		return Config.RetryDelaySeconds
	end
	self.pairingId = r.data.pairingId
	self.view.phase = "awaiting"
	self.view.code = r.data.code
	self.view.message = "Approve this connection in the Brik AI app."
	self:_changed()
	return 0
end

function Client:_pollPairing(gen)
	local r = self.deps.request("GET", self:_url(self.port, "/v1/pair/" .. self.pairingId), nil, nil)
	if gen ~= self.gen then
		return 0
	end
	if not r.ok or type(r.data) ~= "table" then
		-- The app went away while we waited. Start over once it is back.
		self.pairingId = nil
		self.port = nil
		self.view.code = nil
		return Config.RetryDelaySeconds
	end
	local status = r.data.status
	if status == "pending" then
		return Config.PairPollSeconds
	elseif status == "approved" then
		self.token = r.data.token
		self.pairingId = nil
		self.deps.storage.set("token", self.token)
		self.view.phase = "connected"
		self.view.sessionId = r.data.sessionId
		self.view.code = nil
		self.view.message = "Connected."
		self.rev = 0
		self.failures = 0
		self:_changed()
		return 0
	elseif status == "denied" then
		self:_stop("denied", "The request was declined in the Brik AI app.")
	else
		self:_stop("expired", "The request timed out before it was approved.")
	end
	return 1
end

function Client:_apply(data)
	if type(data) ~= "table" or type(data.session) ~= "table" then
		return
	end
	local v = self.view
	local s = data.session
	self.rev = data.rev or self.rev
	self.clockOffset = self.deps.now() - (data.serverMs or 0)
	v.phase = "connected"
	v.message = "Connected."
	v.sessionId = s.id
	v.connectedMs = s.connectedMs
	v.appKind = s.appKind
	v.appVersion = s.appVersion
	v.connectionType = s.connectionType
	v.host = s.host
	v.agent = data.agent
	v.permission = data.permission
	self:_changed()
end

function Client:_poll(gen)
	if not self.port and not self:_findApp() then
		return Config.RetryDelaySeconds
	end
	local path = string.format("/v1/status?since=%d&wait=%d", self.rev, Config.PollWaitSeconds)
	local r = self.deps.request("GET", self:_url(self.port, path), nil, self.token)
	if gen ~= self.gen then
		return 0
	end
	if r.status == 401 then
		self:_stop("ended", "The Brik AI app ended this connection. Connect again to continue.")
		return 1
	end
	if not r.ok then
		self.failures += 1
		if self.failures >= 2 then
			self.port = nil
		end
		self.view.phase = "reconnecting"
		self.view.message = "Lost contact with the Brik AI app. Retrying."
		self:_changed()
		return math.min(2 ^ self.failures, 10)
	end
	self.failures = 0
	self:_apply(r.data)
	return 0.1
end

-- Does one unit of work and returns how many seconds to wait before the next one.
function Client:step()
	if not self.want then
		return 1
	end
	local gen = self.gen
	if self.pairingId then
		return self:_pollPairing(gen)
	end
	if self.token then
		return self:_poll(gen)
	end
	if not self.port and not self:_findApp() then
		return Config.RetryDelaySeconds
	end
	if gen ~= self.gen then
		return 0
	end
	return self:_pair(gen)
end

function Client:connect()
	if self.want and (self.token or self.pairingId) then
		return
	end
	self.gen += 1
	self.want = true
	self.pairingId = nil
	self.view.phase = "searching"
	self.view.message = "Looking for the Brik AI app."
	self:_changed()
end

function Client:disconnect()
	local token, port = self.token, self.port
	self.gen += 1
	if token and port then
		self.deps.request("POST", self:_url(port, "/v1/disconnect"), {}, token)
	end
	self:_stop("idle", IDLE_MESSAGE)
end

-- Answers the permission request that the app is showing. Either side may answer; the first answer wins.
function Client:answerPermission(decision)
	local p = self.view.permission
	if not p or not self.token or not self.port then
		return
	end
	local r = self.deps.request("POST", self:_url(self.port, "/v1/permission/" .. p.id), { decision = decision }, self.token)
	if r.ok or r.status == 409 then
		self.view.permission = nil
		self:_changed()
	end
end

function Client:ping()
	if self.view.phase ~= "connected" or not self.token or not self.port then
		return
	end
	local gen = self.gen
	local r = self.deps.request("GET", self:_url(self.port, "/v1/ping"), nil, self.token)
	if gen ~= self.gen then
		return
	end
	if r.status == 401 then
		self:_stop("ended", "The Brik AI app ended this connection. Connect again to continue.")
	elseif r.ok then
		self.view.latencyMs = r.ms
		self:_changed()
	end
end

-- The login to use for requests that are not about status. Nil unless the connection is up.
function Client:session()
	if self.view.phase ~= "connected" or not self.token or not self.port then
		return nil
	end
	return { token = self.token, port = self.port }
end

function Client:elapsedMs()
	local connected = self.view.connectedMs
	if self.view.phase ~= "connected" or connected == nil then
		return nil
	end
	return (self.deps.now() - self.clockOffset) - connected
end

return Client
