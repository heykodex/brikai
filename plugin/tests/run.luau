--!nonstrict
local H = require("./harness")
print("Format")
require("./format.test")
print("Client")
require("./client.test")
print("Tools")
require("./tools.test")
H.summary()
