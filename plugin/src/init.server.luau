--!nonstrict
-- Brik Connector for Roblox Studio. Entry point.
local HttpService = game:GetService("HttpService")

local Client = require("./Client")
local Config = require("./Config")
local Http = require("./Http")
local Jobs = require("./Jobs")
local Tools = require("./Tools")
local Ui = require("./Ui")

if not plugin then
	return
end

local function nowMs()
	return DateTime.now().UnixTimestampMillis
end

local client = Client.new({
	request = Http(HttpService),
	now = nowMs,
	storage = {
		get = function(key)
			return plugin:GetSetting("brikai." .. key)
		end,
		set = function(key, value)
			plugin:SetSetting("brikai." .. key, value)
		end,
	},
	studio = function()
		local ok, studioVersion = pcall(version)
		return { placeName = game.Name, placeId = game.PlaceId, studioVersion = if ok then studioVersion else "" }
	end,
})

local tools = Tools.new({
	game = game,
	editor = game:GetService("ScriptEditorService"),
	history = game:GetService("ChangeHistoryService"),
	selection = game:GetService("Selection"),
	newInstance = function(className)
		return Instance.new(className)
	end,
	commit = Enum.FinishRecordingOperation.Commit,
	cancel = Enum.FinishRecordingOperation.Cancel,
	yield = task.wait,
})
local jobs = Jobs.new({ client = client, request = Http(HttpService), tools = tools })

local widget = plugin:CreateDockWidgetPluginGui(
	"BrikConnector",
	DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Right, false, false, 320, 560, 260, 360)
)
widget.Title = "Brik Connector"
widget.Name = "BrikConnector"

local toolbar = plugin:CreateToolbar("Brik Connector")
local button = toolbar:CreateButton("BrikConnectorStatus", "Show the Brik Connector status", "", "Brik Connector")
button.ClickableWhenViewportHidden = true
button:SetActive(widget.Enabled)
button.Click:Connect(function()
	widget.Enabled = not widget.Enabled
end)
widget:GetPropertyChangedSignal("Enabled"):Connect(function()
	button:SetActive(widget.Enabled)
end)

local ui = Ui.create(widget, client, nowMs)
client.onChange = ui.render
ui.render()

local stopped = false
plugin.Unloading:Connect(function()
	stopped = true
end)

-- Connection loop: each step makes at most one request and says how long to wait before the next.
task.spawn(function()
	while not stopped do
		local ok, wait = pcall(function()
			return client:step()
		end)
		if not ok then
			warn("[Brik Connector] " .. tostring(wait))
			wait = Config.RetryDelaySeconds
		end
		task.wait(math.max(wait, 0.05))
	end
end)

-- Job loop: the app asks for reads and approved edits, this answers them.
task.spawn(function()
	while not stopped do
		local ok, wait = pcall(function()
			return jobs:step()
		end)
		if not ok then
			warn("[Brik Connector] " .. tostring(wait))
			wait = Config.RetryDelaySeconds
		end
		task.wait(math.max(wait, 0.05))
	end
end)

-- Keeps the elapsed time ticking and measures latency.
task.spawn(function()
	local sincePing = 0
	while not stopped do
		task.wait(1)
		sincePing += 1
		if sincePing >= Config.PingIntervalSeconds then
			sincePing = 0
			pcall(function()
				client:ping()
			end)
		end
		pcall(ui.render)
	end
end)
