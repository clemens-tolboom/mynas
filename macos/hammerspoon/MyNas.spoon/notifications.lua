-- Display only. URL parameters cannot start a backup or run a command.
local messages = {
    schedule = "Schedule check started",
    connected = "Network accepted",
    accessible = "NAS accessible",
    test = "Notifications are working",
    network = "Skipped • Network requirement not met",
    busy = "Skipped • Another transfer is running",
    locked = "Skipped • Another scheduler is running",
    idle = "No backups due",
    nas = "Check failed • Cannot read the NAS",
    error = "Scheduler failed • Check Terminal",
    interrupted = "Scheduler interrupted",
    invalid = "Backup result unavailable • Check Terminal",
    preview_failed = "Preview failed • Check Terminal",
}

local function number(value)
    if type(value) == "string" and value:match("^%d+$") and #value <= 9 then
        return tonumber(value)
    end
end

local function message(params)
    local event = params.event or "test"
    if messages[event] then return messages[event] end
    if event == "source_start" or event == "source_done" or event == "source_failed" then
        local source = params.source
        if type(source) ~= "string" then return end
        local kind = source:match("^([a-z]+)/[a-z0-9][a-z0-9%-]*$")
        if kind ~= "device" and kind ~= "cloud" then return end
        if event == "source_start" then return source .. " started" end
        local seconds = number(params.seconds)
        if not seconds then return end
        local status = event == "source_done" and "completed" or "failed"
        return string.format("%s %s in %d:%02d", source, status, seconds // 60, seconds % 60)
    end
    local count = number(params.count)
    if not count then return end
    local sources = count .. (count == 1 and " source" or " sources")
    if event == "due" then return "Backups due: " .. count end
    if event == "preview" then return "Preview only • " .. sources .. " due" end
    if event == "check" then return "Checks passed • " .. sources .. " due" end
    if event == "running" then return "Backup in progress • " .. sources end
    if event ~= "done" and event ~= "failed" then return end
    local ok, seconds = number(params.ok), number(params.seconds)
    if not ok or ok > count or not seconds then return end
    local title = event == "done" and "Backup completed" or "Backup failed"
    local duration = string.format("%d:%02d", seconds // 60, seconds % 60)
    return string.format("%s\n%d of %d succeeded • %s min:sec", title, ok, count, duration)
end

return message
