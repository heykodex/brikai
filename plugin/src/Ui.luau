--!nonstrict
-- Status only. There is deliberately no text box here: prompts are written in the Brik AI app.
local Format = require("./Format")
local Theme = require("./Theme")
local Config = require("./Config")

local Ui = {}

local function make(className, props, parent)
	local inst = Instance.new(className)
	for k, v in props do
		inst[k] = v
	end
	inst.Parent = parent
	return inst
end

local function label(parent, text, props)
	local p = {
		BackgroundTransparency = 1,
		Text = text,
		Font = Theme.Font,
		TextSize = 13,
		TextColor3 = Theme.Text,
		TextXAlignment = Enum.TextXAlignment.Left,
	}
	for k, v in props or {} do
		p[k] = v
	end
	return make("TextLabel", p, parent)
end

local function card(parent, order)
	local frame = make("Frame", {
		AutomaticSize = Enum.AutomaticSize.Y,
		Size = UDim2.new(1, 0, 0, 0),
		BackgroundColor3 = Theme.Surface,
		BorderSizePixel = 0,
		LayoutOrder = order,
	}, parent)
	make("UICorner", { CornerRadius = UDim.new(0, 6) }, frame)
	make("UIStroke", { Color = Theme.Line, Thickness = 1, ApplyStrokeMode = Enum.ApplyStrokeMode.Border }, frame)
	make("UIPadding", { PaddingTop = UDim.new(0, 12), PaddingBottom = UDim.new(0, 12), PaddingLeft = UDim.new(0, 12), PaddingRight = UDim.new(0, 12) }, frame)
	make("UIListLayout", { Padding = UDim.new(0, 8), SortOrder = Enum.SortOrder.LayoutOrder }, frame)
	return frame
end

local function title(parent, text)
	return label(parent, text, { Font = Theme.FontBold, TextSize = 15, Size = UDim2.new(1, 0, 0, 20), LayoutOrder = 0 })
end

-- A row of "name ... value". With `dot`, the value is left aligned next to a status dot.
local function row(parent, name, order, dot)
	local frame = make("Frame", { Size = UDim2.new(1, 0, 0, 20), BackgroundTransparency = 1, LayoutOrder = order }, parent)
	label(frame, name, { Size = UDim2.new(0.4, 0, 1, 0), TextColor3 = Theme.Muted })
	local dotFrame = nil
	local valueProps = {
		Position = UDim2.new(0.4, 0, 0, 0),
		Size = UDim2.new(0.6, 0, 1, 0),
		TextXAlignment = Enum.TextXAlignment.Right,
		TextTruncate = Enum.TextTruncate.AtEnd,
	}
	if dot then
		valueProps.Position = UDim2.new(0.4, 16, 0, 0)
		valueProps.Size = UDim2.new(0.6, -16, 1, 0)
		valueProps.TextXAlignment = Enum.TextXAlignment.Left
		dotFrame = make("Frame", { Position = UDim2.new(0.4, 0, 0.5, -4), Size = UDim2.fromOffset(8, 8), BorderSizePixel = 0, BackgroundColor3 = Theme.Dim }, frame)
		make("UICorner", { CornerRadius = UDim.new(1, 0) }, dotFrame)
	end
	local value = label(frame, "-", valueProps)
	return { frame = frame, value = value, dot = dotFrame }
end

local function button(parent, text, solid, props)
	local b = make("TextButton", {
		Text = text,
		Font = Theme.FontBold,
		TextSize = 13,
		AutoButtonColor = true,
		Size = UDim2.new(1, 0, 0, 30),
		BackgroundColor3 = if solid then Theme.Text else Theme.Surface,
		TextColor3 = if solid then Theme.Ink else Theme.Text,
		BorderSizePixel = 0,
	}, parent)
	make("UICorner", { CornerRadius = UDim.new(0, 6) }, b)
	if not solid then
		make("UIStroke", { Color = Theme.Dim, Thickness = 1, ApplyStrokeMode = Enum.ApplyStrokeMode.Border }, b)
	end
	for k, v in props or {} do
		b[k] = v
	end
	return b
end

local CONNECTION = {
	connected = { "Connected", true },
	awaiting = { "Waiting for approval", false },
	searching = { "Looking for the app", false },
	reconnecting = { "Reconnecting", false },
	idle = { "Not connected", false },
	notfound = { "App not running", false },
	blocked = { "Blocked by Studio", false },
	incompatible = { "Version mismatch", false },
	denied = { "Declined", false },
	expired = { "Request expired", false },
	ended = { "Ended by the app", false },
}

local AGENT_STATE = { idle = "Idle", working = "Working", waiting = "Waiting for permission" }

