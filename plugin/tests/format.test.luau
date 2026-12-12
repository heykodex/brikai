--!nonstrict
local H = require("./harness")
local Format = require("../src/Format")

H.test("elapsed formats hours, minutes and seconds", function()
	H.eq(Format.elapsed(0), "00:00:00")
	H.eq(Format.elapsed(5_999), "00:00:05")
	H.eq(Format.elapsed(61_000), "00:01:01")
	H.eq(Format.elapsed(3_723_000), "01:02:03")
	H.eq(Format.elapsed(-500), "00:00:00", "never negative")
end)

H.test("latency, file counts and app names", function()
	H.eq(Format.latency(nil), "-")
	H.eq(Format.latency(0.2), "<1 ms")
	H.eq(Format.latency(12.6), "13 ms")
	H.eq(Format.files(1), "1 file")
	H.eq(Format.files(0), "0 files")
	H.eq(Format.files(3), "3 files")
	H.eq(Format.app("desktop", "0.1.0"), "Desktop app 0.1.0")
	H.eq(Format.app("web", nil), "Web app")
end)

return true
