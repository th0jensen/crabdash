-- Crabdash for Rex: the dashboard's sections as Rex panes, from the command
-- palette of any Rex app connected to this machine, including Rex for iOS.
--
-- With Amber, in Rex's config (~/.config/rex/init.lua):
--
--   amber.setup({ plugins = {
--     { "th0jensen/crabdash", build = "sh rex/install.sh",
--       opts = { keys = { dashboard = "opt+space>c" } } },
--   } })
--
-- Or `crabdash-tui rex install`, which adds a block that loads it:
--
--   dofile("/path/to/plugins/crabdash/init.lua").setup({ bin = { "/path/to/crabdash-tui" } })
--
-- Options: `bin`, the command that runs crabdash-tui (by default it's found on
-- PATH, ~/.local/bin or ~/.cargo/bin, and installed with rex/install.sh when missing), and `keys`,
-- bindings by action: dashboard, docker, disks, services, system,
-- container_action, service_action.
--
-- Panes run crabdash-tui on the machine whose session they open in. For a
-- session on another host, they run that host's crabdash-tui, installing it
-- with rex/install.sh first when the host has none. Rex carries the connection, so
-- crabdash-tui only ever reads the machine it runs on.

local M = {}

local SHELL = "com.superlogical.terminal.shell"

-- The desktop app's tabs, in its order.
local SECTIONS = {
  { name = "docker", title = "Docker", about = "containers: start, stop, restart, pause and logs" },
  { name = "disks", title = "Disks", about = "disks, partitions and mounts" },
  { name = "services", title = "Services", about = "system services: start, stop, restart and logs" },
  { name = "system", title = "System", about = "CPU, memory, network, disk activity and processes" },
}

-- Runs the host's crabdash-tui, installing it and Bless with rex/install.sh
-- when it isn't there.
local BOOTSTRAP = [[
bin=$(command -v crabdash-tui 2>/dev/null || true)
[ -n "$bin" ] || bin="$HOME/.local/bin/crabdash-tui"
[ -x "$bin" ] || [ ! -x "$HOME/.cargo/bin/crabdash-tui" ] || bin="$HOME/.cargo/bin/crabdash-tui"
if [ ! -x "$bin" ]; then
  printf 'Installing crabdash-tui on %s…\n' "$(uname -n)"
  if ! curl -fsSL https://raw.githubusercontent.com/th0jensen/crabdash/master/rex/install.sh | sh; then
    printf '\ncrabdash-tui couldn'"'"'t be installed here. The output above says why.\n'
    printf 'Press enter to close.'; read -r _; exit 1
  fi
fi
exec "$bin" "$@"
]]

