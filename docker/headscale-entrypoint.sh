#!/bin/sh
# Entrypoint of Parallax's Headscale image (ADR 0017).
#
# `serve` loads the DNS settings Parallax writes for Tailscale devices
# ($PARALLAX_HEADSCALE_ENV, a volume both containers share) and starts
# Headscale again whenever they change: Headscale reads DNS settings only
# when it starts, and Parallax gets no Docker socket to restart it. Only the
# three variables Parallax writes are taken, as plain values, never run as
# shell. A file that holds anything else is refused, and Headscale keeps
# the last settings that were fine (none at first). Anything other than
# `serve` (`check config`, `users list`) runs Headscale as it is.
set -eu

headscale=${PARALLAX_HEADSCALE_BIN:-/usr/local/bin/headscale}
env_file=${PARALLAX_HEADSCALE_ENV:-/var/lib/parallax-headscale/dns.env}

if [ "${1:-}" != serve ]; then
    exec "$headscale" "$@"
fi

say() { echo "parallax: $*" >&2; }

# What the file holds, as of now; "none" while there is none.
stamp() {
    cksum "$env_file" 2>/dev/null || echo none
}

# The settings in force: each variable's value, and whether it's set.
override= override_set=
global= global_set=
split= split_set=

# Read the file into the settings, or leave them as they are and fail.
# No file is no settings.
load() {
    o= o_set= g= g_set= s= s_set=
    if [ -f "$env_file" ]; then
        while IFS= read -r line || [ -n "$line" ]; do
            case $line in
                '' | '#'*) continue ;;
            esac
            name=${line%%=*}
            value=${line#*=}
            [ "$name" != "$line" ] || return 1
            # One pair of single quotes around the value, as Parallax writes it.
            case $value in
                \'*\') value=${value#\'} value=${value%\'} ;;
            esac
            case $name in
                HEADSCALE_DNS_OVERRIDE_LOCAL_DNS) o=$value o_set=1 ;;
                HEADSCALE_DNS_NAMESERVERS_GLOBAL) g=$value g_set=1 ;;
                HEADSCALE_DNS_NAMESERVERS_SPLIT) s=$value s_set=1 ;;
                *) return 1 ;;
            esac
        done <"$env_file" || return 1
    fi
    override=$o override_set=$o_set
    global=$g global_set=$g_set
    split=$s split_set=$s_set
}

# Headscale with the settings in its environment.
start() {
    (
        [ -z "$override_set" ] || export HEADSCALE_DNS_OVERRIDE_LOCAL_DNS="$override"
        [ -z "$global_set" ] || export HEADSCALE_DNS_NAMESERVERS_GLOBAL="$global"
        [ -z "$split_set" ] || export HEADSCALE_DNS_NAMESERVERS_SPLIT="$split"
        exec "$headscale" "$@"
    ) &
    child=$!
}

# Stopping: Headscale first, then this, whatever either answers. The sleep
# between looks runs in the background, so a stop isn't held up by it.
child= sleeper=
stop() {
    [ -z "$sleeper" ] || kill "$sleeper" 2>/dev/null || true
    if [ -n "$child" ]; then
        kill -TERM "$child" 2>/dev/null || true
        wait "$child" 2>/dev/null || true
    fi
    exit 0
}
trap stop TERM INT

loaded=$(stamp)
load || say "$env_file holds something other than Parallax's DNS settings; starting Headscale without them"
while :; do
    start "$@"
    while kill -0 "$child" 2>/dev/null; do
        sleep 2 &
        sleeper=$!
        wait "$sleeper" 2>/dev/null || true
        sleeper=
        now=$(stamp)
        [ "$now" != "$loaded" ] || continue
        loaded=$now
        if load; then
            say "DNS settings changed, restarting Headscale to load them"
            kill -TERM "$child" 2>/dev/null || true
            wait "$child" || true
            continue 2
        fi
        say "$env_file holds something other than Parallax's DNS settings; keeping the ones Headscale has"
    done
    # Headscale stopped on its own: so does the container, whose restart
    # policy brings it back.
    status=0
    wait "$child" || status=$?
    exit "$status"
done
