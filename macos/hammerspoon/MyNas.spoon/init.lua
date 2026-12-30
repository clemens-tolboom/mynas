--- === MyNas ===
--- Display scheduler events and optionally recognize a home gateway.
local obj = {
    name = "MyNas",
    version = "1.0.0",
    author = "mynas contributors",
    license = "Unspecified",
}

function obj:init()
    self.message = dofile(self.spoonPath .. "notifications.lua")
    self.network = dofile(self.spoonPath .. "network.lua")
end

--- MyNas:start() -> self
--- Listen for display-only mynas URLs. Set homeRouter before starting
--- to also watch the default gateway and Wi-Fi.
function obj:start()
    if self.running then return self end
    hs.urlevent.bind("mynas", function(_, params)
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
