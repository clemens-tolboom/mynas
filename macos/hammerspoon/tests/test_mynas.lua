-- Run with lua macos/hammerspoon/tests/test_mynas.lua. No GUI or actual backups.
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
local path = "macos/hammerspoon/MyNas.spoon/"
local spoon = dofile(path .. "init.lua")
spoon.spoonPath = path
spoon:init()
assert(not handler and not shown)
assert(spoon:start() == spoon)
local first = handler
spoon:start()
assert(first == handler)
local message = spoon.message
local opened = 0
hs.task = {new = function(program, done, args)
    assert(program == "/usr/bin/open")
    assert(#args == 1 and args[1] == os.getenv("HOME") .. "/Applications/mynas.app")
    return {start = function()
        opened = opened + 1
        done(0)
        return true
    end}
end}
handler("mynas", {action="open", path="/other.app", args="backup --all"})
handler("mynas", {action="backup"})
assert(opened == 1 and not shown)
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
for _, event in ipairs({"schedule", "connected", "accessible"}) do
    assert(message({event=event}))
end
assert(message({event="due", count="3"}) == "Backups due: 3")
handler("mynas", {event="source_start", source="device/mac-mini"})
assert(shown == "mynas • device/mac-mini started")
assert(message({event="source_done", source="device/mac-mini", seconds="70"}) == "device/mac-mini completed in 1:10")
assert(message({event="source_failed", source="cloud/photos", seconds="9"}) == "cloud/photos failed in 0:09")
assert(not message({event="source_start", source="cloud/../photos"}))
assert(not message({event="source_done", source="cloud/photos"}))
spoon:stop():stop()
assert(not handler)

-- Exercise router alerts without real Wi-Fi, timers, or ARP.
local callback, tick, stopped = nil, nil, 0
local interface = "en1"
local store = {}
function store:contents(key) return {[key]={Router="192.0.2.1", PrimaryInterface="en1"}} end
function store:monitorKeys(key) assert(key == "State:/Network/Global/IPv4"); return self end
function store:setCallback(fn) callback = fn; return self end
function store:start() return self end
function store:stop() stopped = stopped + 1 end
hs.network = {configuration={open=function() return store end}}
hs.wifi = {currentNetwork=function() return nil end, watcher={new=function() return store end}}
hs.timer = {doAfter=function(_, fn)
    tick = fn
    return {stop=function() tick = nil end}
end}
hs.execute = function(cmd)
    assert(cmd == "/usr/sbin/arp -n 192.0.2.1")
    return "? (192.0.2.1) at 2:0:0:0:0:ab on " .. interface .. " ifscope"
end
spoon.homeRouter = "02:00:00:00:00:AB"
spoon:start()
tick()
assert(shown:find("Welcome home") and shown:find("name unavailable"))
interface = "en2"
callback()
tick()
tick()
assert(shown:find("Router unavailable"))
callback()
spoon:stop()
assert(not handler and not tick and stopped == 2)
print("MyNas Spoon checks passed")
