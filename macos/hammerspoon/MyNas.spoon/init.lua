--- === MyNas ===
--- Display scheduler events and optionally recognize a home gateway.
local obj = {
    name = "MyNas",
    version = "1.0.2",
    author = "mynas contributors",
    license = "Unspecified",
}

function obj:init()
    self.message = dofile(self.spoonPath .. "notifications.lua")
    self.network = dofile(self.spoonPath .. "network.lua")
end

--- MyNas:open()
--- Launch or activate the user's app. Never pass URL arguments to the app.
function obj:open()
    if self.launch then return end
    local path = os.getenv("HOME") .. "/Applications/mynas.app"
    local function finished(code)
        self.launch = nil
        if code ~= 0 then hs.alert.show("Cannot open ~/Applications/mynas.app") end
    end
    self.launch = hs.task.new("/usr/bin/open", finished, {path})
    if not self.launch or not self.launch:start() then finished(1) end
end

--- MyNas:start() -> self
--- Listen for notifications and the Open MyNas action. Set homeRouter before starting
--- to also watch the default gateway and Wi-Fi.
function obj:start()
    if self.running then return self end
    hs.urlevent.bind("mynas", function(_, params)
        if params and params.action then
            if params.action == "open" then self:open() end
            return
        end
        local text = self.message(params or {})
        if not text then return end
        if self.alert then hs.alert.closeSpecific(self.alert) end
        self.alert = hs.alert.show("mynas • " .. text, 6)
    end)
    self.running = true
    if self.homeRouter then self.stopNetwork = self.network(self.homeRouter) end
    return self
end

--- MyNas:stop() -> self
--- Release the URL binding, watchers, pending checks and alerts.
function obj:stop()
    if not self.running then return self end
    hs.urlevent.bind("mynas", nil)
    if self.stopNetwork then self.stopNetwork() end
    if self.alert then hs.alert.closeSpecific(self.alert) end
    self.stopNetwork, self.alert, self.running = nil, nil, false
    return self
end

return obj
