-- Run with lua macos/test_mynas_notify.lua. No GUI or actual backups.
local handler, shown
hs = {
    urlevent = {bind = function(event, fn)
        assert(event == "mynas")
        handler = fn
    end},
    alert = {
        show = function(text) shown = text; return "test-alert" end,
        closeSpecific = function(id) assert(id == "test-alert") end,
    },
}
local message = dofile("macos/mynas_notify.lua")
handler("mynas", {})
assert(shown:find("Notifications are working"))
handler("mynas", {event="running", count="2"})
assert(shown:find("Backup in progress") and shown:find("2 sources"))
assert(message({event="preview", count="1"}):find("1 source due"))
assert(message({event="done", count="1", ok="1", seconds="70"}):find("1:10"))
assert(message({event="failed", count="5", ok="4", seconds="15"}):find("4 of 5"))
assert(not message({event="running", count="oops"}))
assert(not message({event="done", count="1", ok="2", seconds="10"}))
assert(not message({event="run"}))