function Ui.create(widget, client, now)
	local root = make("ScrollingFrame", {
		Size = UDim2.fromScale(1, 1),
		BackgroundColor3 = Theme.Background,
		BorderSizePixel = 0,
		ScrollBarThickness = 4,
		ScrollBarImageColor3 = Theme.Dim,
		CanvasSize = UDim2.new(),
		AutomaticCanvasSize = Enum.AutomaticSize.Y,
		ScrollingDirection = Enum.ScrollingDirection.Y,
	}, widget)
	make("UIListLayout", { Padding = UDim.new(0, 10), SortOrder = Enum.SortOrder.LayoutOrder }, root)
	make("UIPadding", { PaddingTop = UDim.new(0, 12), PaddingBottom = UDim.new(0, 12), PaddingLeft = UDim.new(0, 12), PaddingRight = UDim.new(0, 12) }, root)

	label(root, "Brik Connector", { Font = Theme.FontBold, TextSize = 20, Size = UDim2.new(1, 0, 0, 28), LayoutOrder = 1 })

	-- Permission request: shown here and in the app. Either one can answer.
	local perm = make("Frame", { AutomaticSize = Enum.AutomaticSize.Y, Size = UDim2.new(1, 0, 0, 0), BackgroundColor3 = Theme.Text, BorderSizePixel = 0, LayoutOrder = 2, Visible = false }, root)
	make("UICorner", { CornerRadius = UDim.new(0, 6) }, perm)
	make("UIPadding", { PaddingTop = UDim.new(0, 12), PaddingBottom = UDim.new(0, 12), PaddingLeft = UDim.new(0, 12), PaddingRight = UDim.new(0, 12) }, perm)
	make("UIListLayout", { Padding = UDim.new(0, 6), SortOrder = Enum.SortOrder.LayoutOrder }, perm)
	local permTitle = label(perm, "", { Font = Theme.FontBold, TextSize = 15, TextColor3 = Theme.Ink, Size = UDim2.new(1, 0, 0, 20), LayoutOrder = 1 })
	local permFile = label(perm, "", { Font = Theme.Mono, TextSize = 12, TextColor3 = Theme.Ink, Size = UDim2.new(1, 0, 0, 16), TextTruncate = Enum.TextTruncate.AtEnd, LayoutOrder = 2 })
	local permSummary = label(perm, "", { TextColor3 = Color3.fromHex("#404040"), Size = UDim2.new(1, 0, 0, 0), AutomaticSize = Enum.AutomaticSize.Y, TextWrapped = true, LayoutOrder = 3 })
	local permButtons = make("Frame", { Size = UDim2.new(1, 0, 0, 30), BackgroundTransparency = 1, LayoutOrder = 4 }, perm)
	make("UIListLayout", { FillDirection = Enum.FillDirection.Horizontal, Padding = UDim.new(0, 8), SortOrder = Enum.SortOrder.LayoutOrder }, permButtons)
	local allow = button(permButtons, "Allow", true, { Size = UDim2.new(0.5, -4, 1, 0), BackgroundColor3 = Theme.Ink, TextColor3 = Theme.Text, LayoutOrder = 1 })
	local deny = button(permButtons, "Deny", false, { Size = UDim2.new(0.5, -4, 1, 0), BackgroundColor3 = Theme.Text, TextColor3 = Theme.Ink, LayoutOrder = 2 })
	local denyStroke = deny:FindFirstChildOfClass("UIStroke")
	if denyStroke then
		denyStroke.Color = Theme.Ink
	end
	label(perm, "The same request is open in the Brik AI app. You can answer in either place.", { TextColor3 = Color3.fromHex("#404040"), TextSize = 12, Size = UDim2.new(1, 0, 0, 0), AutomaticSize = Enum.AutomaticSize.Y, TextWrapped = true, LayoutOrder = 5 })
	allow.Activated:Connect(function()
		client:answerPermission("allow")
	end)
	deny.Activated:Connect(function()
		client:answerPermission("deny")
	end)

	-- Pairing: Studio shows the code, the person approves in the app.
	local pair = card(root, 3)
	pair.Visible = false
	title(pair, "Approve in the Brik AI app")
	local pairCode = label(pair, "", { Font = Theme.Mono, TextSize = 34, Size = UDim2.new(1, 0, 0, 44), LayoutOrder = 1 })
	label(pair, "The app shows the same code. Approve only if they match.", { TextColor3 = Theme.Muted, TextSize = 12, Size = UDim2.new(1, 0, 0, 0), AutomaticSize = Enum.AutomaticSize.Y, TextWrapped = true, LayoutOrder = 2 })

	-- Agent card
	local agentCard = card(root, 4)
	title(agentCard, "Agent")
	local rAgent = row(agentCard, "Agent", 1)
	local rModel = row(agentCard, "Model", 2)
	local rState = row(agentCard, "Status", 3, true)
	local rEditing = row(agentCard, "Editing", 4)
	local rCount = row(agentCard, "Files edited", 5)
	local rRecent = label(agentCard, "", { TextColor3 = Theme.Muted, TextSize = 12, Size = UDim2.new(1, 0, 0, 0), AutomaticSize = Enum.AutomaticSize.Y, TextWrapped = true, LayoutOrder = 6, Visible = false })

	-- Connection card
	local connCard = card(root, 5)
	title(connCard, "Connection")
	local cStatus = row(connCard, "Status", 1, true)
	local cType = row(connCard, "Connection type", 2)
	local cApp = row(connCard, "Connected app", 3)
	local cId = row(connCard, "Connection ID", 4)
	local cElapsed = row(connCard, "Time elapsed", 5)
	local cLatency = row(connCard, "Latency", 6)
	local cPlace = row(connCard, "Studio place", 7)
	local cPlugin = row(connCard, "Plugin version", 8)
	local cMessage = label(connCard, "", { TextColor3 = Theme.Muted, TextSize = 12, Size = UDim2.new(1, 0, 0, 0), AutomaticSize = Enum.AutomaticSize.Y, TextWrapped = true, LayoutOrder = 9 })
	local action = button(connCard, "Connect", true, { LayoutOrder = 10 })
	action.Activated:Connect(function()
		local phase = client.view.phase
		if phase == "connected" or phase == "reconnecting" or phase == "awaiting" or phase == "searching" then
			client:disconnect()
		else
			client:connect()
		end
	end)

	local function setDot(r, on)
		if r.dot then
			r.dot.BackgroundColor3 = if on then Theme.Text else Theme.Dim
		end
	end

	local lastPermission = nil
	local ui = {}

	function ui.render()
		local v = client.view
		local connected = v.phase == "connected"

		-- permission
		local p = v.permission
		perm.Visible = p ~= nil
		if p then
			permTitle.Text = if p.kind == "edit" then "Brik wants to edit a file" else "Brik is asking for permission"
			permFile.Text = p.file or ""
			permFile.Visible = p.file ~= nil
			permSummary.Text = p.summary or ""
			if lastPermission ~= p.id then
				lastPermission = p.id
				widget.Enabled = true
			end
		else
			lastPermission = nil
		end

		-- pairing
		pair.Visible = v.phase == "awaiting"
		pairCode.Text = v.code or ""

		-- agent
		local a = v.agent
		rAgent.value.Text = if connected and a then a.name else "-"
		rModel.value.Text = if connected and a and a.model then a.model else "-"
		local stateText = if connected and a then (AGENT_STATE[a.state] or a.state) else "-"
		rState.value.Text = stateText
		setDot(rState, connected and a ~= nil and a.state ~= "idle")
		rEditing.value.Text = if connected and a and a.currentFile then a.currentFile else (if connected then "Nothing" else "-")
		rCount.value.Text = if connected and a then Format.files(a.filesEdited or 0) else "-"
		local recent = if connected and a then a.recentFiles else nil
		rRecent.Visible = recent ~= nil and #recent > 0
		rRecent.Text = if recent and #recent > 0 then "Recently edited: " .. table.concat(recent, ", ") else ""

		-- connection
		local info = CONNECTION[v.phase] or { v.phase, false }
		cStatus.value.Text = info[1]
		setDot(cStatus, info[2])
		cType.value.Text = if connected and v.host then ("Local (" .. v.host .. ")") else "-"
		cApp.value.Text = if connected then Format.app(v.appKind, v.appVersion) else "-"
		cId.value.Text = if connected and v.sessionId then v.sessionId else "-"
		local elapsed = client:elapsedMs()
		cElapsed.value.Text = if elapsed then Format.elapsed(elapsed) else "-"
		cLatency.value.Text = if connected then Format.latency(v.latencyMs) else "-"
		cPlace.value.Text = game.Name
		cPlugin.value.Text = Config.Version
		cMessage.Text = v.message or ""
		cMessage.Visible = (v.message or "") ~= "" and not connected
		action.Text = if (v.phase == "connected" or v.phase == "reconnecting") then "Disconnect" elseif (v.phase == "awaiting" or v.phase == "searching") then "Cancel" else "Connect"
		action.BackgroundColor3 = if connected then Theme.Surface else Theme.Text
		action.TextColor3 = if connected then Theme.Text else Theme.Ink
	end

	return ui
end

return Ui