-- Amber passes its plugin context second; nothing here needs it.
function M.setup(opts)
  opts = opts or {}
  local bin = opts.bin
  if type(bin) == "string" then bin = { bin } end

  -- The configured crabdash-tui, or else the host's, found or installed.
  local function command(ctx, ...)
    local out = {}
    if ctx.server == nil and bin ~= nil then
      for _, part in ipairs(bin) do out[#out + 1] = part end
    else
      out = { "sh", "-c", BOOTSTRAP, "crabdash-tui" }
    end
    for _, part in ipairs({ ... }) do out[#out + 1] = part end
    return out
  end

  local function pane(ctx, section)
    return rex.layout.block{
      flavor = SHELL,
      label = section.title,
      options = { command = command(ctx, section.name) },
    }
  end

  local function fail(what, err)
    error("crabdash: couldn't open " .. what .. ": " .. tostring(err), 0)
  end

  rex.action{
    name = "crabdash_dashboard",
    title = "Crabdash: Open Dashboard",
    description = "Open a tab with a pane for each Crabdash section: Docker, Disks, Services and System.",
    category = "Crabdash",
    keywords = "crabdash dashboard homelab docker containers disks services system monitor",
    run = function(ctx)
      local p = function(index) return pane(ctx, SECTIONS[index]) end
      local _, err = rex.session.new_window{
        window_label = "Crabdash",
        focus = true,
        layout = rex.layout.horizontal(0.5,
          rex.layout.vertical(0.5, p(1), p(2)),
          rex.layout.vertical(0.5, p(3), p(4))),
      }
      if err ~= nil then fail("the dashboard", err) end
    end,
  }

  -- Opens a section beside the pane the palette was called from.
  local function open_section(ctx, section)
    local layout = pane(ctx, section)
    local err
    if ctx.block_id == nil then
      _, err = rex.session.new_window{ window_label = section.title, layout = layout, focus = true }
    else
      _, err = rex.session.new_split{
        anchor_id = ctx.block_id,
        direction = "horizontal",
        side = "after",
        focus = true,
        layout = layout,
      }
    end
    if err ~= nil then fail(section.title, err) end
  end

  local by_name = {}
  for _, section in ipairs(SECTIONS) do
    by_name[section.name] = section
    rex.action{
      name = "crabdash_" .. section.name,
      title = "Crabdash: " .. section.title,
      description = "Open Crabdash's " .. section.about .. " in a pane beside this one.",
      category = "Crabdash",
      keywords = "crabdash " .. section.name .. " " .. section.about,
      run = function(ctx) open_section(ctx, section) end,
    }
  end

  -- Acting from the palette -------------------------------------------------
  --
  -- Rex's own palette asks which container or service and what to do
  -- (`rex.ui.pick`), so a phone can restart something without a keyboard.
  -- The rows come from `crabdash-tui list`, run on this machine; a session on
  -- another host, or a Rex without palette prompts, opens the section instead.

  local HOME = os.getenv("HOME") or ""
  local windows = os.getenv("OS") == "Windows_NT"
  local env
  if not windows then
    env = { PATH = table.concat({ HOME .. "/.cargo/bin", HOME .. "/.local/bin",
      "/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin" }, ":") }
  end

  local function local_argv(...)
    local out = {}
    for _, part in ipairs(bin or { "crabdash-tui" }) do out[#out + 1] = part end
    for _, part in ipairs({ ... }) do out[#out + 1] = part end
    return out
  end

  local function run(timeout, ...)
    local result = rex.exec(local_argv(...), { env = env, timeout = timeout })
    if result == nil then
      return nil, "crabdash-tui didn't start. Install it with rex/install." .. (windows and "ps1" or "sh") .. "."
    end
    if not result.ok then
      local why = (result.stderr or ""):gsub("^%s+", ""):gsub("%s+$", "")
      return nil, why ~= "" and why or "crabdash-tui exited with an error"
    end
    return result.stdout or ""
  end

  local LABELS = {
    start = "Start", stop = "Stop", restart = "Restart",
    pause = "Pause", unpause = "Resume", logs = "Logs",
  }
  local ICONS = { logs = "document" }

  -- Asks until answered; nil when the user cancels or Rex can't ask here.
  local function pick(spec)
    local answer, reason, detail = rex.ui.pick(spec)
    if answer ~= nil then return answer end
    if reason == "busy" then
      error("crabdash: Rex is already asking something else. Answer or close that, then try again.", 0)
    end
    if reason == "failed" or reason == "unsupported" then
      rex.log("warn", "crabdash: palette prompt failed: " .. tostring(detail or reason))
    end
    return nil
  end

  local function logs_layer(ctx, kind, row)
    local _, err = rex.session.new_layer{
      bounds = { 0.1, 0.08, 0.8, 0.84 },
      focus = true,
      layout = rex.layout.block{
        flavor = SHELL,
        label = "Logs: " .. row.title,
        options = { command = command(ctx, "act", kind, row.id, "logs") },
      },
    }
    if err ~= nil then fail("the logs", err) end
  end

  local function act_from_palette(ctx, kind, section, noun)
    local can_ask = type(rex.ui) == "table" and type(rex.ui.pick) == "function"
    if ctx.server ~= nil or not can_ask then
      return open_section(ctx, by_name[section])
    end
    local out, err = run(20, "list", kind)
    if out == nil then error("crabdash: couldn't list " .. noun .. "s: " .. err, 0) end
    local ok, rows = pcall(rex.json.decode, out)
    if not ok or type(rows) ~= "table" then
      error("crabdash: crabdash-tui printed something that isn't a list", 0)
    end
    local items, by_id = {}, {}
    for _, row in ipairs(rows) do
      by_id[row.id] = row
      items[#items + 1] = { id = row.id, title = row.title, subtitle = row.subtitle,
        detail = row.detail, icon = row.icon }
    end
    if #items == 0 then error("crabdash: no " .. noun .. "s on this machine", 0) end
    local id = pick{ title = "Crabdash: " .. noun:gsub("^%l", string.upper), placeholder = "Search " .. noun .. "s", items = items }
    if id == nil then return end
    local row = by_id[id]
    local actions = {}
    for _, name in ipairs(row.actions or {}) do
      actions[#actions + 1] = { id = name, title = LABELS[name] or name, icon = ICONS[name] }
    end
    local action = pick{ title = row.title, placeholder = "Action", items = actions }
    if action == nil then return end
    if action == "logs" then return logs_layer(ctx, kind, row) end
    local _, act_err = run(120, "act", kind, id, action)
    if act_err ~= nil then
      error("crabdash: couldn't " .. action .. " " .. row.title .. ": " .. act_err, 0)
    end
  end

  rex.action{
    name = "crabdash_container_action",
    title = "Crabdash: Container Action…",
    description = "Pick a Docker container, then start, stop, restart, pause or view its logs.",
    category = "Crabdash",
    keywords = "crabdash docker container start stop restart pause logs",
    run = function(ctx) return act_from_palette(ctx, "docker", "docker", "container") end,
  }

  rex.action{
    name = "crabdash_service_action",
    title = "Crabdash: Service Action…",
    description = "Pick a system service, then start, stop, restart or view its logs.",
    category = "Crabdash",
    keywords = "crabdash service systemd launchd start stop restart logs",
    run = function(ctx) return act_from_palette(ctx, "services", "services", "service") end,
  }

  -- Reopening after a restart: panes report `crabdash-tui SECTION` (OSC
  -- 7577), and this rule lets Rex run it again without asking.
  local programs = { "crabdash-tui" }
  if windows then
    programs[#programs + 1] = "crabdash-tui.exe"
  else
    programs[#programs + 1] = HOME .. "/.local/bin/crabdash-tui"
    programs[#programs + 1] = HOME .. "/.cargo/bin/crabdash-tui"
  end
  -- Trust the explicit executable installed here, including drive-letter
  -- and UNC paths. Don't trust an arbitrary relative command.
  if bin ~= nil and type(bin[1]) == "string" and
      (bin[1]:sub(1, 1) == "/" or bin[1]:match("^%a:[/\\]") or bin[1]:sub(1, 2) == "\\\\") then
    programs[#programs + 1] = bin[1]
  end
  if type(rex.set) == "function" then
    pcall(rex.set, "resume.trust.crabdash", {
      command = { programs, { "docker", "disks", "services", "system" } },
    })
  end

  for name, key in pairs(opts.keys or {}) do
    local known = { dashboard = 1, docker = 1, disks = 1, services = 1, system = 1,
      container_action = 1, service_action = 1 }
    if not known[name] then
      error("crabdash: unknown key action " .. tostring(name), 0)
    end
    rex.bind(key, "crabdash_" .. name)
  end
end

return M
