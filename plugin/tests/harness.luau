--!nonstrict
local Harness = {}
local failed, passed = 0, 0

function Harness.test(name, fn)
	local ok, err = pcall(fn)
	if ok then
		passed += 1
		print("  ok   " .. name)
	else
		failed += 1
		print("  FAIL " .. name .. "\n       " .. tostring(err))
	end
end

function Harness.eq(actual, expected, msg)
	if actual ~= expected then
		error(string.format("%s: expected %s, got %s", msg or "values differ", tostring(expected), tostring(actual)), 2)
	end
end

function Harness.truthy(v, msg)
	if not v then
		error(msg or "expected a truthy value", 2)
	end
end

function Harness.summary()
	print(string.format("%d passed, %d failed", passed, failed))
	if failed > 0 then
		error("tests failed")
	end
end

return Harness
