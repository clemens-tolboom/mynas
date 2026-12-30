-- Compare the active IPv4 gateway on its actual interface, even with a hidden SSID.
local ipv4 = "State:/Network/Global/IPv4"

local function normalize(mac)
    local parts = {}
    for part in mac:gmatch("[^:]+") do
        if not part:match("^%x%x?$") then return nil end
        parts[#parts + 1] = string.format("%02x", tonumber(part, 16))
    end
    if #parts == 6 then return table.concat(parts, ":") end
end

local function gatewayMac(store)
    local state = store and store:contents(ipv4)
    local route = state and state[ipv4]
    local ip = route and route.Router
    if not ip or not ip:match("^%d+%.%d+%.%d+%.%d+$") then return nil end
    local output = hs.execute("/usr/sbin/arp -n " .. ip)
    for mac, interface in output:gmatch(" at ([%x:]+) on (%S+)") do
        if interface == route.PrimaryInterface then return normalize(mac) end
    end
end

return function(homeRouter)
    local home = normalize(homeRouter)
    local store = hs.network.configuration.open()
    local pending, alert

    local function show(retry)
        pending = nil
        local mac = gatewayMac(store)
        if not mac and retry then
            pending = hs.timer.doAfter(4, function() show(false) end)
            return
        end
        local name = hs.wifi.currentNetwork()
        if not name or name == "" or name == "<redacted>" then name = "name unavailable" end
        local status = "Router unavailable"
        if mac then status = mac == home and "Welcome home" or "Different router" end
        if alert then hs.alert.closeSpecific(alert) end
        alert = hs.alert.show("mynas • " .. status .. "\nWi-Fi: " .. name, 5)
    end

    local function changed()
        if pending then pending:stop() end
        pending = hs.timer.doAfter(2, function() show(true) end)
    end

    local wifi = hs.wifi.watcher.new(changed):start()
    if store then store:monitorKeys(ipv4):setCallback(changed):start() end
    changed()

    return function()
        if pending then pending:stop() end
        if alert then hs.alert.closeSpecific(alert) end
        wifi:stop()
        if store then store:stop() end
    end
end
