# BoardIt plugins

A plugin is your own board action: a folder in BoardIt's data folder, `plugins/<name>/`,
with a `plugin.json` and a shell script. BoardIt shows plugins in the **Plugins** tab,
in the command palette (Ctrl+K) and to AI agents over MCP (`plugin_list`, `plugin_run`).

```json
{
  "title": "Biggest folders",
  "icon": "🗂",
  "description": "What it does, shown before it runs.",
  "script": "run.sh",
  "output": "text | json | table",
  "risk": "change | danger",
  "sudo": false,
  "stream": false,
  "params": [
    { "name": "path", "label": "Folder", "kind": "path", "default": "~" },
    { "name": "count", "kind": "int", "min": 1, "max": 50, "default": "10" },
    { "name": "mode", "kind": "choice", "options": ["fast", "full"] },
    { "name": "note", "kind": "text", "max": 200 },
    { "name": "unit", "kind": "name" }
  ]
}
```

* The script runs on the board as your user (or as root with `"sudo": true`, after BoardIt
  asks for the password). `{{name}}` is replaced by the parameter, always shell-quoted.
* Every run is confirmed in the BoardIt window. A plugin never sees BoardIt's passwords,
  keys or tokens: only its own parameters.
* `table` output is a JSON array of objects; `json` is any JSON; `text` is shown as is.
* `stream: true` shows the output as it comes (logs, long jobs) until it ends or you stop it.

Two examples are in this folder: `disk-top` and `blink-pin`. **Plugins → Add the examples**
copies them into your plugins folder.
