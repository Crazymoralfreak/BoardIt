#!/usr/bin/env bash
# Checks that `<app> mcp` answers an MCP handshake and lists its tools.
# Usage: tools/ci/mcp.sh <path to the app binary>
set -euo pipefail

reply=$(printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"ci","version":"1"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  | "$1" mcp)

tools=$(printf '%s' "$reply" | grep -o '"name":"[a-z_]*"' | wc -l | tr -d ' ')
if ! printf '%s' "$reply" | grep -q '"name":"list_boards"'; then
  echo "::error title=MCP::the server did not list its tools"
  printf '%s\n' "$reply"
  exit 1
fi
echo "MCP server answered with ${tools} names, list_boards among them"
