# ADR 0019: Built-in web GUI

Status: accepted (steps 15–16).

## Decision

Parallax serves a built-in web GUI from inside `parallax daemon`, using
Dioxus 0.7 fullstack (server-side rendering plus an embedded WebAssembly
client bundle) styled with Tailwind CSS v4 (compiled by the standalone
`tailwindcss` binary, with no Node runtime or npm in the build). The
shipped `parallax` binary remains a single self-contained executable with
all CSS, JavaScript glue, and WebAssembly bytes embedded at compile time.

- **Listener and port (`[server.gui]`).** Enabled by default on
  `127.0.0.1:20568` (`0x5058`, ASCII "PX", matching Parallax's `nflog`
  group; IANA-unassigned and clear of Headscale's `8080`/`9090` and the
  HTTPS proxy's `8443`). Binding loopback lets an operator's reverse
  proxy reach the GUI locally without exposing the port on the LAN or
  tunnel interfaces. Setting a LAN address or `0.0.0.0` exposes it on the
  LAN while the firewall gates tunnel access.
- **Explicit tunnel grant (`Rule::Gui`).** When `server.gui.enabled` is
  true and `server.gui.listen` is not loopback, the firewall's `INPUT`
  chain accepts TCP to `server.gui.port` from tunnel interfaces (`wg0`,
  `tailscale0`) only for tiers holding `Rule::Gui`, then logs (if
  `log_denied`) and drops all other tunnel traffic to that port before
  both the `100.64.0.0/10` tailnet pass (for `0.0.0.0`) and the
  `gateway_address` accepts. Neither `all_networks` nor a host rule
  covering the gateway opens the GUI implicitly, and guest tiers never
  reach it. Validation warns loudly when an `everyone = true` grant
  includes `gui`.
- **Authentication and sessions (`parallax.db`, migration 0010).** A
  single local `admin` account stored in `gui_users` with an Argon2id
  PHC hash and credential generation counter, plus random 32-byte session
  tokens stored by SHA-256 digest in `gui_sessions` and issued via
  `HttpOnly; SameSite=Lax` cookies (`Secure` added automatically when
  `X-Forwarded-Proto: https` arrives from a loopback reverse proxy).
  First-run browser setup requires a one-time setup token written `0600`
  to `<out>/gui-setup.token` by the daemon (and deleted once an admin
  exists), or the operator can initialize or reset the password directly
  with `parallax gui password`, which revokes active sessions and bumps
  the credential generation. Password verification is concurrency-bounded
  and rate-limited, and auth POSTs enforce same-origin headers. Backup
  snapshots exclude `gui_sessions` (so logins never churn checksums or
  leak active tokens), and backup restores always clear `gui_sessions`
  and bump the credential generation while keeping `gui_users` from the
  restored snapshot. The schema leaves room for passkeys or OIDC later.
- **Direct daemon integration.** The Axum server runs as a task inside
  `parallax daemon` alongside DNS and the HTTPS proxy (ADR 0007),
  binding only once the matching firewall ruleset is confirmed applied
  (`applied == config` for `server.gui`), reading the daemon's published
  in-memory view, querying `logs.db`, and reading or updating
  `gui_users`/`gui_sessions` through a cloned Turso handle without
  blocking the apply engine.
- **Read-only foundation first.** The initial release ships the listener,
  firewall gating, authentication, and read-only views (Overview,
  three-column Topology with path tracing and slide-over inspector, Peers
  and Headscale users with "what can this peer reach?", Grants, Networks
  and Services, and Activity Logs). Configuration edits, plan diffs,
  drag-to-wire with per-peer direct grants, and the add-device flow land
  in follow-up work.

## Why

- **Single binary.** Embedding the compiled Tailwind CSS and Dioxus
  WebAssembly bundle keeps Docker, static musl binaries, `.deb`, and Arch
  packages identical in shape with no separate frontend container or
  runtime asset folder.
- **No Node in the build.** Using the official standalone `tailwindcss`
  CLI (SHA-256 pinned in CI and Docker) and `wasm-bindgen` static musl
  binaries keeps the toolchain Rust-only while still letting designers
  edit every color, radius, and spacing token in a single Tailwind
  `@theme` CSS file (`crates/parallax-gui/assets/input.css`).
- **Fail-closed firewalling.** Placing the `gui` accept/drop rules ahead
  of both `own_tailnet` and `gateway_address` ensures an operator testing
  on `0.0.0.0` or a LAN IP cannot accidentally expose the admin UI to a
  guest peer or an unprivileged Tailscale node.

## Rejected

- **Listening on `8080` or `9090`.** Both are used by Headscale in
  `docker/compose.yml` under host networking.
- **Implicit GUI access under `all_networks`.** Keeping GUI access a
  separate `gui` rule prevents broad LAN grants from silently granting
  control-plane changes over a tunnel.
- **HTTP over the Unix socket.** The daemon already hosts DNS and the
  HTTPS proxy in-process (ADR 0007); running the GUI server inside it
  avoids duplicating protocol plumbing and keeps reads zero-copy from the
  published view.
