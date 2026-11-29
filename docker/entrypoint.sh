#!/bin/sh
# Parallax container entrypoint.
#   run       on first start import the configuration, check the host
#             (`parallax doctor`), create the server key, start tailscaled
#             (unless the host's own is used),
#             then become `parallax daemon`: it applies, serves DNS and the
#             HTTPS proxy, applies every saved change, repairs drift and backs
#             up when due. SIGHUP re-applies; SIGTERM takes the gateway down.
#   <other>   pass through to the parallax binary (e.g. `doctor`, `peer add ...`),
#             which talks to the running daemon over its socket
set -eu

# The database is the configuration. CONFIG is only read once, on the first
# start, to fill an empty database.
CONFIG="${PARALLAX_CONFIG:-/etc/parallax/parallax.toml}"
export PARALLAX_DB="${PARALLAX_DB:-/var/lib/parallax/parallax.db}"
OUT="${PARALLAX_OUT:-/var/lib/parallax}"

# --- first start: import the TOML, then rename it ----------------------------
# Renamed so nobody keeps editing a file Parallax no longer reads. `--if-empty`
# decides inside the database's write transaction, so a database left empty by
# an interrupted import is filled on the next start, and one that already
# holds a configuration is never overwritten.
first_start() {
    if [ ! -f "$CONFIG" ]; then
        return 0   # `parallax doctor` says if the database holds nothing either
    fi
    out="$(parallax config import --if-empty "$CONFIG")"
    case "$out" in
        imported*)
            echo "parallax: $out"
            if mv "$CONFIG" "$CONFIG.imported" 2>/dev/null; then
                echo "parallax: renamed $CONFIG to $CONFIG.imported; from now on change the configuration with \`parallax config edit\`"
            else
                echo "parallax: warning: could not rename $CONFIG (read-only?); it is ignored from now on" >&2
            fi
            ;;
        *)
            echo "parallax: warning: $CONFIG is ignored; the configuration lives in $PARALLAX_DB (change it with \`parallax config edit\`)" >&2
            ;;
    esac
}

MODE="${1:-run}"
if [ "$MODE" != "run" ]; then
    exec parallax "$@"
fi

# --- the subnet router's marker (#130) ----------------------------------------
# /var/run/tailscale/tailscaled.sock.parallax tells the daemon the tailscaled
# there is the image's own (below), which starts routing nothing: it logs in no
# other. Settled before `parallax doctor` reads it.
case "${PARALLAX_TAILSCALED:-own}" in
    own)
        # Mounted, the directory is the host's, and so is any tailscaled there.
        if mountpoint -q /var/run/tailscale; then
            echo "parallax: /var/run/tailscale is mounted from the host; to use the host's Tailscale, set PARALLAX_TAILSCALED=host (docker/compose.yml)" >&2
            exit 1
        fi
        mkdir -p /var/run/tailscale
        : >/var/run/tailscale/tailscaled.sock.parallax
        ;;
    host)
        # Never the host's: one left on a directory mounted while the image ran
        # its own would let the daemon log the host's in.
        rm -f /var/run/tailscale/tailscaled.sock.parallax ||
            echo "parallax: warning: could not remove /var/run/tailscale/tailscaled.sock.parallax: Parallax may log the host's tailscaled in" >&2
        ;;
    *)
        echo "parallax: PARALLAX_TAILSCALED is own (the default) or host, not '$PARALLAX_TAILSCALED'" >&2
        exit 1
        ;;
esac

first_start

# --- startup checks: privileges, kernel features, tools, interfaces --------
if ! parallax doctor; then
    echo "parallax: not starting; fix the problems above (docs/setup.md explains each)" >&2
    exit 1
fi

# --- private key bootstrap -------------------------------------------------
# Creates the key and records its public half only when the key file is missing.
parallax keygen --if-missing --write-config

# --- tailscaled: the subnet router ----------------------------------------------
# The daemon logs it in to Headscale and keeps its settings (its own filtering and
# NAT off: Parallax's firewall is the gate). PARALLAX_TAILSCALED=host: this machine
# already runs Tailscale, its socket is mounted at /var/run/tailscale (compose.yml),
# and Parallax uses that client as the operator's own node and leaves it as it is.
# Logged out, it stays so: the host starts it on its saved routes, before Parallax
# (#130). Only the image's own gets the marker (above) that lets the daemon log it in.
# The image's own is kept running: nothing else would start it again if it
# exited, and the container stays up as long as the daemon does (#80).
# `--cleanup` clears what an exited one left, as parallax-tailscaled.service does.
# `--config` starts it stopped and advertising nothing, as that unit does: it
# routes only once the daemon brings it up, after its firewall (#120).
keep_tailscaled() {
    : >/var/log/tailscaled.log
    while :; do
        tailscaled --cleanup >>/var/log/tailscaled.log 2>&1 || true
        tailscaled --config=/usr/share/parallax/tailscaled.json --state=/var/lib/tailscale/tailscaled.state \
            --socket=/var/run/tailscale/tailscaled.sock --tun=tailscale0 --port=41641 \
            >>/var/log/tailscaled.log 2>&1 || true
        echo "parallax: warning: tailscaled exited; starting it again in 5 s (/var/log/tailscaled.log)" >&2
        sleep 5
    done
}
if [ "${PARALLAX_TAILSCALED:-own}" = own ]; then
    keep_tailscaled &
fi

# The daemon holds the database from here on; `docker exec parallax parallax ...`
# goes through its socket. tini (the image's init) forwards signals to it and
# reaps what's orphaned.
exec parallax daemon -o "$OUT"
