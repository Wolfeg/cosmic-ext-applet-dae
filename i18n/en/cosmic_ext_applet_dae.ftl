app-title = dae Monitor
app-comment = Native COSMIC panel applet for monitoring and controlling dae
app-keywords = COSMIC;dae;proxy;ebpf;network;

status-running = Running
status-reloading = Reloading...
status-suspended = Suspended
status-stopped = Stopped
status-degraded = Degraded
status-offline = Offline
status-connecting = Connecting...

header-reload = Reload config
header-web-ui = Open Web UI
header-settings = Settings
header-back = Back

traffic-download = Download
traffic-upload = Upload

resources-title = Engine Resources
resources-cpu = CPU
resources-rss = RSS
resources-cgroup = cgroup
resources-ebpf = eBPF
resources-oom = OOM

groups-title = Policy Groups
groups-pinned = Pinned
groups-empty = No policy groups reported
groups-members-loading = Loading members...

availability-title = Node Availability
availability-available = Available
availability-unavailable = Unavailable
availability-unknown = Unknown

outbounds-title = Outbound Usage
outbounds-empty = No outbound stats yet
outbounds-errors = err

providers-title = Subscriptions
providers-refresh-all = Refresh all
providers-refresh = Refresh
providers-nodes = { $count ->
    [one] { $count } node
   *[other] { $count } nodes
}
providers-empty = No providers configured
providers-ok = OK
providers-stale = Stale
providers-unknown = Unknown
providers-error = Error
providers-refreshing = Refreshing...
providers-queued = Queued

notices-title = Notices
notices-clear = Clear
notices-empty = No warnings or errors

settings-title = Settings
settings-connection = Connection
settings-api-url = API URL
settings-api-token = Bearer Token
settings-token-env-hint = DAE_API_TOKEN env var is set and overrides this field
settings-web-ui-url = Web UI URL (optional)
settings-web-ui-hint = Leave empty to open API URL
settings-test = Test connection
settings-testing = Testing...
settings-save = Save
settings-saved = Settings saved

settings-behavior = Behavior
settings-poll-interval = Poll interval
settings-panel-mode = Panel display
settings-panel-layout = Panel layout
panel-layout-stacked = 2 lines
panel-layout-oneline = 1 line
settings-panel-flag-only = Flag only (if present)
settings-panel-show-latency = Show latency
settings-panel-group = Panel group
settings-panel-group-auto = First
settings-http-warning = Warning: sending bearer token over non-loopback HTTP
settings-invalid-url = Invalid URL (must be http:// or https:// with host)
panel-mode-speed = Speed
panel-mode-node = Node
panel-mode-icon = Icon

settings-widgets = Visible Widgets
widget-traffic = Traffic & sparklines
widget-resources = Engine resources
widget-groups = Policy groups
widget-availability = Node availability
widget-outbounds = Outbound usage
widget-providers = Subscriptions
widget-notices = Notices & logs

action-reload-ok = Reload triggered
action-refresh-ok = Subscriptions refreshed
action-pin-ok = Node pinned
action-unpin-ok = Returned to auto selection
