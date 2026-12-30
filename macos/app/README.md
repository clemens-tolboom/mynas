# Finder preview

Open **mynas.app** on an Apple silicon Mac running macOS 13 or later.
Choose **Use example** to explore the bundled sample. **Check settings**
validates the configuration. **Backup plan** shows what a sync would do.
The app runs its own bundled CLI and never starts a live backup.

## Saved configuration

On first launch the app creates
`~/Library/Application Support/mynas/preview.json` with this setting.

```json
{"configPath": "~/.config/mynas/mynas.conf"}
```

**Choose config…** remembers a different path for the app. **Use default**
resets it. **Use example** temporarily previews a bundled example without
changing the saved path. If your shell uses a custom XDG directory, choose
that file in the app too.

Removing the app or its preview.json leaves your CLI settings, source
folders and rclone credentials intact. The app recreates a missing pointer
on its next launch. It never creates or overwrites your backup settings.
