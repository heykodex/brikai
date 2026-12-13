--!nonstrict
-- A tiny stand-in for the parts of the Roblox DataModel the tools touch.
local Fake = {}

local SCRIPTS = { Script = true, LocalScript = true, ModuleScript = true }

local Instance = {}

function Instance.__index(t, k)
	local m = rawget(Instance, k)
	if m then
		return m
	end
	return rawget(t, "_props")[k]
end

function Instance.__newindex(t, k, v)
	if k == "Parent" then
		local old = rawget(t, "_props").Parent
		if old then
			for i, c in ipairs(old._children) do
				if c == t then
					table.remove(old._children, i)
					break
				end
			end
		end
		rawget(t, "_props").Parent = v
		if v then
			table.insert(v._children, t)
		end
	else
		rawget(t, "_props")[k] = v
	end
end

function Instance:GetChildren()
	return table.clone(self._children)
end

function Instance:GetDescendants()
	local out = {}
	local function walk(n)
		for _, c in ipairs(n._children) do
			table.insert(out, c)
			walk(c)
		end
	end
	walk(self)
	return out
end

function Instance:IsA(class)
	if self.ClassName == class or class == "Instance" then
		return true
	end
	return class == "LuaSourceContainer" and SCRIPTS[self.ClassName] == true
end

function Fake.new(className, name, props)
	local inst = setmetatable({ _children = {}, _props = { ClassName = className, Name = name } }, Instance)
	for k, v in pairs(props or {}) do
		inst._props[k] = v
	end
	if SCRIPTS[className] and inst._props.Source == nil then
		inst._props.Source = ""
	end
	return inst
end

function Fake.child(parent, className, name, props)
	local c = Fake.new(className, name, props)
	c.Parent = parent
	return c
end

-- Services and recordings.
function Fake.env(game, extra)
	local env = {
		game = game,
		selection = { selected = {}, Get = function(self)
			return self.selected
		end },
		history = {
			log = {},
			TryBeginRecording = function(self, label)
				table.insert(self.log, "begin " .. label)
				return #self.log
			end,
			FinishRecording = function(self, id, op)
				table.insert(self.log, "finish " .. tostring(op))
			end,
		},
		newInstance = function(class)
			return Fake.new(class, class)
		end,
		commit = "commit",
		cancel = "cancel",
	}
	for k, v in pairs(extra or {}) do
		env[k] = v
	end
	return env
end

return Fake
