--!nonstrict
local H = require("./harness")
print("Format")
require("./format.test")
print("Client")
require("./client.test")
H.summary()
