--!nonstrict
local H = require("./harness")
local Client = require("../src/Client")

local SESSION = { id = "bk-1234abcd", connectedMs = 1_000_000, appKind = "desktop", appVersion = "0.1.0", connectionType = "local", host = "127.0.0.1:38918" }
local AGENT = { name = "Brik agent", model = "gemini-2.5-flash", state = "idle", currentFile = nil, filesEdited = 2, recentFiles = { "A", "B" } }

-- A scripted app. `routes` maps "METHOD path" to a function(body, token) returning a response.
local function rig(opts)
	opts = opts or {}
	local stored = opts.stored or {}
	local clock = { t = 1_000_500 }
	local log = {}
	local routes = opts.routes or {}
	local r = { log = log, stored = stored, clock = clock, routes = routes }
	r.deps = {
		now = function()
			return clock.t
		end,
		storage = {
			get = function(k)
				return stored[k]
			end,
			set = function(k, v)
				stored[k] = v
			end,
		},
		studio = function()
			return { placeName = "Coin Rush", placeId = 42, studioVersion = "0.700" }
		end,
		request = function(method, url, body, token)
			local port, path = string.match(url, "^http://127%.0%.0%.1:(%d+)(.*)$")
			table.insert(log, method .. " " .. port .. path)
			local key = method .. " " .. (string.match(path, "^[^?]*"))
			if string.find(key, "/v1/pair/", 1, true) then
				key = method .. " /v1/pair/:id"
			end
			if string.find(key, "/v1/permission/", 1, true) then
				key = method .. " /v1/permission/:id"
			end
			local route = routes[port .. " " .. key] or routes[key]
			if not route then
				return { ok = false, status = 0, err = "Couldn't connect to server", ms = 1 }
			end
			return route(body, token, path)
		end,
	}
	r.client = Client.new(r.deps)
	return r
end

local function reply(data, status)
	status = status or 200
	return { ok = status >= 200 and status < 300, status = status, data = data, ms = 7 }
end

local HELLO = function()
	return reply({ app = "brikai", appKind = "desktop", version = "0.1.0", protocol = 1 })
end

local function statusRoute(rev)
	return function()
		return reply({ rev = rev or 5, serverMs = 1_000_500, session = SESSION, agent = AGENT, permission = nil })
	end
end

