# Original client data (official sources)

The ruleset manifest in data/json identifies existing repository-root original
RO client tables and their logical runtime Lua locations. The files remain at
their existing paths while the frozen-era Python desktop and unchanged updater
still refer to them; do not duplicate them. Move/stage the original bytes here
once the shared IO loaders and data update path are integrated. This directory
must not contain authored JSON overrides or the custom executable scripts, which
live separately in data/json and data/lua/custom/.
