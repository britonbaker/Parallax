# ADR 0018: Tailscale works as it normally would

Status: accepted (step 13a). Builds on ADR 0015 (the subnet router),
ADR 0016 (a Tailscale peer is a Headscale user) and ADR 0017 (Headscale's
policy from the grants).

## Context

Parallax adds to Tailscale; it shouldn't take any of Tailscale's own features
away. MagicDNS names, `tailscale cert` and HTTPS `tailscale serve`,
Taildrop, Tailscale SSH and a person's own subnet routers should work as
they do on any tailnet, between a user's own devices. At the pinned
Headscale:

- HTTPS certificates and Taildrop come from Headscale's configuration
  (`dns.certificates`, `taildrop.enabled`, on by default), not the policy.
  A node gets a certificate for its MagicDNS name; Headscale answers the
  ACME DNS-01 challenge through the operator's DNS provider.
- Tailscale SSH comes only from the policy's `ssh` section, which ADR 0017
  left out, so it was off.
- `autogroup:self` covers the addresses of a user's own nodes, not the
  routes they serve. A user's own subnet router was unusable even with its
  routes approved.
- Parallax's firewall dropped everything arriving on the Tailscale
  interface for the gateway host except DNS and ping, and all IPv6. When
  Parallax uses the host's own `tailscaled`, that host's SSH,
  `tailscale serve`, Taildrop and anything on its tailnet address stopped
  working once Parallax ran.

## Decision

- **The host's own tailnet address in host mode.** In the input chain, when
  Parallax uses the host's own `tailscaled` (not Parallax's own `parallax`
  subnet router) and Headscale identifies its user, the firewall allows
  packets on the Tailscale interface to this host's own tailnet IPv6 address
  (after the invalid-state drop, before the IPv6 drop) and tailnet IPv4
  address (after the marking of logged peers' connections) **from that user's
  other untagged devices only** (under `iptables-nft`, it returns from
  Parallax's chain instead, so the host's own INPUT rules still decide, as
  other tables do under nftables; `iptables-nft` renders IPv4 tables only, so
  host IPv6 filtering stays with the host firewall on that backend). When
  Parallax runs its own subnet router (`user = parallax`), or while the host
  router's user is unknown, no exception is emitted at all. Limiting sources
  in the firewall keeps the gateway fail-closed even when Headscale is not
  enforcing Parallax's policy (before the first write, under an operator policy
  before `--take-over`, under `policy.mode: file`, or while policy writes fail;
  issue #155). Replies and related packets to flows the host itself initiated
  sit ahead of the IPv6 drop in `input` so outbound tailnet IPv6 still works.
  Everything else to the gateway host stays as before.
- **Tailscale SSH between a user's own devices**: one `ssh` rule,
  `accept`, from every active Tailscale peer's user to `autogroup:self`, as
  any user or root. Tailscale's own default is `check`, which holds a
  session until the user logs in again; without OIDC that would be an
  approval through Headscale every 12 hours. A device still runs SSH only
  if its owner turns it on (`tailscale set --ssh`).
- **A user's own subnet routes, for that user only.** The routes each node
  serves (advertised and approved; the operator approves them, Parallax
  never does) come with the nodes Parallax reads from Headscale. The policy
  gives each active Tailscale peer's user the routes of its own nodes. Left
  out:
  - exit routes: Parallax is never an exit node, and Headscale can't keep a
    user to their own exit nodes without tags;
  - Parallax's own routes, which the gateway's `tailscaled` serves in host
    mode;
  - a route overlapping Parallax's routes or the tailnet's own ranges;
  - a route overlapping one another user's node serves, or one a node
    outside the peers' nodes serves (tagged, of a user whose name two users
    share, or without an IPv4 address): Headscale picks one node per route
    for everyone, so one user's devices could land on the other's network,
    and a policy can't name the node without tags.
  Contests are judged against every node Headscale has before anything is
  left out, so a route covering one that's left out can't slip through.
  A route left out for any but the first two reasons is named by
  `parallax doctor` and `parallax headscale policy`.
- **MagicDNS, certificates and Taildrop stay Headscale's configuration**,
  the operator's (step 10 manages it). `parallax doctor` reports them, and
  warns when a network zone is the MagicDNS domain or inside it: on a
  device the longer suffix wins, so that zone hides MagicDNS names. A
  MagicDNS domain inside a zone (`ts.mydomain.com` under `mydomain.com`) is
  fine: its names win there.

## Consequences

- A user's devices do between themselves what they do on any tailnet; no
  one reaches another user's devices, as before.
- A change to a node's served routes is an access change: the daemon
  updates the policy within a poll, and logs it. Daemon protocol 11.
- Until then the policy is the one before the change. A route that moved to
  another user's node stays granted to the first user for up to a poll (and
  while an apply fails, the policy stays that of the last one that worked),
  since a grant names a CIDR, not the node serving it. These routes never
  pass Parallax's firewall.
- With the host's own `tailscaled`, the operator's devices reach the
  gateway host on any port of its tailnet address, as Tailscale allows,
  while WireGuard peers and other users' devices still reach only what
  their grants allow.
- Not covered: Funnel and Tailscale Services (Headscale has neither), app
  connectors (tags), Taildrive (not in Tailscale's default policy either),
  sharing a device with another user.

## Alternatives

- **`check` for SSH**, as Tailscale's default: a login approval through
  Headscale every 12 hours, without OIDC.
- **Mirroring the host's tailnet services in the firewall.** Parallax would
  decide what Tailscale already decided, from a policy it writes itself.
- **Leaving own subnet routes out.** Simpler, but someone with a second
  site behind their own Tailscale router would find it unreachable, which
  Tailscale itself doesn't do.
