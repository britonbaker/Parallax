# ADR 0015: The subnet router: one tailscaled, driven through its CLI

Status: accepted (step 13). Builds on ADR 0014 (Headscale's API) and
ADR 0013 (the native install).

## Context

Tailscale devices reach the home networks through a subnet router: a
Tailscale client on the gateway that advertises routes to them. Parallax's
firewall already matches `tailscale0` (NETMAP, the `ts_` tier sets, the
proxy redirect), so the router only has to carry packets. Something has to
log it in to Headscale, advertise the right routes, approve them, and keep
its own filtering and NAT out of the way.

Two `tailscaled` on one machine share `tailscale0`, port 41641 and routing
table 52, so they can't run side by side. Some gateways will already be on
Tailscale (the operator's own node), and Parallax never changes an
operator's own Tailscale or Headscale objects (step 10, external mode).

## Decision

- **One `tailscaled` per machine.** Parallax uses whichever client is at
  `--tailscale-socket` (Tailscale's usual socket by default). The image
  starts its own unless `PARALLAX_TAILSCALED=host`; native installs get
  `parallax-tailscaled.service`, which conflicts with `tailscaled.service`
  and is enabled only on a machine not already on Tailscale.
- **Ownership is read, not configured.** A client Parallax started that's
  logged out, or logged in as a node of the configured Headscale under the
  user `parallax` (Parallax's own, created on first login), is Parallax's
  to manage. One
  logged in as any other node is the operator's: Parallax never runs
  `tailscale up` or `set` on it, never approves its routes, and tells the
  operator what to run instead. A node key not known to the configured
  Headscale is left alone too. No configuration field, so no migration.
  Logged out means `LoggedOut` in its prefs (never logged in, or `tailscale
  logout`), not just a missing node key: a `tailscaled` restarted with an
  expired profile has no key either, and its profile's node says whose it is
  (#76).
- **The Headscale user `parallax` is reserved for Parallax's router.**
  Ownership is that user's name, so an operator's own account must not be
  called `parallax` (local or OIDC): Parallax would manage that account's
  nodes as its own. Checking which pre-auth key a node used would need state
  Parallax doesn't keep, for a name an operator can simply avoid.
- **Driven through the `tailscale` CLI** (`status --json`, `debug prefs`,
  `up`, `set`), like `wg` and `nft` (ADR 0001), through `ProcessRunner`.
  Headscale's API creates the user and a single-use pre-auth key (void after
  two days if the login fails) and approves routes. The key goes to
  `tailscale up` on stdin (`--auth-key=file:/dev/stdin`), never in argv.
- **Its settings are Parallax's:** routes to each network's client subnet
  plus the DNS and proxy addresses (so Tailscale devices use the same DNS
  address as WireGuard's, wherever the router's tailnet IP is), netfilter
  mode off, no SNAT, no accepted DNS or routes. Each network's `masquerade`
  decides NAT for both transports. Approved routes are set to exactly the
  advertised ones, so a removed network is withdrawn.
- **The daemon keeps it so**, every 30 seconds and after each saved change,
  in a task of its own: it doesn't touch the database, so it doesn't go
  through the engine. Problems are logged once; `parallax doctor` reports
  the state and only warns. A look whose configuration is replaced, or that
  is in flight when the daemon stops, changes nothing more.
- **It stops routing when Parallax stops.** Its own filtering is off, so
  without Parallax's firewall it would forward Tailscale peers into unmapped
  networks unfiltered (#75). A stopping daemon first takes its own router's
  routes away (`tailscale set --advertise-routes=`: tailscaled then drops
  forwarded packets at once, Headscale or not), then removes the firewall.
  If that fails or takes too long, the daemon fails closed: it leaves the
  firewall and `wg0` in place, as a crash does, and says so. A node key a
  look found as Parallax's is trusted at shutdown without asking
  Headscale, and kept while later looks can't tell whose the router is (the
  configuration moved to another Headscale, which doesn't know it; waiting;
  a failed look); only a look that finds the operator's node clears it
  (#119). A tailscaled socket that can't be reached means no router only
  when no look found Parallax's own router (restarted, a host's own
  tailscaled would route its saved routes again) and the Tailscale interface is gone too, the current
  configuration's and the last applied one's; a socket that refuses gets a
  few seconds for a restarting tailscaled to come back. A client is matched to
  its Headscale node by key and node id, since an earlier login can leave
  two nodes with one key.
  `parallax-tailscaled.service` is `PartOf=parallax.service` and wanted by
  it, so it stops, restarts and starts with Parallax.
- **Started again, it routes nothing until Parallax is back** (#120). A
  crash, `SIGKILL` or power cut skips the withdraw, and at boot the router
  starts before Parallax. So Parallax's own `tailscaled` (the unit's, the
  image's) starts with `--config` set to stopped and no routes, unlocked so
  the daemon can still change it: whatever it saved, only a running
  daemon brings it up, after its firewall. If only the daemon dies, the
  router keeps routing, but the firewall stays in place with it. A daemon whose first apply
  fails withdraws the router's routes before it removes what the apply
  added, as at shutdown, and keeps it all if it can't.
- **Parallax logs in only a `tailscaled` it started** (#130). A host's own
  starts at boot on the routes it saved, before Parallax, and Parallax
  can't give it `--config`. Nothing on the socket says how a `tailscaled`
  was started (its LocalAPI doesn't name the config file, and reloading it
  would stop a running router), and the service can't see the host's
  processes (`ProtectProc=invisible`, or Docker's PID namespace). So the unit
  and the image leave a file next to the socket (`<socket>.parallax`),
  `parallax-tailscaled.service` in its runtime directory, which goes when it
  stops. Without it, a logged-out client stays logged out, and the operator
  is told to log it in as their own node or use Parallax's. One already
  logged in as Parallax's node (by an older Parallax) gets its routes taken
  away and is used no more; until they're gone, a stopping daemon still
  withdraws it as Parallax's.
  This drops a host client Parallax used to take over: the operator's own
  node, the documented case, is unchanged.
- **Native `tailscaled` runs as root, bounded:** only `CAP_NET_ADMIN` and
  `CAP_NET_RAW`, only `/dev/net/tun`, the service's sandbox otherwise. Its
  `ExecStartPost` makes `parallax` its operator, so the unprivileged daemon
  can manage it.

## Consequences

- A machine already on hosted Tailscale (not the configured Headscale) can't
  be the router; Parallax says so.
- The operator's own router needs their hands on every route change.
- `tailscale up --reset` puts every setting back on login, so manual
  changes to Parallax's own router don't survive (by design).
- *(Step 12, ADR 0017: the policy doesn't use `autoApprovers`; the API
  approval here stays, since it also withdraws removed routes.)*
- Tags, `autoApprovers` and the ACL policy (step 12) can later replace the
  API route approval; the ownership rule stays.
