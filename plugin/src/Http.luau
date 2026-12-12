--!nonstrict
-- Wraps HttpService:RequestAsync so the rest of the plugin deals in plain tables and never throws.

return function(HttpService)
	return function(method, url, body, token)
		local headers = { ["Content-Type"] = "application/json" }
		if token then
			headers["Authorization"] = "Bearer " .. token
		end
		local payload = nil
		if method ~= "GET" then
			payload = HttpService:JSONEncode(body or {})
		end
		local started = os.clock()
		local ok, res = pcall(function()
			return HttpService:RequestAsync({ Url = url, Method = method, Headers = headers, Body = payload })
		end)
		local ms = (os.clock() - started) * 1000
		if not ok then
			return { ok = false, status = 0, err = tostring(res), ms = ms }
		end
		local data = nil
		if res.Body and #res.Body > 0 then
			local decoded, value = pcall(function()
				return HttpService:JSONDecode(res.Body)
			end)
			if decoded then
				data = value
			end
		end
		return { ok = res.Success, status = res.StatusCode, data = data, ms = ms }
	end
end
