# ADR 0017: Headscale's policy and DNS settings, from the grants

Status: accepted (step 12). Builds on ADR 0014 (Headscale through its API),
ADR 0015 (the subnet router) and ADR 0016 (a Tailscale peer is a Headscale
user).

## Context

Tailscale devices talk to each other directly, peer to peer at their
`100.64.x` addresses. That traffic never passes the gateway, so Parallax's
firewall never sees it: only Headscale's policy decides it. Headscale treats
a policy with no `acls` and no `grants` as allow-all, and the shipped
configuration had none. A guest's phone could reach anything listening on
the operator's own devices, and every device was offered every route the
subnet router advertises.

Headscale also tells devices which DNS server to ask for which names. That
lives only in its configuration (`dns.nameservers`), which it reads when it
starts; neither API sets it, and a reload signal doesn't reload it.

## Decision

- **Parallax generates the policy from the grants** (`generate/headscale.rs`,
  golden-tested). Sources are Headscale users (`name@`), one entry per tier
  of active Tailscale peers; never `*` or `autogroup:member`, which would
  cover users that are no peer.
  - A user may send into each route the router advertises that its grants
    reach anything in, whole, on every port. Hosts and ports within it stay
    the firewall's, as for WireGuard, so there's one place that decides and
    logs what it drops (activity logging records a Tailscale device's
    blocked attempts only if they reach the firewall). Headscale offers a
    device a route only if its policy reaches into it, so a guest's devices
    don't send the rest of the networks to the gateway at all.
  - Every active Tailscale peer may send to the DNS and proxy addresses
    (each a /32), which answer each device for its own grants. Validation
    warns when one sits inside a network: Headscale would then offer every
    device that whole network's route.
  - A user's own devices reach each other (`autogroup:self`), as on any
    tailnet; no one reaches another user's devices, even with the same
    grants.
  - Nothing reaches the internet through it: Parallax is never an exit node.
    No `tagOwners`, no `ssh` (Tailscale SSH stays off, as it was; ADR 0018
    turns it on between a user's own devices, and adds their own subnet
    routes).
  - No active Tailscale peer: an explicit empty `grants` list, which
    Headscale reads as deny-all (a missing one is allow-all).
- **The daemon keeps it in Headscale**, from the last apply that worked and
  that apply's configuration (so it's never ahead of the firewall, and goes
  to the Headscale that configuration names),
  after each apply that changes it and every 10 seconds, so a hand edit is
  put back. Failures are logged once and never fail an apply: WireGuard, DNS
  and the proxy work without Headscale. A revoked grant still ends access at
  once in the firewall; the policy follows within a poll. With no Tailscale
  peer Headscale may not be there at all, so it's asked once, quietly;
  after the last one is removed, the policy that empties it is tried until
  Headscale has it.
- **It replaces only no policy or one it wrote** (its first line is exactly
  Parallax's; Headscale stores the text as given, comments included).
  Anything else is the operator's: left alone, logged, and `parallax doctor`
  warns. It reads through `GET /api/v1/policy` (which keeps comments; a
  database with none yet answers 500 `acl policy not found`, read as none)
  and writes through `POST /api/v2/tailnet/-/acl` with `If-Match` set to
  the ETag of what it read (Headscale's quoted SHA-256 of the stored text,
  or `ts-default` for none): a policy the operator saves in between makes
  the write fail (412), and it's read and judged again. `parallax headscale
  policy --take-over` replaces the operator's once, refused while the
  daemon's last apply failed; the daemon keeps it from then on. Headscale
  must keep its policy in its database (`policy.mode: database`; its
  default is a file); in file mode Parallax says so.
- **No `autoApprovers`.** The API approval of ADR 0015 approves exactly the
  advertised routes and withdraws removed ones, which `autoApprovers` can't.
- **DNS settings as Headscale variables.** Headscale takes every setting from
  a `HEADSCALE_*` variable over its configuration file, an open map as JSON
  (`HEADSCALE_DNS_NAMESERVERS_SPLIT='{"mydomain.com":["10.8.0.1"]}'`). The
  daemon writes them, from `server.headscale.dns`, to `--headscale-env`
  (`PARALLAX_HEADSCALE_ENV`): `split` sends each network's zones to the DNS
  address and leaves the rest to the device; `tunnel_wide` makes the DNS
  address every device's resolver; `none` writes the file with no
  variables, so Headscale's own `config.yaml` decides again. Parallax's
  Headscale image starts Headscale through an entrypoint that loads that
  file and restarts Headscale when it changes; other subcommands run
  Headscale directly.
- **`parallax doctor` checks both**: the live policy against the generated
  one (warning when it differs, even if Parallax wrote it), and the running
  configuration (`GET /api/v1/config`) against the DNS settings, read with a
  small reader for Headscale's own rendering rather than a YAML library. It
  also warns when more than one node has approved routes into Parallax's:
  Headscale could send devices through one that isn't Parallax's router,
  where nothing checks hosts and ports.
- The entrypoint takes the three variables Parallax writes by exact name,
  as values, never running the file as shell. A file holding anything else
  is refused before Headscale is stopped, and Headscale keeps the settings
  it has.

## Consequences

- Devices of one user see each other; devices of different users don't, and
  a device joining needs no policy change (the policy names users).
- Tailscale devices' traffic to an ungranted port inside a granted route
  still reaches the firewall, which drops and logs it.
- The operator's `config.yaml` is never edited, and Parallax never mounts
  Headscale's configuration directory (where a DNS provider's token may
  be). The two containers share only a volume with the DNS settings.
- A change of zones or of the DNS address restarts Headscale: devices lose
  their connection to it for a few seconds; tunnels keep working.
- A Headscale not on Parallax's image (a native one, an operator's own
  build) gets its DNS settings from `parallax headscale dns`, in its
  environment; doctor tells whether they're in place.
- Headscale's DNS nameservers are addresses on port 53: validation warns
  when `server.dns.port` isn't, unless `server.headscale.dns` is `none`.
- Zones are written in lower case, as Headscale keeps them.
- A user name holding an `@` is left out of the policy (validation warns):
  Headscale matches such a name against users' email addresses before their
  names, so it could mean another user. Its devices reach nothing over
  Tailscale until it's renamed.

## Alternatives

- **Mirroring every host and port in the policy.** Twice the same check,
  and Tailscale would drop an ungranted attempt before the firewall could
  log it. It doesn't narrow which routes a device is offered: Headscale
  offers a whole route as soon as any rule reaches into it.
- **No direct traffic between devices at all.** Would take away what
  Tailscale does between a person's own devices (SSH, file transfer, apps
  served on the tailnet).
- **Always replacing the policy.** Would silently drop a policy an operator
  wrote. Printing it for the operator to paste instead would need a paste
  for every grant change.
- **Rewriting Headscale's `config.yaml`.** Loses the operator's comments and
  needs its directory, credentials included; a restart is needed either way.
  Managing the whole file belongs with a managed Headscale (step 10).
