#!/bin/sh
# Entrypoint of Parallax's Headscale image (ADR 0017).
#
# `serve` loads the DNS settings Parallax writes for Tailscale devices
# ($PARALLAX_HEADSCALE_ENV, a volume both containers share) and starts
# Headscale again whenever the file changes: Headscale reads DNS settings
# only when it starts, and Parallax gets no Docker socket to restart it.
# Only HEADSCALE_DNS_* lines are taken, as plain values, never run as shell.
# Anything else (`check config`, `users list`) runs Headscale as it is.
set -eu

headscale=${PARALLAX_HEADSCALE_BIN:-/usr/local/bin/headscale}
env_file=${PARALLAX_HEADSCALE_ENV:-/var/lib/parallax-headscale/dns.env}

if [ "${1:-}" != serve ]; then
    exec "$headscale" "$@"
fi

# What the file holds, as of now; "none" while there is none.
stamp() {
    cksum "$env_file" 2>/dev/null || echo none
}

# Headscale with the file's settings in its environment.
start() {
    (
        if [ -f "$env_file" ]; then
            while IFS= read -r line || [ -n "$line" ]; do
                case $line in
                    HEADSCALE_DNS_[A-Z_]*=*)
                        name=${line%%=*}
                        value=${line#*=}
                        # One pair of single quotes around the value, as
                        # Parallax writes it.
                        case $value in
                            \'*\') value=${value#\'} value=${value%\'} ;;
                        esac
                        export "$name=$value"
                        ;;
                esac
            done <"$env_file"
        fi
        exec "$headscale" "$@"
    ) &
    child=$!
}

child=
trap 'kill -TERM "$child" 2>/dev/null; wait "$child"; exit 0' TERM INT

while :; do
    loaded=$(stamp)
    start "$@"
    while kill -0 "$child" 2>/dev/null; do
        sleep 2
        if [ "$(stamp)" != "$loaded" ]; then
            echo "parallax: DNS settings changed, restarting Headscale to load them" >&2
            kill -TERM "$child" 2>/dev/null || true
            wait "$child" || true
            continue 2
        fi
    done
    # Headscale stopped on its own: so does the container, whose restart
    # policy brings it back.
    status=0
    wait "$child" || status=$?
    exit "$status"
done