H.test("stays idle until the person clicks Connect", function()
	local r = rig()
	H.eq(r.client.view.phase, "idle")
	r.client:step()
	H.eq(#r.log, 0, "no requests, so no unsolicited prompt in the app")
end)

H.test("finds the app on a later port, pairs, and shows the code until approved", function()
	local polls = 0
	local r = rig({
		routes = {
			["38918 GET /v1/hello"] = HELLO,
			["POST /v1/pair"] = function(body)
				H.eq(body.studio.placeName, "Coin Rush")
				H.eq(body.pluginVersion, require("../src/Config").Version)
				return reply({ pairingId = "p1", code = "4821" })
			end,
			["GET /v1/pair/:id"] = function()
				polls += 1
				if polls < 2 then
					return reply({ status = "pending" })
				end
				return reply({ status = "approved", token = "tok", sessionId = "bk-1234abcd" })
			end,
			["GET /v1/status"] = statusRoute(),
		},
	})
	local c = r.client
	c:connect()
	H.eq(c.view.phase, "searching")
	c:step() -- discover + pair
	H.eq(c.view.phase, "awaiting")
	H.eq(c.view.code, "4821")
	H.eq(c.port, 38918)
	H.eq(c:step(), 1, "pending: checks again in a second")
	H.eq(c.view.phase, "awaiting")
	c:step() -- approved
	H.eq(c.view.phase, "connected")
	H.eq(r.stored.token, "tok", "token is remembered for next time")
	H.eq(r.stored.port, 38918)
	c:step() -- first status
	H.eq(c.view.sessionId, "bk-1234abcd")
	H.eq(c.view.appKind, "desktop")
	H.eq(c.view.connectionType, "local")
	H.eq(c.view.host, "127.0.0.1:38918")
	H.eq(c.view.agent.model, "gemini-2.5-flash")
	H.eq(c.view.agent.filesEdited, 2)
end)

H.test("says so when the app is not running", function()
	local r = rig()
	r.client:connect()
	local wait = r.client:step()
	H.eq(r.client.view.phase, "notfound")
	H.eq(wait, 3)
	H.truthy(string.find(r.client.view.message, "isn't running", 1, true))
	H.eq(r.client.want, true, "keeps looking")
end)

H.test("explains when Studio blocks HTTP", function()
	local r = rig()
	r.deps.request = function()
		return { ok = false, status = 0, err = "Http requests are not enabled for this plugin", ms = 1 }
	end
	r.client:connect()
	r.client:step()
	H.eq(r.client.view.phase, "blocked")
end)

H.test("refuses an app that speaks a different protocol", function()
	local r = rig({ routes = { ["GET /v1/hello"] = function() return reply({ app = "brikai", protocol = 99 }) end } })
	r.client:connect()
	r.client:step()
	H.eq(r.client.view.phase, "incompatible")
end)

H.test("a declined request stops and stores nothing", function()
	local r = rig({
		routes = {
			["GET /v1/hello"] = HELLO,
			["POST /v1/pair"] = function() return reply({ pairingId = "p1", code = "1111" }) end,
			["GET /v1/pair/:id"] = function() return reply({ status = "denied" }) end,
		},
	})
	r.client:connect()
	r.client:step()
	r.client:step()
	H.eq(r.client.view.phase, "denied")
	H.eq(r.client.want, false, "does not nag the person again by itself")
	H.eq(r.stored.token, nil)
end)

H.test("an expired request stops", function()
	local r = rig({
		routes = {
			["GET /v1/hello"] = HELLO,
			["POST /v1/pair"] = function() return reply({ pairingId = "p1", code = "1111" }) end,
			["GET /v1/pair/:id"] = function() return reply({ status = "expired" }) end,
		},
	})
	r.client:connect()
	r.client:step()
	r.client:step()
	H.eq(r.client.view.phase, "expired")
	H.eq(r.client.want, false)
end)

local function connected(extra)
	local routes = {
		["GET /v1/hello"] = HELLO,
		["POST /v1/pair"] = function() return reply({ pairingId = "p1", code = "4821" }) end,
		["GET /v1/pair/:id"] = function() return reply({ status = "approved", token = "tok", sessionId = "bk-1234abcd" }) end,
		["GET /v1/status"] = statusRoute(),
	}
	for k, v in extra or {} do
		routes[k] = v
	end
	local r = rig({ routes = routes })
	r.client:connect()
	r.client:step()
	r.client:step()
	r.client:step()
	H.eq(r.client.view.phase, "connected")
	return r
end

H.test("long-polls with the last revision it saw and sends the token", function()
	local seen
	local r = connected({ ["GET /v1/status"] = function(_, token, path) seen = { token, path }; return reply({ rev = 9, serverMs = 1_000_500, session = SESSION, agent = AGENT }) end })
	r.client:step()
	H.eq(seen[1], "tok")
	H.eq(seen[2], "/v1/status?since=9&wait=20", "continues from the revision it already has")
end)

H.test("an agent that is editing a file shows it", function()
	local r = connected({ ["GET /v1/status"] = function()
		return reply({ rev = 2, serverMs = 1_000_500, session = SESSION, agent = { name = "Brik agent", model = "m", state = "working", currentFile = "ServerScriptService.CoinService", filesEdited = 3, recentFiles = {} } })
	end })
	r.client:step()
	H.eq(r.client.view.agent.currentFile, "ServerScriptService.CoinService")
	H.eq(r.client.view.agent.state, "working")
end)

H.test("elapsed time counts from when the app approved the connection", function()
	local r = connected()
	r.client:step()
	H.eq(r.client:elapsedMs(), 500)
	r.clock.t += 65_000
	H.eq(r.client:elapsedMs(), 65_500)
end)

H.test("when the app ends the connection the token is forgotten and Connect is needed", function()
	local r = connected()
	r.routes["GET /v1/status"] = function() return reply({ error = "no" }, 401) end
	r.client:step()
	H.eq(r.client.view.phase, "ended")
	H.eq(r.client.want, false)
	H.eq(r.stored.token, nil)
	H.eq(r.client.view.agent, nil)
	local n = #r.log
	r.client:step()
	H.eq(#r.log, n, "no further requests until the person reconnects")
end)

H.test("loses contact, backs off, rediscovers the app, and recovers", function()
	local r = connected()
	r.client:step()
	r.routes["GET /v1/status"] = function() return { ok = false, status = 0, err = "timeout", ms = 1 } end
	H.eq(r.client:step(), 2)
	H.eq(r.client.view.phase, "reconnecting")
	H.eq(r.client:step(), 4)
	H.eq(r.client.port, nil, "searches for the app again after repeated failures")
	r.routes["GET /v1/status"] = statusRoute(11)
	r.routes["GET /v1/hello"] = HELLO
	r.client:step() -- finds the app again
	r.client:step() -- and polls
	H.eq(r.client.view.phase, "connected")
end)

H.test("picks the connection back up after Studio restarts without asking again", function()
	local seen
	local r = rig({
		stored = { token = "old", port = 38917 },
		routes = {
			["38917 GET /v1/hello"] = HELLO,
			["GET /v1/status"] = function(_, token) seen = token; return reply({ rev = 1, serverMs = 1_000_500, session = SESSION, agent = AGENT }) end,
		},
	})
	H.eq(r.client.view.phase, "reconnecting")
	r.client:step()
	H.eq(seen, "old")
	H.eq(r.client.view.phase, "connected")
	for _, line in r.log do
		H.truthy(not string.find(line, "/v1/pair", 1, true), "never starts a new pairing by itself")
	end
end)

H.test("a permission answer is sent and clears the request", function()
	local sent
	local r = connected({
		["GET /v1/status"] = function() return reply({ rev = 3, serverMs = 1_000_500, session = SESSION, agent = AGENT, permission = { id = "perm-1", kind = "edit", file = "A", summary = "x" } }) end,
		["POST /v1/permission/:id"] = function(body, token, path) sent = { body.decision, token, path }; return reply({ ok = true }) end,
	})
	r.client:step()
	H.eq(r.client.view.permission.id, "perm-1")
	r.client:answerPermission("allow")
	H.eq(sent[1], "allow")
	H.eq(sent[2], "tok")
	H.eq(sent[3], "/v1/permission/perm-1")
	H.eq(r.client.view.permission, nil)
end)

H.test("an already answered permission request just disappears", function()
	local r = connected({
		["GET /v1/status"] = function() return reply({ rev = 3, serverMs = 1_000_500, session = SESSION, agent = AGENT, permission = { id = "perm-1", kind = "edit", summary = "x" } }) end,
		["POST /v1/permission/:id"] = function() return reply({ error = "answered" }, 409) end,
	})
	r.client:step()
	r.client:answerPermission("deny")
	H.eq(r.client.view.permission, nil)
end)

H.test("disconnect tells the app and forgets the connection", function()
	local told
	local r = connected({ ["POST /v1/disconnect"] = function(_, token) told = token; return reply({ ok = true }) end })
	r.client:step()
	r.client:disconnect()
	H.eq(told, "tok")
	H.eq(r.client.view.phase, "idle")
	H.eq(r.stored.token, nil)
	H.eq(r.client.view.sessionId, nil)
	H.eq(r.client.want, false)
end)

H.test("a request that finishes after Disconnect is ignored", function()
	local r
	local armed = false
	r = connected({ ["GET /v1/status"] = function()
		if armed then
			r.client:disconnect()
		end
		return reply({ rev = 4, serverMs = 1_000_500, session = SESSION, agent = AGENT })
	end })
	armed = true
	r.client:step()
	H.eq(r.client.view.phase, "idle", "stale response did not bring the connection back")
end)

H.test("ping records latency and notices an ended connection", function()
	local r = connected({ ["GET /v1/ping"] = function() return reply({ ok = true }) end })
	r.client:step()
	r.client:ping()
	H.eq(r.client.view.latencyMs, 7)
	r.routes["GET /v1/ping"] = function() return reply({}, 401) end
	r.client:ping()
	H.eq(r.client.view.phase, "ended")
end)

H.test("onChange fires when the view changes", function()
	local r = connected()
	local n = 0
	r.client.onChange = function() n += 1 end
	r.client:step()
	H.truthy(n >= 1)
end)

return true
