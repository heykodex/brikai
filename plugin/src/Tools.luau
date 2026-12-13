--!nonstrict
-- What the agent can do inside the open place. Every tool takes plain tables and returns plain tables, and nothing
-- here reaches Roblox except through `env`, so the logic is tested outside Studio. Reading is free. The two tools
-- that change the project are only called after the person has allowed them in the app or in Studio, and each one
-- is wrapped in a single undo step.
local Tools = {}

local MAX_SOURCE = 300000
local MAX_LIST = 300
local MAX_HITS = 40
local MAX_LINES_PER_HIT = 5
local SCRIPT_CLASSES = { Script = true, LocalScript = true, ModuleScript = true }

-- FNV-1a over the bytes, 32 bit. The multiply is split so every step stays exact in a double.
function Tools.hash(source)
	local h = 2166136261
	for i = 1, #source do
		h = bit32.bxor(h, string.byte(source, i))
		h = ((h % 256) * 16777216 + h * 403) % 4294967296
	end
	return string.format("%08x-%d", h, #source)
end

local function lineCount(s)
	if s == "" then
		return 0
	end
	local _, n = string.gsub(s, "\n", "")
	return n + (if string.sub(s, -1) == "\n" then 0 else 1)
end

local function addressable(name)
	return name ~= "" and not string.find(name, "/", 1, true)
end

function Tools.new(env)
	local game = env.game
	local self = {}

	local function isScript(inst)
		return inst:IsA("LuaSourceContainer")
	end

	local function pathOf(inst)
		local names = {}
		local cur = inst
		while cur and cur ~= game do
			table.insert(names, 1, cur.Name)
			cur = cur.Parent
		end
		return table.concat(names, "/")
	end

	-- Walks a slash-separated path from the DataModel. Refuses names it cannot tell apart.
	local function resolve(path)
		if type(path) ~= "string" then
			return nil, "A path is required."
		end
		local node = game
		if path == "" then
			return node
		end
		for part in string.gmatch(path, "[^/]+") do
			local found, count = nil, 0
			for _, child in ipairs(node:GetChildren()) do
				if child.Name == part then
					count += 1
					found = found or child
				end
			end
			if count == 0 then
				return nil, string.format("Nothing named %q at %s.", part, if node == game then "the top level" else pathOf(node))
			end
			if count > 1 then
				return nil, string.format("%d objects are named %q here, so the path is ambiguous. Ask the user to rename one.", count, part)
			end
			node = found
		end
		return node
	end

	local function readSource(script)
		if env.editor then
			local ok, doc = pcall(function()
				return env.editor:FindScriptDocument(script)
			end)
			if ok and doc then
				local okText, text = pcall(function()
					return doc:GetText()
				end)
				if okText and type(text) == "string" then
					return text
				end
			end
		end
		return script.Source
	end

	local function writeSource(script, source)
		if env.editor then
			local ok = pcall(function()
				env.editor:UpdateSourceAsync(script, function()
					return source
				end)
			end)
			if ok then
				return
			end
		end
		script.Source = source
	end

	local function recording(label, work)
		local id = env.history:TryBeginRecording(label)
		local ok, result, err = pcall(work)
		if id then
			env.history:FinishRecording(id, if ok and result then env.commit else env.cancel)
		end
		if not ok then
			return nil, "Studio refused the change: " .. tostring(result)
		end
		return result, err
	end

	local function scriptAt(path)
		local inst, err = resolve(path)
		if not inst then
			return nil, err
		end
		if inst == game or not isScript(inst) then
			return nil, string.format("%s is a %s, not a script.", path, inst.ClassName)
		end
		return inst
	end

	-- ---- reading -----------------------------------------------------------------------------------------------

	function self.list_tree(args)
		local root, err = resolve(args.path or "")
		if not root then
			return nil, err
		end
		local depth = math.clamp(math.floor(tonumber(args.depth) or 2), 1, 4)
		local out, count, cut = {}, 0, false
		local function walk(node, level)
			local seen = {}
			for _, child in ipairs(node:GetChildren()) do
				seen[child.Name] = (seen[child.Name] or 0) + 1
			end
			for _, child in ipairs(node:GetChildren()) do
				if count >= MAX_LIST then
					cut = true
					return
				end
				count += 1
				local entry = { path = pathOf(child), className = child.ClassName, isScript = isScript(child) }
				if seen[child.Name] > 1 or not addressable(child.Name) then
					entry.ambiguous = true
				end
				table.insert(out, entry)
				if level < depth then
					walk(child, level + 1)
				end
			end
		end
		walk(root, 1)
		return { path = args.path or "", items = out, truncated = cut }
	end

	function self.read_script(args)
		local script, err = scriptAt(args.path)
		if not script then
			return nil, err
		end
		local source = readSource(script)
		if #source > MAX_SOURCE then
			return nil, string.format("%s is %d characters, which is more than Brik can read at once.", args.path, #source)
		end
		return {
			path = args.path,
			className = script.ClassName,
			source = source,
			hash = Tools.hash(source),
			lineCount = lineCount(source),
		}
	end

	function self.search_scripts(args)
		local query = args.query
		if type(query) ~= "string" or query == "" then
			return nil, "A search text is required."
		end
		local needle = string.lower(query)
		local hits, scanned, cut = {}, 0, false
		for _, inst in ipairs(game:GetDescendants()) do
			scanned += 1
			if env.yield and scanned % 400 == 0 then
				env.yield()
			end
			if isScript(inst) then
				local source = readSource(inst)
				if string.find(string.lower(source), needle, 1, true) then
					if #hits >= MAX_HITS then
						cut = true
						break
					end
					local matches, n = {}, 0
					for line in string.gmatch(source .. "\n", "(.-)\n") do
						n += 1
						if string.find(string.lower(line), needle, 1, true) then
							table.insert(matches, { line = n, text = string.sub(line, 1, 200) })
							if #matches >= MAX_LINES_PER_HIT then
								break
							end
						end
					end
					table.insert(hits, { path = pathOf(inst), matches = matches })
				end
			end
		end
		return { query = query, hits = hits, truncated = cut }
	end

	function self.get_selection()
		local items = {}
		for i, inst in ipairs(env.selection:Get()) do
			if i > 50 then
				break
			end
			table.insert(items, { path = pathOf(inst), className = inst.ClassName, isScript = isScript(inst) })
		end
		return { items = items }
	end

	-- ---- changing ----------------------------------------------------------------------------------------------

	function self.update_script(args)
		local script, err = scriptAt(args.path)
		if not script then
			return nil, err
		end
		if type(args.source) ~= "string" then
			return nil, "The new source is missing."
		end
		if #args.source > MAX_SOURCE then
			return nil, "The new source is too large."
		end
		local current = readSource(script)
		if type(args.base_hash) ~= "string" or Tools.hash(current) ~= args.base_hash then
			return nil, "The script changed since Brik read it, so nothing was changed. Read it again."
		end
		local done, failure = recording("Brik: edit " .. script.Name, function()
			writeSource(script, args.source)
			return true
		end)
		if not done then
			return nil, failure
		end
		local after = readSource(script)
		return { path = args.path, hash = Tools.hash(after), lineCount = lineCount(after) }
	end

	function self.create_script(args)
		if not SCRIPT_CLASSES[args.class_name] then
			return nil, "class_name must be Script, LocalScript or ModuleScript."
		end
		local name = args.name
		if type(name) ~= "string" or #name == 0 or #name > 100 or not addressable(name) or string.find(name, "%c") then
			return nil, "The script needs a name of 1 to 100 characters without a slash."
		end
		if type(args.source) ~= "string" or #args.source > MAX_SOURCE then
			return nil, "The source is missing or too large."
		end
		local parent, err = resolve(args.parent)
		if not parent then
			return nil, err
		end
		if parent == game then
			return nil, "Put the script inside a service such as ServerScriptService, not at the top level."
		end
		for _, child in ipairs(parent:GetChildren()) do
			if child.Name == name then
				return nil, string.format("%s already contains something named %q.", args.parent, name)
			end
		end
		local created, failure = recording("Brik: create " .. name, function()
			local inst = env.newInstance(args.class_name)
			inst.Name = name
			inst.Source = args.source
			inst.Parent = parent
			return inst
		end)
		if not created then
			return nil, failure
		end
		return { path = pathOf(created), className = args.class_name, hash = Tools.hash(args.source), lineCount = lineCount(args.source) }
	end

	-- Runs a tool by name. Returns ok, value or ok, message.
	function self.run(name, args)
		local tool = ({
			list_tree = self.list_tree,
			read_script = self.read_script,
			search_scripts = self.search_scripts,
			get_selection = self.get_selection,
			update_script = self.update_script,
			create_script = self.create_script,
		})[name]
		if not tool then
			return false, "Brik Connector does not have a tool named " .. tostring(name) .. "."
		end
		local ok, value, err = pcall(tool, if type(args) == "table" then args else {})
		if not ok then
			return false, "Something went wrong in Studio: " .. tostring(value)
		end
		if value == nil then
			return false, err or "The tool failed."
		end
		return true, value
	end

	return self
end

return Tools
