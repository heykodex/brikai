--!nonstrict
local H = require("./harness")
local Fake = require("./fakegame")
local Tools = require("../src/Tools")
local Jobs = require("../src/Jobs")

local function world()
	local game = Fake.new("DataModel", "Game")
	local sss = Fake.child(game, "ServerScriptService", "ServerScriptService")
	local coins = Fake.child(sss, "Script", "CoinService", { Source = "local coins = 0\ncoins += 1\nprint(coins)\n" })
	local mods = Fake.child(game, "ReplicatedStorage", "ReplicatedStorage")
	local util = Fake.child(mods, "ModuleScript", "Util", { Source = "return {}" })
	Fake.child(game, "Workspace", "Workspace")
	local env = Fake.env(game)
	return Tools.new(env), env, { game = game, sss = sss, coins = coins, mods = mods, util = util }
end

H.test("hash matches the FNV-1a test vectors and notices any change", function()
	H.eq(Tools.hash("a"), "e40c292c-1")
	H.eq(Tools.hash("foobar"), "bf9cf968-6")
	H.eq(Tools.hash(""), "811c9dc5-0")
	H.truthy(Tools.hash("print(1)") ~= Tools.hash("print(2)"))
end)

H.test("list_tree shows the top level, then deeper levels on request", function()
	local t = world()
	local top = t.list_tree({})
	H.eq(#top.items, 5, "services plus their children at depth 2")
	local only = t.list_tree({ depth = 1 })
	H.eq(#only.items, 3)
	H.eq(only.items[1].path, "ServerScriptService")
	local inner = t.list_tree({ path = "ServerScriptService" })
	H.eq(inner.items[1].path, "ServerScriptService/CoinService")
	H.eq(inner.items[1].isScript, true)
end)

H.test("list_tree flags names it cannot address and stops at a limit", function()
	local t, _, w = world()
	Fake.child(w.sss, "Script", "Dup")
	Fake.child(w.sss, "Script", "Dup")
	Fake.child(w.sss, "Script", "a/b")
	local r = t.list_tree({ path = "ServerScriptService" })
	local flagged = 0
	for _, i in ipairs(r.items) do
		if i.ambiguous then
			flagged += 1
		end
	end
	H.eq(flagged, 3)
	for i = 1, 400 do
		Fake.child(w.mods, "Folder", "F" .. i)
	end
	local big = t.list_tree({ path = "ReplicatedStorage", depth = 1 })
	H.eq(#big.items, 300)
	H.eq(big.truncated, true)
end)

H.test("read_script returns the source, a hash and the line count", function()
	local t = world()
	local r = t.read_script({ path = "ServerScriptService/CoinService" })
	H.eq(r.className, "Script")
	H.eq(r.lineCount, 3)
	H.eq(r.hash, Tools.hash(r.source))
end)

H.test("read_script prefers what is open in the editor over the saved source", function()
	local game = Fake.new("DataModel", "Game")
	local s = Fake.child(game, "Script", "S", { Source = "saved" })
	local env = Fake.env(game, { editor = {
		FindScriptDocument = function()
			return { GetText = function()
				return "unsaved"
			end }
		end,
	} })
	H.eq(Tools.new(env).read_script({ path = "S" }).source, "unsaved")
	H.eq(s.Source, "saved")
end)

H.test("run reports readable errors for a missing path, a non-script and an unknown tool", function()
	local t = world()
	local ok, msg = t.run("read_script", { path = "ServerScriptService/Nope" })
	H.eq(ok, false)
	H.truthy(string.find(msg, "Nothing named \"Nope\""), msg)
	ok, msg = t.run("read_script", { path = "Workspace" })
	H.truthy(string.find(msg, "not a script"), msg)
	ok, msg = t.run("read_script", { path = "Workspace/../x" })
	H.eq(ok, false)
	ok, msg = t.run("format_disk", {})
	H.truthy(string.find(msg, "does not have a tool"), msg)
	ok, msg = t.run("read_script", nil)
	H.eq(ok, false)
end)

H.test("ambiguous paths are refused rather than guessed", function()
	local t, _, w = world()
	Fake.child(w.sss, "Script", "Twin")
	Fake.child(w.sss, "Script", "Twin")
	local ok, msg = t.run("read_script", { path = "ServerScriptService/Twin" })
	H.eq(ok, false)
	H.truthy(string.find(msg, "ambiguous"), msg)
end)

H.test("search_scripts finds matching lines in any script, ignoring case", function()
	local t = world()
	local r = t.search_scripts({ query = "COINS +=" })
	H.eq(#r.hits, 1)
	H.eq(r.hits[1].path, "ServerScriptService/CoinService")
	H.eq(r.hits[1].matches[1].line, 2)
	H.eq(#t.search_scripts({ query = "zzz" }).hits, 0)
	local ok = t.run("search_scripts", { query = "" })
	H.eq(ok, false)
end)

H.test("get_selection lists what is selected", function()
	local t, env, w = world()
	env.selection.selected = { w.coins, w.mods }
	local r = t.get_selection()
	H.eq(#r.items, 2)
	H.eq(r.items[1].isScript, true)
	H.eq(r.items[2].path, "ReplicatedStorage")
end)

H.test("update_script changes the source in one undo step", function()
	local t, env, w = world()
	local read = t.read_script({ path = "ServerScriptService/CoinService" })
	local ok, r = t.run("update_script", { path = "ServerScriptService/CoinService", source = "print('new')", base_hash = read.hash })
	H.eq(ok, true)
	H.eq(w.coins.Source, "print('new')")
	H.eq(r.hash, Tools.hash("print('new')"))
	H.eq(#env.history.log, 2)
	H.eq(env.history.log[1], "begin Brik: edit CoinService")
	H.eq(env.history.log[2], "finish commit")
end)

H.test("update_script goes through the editor when there is one", function()
	local game = Fake.new("DataModel", "Game")
	local s = Fake.child(game, "Script", "S", { Source = "old" })
	local used = false
	local env = Fake.env(game, { editor = {
		FindScriptDocument = function()
			return nil
		end,
		UpdateSourceAsync = function(_, script, transform)
			used = true
			script.Source = transform(script.Source)
		end,
	} })
	local ok = Tools.new(env).run("update_script", { path = "S", source = "new", base_hash = Tools.hash("old") })
	H.eq(ok, true)
	H.eq(used, true)
	H.eq(s.Source, "new")
end)

H.test("update_script refuses when the script changed after it was read", function()
	local t, env, w = world()
	local read = t.read_script({ path = "ServerScriptService/CoinService" })
	w.coins.Source = "someone edited this"
	local ok, msg = t.run("update_script", { path = "ServerScriptService/CoinService", source = "x", base_hash = read.hash })
	H.eq(ok, false)
	H.truthy(string.find(msg, "changed since Brik read it"), msg)
	H.eq(w.coins.Source, "someone edited this")
	H.eq(#env.history.log, 0, "nothing is recorded when nothing is attempted")
	ok = t.run("update_script", { path = "ServerScriptService/CoinService", source = "x" })
	H.eq(ok, false, "a missing hash is refused too")
end)

H.test("a failed write is cancelled so it leaves no half-done undo step", function()
	local game = Fake.new("DataModel", "Game")
	local s = Fake.child(game, "Script", "S", { Source = "old" })
	local env = Fake.env(game, { editor = {
		FindScriptDocument = function()
			return nil
		end,
		UpdateSourceAsync = function()
			error("editor busy")
		end,
	} })
	-- The fallback path assigns Source, so make that fail as well.
	local meta = getmetatable(s)
	local original = meta.__newindex
	meta.__newindex = function(t, k, v)
		if k == "Source" then
			error("read only")
		end
		original(t, k, v)
	end
	local ok, msg = Tools.new(env).run("update_script", { path = "S", source = "new", base_hash = Tools.hash("old") })
	meta.__newindex = original
	H.eq(ok, false)
	H.truthy(string.find(msg, "Studio refused the change"), msg)
	H.eq(env.history.log[2], "finish cancel")
end)

H.test("create_script adds a script under the parent in one undo step", function()
	local t, env, w = world()
	local ok, r = t.run("create_script", { parent = "ServerScriptService", name = "Spawner", class_name = "Script", source = "print(1)\nprint(2)" })
	H.eq(ok, true)
	H.eq(r.path, "ServerScriptService/Spawner")
	H.eq(r.lineCount, 2)
	local made = w.sss:GetChildren()[2]
	H.eq(made.Name, "Spawner")
	H.eq(made.Source, "print(1)\nprint(2)")
	H.eq(env.history.log[2], "finish commit")
end)

H.test("create_script refuses bad classes, names, parents and duplicates", function()
	local t = world()
	local function fails(args, text)
		local ok, msg = t.run("create_script", args)
		H.eq(ok, false, text)
		return msg
	end
	fails({ parent = "ServerScriptService", name = "X", class_name = "Part", source = "" }, "class")
	fails({ parent = "ServerScriptService", name = "a/b", class_name = "Script", source = "" }, "slash")
	fails({ parent = "ServerScriptService", name = "", class_name = "Script", source = "" }, "empty name")
	fails({ parent = "Nope", name = "X", class_name = "Script", source = "" }, "parent")
	fails({ parent = "", name = "X", class_name = "Script", source = "" }, "top level")
	H.truthy(string.find(fails({ parent = "ServerScriptService", name = "CoinService", class_name = "Script", source = "" }, "dup"), "already contains"))
end)

H.test("jobs run a command and post the result", function()
	local t = world()
	local calls = {}
	local jobs = Jobs.new({
		client = { session = function()
			return { token = "tok", port = 38917 }
		end },
		tools = t,
		request = function(method, url, body, token)
			table.insert(calls, { method = method, url = url, body = body, token = token })
			if method == "GET" then
				return { ok = true, status = 200, data = { command = { id = "job-1", name = "read_script", args = { path = "ServerScriptService/CoinService" } } } }
			end
			return { ok = true, status = 200 }
		end,
	})
	H.eq(jobs:step(), 0)
	H.eq(calls[1].url, "http://127.0.0.1:38917/v1/commands?wait=20")
	H.eq(calls[1].token, "tok")
	H.eq(calls[2].url, "http://127.0.0.1:38917/v1/results/job-1")
	H.eq(calls[2].body.ok, true)
	H.eq(calls[2].body.value.className, "Script")
end)

H.test("jobs report a tool failure back instead of dropping it", function()
	local t = world()
	local posted
	local jobs = Jobs.new({
		client = { session = function()
			return { token = "tok", port = 1 }
		end },
		tools = t,
		request = function(method, _, body)
			if method == "GET" then
				return { ok = true, status = 200, data = { command = { id = "j", name = "read_script", args = { path = "Nope" } } } }
			end
			posted = body
			return { ok = true, status = 200 }
		end,
	})
	jobs:step()
	H.eq(posted.ok, false)
	H.truthy(string.find(posted.error, "Nothing named"), posted.error)
end)

H.test("jobs do nothing without a connection and back off when the app errors", function()
	local asked = false
	local idle = Jobs.new({ client = { session = function()
		return nil
	end }, tools = {}, request = function()
		asked = true
	end })
	H.eq(idle:step(), 1)
	H.eq(asked, false)
	local function jobsAnswering(r)
		return Jobs.new({ client = { session = function()
			return { token = "t", port = 1 }
		end }, tools = {}, request = function()
			return r
		end })
	end
	H.eq(jobsAnswering({ ok = false, status = 0 }):step(), 2)
	H.eq(jobsAnswering({ ok = false, status = 401 }):step(), 1)
	H.eq(jobsAnswering({ ok = true, status = 200, data = { command = nil } }):step(), 0.05)
end)

return true
