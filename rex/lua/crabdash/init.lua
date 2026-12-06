-- Amber's entry point for this repository: { "th0jensen/crabdash" }.
-- The plugin itself ships inside crabdash-tui, in crates/tui/lua.
local root = debug.getinfo(1, "S").source:match("^@?(.*)/rex/lua/crabdash/init%.lua$")
return dofile(root .. "/crates/tui/lua/crabdash/init.lua")
