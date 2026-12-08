# crabdash-tui

[Crabdash](https://github.com/th0jensen/crabdash)'s dashboard in the terminal: Docker
containers, disks, system services and system activity for the machine it runs on,
read with the same code as the desktop app's local machine.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/th0jensen/crabdash/master/rex/install.sh | sh
```

This downloads prebuilt `crabdash-tui` and [Bless](https://github.com/th0jensen/bless),
the log pager, into `~/.local/bin`. Without a release for the platform, the
script builds with cargo (Linux also needs `libssl-dev` and `pkg-config`).

On Windows (x64 or ARM64), install or update Rex first (the `rex.com` console CLI),
then run in PowerShell:

```powershell
Invoke-WebRequest https://raw.githubusercontent.com/th0jensen/crabdash/master/rex/install.ps1 -OutFile "$env:TEMP/crabdash-install.ps1"
powershell -NoProfile -ExecutionPolicy Bypass -File "$env:TEMP/crabdash-install.ps1"
```

The Windows installer downloads the matching release into `~/.local/bin`,
adds that directory to your user PATH, and installs the Rex plugin directly.
Open a new terminal for PATH changes to take effect. If you already downloaded
a release ZIP, run its included `install.ps1` beside `crabdash-tui.exe`.
For a standalone executable, pass `-BinaryPath C:\path\to\crabdash-tui.exe`.
Windows uses the built-in log viewer.

From a checkout: `cargo install --locked --path crates/tui`.

## Use

```sh
crabdash-tui [docker|disks|services|system]
```

For slow launches, set `CRABDASH_STARTUP_TRACE` to a local log file before
starting Crabdash. It records elapsed times for terminal setup, the first frame
and the first data update without logging terminal contents or secrets.

The borderless dashboard fills its Rex pane. Tap the top tabs to switch sections,
the search field to type, and chips to filter or sort. Tap a container or service
to expand its metadata and action buttons in place; tap again to collapse it.
Wide panes put actions beside metadata. Swipe/wheel to scroll without activating rows.

System reflows meters beside or above processes as the viewport changes. It shows
per-core CPU, memory, swap, GPU telemetry where available, CPU history and I/O.
Short panes preserve process rows and usable actions rather than fixed-height charts.

Keys: **←/→** or **1**–**4** switch sections; **/** searches; **f/F** cycles filters or
sort order; **j/k** or **↑/↓** selects; **Tab/Enter** expands; **s/r/p/l** starts/stops,
restarts, pauses/resumes or opens logs. **Esc** clears, collapses or closes; **q** quits.
While editing a search, **Enter/Esc** leaves the field and **Ctrl+U** clears it.
Each section keeps its own search. Container/service actions keep their selected
identity across refreshes.

Logs open in [Bless](https://github.com/th0jensen/bless) when it's installed
(`CRABDASH_BLESS`, beside `crabdash-tui`, on PATH or in `~/.local/bin`): ANSI-aware,
unwrapped lines with horizontal panning and search. Quit it to return to the dashboard.
Without Bless, on Windows, or for empty logs, the built-in viewer shows them; it also
supports search and scrolling.

## Rex

On macOS and Linux, with [Amber](https://github.com/rawnly/amber), add it to Rex's config:

```lua
amber.setup({
  plugins = {
    {
      "th0jensen/crabdash",
      build = "sh rex/install.sh", -- downloads crabdash-tui and Bless
      opts = { keys = { dashboard = "opt+space>c" } },
    },
  },
})
```

| Option | Default | Meaning |
| --- | --- | --- |
| `bin` | `crabdash-tui` on PATH, in `~/.local/bin` or `~/.cargo/bin`, installed with `rex/install.sh` when missing | Command that runs crabdash-tui |
| `keys` | none | Bindings by action: `dashboard`, `docker`, `disks`, `services`, `system`, `container_action`, `service_action` |

Without Amber (already done by the PowerShell installer):

```sh
crabdash-tui rex install     # crabdash-tui rex uninstall removes it
```

This adds a block to Rex's config that loads the plugin (it refuses when Amber already
does). Either way, every Rex app connected to this machine offers Crabdash in its
command palette, including Rex for iOS:

- **Crabdash: Open Dashboard** opens a tab with a pane for each section.
- **Crabdash: Docker**, **Disks**, **Services** and **System** open one section beside
  the current pane.
- **Crabdash: Container Action…** and **Service Action…** ask in Rex's palette which
  container or service and what to do (start, stop, restart, pause, logs), so a phone
  needs no keyboard. Logs open in a floating layer. For a session on another host they
  open the section instead.

Panes report their section to Rex ([OSC 7577](https://www.superlogical.com/rex/docs/build/program-resume)),
and the plugin trusts that command, so Rex reopens them after a restart. Quitting with
**q** or **Esc** forgets it.

Rex carries the connection, so each pane reads the machine its session runs on. A
pane for a session on another host runs that host's `crabdash-tui`, installing it and
Bless with `rex/install.sh` first when it is missing. With `rex install`, upgrading
`crabdash-tui` updates the plugin the next time it runs; with Amber, run Amber: Update
Plugins.

Each pane titles itself "Crabdash · *Section*" and reports its status with the
[Program Status Protocol](https://www.superlogical.com/rex/docs/build/program-status)
(OSC 7501, `app=crabdash`), so Rex shows a working indicator and message on the tab
while a container or service action runs.
