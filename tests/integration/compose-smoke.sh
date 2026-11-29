#!/usr/bin/env bash
# Smoke test of docker/compose.yml: both containers from local images, started
# the way the compose file starts them. Headscale under the image's
# entrypoint; Parallax under its own (docker/entrypoint.sh, with its own
# tailscaled) once it has a Headscale API key. A Tailscale peer added through
# `docker exec` makes the daemon log its subnet router in, advertise and
# approve the routes, give Headscale the policy and write the DNS settings
# onto the shared volume, which restart Headscale with them. `parallax
# doctor` must then see it all in place.
#
# Needs root, docker with compose, curl and python3; ip_forward=1 and the
# wireguard module on the host. Parallax runs host-networked, so wg0,
# tailscale0 and its nftables table land in this machine's own namespace:
# the test refuses to start if any of them, or a port it needs, is taken, and
# removes what it made, whatever happens. Nothing in docker/ is written: the
# configuration and state live in a temporary directory and the project's
# own volumes.
#
#   sudo tests/integration/compose-smoke.sh
#
# PARALLAX_IMAGE and HEADSCALE_IMAGE name the images (default parallax:ci and
# parallax-headscale:ci, as the CI docker job builds them).
set -euo pipefail
# Under pipefail `cmd | grep -q` fails when grep stops reading early (#89).

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PARALLAX_IMAGE=${PARALLAX_IMAGE:-parallax:ci}
HEADSCALE_IMAGE=${HEADSCALE_IMAGE:-parallax-headscale:ci}
PROJECT=parallax-ci-$$
PX=$PROJECT-parallax
HS=$PROJECT-headscale
# The network's interface: a dummy of the test's own, with no address, so
# nothing on the host's own networks changes.
LAN_IF=pxsmoke0

[ "$(id -u)" = 0 ] || { echo "run as root"; exit 2; }
for t in docker curl python3 ip nft ss; do command -v $t >/dev/null || { echo "missing $t"; exit 2; }; done
docker compose version >/dev/null || { echo "docker compose is missing"; exit 2; }
for image in "$PARALLAX_IMAGE" "$HEADSCALE_IMAGE"; do
    docker image inspect "$image" >/dev/null 2>&1 || { echo "no image $image; build it first (.github/workflows/ci.yml)"; exit 2; }
done
[ "$(sysctl -n net.ipv4.ip_forward)" = 1 ] || { echo "needs net.ipv4.ip_forward=1"; exit 2; }
[ -d /sys/module/wireguard ] || { echo "needs the wireguard module (modprobe wireguard)"; exit 2; }
# Host networking: what Parallax makes must not be there already.
for link in wg0 tailscale0 "$LAN_IF"; do
    ! ip link show "$link" >/dev/null 2>&1 || { echo "$link already exists on this host; is a gateway running?"; exit 2; }
done
! nft list table inet parallax >/dev/null 2>&1 || { echo "table inet parallax already exists on this host; is a gateway running?"; exit 2; }
# The routing rules the router's tailscaled adds (table 52).
{ ip rule; ip -6 rule; } 2>/dev/null | grep >/dev/null 'lookup 52' \
    && { echo "a tailscaled's routing rules (table 52) are on this host; is Tailscale running?"; exit 2; }
for port in 8080 8443; do
    [ -z "$(ss -Hltn "sport = :$port")" ] || { echo "TCP port $port is taken on this host"; exit 2; }
done
for port in 51820 41641; do
    [ -z "$(ss -Hlun "sport = :$port")" ] || { echo "UDP port $port is taken on this host"; exit 2; }
done
# Parallax's DNS server takes port 53 on its own address only.
ss -Hlntu 'sport = :53' | awk '{ print $5 }' | grep >/dev/null -E '^(0\.0\.0\.0|\*|\[::\]):53$' \
    && { echo "port 53 is taken on every address of this host"; exit 2; }

