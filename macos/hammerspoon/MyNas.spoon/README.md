# MyNas

Show scheduler alerts with Hammerspoon. The mynas Mac app is optional.
This Spoon never starts backups or changes scheduler settings.

Double-click the extracted `MyNas.spoon` or copy it to
`~/.hammerspoon/Spoons/`. Add these lines to your existing
`~/.hammerspoon/init.lua` and reload Hammerspoon.

```lua
hs.loadSpoon("MyNas")
-- Optional home alert. Replace the example with your router's MAC.
-- spoon.MyNas.homeRouter = "02:00:00:00:00:01"
spoon.MyNas:start()
```

After reloading Hammerspoon, use `hammerspoon://mynas?action=open`
or `spoon.MyNas:open()` to launch or activate `~/Applications/mynas.app`.
The URL cannot choose a different app or start a backup.

If migrating, remove the old `require("mynas")` and `require("mynas_notify")`
lines and move the old `~/.hammerspoon/mynas.lua` out of the module search
path. On case-insensitive disks it can shadow MyNas.

Test the alert with `open hammerspoon://mynas` in Terminal.
`spoon.MyNas:stop()` disables alerts and stops the network watchers.
Use `:start()` to resume. The optional router check uses the local ARP
cache for display only. It never authorizes a transfer.
