# ADR 0016: A Tailscale peer is a Headscale user

Status: accepted (step 11b). Builds on ADR 0010 (named grants) and ADR 0014
(Headscale through its API); replaces 0014's one node per peer.

## Context

Until now a Tailscale peer named one Headscale node by id, or a fixed
address. That fits WireGuard, where a peer is one key on one device, but
not Tailscale: a person logs in a phone, a tablet and a TV as one Headscale
user, and new devices come and go without anyone editing Parallax. Peers
also couldn't be added or exported from the CLI, only written by hand with
the node id copied from Headscale.

## Decision

- **A Tailscale peer is a Headscale user** (`[peer.tailscale] user`). Every
  node of that user is the peer: their addresses join the peer's tier, so
  each gets the peer's grants. Tiers, chains, DNS and the proxy are as
  before; a tier's `ts_` set holds more addresses.
- **Only plain user nodes count.** A node needs a user, no tags and an IPv4
  address in `100.64.0.0/10`. Tagged nodes belong to their tags in
  Headscale, whatever user registered them. A user name two Headscale users
  share (possible with OIDC logins) gives neither their nodes, since grants
  couldn't tell them apart. The subnet router's user (`parallax`) can't be
  a peer, and two peers can't name the same user. User names follow
  Headscale's rule, in ASCII.
- **`peer add --transport tailscale` creates the user**, after the
  configuration with the new peer validates. A user that already exists is
  only taken with `--existing`, so a typo can't give someone else's devices
  these grants; `--existing` on a missing user is refused too.
- **Logins.** `peer add` and `parallax export` print a fresh single-use,
  non-ephemeral pre-auth key for the user, valid to the end of the next day
  (UTC), with the `tailscale up` line; it's never stored. Phones and TVs sign
  in from the Tailscale app, and `peer register <peer> <id>` approves that
  login (`/api/v1/auth/register`) as the peer's user, from the id or the
  address of the page the app opens.
- **Removing a peer only takes its grants away.** Parallax never deletes a
  Headscale user or node; the operator does, with Headscale's own commands.
- **Storage.** Migration 0009 adds `tailscale_user`; an existing Tailscale
  peer becomes the user of its own name, disabled: its name was only a
  label, and a Headscale user of that name may be someone else. The node id and address columns
  stay, always empty, rather than rebuilding `peers` under the tables that
  refer to it. Configuration files with `node_id` or `address` are refused
  as unknown fields.
- The daemon protocol carries each node's user (protocol 9). Apply ordering
  keys Tailscale addresses by node, its user and the Headscale, so an address
  that moves to another node, user or Headscale is caught.

## Consequences

- A device joins with no change in Parallax: it gets its access within a
  poll (10 seconds) of logging in.
- Grants are per user, not per device. A device that needs other access
  logs in as another user, with its own peer.
- Activity logging records a Tailscale peer's traffic from every node of
  its user (step 11b.2). The daemon keeps the Headscale answer the last
  working apply used beside that apply's configuration, and the collector
  logs a node's address only while that answer and the latest agree it's
  the same node of the same user at the same Headscale, as it does for a
  WireGuard key (issue #37). Each record keeps the node's id and the name
  Headscale showed for it (logs.db migration 0003, protocol 10), so a
  device nobody expected on a user stands out by its id. Devices joining or
  leaving aren't records yet: that would need Headscale's answer kept
  across restarts, which ADR 0014 doesn't do.
- What Tailscale devices reach of each other directly is still Headscale's
  own policy; step 12 generates it from the grants (ADR 0017).

## Alternatives

- **A separate list of Headscale users beside peers.** Matches the wording
  "peers and Headscale users", but every tier, message and table that names
  peers would need a second kind of principal, for no difference in what
  either does.
- **Adopting existing users silently.** One flag fewer, but a typo would
  hand grants to whoever already has that name.
- **One peer per node, as before.** Every new device would need a change in
  Parallax, and the user is what Headscale's own policy (step 12) speaks in.