WORK=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/parallax-compose.XXXXXX")
mkdir -p "$WORK/config" "$WORK/headscale" "$WORK/backups"
# Paths in both files resolve against the project directory: the temporary one.
compose() {
    docker compose -p "$PROJECT" --project-directory "$WORK" -f "$ROOT/docker/compose.yml" \
        -f "$WORK/compose.smoke.yml" "$@"
}
UP=
cleanup() {
    status=$?
    trap '' INT TERM HUP
    set +e
    if [ "$status" != 0 ] && [ -n "$UP" ]; then
        echo "--- containers"; compose ps -a
        echo "--- logs"; compose logs --no-color --timestamps
        echo "--- tailscaled (parallax)"; docker exec "$PX" cat /var/log/tailscaled.log 2>/dev/null | tail -40
    fi
    [ -n "$UP" ] && compose down -v --remove-orphans --timeout 30
    # Made here, after the checks above found none: a gateway that died
    # without its teardown leaves them on the host.
    for link in wg0 tailscale0 "$LAN_IF"; do ip link del "$link" 2>/dev/null; done
    nft delete table inet parallax 2>/dev/null
    for v in 4 6; do for pref in 5210 5230 5250 5270; do ip -$v rule del pref $pref 2>/dev/null; done; done
    rm -rf "$WORK"
    exit "$status"
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP

fail() { echo "FAIL: $*"; exit 1; }
pass() { echo "PASS: $*"; }
wait_for() { # tries (seconds), command...
    local n=$1; shift
    for _ in $(seq "$n"); do "$@" && return 0; sleep 1; done
    return 1
}

# Only what the test needs differs: the images, names of its own, no restarts
# (a failing container shows), and Headscale's API on loopback only.
cat > "$WORK/compose.smoke.yml" <<YAML
services:
  parallax:
    image: $PARALLAX_IMAGE
    container_name: $PX
    restart: "no"
  headscale:
    image: $HEADSCALE_IMAGE
    container_name: $HS
    restart: "no"
    ports: !override
      - "127.0.0.1:8080:8080"
YAML
# Every bind mount from the temporary directory, none from docker/.
compose config --format json | python3 -c '
import json, sys
work = sys.argv[1]
binds = [v["source"] for s in json.load(sys.stdin)["services"].values()
         for v in s.get("volumes", []) if v["type"] == "bind"]
bad = [b for b in binds if not b.startswith(work + "/")]
assert binds and not bad, bad' "$WORK" || fail "the compose project would mount something outside $WORK"
# The shipped Headscale configuration, reached where Parallax reaches it.
sed 's|^server_url: .*|server_url: http://127.0.0.1:8080|' "$ROOT/docker/headscale/config.yaml" \
    > "$WORK/headscale/config.yaml"
grep -q '^server_url: http://127.0.0.1:8080$' "$WORK/headscale/config.yaml" || fail "could not set Headscale's server_url"
ip link add "$LAN_IF" type dummy
ip link set "$LAN_IF" up

# 1. Headscale, under the image's entrypoint, answering its API and CLI.
UP=1
compose up -d headscale
wait_for 60 curl -sf -m 2 -o /dev/null http://127.0.0.1:8080/health || fail "Headscale did not answer on :8080"
docker top "$HS" | grep >/dev/null ' /usr/local/bin/parallax-headscale-entrypoint serve$' \
    || { docker top "$HS"; fail "Headscale does not run under parallax-headscale-entrypoint"; }
docker top "$HS" | grep >/dev/null ' /usr/local/bin/headscale serve$' \
    || { docker top "$HS"; fail "the entrypoint did not start Headscale"; }
docker exec "$HS" headscale users list >/dev/null || fail "Headscale's CLI does not answer"
KEY=$(docker exec "$HS" headscale apikeys create --expiration 1d | tail -n1)
[ -n "$KEY" ] || fail "no Headscale API key"
hs_api() { curl -sf -m 5 -H "Authorization: Bearer $KEY" "http://127.0.0.1:8080$1"; }
hs_api /api/v1/user >/dev/null || fail "Headscale's API refuses the new key"
pass "Headscale runs under its entrypoint and answers its API and CLI"

# 2. Parallax, Headscale on, a grant; its first start imports this.
install -m 0600 /dev/null "$WORK/config/headscale-api.key"
echo "$KEY" > "$WORK/config/headscale-api.key"
cat > "$WORK/config/parallax.toml" <<TOML
[server.wireguard]
supernet = "10.8.0.0/16"
endpoint = "vpn.mydomain.com:51820"
private_key_file = "/etc/parallax/wg-server.key"
# Filled in by \`parallax keygen --write-config\` on the first start.
public_key = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="

[server.headscale]
server_url = "http://127.0.0.1:8080"
api_key_file = "/etc/parallax/headscale-api.key"

[[network]]
name = "home"
interface = "$LAN_IF"
subnet = "192.168.1.0/24"
mapped_to = "198.18.1.0/24"
upstream_dns = ["192.168.1.1"]
domains = ["mydomain.com"]

[[service]]
name = "immich"
host = "192.168.1.5"
ports = ["443/tcp"]

[[grant]]
name = "family"
rules = [{ kind = "service", name = "immich" }]
TOML
compose up -d parallax
px() { docker exec "$PX" parallax "$@"; }
wait_for 60 px status >/dev/null 2>&1 || fail "Parallax's daemon did not answer"
docker logs "$PX" 2>&1 | grep >/dev/null "parallax: imported" || fail "the first start did not import parallax.toml"
docker top "$PX" | grep >/dev/null ' tailscaled --config=/usr/share/parallax/tailscaled.json ' \
    || { docker top "$PX"; fail "the entrypoint did not start Parallax's own tailscaled"; }
pass "Parallax starts under its entrypoint with its own tailscaled"

# 3. The DNS settings, which the daemon writes at its start, on the shared
# volume; Headscale's entrypoint restarts it with them. Before any change
# that needs Headscale: it's away for that moment.
dns_env() { docker exec "$HS" cat /var/lib/parallax-headscale/dns.env 2>/dev/null; }
split_env() { dns_env | grep -Fx >/dev/null "HEADSCALE_DNS_NAMESERVERS_SPLIT='{\"mydomain.com\":[\"10.8.0.1\"]}'"; }
wait_for 60 split_env || { dns_env || true; fail "the daemon did not write the DNS settings onto the shared volume"; }
restarted() { docker logs "$HS" 2>&1 | grep >/dev/null "DNS settings changed, restarting Headscale to load them"; }
wait_for 30 restarted || fail "the entrypoint did not restart Headscale for the DNS settings"
hs_dns() { hs_api '/api/v1/config?docs=false' | sed -n '/^dns:/,/^[a-z]/p' | tr -d ' \n'; }
split_on() { hs_dns 2>/dev/null | grep -F >/dev/null 'split:mydomain.com:-10.8.0.1'; }
wait_for 60 split_on || { hs_dns || true; fail "Headscale did not load the split DNS settings"; }
pass "the daemon writes dns.env; Headscale's entrypoint restarts Headscale with the split DNS settings"

# 4. A Tailscale peer: the router logged in, its routes advertised and
# approved, the policy given.
px peer add phone --transport tailscale --grant family > "$WORK/peer.out" 2> "$WORK/peer.err" \
    || { cat "$WORK/peer.err"; fail "peer add --transport tailscale failed"; }
grep -q "created Headscale user 'phone'" "$WORK/peer.err" || { cat "$WORK/peer.err"; fail "peer add did not create the Headscale user"; }
logged_in() { docker logs "$PX" 2>&1 | grep >/dev/null "logged the router in to Headscale"; }
wait_for 90 logged_in || fail "the daemon did not log its router in"
routes() {
    hs_api /api/v1/node | python3 -c '
import json, sys
for n in json.load(sys.stdin)["nodes"]:
    if n["givenName"] == "parallax-gateway" and n["user"]["name"] == "parallax":
        print(",".join(sorted(n["approvedRoutes"])), ",".join(sorted(n["availableRoutes"])))'
}
routed() { [ "$(routes)" = "10.8.0.1/32,198.18.1.0/24 10.8.0.1/32,198.18.1.0/24" ]; }
wait_for 90 routed || { hs_api /api/v1/node; fail "the router's routes were not advertised and approved ('$(routes)')"; }
policy() { hs_api /api/v1/policy | python3 -c 'import json, sys; print(json.load(sys.stdin)["policy"])'; }
policy_in() { policy 2>/dev/null | grep -F >/dev/null '{"src": ["phone@"], "dst": ["198.18.1.0/24"], "ip": ["*"]}'; }
wait_for 60 policy_in || { policy || true; fail "Headscale does not have Parallax's policy for the peer"; }
policy | head -n1 | grep >/dev/null '^// Generated by Parallax' || fail "the policy does not say Parallax wrote it"
split_on || { hs_dns || true; fail "Headscale lost the split DNS settings"; }
pass "a Tailscale peer is a new Headscale user; the daemon logs its router in, advertises and approves its routes, and gives Headscale the policy"

# 5. doctor sees it all in place; headscale status works.
ok_all() {
    px doctor > "$WORK/doctor" 2>&1 || true
    for check in "headscale" "headscale policy" "headscale dns" "tailscale router"; do
        grep >/dev/null "^ok    $check: " "$WORK/doctor" || return 1
    done
}
wait_for 30 ok_all || { cat "$WORK/doctor"; fail "doctor does not report Headscale's API, policy, DNS and the router ok"; }
px headscale status > "$WORK/hs-status" 2>&1 || { cat "$WORK/hs-status"; fail "parallax headscale status failed"; }
grep >/dev/null "^user phone (id [0-9]*): peer phone, 0 nodes$" "$WORK/hs-status" \
    || { cat "$WORK/hs-status"; fail "headscale status does not show the peer's user"; }
pass "doctor reports Headscale's API, policy, DNS and the router ok; headscale status shows the peer"

# 6. Down: the gateway takes itself off the host.
compose down -v --remove-orphans --timeout 30
UP=
for link in wg0 tailscale0; do
    ! ip link show "$link" >/dev/null 2>&1 || fail "$link is still on the host after compose down"
done
! nft list table inet parallax >/dev/null 2>&1 || fail "table inet parallax is still on the host after compose down"
pass "compose down takes wg0, tailscale0 and the firewall off the host"
# The container's tailscaled is killed, not stopped, when the container goes
# (tini signals only the daemon), so its routing rules stay until the next
# start's --cleanup. Said, not failed: the cleanup above removes them.
{ ip rule; ip -6 rule; } | grep >/dev/null 'lookup 52' \
    && echo "NOTE: tailscaled's routing rules (table 52) are left on the host after compose down"
echo "SMOKE PASS"
