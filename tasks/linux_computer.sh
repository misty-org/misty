#!/usr/bin/env bash
# Proves that a Linux computer works as one of a person's devices: a container with the real misty-agents signs in to
# a real server by code, and an agent on it works for the owner's other device.
# The agent program is a stand-in, so nobody has to sign in to one. Needs Docker, and misty-server and misty-cli beside
# this folder. `linux_computer.sh keep` leaves the last build as it is.
set -euo pipefail
command -v docker >/dev/null || { echo "Install Docker first." >&2; exit 1; }
root="$(cd "$(dirname "$0")/.." && pwd)"
workspace="$(cd "$root/.." && pwd)"
name="misty-linux-computer-$$"
[ "${1:-}" = keep ] || "$root/tasks/linux_agents.sh" build --locked -p misty-agents

trap 'docker rm --force "$name" >/dev/null 2>&1 || true' EXIT
# The server takes plain HTTP only at localhost, so that name leads from the container to this computer.
docker run --detach --init --name "$name" --add-host localhost:host-gateway --volume misty-linux-target:/target:ro \
  --env MISTY_AGENTS=/home/misty/bin/misty-agents --workdir /tmp misty-linux-agents:local sleep 1800 >/dev/null
docker exec --interactive "$name" sh -s <<'E2'
set -eu
mkdir -p ~/bin ~/.local/bin
cp /target/debug/misty-agents ~/bin/
cat > ~/.local/bin/claude <<'AGENT'
#!/bin/sh
case "$1" in
  --version) echo "1.0.0 (stand-in)"; exit ;;
  auth) echo "logged in"; exit ;;
esac
while read -r line; do
  case "$line" in *'"type":"user"'*) ;; *) continue ;; esac
  printf '%s\n' "$line" >> "$PWD/heard.log"
  uname -s > "$PWD/answer.txt"
  echo '{"type":"system","subtype":"init","session_id":"s","model":"haiku","tools":[],"mcp_servers":[]}'
  echo '{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"Hello from Linux."}]}}'
  echo '{"type":"result","subtype":"success","is_error":false,"result":"Hello from Linux.","session_id":"s","usage":{"input_tokens":1,"output_tokens":1}}'
done
AGENT
chmod +x ~/.local/bin/claude
E2

export MISTY_TEST_COMPUTER="docker exec --interactive $name sh -s"
if misty server test --workspace "$workspace" --isolated ./test/contract/http/computers -count=1; then exit 0; fi
docker exec "$name" sh -c 'tail -n 40 ~/*.log' >&2 || true
exit 1
