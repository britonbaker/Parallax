//! What Parallax reads from Headscale, the Tailscale control server: its
//! users and nodes, through the admin API (`/api/v1`) at
//! `server.headscale.server_url`, with the API key in
//! `server.headscale.api_key_file` (ADR 0014).
//!
//! A Tailscale peer is a Headscale user (ADR 0016): every node that user
//! logs in is the peer. Headscale decides each node's address, so the
//! addresses it reports for the user's nodes are the ones the firewall, DNS
//! and the proxy use for that peer: the daemon asks every [`POLL_SECONDS`]
//! and applies again when one changes. Only the latest answer counts; when
//! Headscale can't be reached, the last one stays in effect (the nodes keep
//! the tunnels they have meanwhile).
//!
//! The requests go through [`HeadscaleApi`], so everything here is tested
//! against recorded replies.

use std::collections::BTreeMap;
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::doctor::{Check, Outcome};
use crate::io::{HeadscaleApi, HttpReply};
use crate::model::{Config, HeadscaleServer, TransportKind};
use crate::secret::Secret;
use crate::{Error, Result, TAILSCALE_CGNAT, TAILSCALE_ULA};

/// How often the daemon asks Headscale for its nodes. A new node gets its
/// access within this long of logging in.
pub const POLL_SECONDS: u64 = 10;

/// A Headscale user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: u64,
    pub name: String,
}

/// A Headscale node: one device logged in to the tailnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: u64,
    /// The name Headscale shows for it (`givenName`): the hostname it
    /// logged in with, made unique by Headscale; only an admin changes it
    /// after that.
    pub name: String,
    /// The user it belongs to; empty for a node without one.
    pub user: String,
    /// That user's id.
    pub user_id: Option<u64>,
    /// Its tags. A tagged node belongs to its tags, not to a user, so it is
    /// never a peer, whatever user it logged in as.
    pub tags: Vec<String>,
    /// Its tailnet IPv4 address; `None` when Headscale gave it only IPv6.
    pub address: Option<Ipv4Addr>,
    /// Its tailnet IPv6 address (in [`TAILSCALE_ULA`]); `None` when Headscale
    /// gave it only IPv4.
    pub address6: Option<Ipv6Addr>,
    pub online: bool,
    /// `nodekey:...`, as its client reports it.
    pub node_key: String,
    /// The routes it advertises, and those Headscale approved.
    pub available_routes: Vec<String>,
    pub approved_routes: Vec<String>,
}

/// A node that can be a peer: it has a user, no tags and an IPv4 address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub user_id: u64,
    pub user: String,
    pub address: Ipv4Addr,
    /// Its name ([`Node::name`]), which activity records keep. Its id, not
    /// this, says which device it is: a new device may pick a familiar
    /// name.
    pub name: String,
    /// The subnet routes it serves: advertised and approved, sorted. Its
    /// user's devices may reach them (ADR 0018), the operator approves
    /// them, Parallax never does.
    pub routes: Vec<ipnet::IpNet>,
}

/// The nodes that can be peers, by node id: what generation needs.
pub type Tailnet = BTreeMap<u64, Member>;

/// The gateway host's own Tailscale node in host mode (not Parallax's own
/// router) and the other untagged devices of its Headscale user, for the
/// `tailscale0` input exception (issue #155). Empty in own-router mode or when
/// unknown: the firewall then emits no exception and fails closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostTailnet {
    /// This host's own tailnet IPv4 address (in `100.64.0.0/10`), when it has
    /// one and its user has at least one other IPv4 device.
    pub v4: Option<Ipv4Addr>,
    /// This host's own tailnet IPv6 address (in `fd7a:115c:a1e0::/48`), when
    /// it has one and its user has at least one other IPv6 device.
    pub v6: Option<Ipv6Addr>,
    /// Tailnet IPv4 addresses of the host router's user's other untagged
    /// devices, sorted.
    pub sources_v4: Vec<Ipv4Addr>,
    /// Tailnet IPv6 addresses of the host router's user's other untagged
    /// devices, sorted.
    pub sources_v6: Vec<Ipv6Addr>,
}

impl HostTailnet {
    /// Keep only tailnet-range addresses, sort and dedup sources, and drop a
    /// family whose host address or source list is missing so an empty family
    /// always equals `None`/`[]`.
    pub fn normalized(mut self) -> Self {
        self.v4 = self.v4.filter(|a| TAILSCALE_CGNAT.contains(a));
        self.v6 = self.v6.filter(|a| TAILSCALE_ULA.contains(a));
        self.sources_v4.retain(|a| TAILSCALE_CGNAT.contains(a));
        self.sources_v4.sort();
        self.sources_v4.dedup();
        self.sources_v6.retain(|a| TAILSCALE_ULA.contains(a));
        self.sources_v6.sort();
        self.sources_v6.dedup();
        if self.v4.is_none() || self.sources_v4.is_empty() {
            self.v4 = None;
            self.sources_v4.clear();
        }
        if self.v6.is_none() || self.sources_v6.is_empty() {
            self.v6 = None;
            self.sources_v6.clear();
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.v4.is_none() && self.v6.is_none()
    }
}

/// The gateway host's own Tailscale node and its user's other untagged
/// devices, for the `tailscale0` input exception in host mode (issue #155).
/// Empty in own-router mode (`client.own`, or the node belongs to
/// [`crate::subnet_router::USER`]), while the client isn't running, or when
/// the node is tagged or has no user: the firewall then emits no exception
/// and fails closed.
pub fn host_tailnet(client: &crate::subnet_router::Client, nodes: &[Node]) -> HostTailnet {
    if client.own || client.state != "Running" {
        return HostTailnet::default();
    }
    let Some(host) = client.node(nodes) else {
        return HostTailnet::default();
    };
    if host.user == crate::subnet_router::USER || !host.tags.is_empty() {
        return HostTailnet::default();
    }
    let Some(user_id) = host.user_id else {
        return HostTailnet::default();
    };
    let sources_v4 = nodes
        .iter()
        .filter(|n| n.id != host.id && n.tags.is_empty() && n.user_id == Some(user_id))
        .filter_map(|n| n.address)
        .collect();
    let sources_v6 = nodes
        .iter()
        .filter(|n| n.id != host.id && n.tags.is_empty() && n.user_id == Some(user_id))
        .filter_map(|n| n.address6)
        .collect();
    HostTailnet {
        v4: host.address,
        v6: host.address6,
        sources_v4,
        sources_v6,
    }
    .normalized()
}

/// What changed in the host-mode Tailscale input exception, for the log.
pub fn host_tailnet_changes(before: &HostTailnet, after: &HostTailnet) -> Option<String> {
    if before == after {
        return None;
    }
    if after.is_empty() {
        return Some("host Tailscale input exception: off".into());
    }
    let mut parts = Vec::new();
    if let Some(v4) = after.v4 {
        let srcs: Vec<String> = after.sources_v4.iter().map(ToString::to_string).collect();
        parts.push(format!("{v4} from {}", srcs.join(", ")));
    }
    if let Some(v6) = after.v6 {
        let srcs: Vec<String> = after.sources_v6.iter().map(ToString::to_string).collect();
        parts.push(format!("{v6} from {}", srcs.join(", ")));
    }
    Some(format!(
        "host Tailscale input exception: allowing {}",
        parts.join("; ")
    ))
}

/// The nodes of `user`, by id. None when two Headscale users share the
/// name (possible with OIDC logins): the grants can't tell them apart, so
/// neither gets them.
pub fn nodes_of<'t>(tailnet: &'t Tailnet, user: &str) -> Vec<(u64, &'t Member)> {
    let nodes: Vec<(u64, &Member)> = tailnet
        .iter()
        .filter(|(_, m)| m.user == user)
        .map(|(id, m)| (*id, m))
        .collect();
    if nodes.windows(2).any(|w| w[0].1.user_id != w[1].1.user_id) {
        return Vec::new();
    }
    nodes
}

/// The addresses of `user`'s nodes, sorted ([`nodes_of`]).
pub fn addresses_of(tailnet: &Tailnet, user: &str) -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = nodes_of(tailnet, user)
        .into_iter()
        .map(|(_, m)| m.address)
        .collect();
    out.sort();
    out
}

/// Whether a Headscale user can be named `name`: Headscale's own rule
/// (at least two characters, a letter first, then letters, digits, `-`,
/// `.`, `_` and at most one `@`), in ASCII only, so the name goes into a
/// request as it is.
pub fn check_user_name(name: &str) -> std::result::Result<(), &'static str> {
    if name.len() < 2 {
        return Err("is too short: at least two characters");
    }
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return Err("must start with a letter");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '@'))
    {
        return Err("may hold only ASCII letters, digits, '-', '.', '_' and '@'");
    }
    if name.matches('@').count() > 1 {
        return Err("may hold at most one '@'");
    }
    Ok(())
}

/// Whether any peer is on Tailscale, so the gateway has to ask Headscale
/// for its users' nodes.
pub fn needed(config: &Config) -> bool {
    config
        .peers
        .iter()
        .any(|p| p.transport == TransportKind::Tailscale)
}

/// Headscale's version (`/version`, which needs no key).
pub fn version(server: &HeadscaleServer, api: &dyn HeadscaleApi) -> Result<String> {
    #[derive(Deserialize)]
    struct Version {
        version: String,
    }
    let body = get(server, api, "/version")?;
    let v: Version = parse(server, "/version", &body)?;
    Ok(v.version)
}

/// Every user.
pub fn users(server: &HeadscaleServer, api: &dyn HeadscaleApi) -> Result<Vec<User>> {
    #[derive(Deserialize)]
    struct Users {
        users: Vec<WireUser>,
    }
    const PATH: &str = "/api/v1/user";
    let body = get(server, api, PATH)?;
    let users: Users = parse(server, PATH, &body)?;
    users
        .users
        .into_iter()
        .map(|u| u.into_user(server, PATH))
        .collect()
}

/// Every node.
pub fn nodes(server: &HeadscaleServer, api: &dyn HeadscaleApi) -> Result<Vec<Node>> {
    #[derive(Deserialize)]
    struct Nodes {
        nodes: Vec<WireNode>,
    }
    const PATH: &str = "/api/v1/node";
    let body = get(server, api, PATH)?;
    let nodes: Nodes = parse(server, PATH, &body)?;
    nodes
        .nodes
        .into_iter()
        .map(|n| n.into_node(server, PATH))
        .collect()
}

/// The user called `name`, if there is one.
pub fn user(server: &HeadscaleServer, api: &dyn HeadscaleApi, name: &str) -> Result<Option<User>> {
    #[derive(Deserialize)]
    struct Users {
        users: Vec<WireUser>,
    }
    // Names Parallax asks for are its own constants: nothing to escape.
    let path = format!("/api/v1/user?name={name}");
    let body = get(server, api, &path)?;
    let users: Users = parse(server, &path, &body)?;
    users
        .users
        .into_iter()
        .find(|u| u.name == name)
        .map(|u| u.into_user(server, &path))
        .transpose()
}

/// Create the user `name`.
pub fn create_user(server: &HeadscaleServer, api: &dyn HeadscaleApi, name: &str) -> Result<User> {
    #[derive(Deserialize)]
    struct Created {
        user: WireUser,
    }
    const PATH: &str = "/api/v1/user";
    let body = post(server, api, PATH, &serde_json::json!({ "name": name }))?;
    let created: Created = parse(server, PATH, &body)?;
    created.user.into_user(server, PATH)
}

/// The one user called `name`, with how many nodes it has; `None` when
/// Headscale has no such user. An error when several share the name
/// (possible with OIDC logins): a peer couldn't tell them apart.
pub fn existing_user(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    name: &str,
) -> Result<Option<(User, usize)>> {
    let Some(user) = unique_user(server, api, name)? else {
        return Ok(None);
    };
    let count = nodes(server, api)?
        .iter()
        .filter(|n| n.user_id == Some(user.id) && n.tags.is_empty())
        .count();
    Ok(Some((user, count)))
}

/// The one user called `name`: [`existing_user`] without the nodes.
fn unique_user(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    name: &str,
) -> Result<Option<User>> {
    let mut found: Vec<User> = users(server, api)?
        .into_iter()
        .filter(|u| u.name == name)
        .collect();
    match (found.pop(), found.is_empty()) {
        (None, _) => Ok(None),
        (Some(user), true) => Ok(Some(user)),
        (Some(_), false) => Err(Error::Headscale(format!(
            "Headscale at {} has {} users called '{name}'; a peer can't tell them apart",
            server.server_url,
            found.len() + 1
        ))),
    }
}

/// Log a device in as `user`: the login it started from the Tailscale app
/// (its id, `hskey-authreq-...`, is on the page the app opens) becomes a
/// node of that user. Returns the node.
pub fn register(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    user: &str,
    auth_id: &str,
) -> Result<Node> {
    #[derive(Deserialize)]
    struct Registered {
        node: WireNode,
    }
    // Headscale picks the user by name: make sure the name is one user's.
    if unique_user(server, api, user)?.is_none() {
        return Err(no_user(server, user));
    }
    const PATH: &str = "/api/v1/auth/register";
    let request = serde_json::json!({ "user": user, "authId": auth_id });
    let body = post(server, api, PATH, &request)?;
    let registered: Registered = parse(server, PATH, &body)?;
    registered.node.into_node(server, PATH)
}

/// The login id in what someone pasted: the id itself, or the address of
/// the page the Tailscale app opened (`.../register/hskey-authreq-...`).
pub fn auth_id(pasted: &str) -> std::result::Result<&str, String> {
    const PREFIX: &str = "hskey-authreq-";
    let id = pasted
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let random = id.strip_prefix(PREFIX).unwrap_or_default();
    if random.len() == 24 && random.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(id)
    } else {
        Err(format!(
            "'{pasted}' isn't a Headscale login id: it looks like {PREFIX} and 24 hex digits, on the page the Tailscale app opens"
        ))
    }
}

/// A single-use pre-auth key for `user`, void after `expires` (UTC
/// midnight). Headscale shows the key only in this reply.
pub fn create_pre_auth_key(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    user: u64,
    expires: crate::date::Date,
) -> Result<Secret> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Created {
        pre_auth_key: Key,
    }
    #[derive(Deserialize)]
    struct Key {
        key: String,
    }
    const PATH: &str = "/api/v1/preauthkey";
    let request = serde_json::json!({
        "user": user.to_string(),
        "reusable": false,
        "ephemeral": false,
        "expiration": format!("{expires}T00:00:00Z"),
    });
    let body = post(server, api, PATH, &request)?;
    // Not `parse`: its error would quote serde's, which can quote the key.
    let created: Created = serde_json::from_str(&body).map_err(|_| {
        Error::Headscale(format!(
            "Headscale at {} answered POST {PATH} with a reply Parallax can't read",
            server.server_url
        ))
    })?;
    Ok(Secret::new(created.pre_auth_key.key))
}

/// How a device logs in as a Tailscale peer's Headscale user: a fresh
/// single-use pre-auth key, void at the start of `expires` (UTC), for a
/// computer, and the steps for a phone or TV, whose app signs in through
/// Headscale's page instead (`parallax peer register`).
#[derive(Debug)]
pub struct Login {
    pub key: Secret,
    pub expires: crate::date::Date,
}

/// A new [`Login`] for `user`, which must exist. The key works until the
/// end of the next day (UTC), as the subnet router's does.
pub fn login(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    user: &str,
    today: crate::date::Date,
) -> Result<Login> {
    let Some(found) = unique_user(server, api, user)? else {
        return Err(no_user(server, user));
    };
    login_for(server, api, &found, today)
}

/// [`login`] for a user already looked up.
pub fn login_for(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    user: &User,
    today: crate::date::Date,
) -> Result<Login> {
    let expires = crate::date::Date::from_unix_days(today.to_unix_days() + 2);
    let key = create_pre_auth_key(server, api, user.id, expires)?;
    Ok(Login { key, expires })
}

fn no_user(server: &HeadscaleServer, user: &str) -> Error {
    Error::Headscale(format!(
        "Headscale at {} has no user '{user}'; create it with `headscale users create {user}`, or remove the peer and add it again",
        server.server_url
    ))
}

impl Login {
    /// What `parallax export` prints for `peer`, Headscale user `user`.
    /// It holds the key: shown once, never stored.
    pub fn instructions(&self, server: &HeadscaleServer, peer: &str, user: &str) -> String {
        let url = server.server_url.trim_end_matches('/');
        format!(
            "# Tailscale login for peer '{peer}' (Headscale user {user}).\n\
             # On a computer: run this once. The key logs in one device, until {} 00:00 UTC.\n\
             tailscale up --login-server {url} --accept-routes --auth-key {}\n\
             # On a phone or TV: in the Tailscale app, use the custom server {url} and\n\
             # sign in. Then approve the login with the id on the page it opens:\n\
             #   parallax peer register {peer} <id>\n",
            self.expires,
            self.key.expose()
        )
    }
}

/// Approve exactly `routes` for node `id`; any other approved route is
/// withdrawn.
pub fn approve_routes(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    id: u64,
    routes: &[ipnet::Ipv4Net],
) -> Result<()> {
    let path = format!("/api/v1/node/{id}/approve_routes");
    let routes: Vec<String> = routes.iter().map(ToString::to_string).collect();
    post(server, api, &path, &serde_json::json!({ "routes": routes })).map(drop)
}

/// Where Headscale's policy stands against the one Parallax generates
/// (ADR 0017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyState {
    /// Headscale has it already.
    InPlace,
    /// Parallax just wrote it.
    Written,
    /// Headscale has a policy Parallax didn't write: left alone until
    /// `parallax headscale policy --take-over`.
    NotOurs,
}

/// Whether Parallax may replace `live`: none, or one it wrote (its first
/// line is exactly [`crate::generate::headscale::MARKER`]).
pub fn policy_is_ours(live: &str) -> bool {
    live.trim().is_empty() || live.lines().next() == Some(crate::generate::headscale::MARKER)
}

/// Headscale's policy as stored, comments and all; empty when none is.
/// The v1 API keeps the text as written (v2 serves comments only to a
/// client asking for HuJSON).
pub fn policy(server: &HeadscaleServer, api: &dyn HeadscaleApi) -> Result<String> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(default)]
        policy: String,
    }
    const PATH: &str = "/api/v1/policy";
    let reply = api.get(PATH)?;
    // A database with no policy yet answers this way (Headscale's
    // `ErrPolicyNotFound`).
    if reply.status == 500 && reply.body.contains("acl policy not found") {
        return Ok(String::new());
    }
    let body = answer(server, "GET", PATH, reply)?;
    Ok(parse::<Reply>(server, PATH, &body)?.policy)
}

/// The `If-Match` that holds while Headscale still stores `live`: its
/// ETag, the quoted SHA-256 of the stored text, or `ts-default` while none
/// is stored (Headscale's v2 ACL API).
fn if_match(live: &str) -> String {
    use sha2::{Digest, Sha256};
    if live.is_empty() {
        return "\"ts-default\"".into();
    }
    let sum = Sha256::digest(live.as_bytes());
    let hex: String = sum.iter().map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

/// Give Headscale `wanted` unless it has it already, or has a policy
/// Parallax didn't write and `take_over` isn't set. The write holds only if
/// Headscale still has the policy just read, so one an operator saves in
/// between is never replaced unseen: it's read again and judged again.
pub fn keep_policy(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    wanted: &str,
    take_over: bool,
) -> Result<PolicyState> {
    const PATH: &str = "/api/v2/tailnet/-/acl";
    for _ in 0..3 {
        let live = policy(server, api)?;
        if live == wanted {
            return Ok(PolicyState::InPlace);
        }
        if !take_over && !policy_is_ours(&live) {
            return Ok(PolicyState::NotOurs);
        }
        let reply = api.post_if_match(PATH, wanted, &if_match(&live))?;
        match reply.status {
            412 => continue,
            // Headscale takes a policy over its API only from its database.
            400 if reply.body.contains("update is disabled") => {
                return Err(Error::Headscale(format!(
                    "Headscale at {} keeps its policy in a file, so Parallax can't write it: set `policy.mode: database` in Headscale's config.yaml (as docker/headscale/config.yaml does) and restart it",
                    server.server_url
                )))
            }
            _ => return answer(server, "POST", PATH, reply).map(|_| PolicyState::Written),
        }
    }
    Err(Error::Headscale(format!(
        "Headscale at {}: its policy kept changing while Parallax wrote its own; trying again later",
        server.server_url
    )))
}

/// The nodes that can be peers: those with a user, no tags and an IPv4
/// address, whose user's name no other user in `users` has. A second user
/// of the same name (possible with OIDC logins) may have no nodes at all,
/// so the node list alone can't tell.
pub fn tailnet(nodes: &[Node], users: &[User]) -> Tailnet {
    nodes
        .iter()
        .filter_map(|n| {
            let mut member = member_of(n, users)?;
            // A route another user's node, or one outside the map, also
            // serves isn't only this user's: Headscale sends a route to one
            // node for everyone (ADR 0018). Judged here, against every node,
            // before anything is left out.
            let routes = std::mem::take(&mut member.routes);
            member.routes = routes
                .into_iter()
                .filter(|r| contester(nodes, users, n, member.user_id, r).is_none())
                .collect();
            Some((n.id, member))
        })
        .collect()
}

/// Another node serving a route that overlaps `route` of `node` (of user
/// `user_id`): one not of the same user, or outside the map. Not
/// Parallax's own router: it serves only Parallax's routes, which
/// generation judges against the configuration, and says so.
fn contester<'n>(
    nodes: &'n [Node],
    users: &[User],
    node: &Node,
    user_id: u64,
    route: &ipnet::IpNet,
) -> Option<&'n Node> {
    nodes.iter().find(|o| {
        let member = member_of(o, users);
        o.id != node.id
            && !member
                .as_ref()
                .is_some_and(|m| m.user == crate::subnet_router::USER)
            && member.is_none_or(|m| m.user_id != user_id)
            && serves_overlapping(o, route)
    })
}

/// `n` as a [`Member`], if it can be a peer's: a user, no tags, an IPv4
/// address, and a user's name no other user in `users` has. The one user
/// of the node's name must be the node's own: the users were listed before
/// the nodes, and another of that name may have come since.
fn member_of(n: &Node, users: &[User]) -> Option<Member> {
    let mut named = users.iter().filter(|u| u.name == n.user);
    let unique = match (named.next(), named.next()) {
        (Some(only), None) => n.user_id == Some(only.id),
        _ => false,
    };
    if !n.tags.is_empty() || !unique {
        return None;
    }
    Some(Member {
        user_id: n.user_id?,
        user: n.user.clone(),
        address: n.address?,
        name: n.name.clone(),
        routes: served_routes(n),
    })
}

/// Whether `node` serves a route, other than an exit route, that
/// overlaps `route`.
fn serves_overlapping(node: &Node, route: &ipnet::IpNet) -> bool {
    // An exit route is never given (ADR 0018), so it's never contested.
    if route.prefix_len() == 0 {
        return false;
    }
    served_routes(node)
        .iter()
        .any(|o| o.prefix_len() > 0 && (o.contains(route) || route.contains(o)))
}

/// The routes of active Tailscale peers' own nodes the policy leaves out,
/// each with why (ADR 0018): those [`contested_routes`] names, then those
/// [`crate::generate::headscale::own_routes`] does. `parallax doctor` and
/// `parallax headscale policy` show them.
pub fn left_out_routes(model: &crate::Model<'_>, nodes: &[Node], users: &[User]) -> Vec<String> {
    let peers: Vec<String> = model
        .active_peers()
        .filter(|p| p.transport == crate::model::TransportKind::Tailscale)
        .filter_map(|p| p.tailscale.as_ref())
        .filter(|t| !t.user.contains('@'))
        .map(|t| format!("user {}'s ", t.user))
        .collect();
    contested_routes(nodes, users)
        .into_iter()
        .filter(|p| peers.iter().any(|u| p.starts_with(u)))
        .chain(crate::generate::headscale::own_routes(model).1)
        .collect()
}

/// The routes members serve that [`tailnet`] leaves out because another
/// user's node, or one outside it (tagged, of a user whose name two users
/// share, or without an IPv4 address), serves an overlapping one, as
/// `parallax doctor` says.
pub fn contested_routes(nodes: &[Node], users: &[User]) -> Vec<String> {
    let mut out = Vec::new();
    for n in nodes {
        let Some(member) = member_of(n, users) else {
            continue;
        };
        for route in &member.routes {
            let Some(o) = contester(nodes, users, n, member.user_id, route) else {
                continue;
            };
            let whose = match member_of(o, users) {
                Some(m) => format!("user {}'s node {:?}", m.user, m.name),
                None => format!(
                    "node {:?} (tagged, of an ambiguous user or without an IPv4 address)",
                    o.name
                ),
            };
            out.push(format!(
                "user {}'s node {:?} serves {route}, which overlaps a route {whose} serves, and Headscale sends a route to one node for everyone",
                member.user, member.name
            ));
        }
    }
    out
}

/// The routes `node` serves: advertised and approved, parsed, sorted. An
/// approval alone serves nothing (Headscale keeps it for a route the node
/// stopped advertising).
fn served_routes(node: &Node) -> Vec<ipnet::IpNet> {
    let mut out: Vec<ipnet::IpNet> = node
        .approved_routes
        .iter()
        .filter(|r| node.available_routes.contains(r))
        .filter_map(|r| r.parse::<ipnet::IpNet>().ok())
        .map(|r| r.trunc())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Whether `a` and `b` give the same access: the same nodes, of the same
/// users, at the same addresses, serving the same routes. Names aside: a device renamed changes no
/// firewall, DNS or proxy rule, only what activity records call it.
pub fn same_access(a: &Tailnet, b: &Tailnet) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|((i, m), (j, n))| {
            i == j
                && m.user_id == n.user_id
                && m.user == n.user
                && m.address == n.address
                && m.routes == n.routes
        })
}

/// What changed between two tailnets, one line per node, for the log.
pub fn changes(before: Option<&Tailnet>, after: &Tailnet) -> Vec<String> {
    let empty = Tailnet::new();
    let before = before.unwrap_or(&empty);
    let mut lines = Vec::new();
    for (id, m) in after {
        let (user, address) = (&m.user, m.address);
        match before.get(id) {
            Some(old) if old == m => {}
            Some(old) if old.user_id == m.user_id && old.user != m.user => {
                lines.push(format!(
                    "Headscale node {id}: its user {} is now called {user}",
                    old.user
                ));
                if old.address != address {
                    lines.push(format!(
                        "Headscale node {id} of user {user} moved from {} to {address}",
                        old.address
                    ));
                }
            }
            Some(old) if old.user_id != m.user_id => lines.push(format!(
                "Headscale node {id} moved from user {} to user {user}, at {address}",
                old.user
            )),
            Some(old) if old.address != address => lines.push(format!(
                "Headscale node {id} of user {user} moved from {} to {address}",
                old.address
            )),
            Some(_) => {}
            None if m.routes.is_empty() => lines.push(format!(
                "Headscale node {id} {:?} of user {user} is {address}",
                m.name
            )),
            None => lines.push(format!(
                "Headscale node {id} {:?} of user {user} is {address}, serving routes {}",
                m.name,
                m.routes
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
        if let Some(old) = before
            .get(id)
            .filter(|old| old.user_id == m.user_id && old.routes != m.routes)
        {
            let list = |r: &[ipnet::IpNet]| {
                if r.is_empty() {
                    "none".to_string()
                } else {
                    r.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            lines.push(format!(
                "Headscale node {id} of user {user} serves routes {} (was {})",
                list(&m.routes),
                list(&old.routes)
            ));
        }
        if let Some(old) = before
            .get(id)
            .filter(|old| old.user_id == m.user_id && old.name != m.name)
        {
            lines.push(format!(
                "Headscale node {id} of user {user}: {:?} is now called {:?}",
                old.name, m.name
            ));
        }
    }
    for (id, old) in before.iter().filter(|(id, _)| !after.contains_key(id)) {
        lines.push(format!(
            "Headscale node {id} {:?} of user {} is gone",
            old.name, old.user
        ));
    }
    lines
}

/// The peer that is Headscale user `user`, if any.
fn peer_of<'a>(config: &'a Config, user: &str) -> Option<&'a str> {
    tailscale_peers(config)
        .find(|(_, u)| *u == user)
        .map(|(name, _)| name)
}

/// Each Tailscale peer's name and Headscale user.
fn tailscale_peers(config: &Config) -> impl Iterator<Item = (&str, &str)> {
    config
        .peers
        .iter()
        .filter(|p| p.transport == TransportKind::Tailscale)
        .filter_map(|p| Some((p.name.as_str(), p.tailscale.as_ref()?.user.as_str())))
}

/// Why a Tailscale peer's user gets no access, if it doesn't: missing in
/// Headscale, or its name shared by several users.
fn user_problem(user: &str, users: &[User]) -> Option<String> {
    match users.iter().filter(|u| u.name == user).count() {
        0 => Some(format!("Headscale has no user '{user}'")),
        1 => None,
        n => Some(format!(
            "{n} Headscale users are called '{user}', so none of their nodes get its grants"
        )),
    }
}

/// `parallax headscale status`: Headscale's version, users and nodes, and
/// which peer each user is.
pub fn status(config: &Config, api: &dyn HeadscaleApi) -> Result<Vec<String>> {
    let server = &config.server.headscale;
    let version = version(server, api)?;
    let users = users(server, api)?;
    let nodes = nodes(server, api)?;
    let mut lines = vec![format!("Headscale {version} at {}", server.server_url)];
    for u in &users {
        let peer = peer_of(config, &u.name).map_or("no peer".into(), |p| format!("peer {p}"));
        let count = nodes.iter().filter(|n| n.user_id == Some(u.id)).count();
        lines.push(format!(
            "user {} (id {}): {peer}, {count} node{}",
            u.name,
            u.id,
            if count == 1 { "" } else { "s" }
        ));
    }
    for n in &nodes {
        let address = n
            .address
            .map_or("no IPv4 address".into(), |a| a.to_string());
        let online = if n.online { "online" } else { "offline" };
        let owner = if !n.tags.is_empty() {
            format!("tags {}, never a peer", n.tags.join(","))
        } else if n.user_id.is_none() {
            "no user".into()
        } else {
            format!("user {}", n.user)
        };
        lines.push(format!(
            "node {} {}: {owner}, {address}, {online}",
            n.id, n.name
        ));
    }
    for (name, user) in tailscale_peers(config) {
        if let Some(problem) = user_problem(user, &users) {
            lines.push(format!("peer {name}: {problem}"));
        }
    }
    Ok(lines)
}

/// `parallax doctor`: whether Headscale answers, with a user for every
/// Tailscale peer. Not asked while no peer is on Tailscale.
pub fn check(config: &Config, api: &dyn HeadscaleApi) -> Check {
    let server = &config.server.headscale;
    let outcome = if !needed(config) {
        Outcome::Ok("not asked: no peer is on Tailscale".into())
    } else {
        let answer =
            version(server, api).and_then(|v| Ok((v, users(server, api)?, nodes(server, api)?)));
        match answer {
            // A warning: the gateway runs without Headscale (WireGuard,
            // DNS, the proxy), and doctor gates its start.
            Err(e) => Outcome::Warn(format!(
                "{e}. The daemon keeps the nodes Headscale last listed; after a restart, Tailscale peers get no access until it answers"
            )),
            Ok((version, users, nodes)) => {
                let problems: Vec<String> = tailscale_peers(config)
                    .filter_map(|(name, user)| {
                        user_problem(user, &users).map(|p| format!("peer {name}: {p}"))
                    })
                    .collect();
                if problems.is_empty() {
                    Outcome::Ok(format!(
                        "{version} at {}: {} nodes, a user for every Tailscale peer",
                        server.server_url,
                        nodes.len()
                    ))
                } else {
                    Outcome::Warn(format!(
                        "{version} at {}: {}; those peers get no access",
                        server.server_url,
                        problems.join("; ")
                    ))
                }
            }
        }
    };
    Check {
        name: "headscale".into(),
        outcome,
    }
}

/// `parallax doctor`: whether Headscale has the policy Parallax gives it
/// (ADR 0017). Only asked while a peer is on Tailscale; only warns.
pub fn check_policy(model: &crate::Model<'_>, api: &dyn HeadscaleApi) -> Check {
    let config = model.config();
    let server = &config.server.headscale;
    let outcome = if !needed(config) {
        Outcome::Ok("not asked: no peer is on Tailscale".into())
    } else {
        let wanted = crate::generate::headscale::policy(model);
        match policy(server, api)
            .and_then(|live| Ok((live, users(server, api)?)))
            .and_then(|(live, users)| Ok((live, users, nodes(server, api)?)))
        {
            Err(e) => Outcome::Warn(e.to_string()),
            Ok((live, users, nodes)) => {
                let mut problems = Vec::new();
                if live != wanted {
                    problems.push(if live.trim().is_empty() {
                        "has no policy yet, so every Tailscale device reaches every other: the daemon writes Parallax's within seconds".to_string()
                    } else if policy_is_ours(&live) {
                        // Names resolved here may lag the daemon's; a
                        // failing write is in its log.
                        "has a policy Parallax wrote, but not the one this configuration gives (`parallax headscale policy` shows it): the daemon writes it within seconds; if this stays, see the daemon's log".to_string()
                    } else {
                        "has a policy Parallax didn't write, so Tailscale devices aren't limited to their grants there; `parallax headscale policy --take-over` replaces it".to_string()
                    });
                }
                let routes = crate::subnet_router::routes(model);
                let serving: Vec<&str> = nodes
                    .iter()
                    .filter(|n| {
                        n.approved_routes.iter().any(|r| {
                            r.parse::<ipnet::Ipv4Net>().is_ok_and(|r| {
                                routes.iter().any(|o| o.contains(&r) || r.contains(o))
                            })
                        })
                    })
                    .map(|n| n.name.as_str())
                    .collect();
                problems.extend(
                    left_out_routes(model, &nodes, &users)
                        .into_iter()
                        .map(|p| format!("has a route Parallax leaves out of the policy: {p}")),
                );
                if serving.len() > 1 {
                    problems.push(format!(
                        "has nodes {} all with approved routes into Parallax's ({}): it may send Tailscale devices through one that isn't Parallax's router, where its firewall checks nothing. Leave those routes to Parallax's router",
                        serving.join(", "),
                        routes.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
                    ));
                }
                if problems.is_empty() {
                    Outcome::Ok(format!(
                        "Headscale at {} has Parallax's policy",
                        server.server_url
                    ))
                } else {
                    Outcome::Warn(format!(
                        "Headscale at {} {}",
                        server.server_url,
                        problems.join("; it ")
                    ))
                }
            }
        }
    };
    Check {
        name: "headscale policy".into(),
        outcome,
    }
}

/// Headscale's DNS settings for Tailscale devices, as its running
/// configuration has them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DnsSettings {
    pub override_local_dns: bool,
    pub global: Vec<String>,
    pub split: BTreeMap<String, Vec<String>>,
}

impl DnsSettings {
    /// What `server.headscale.dns` asks for; `None` for `none`.
    pub fn wanted(model: &crate::Model<'_>) -> Option<DnsSettings> {
        let shim = model.shim_address().to_string();
        match model.server().headscale.dns {
            crate::model::DnsMode::Split => Some(DnsSettings {
                override_local_dns: false,
                global: Vec::new(),
                split: model
                    .zones()
                    .into_iter()
                    .map(|(z, _)| (z.to_ascii_lowercase(), vec![shim.clone()]))
                    .collect(),
            }),
            crate::model::DnsMode::TunnelWide => Some(DnsSettings {
                override_local_dns: true,
                global: vec![shim],
                split: BTreeMap::new(),
            }),
            crate::model::DnsMode::None => None,
        }
    }

    /// The `dns` section of the YAML `GET /api/v1/config` returns. That's
    /// Headscale's own rendering, two spaces an indent, so only that shape
    /// is read: `key: value`, `key: []`/`{}`, and `- item` lists.
    pub fn from_config(yaml: &str) -> Option<DnsSettings> {
        let mut out = DnsSettings::default();
        let mut in_dns = false;
        // The key above the current line, by indent: dns > nameservers > ...
        let mut path: Vec<(usize, String)> = Vec::new();
        let mut seen = false;
        for line in yaml.lines() {
            let text = line.trim_end();
            let content = text.trim_start();
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            let indent = text.len() - content.len();
            if indent == 0 {
                in_dns = content == "dns:";
                seen |= in_dns;
                path.clear();
                continue;
            }
            if !in_dns {
                continue;
            }
            while path.last().is_some_and(|(i, _)| *i >= indent) {
                path.pop();
            }
            let unquote = |s: &str| s.trim().trim_matches('"').trim_matches('\'').to_string();
            let keys: Vec<&str> = path.iter().map(|(_, k)| k.as_str()).collect();
            if let Some(item) = content.strip_prefix("- ") {
                match keys.as_slice() {
                    ["nameservers", "global"] => out.global.push(unquote(item)),
                    ["nameservers", "split", zone] => out
                        .split
                        .entry((*zone).to_string())
                        .or_default()
                        .push(unquote(item)),
                    _ => {}
                }
                continue;
            }
            let Some((key, value)) = content.split_once(':') else {
                continue;
            };
            let (key, value) = (unquote(key), value.trim());
            match (keys.as_slice(), key.as_str()) {
                ([], "override_local_dns") => out.override_local_dns = value == "true",
                (["nameservers", "split"], zone) => {
                    out.split.entry(zone.to_string()).or_default();
                }
                _ => {}
            }
            if value.is_empty() {
                path.push((indent, key));
            }
        }
        seen.then_some(out)
    }
}

/// `parallax doctor`: whether Headscale tells Tailscale devices to ask
/// Parallax's DNS server, as `server.headscale.dns` says (ADR 0017). Only
/// asked while a peer is on Tailscale; only warns.
pub fn check_dns(model: &crate::Model<'_>, api: &dyn HeadscaleApi) -> Check {
    let config = model.config();
    let server = &config.server.headscale;
    let fix = "Parallax's Headscale image loads them from the daemon (PARALLAX_HEADSCALE_ENV); give any other Headscale the variables `parallax headscale dns` prints, in its environment, and restart it";
    let outcome = match DnsSettings::wanted(model) {
        _ if !needed(config) => Outcome::Ok("not asked: no peer is on Tailscale".into()),
        None => Outcome::Ok("server.headscale.dns is none: Headscale's own settings apply".into()),
        Some(wanted) => {
            const PATH: &str = "/api/v1/config?docs=false";
            match get(server, api, PATH).map(|yaml| DnsSettings::from_config(&yaml)) {
                Err(e) => Outcome::Warn(e.to_string()),
                Ok(None) => Outcome::Warn(format!(
                    "Headscale at {} answered {PATH} without a dns section",
                    server.server_url
                )),
                Ok(Some(live)) if live == wanted => Outcome::Ok(format!(
                    "Headscale at {} sends Tailscale devices to Parallax's DNS server ({})",
                    server.server_url,
                    config.server.headscale.dns.as_str()
                )),
                Ok(Some(live)) => Outcome::Warn(format!(
                    "Headscale at {} doesn't send Tailscale devices to Parallax's DNS server as server.headscale.dns = {} says (it has override_local_dns {}, global {:?}, split {:?}), so home names don't resolve for them: {fix}",
                    server.server_url,
                    config.server.headscale.dns.as_str(),
                    live.override_local_dns,
                    live.global,
                    live.split
                )),
            }
        }
    };
    Check {
        name: "headscale dns".into(),
        outcome,
    }
}

/// A scalar of the YAML `GET /api/v1/config` returns, at `path`
/// (`["dns", "base_domain"]`), unquoted. Headscale's own rendering, two
/// spaces an indent, as [`DnsSettings::from_config`] reads it.
fn config_scalar(yaml: &str, path: &[&str]) -> Option<String> {
    let mut above: Vec<(usize, String)> = Vec::new();
    for line in yaml.lines() {
        let text = line.trim_end();
        let content = text.trim_start();
        if content.is_empty() || content.starts_with('#') || content.starts_with("- ") {
            continue;
        }
        let indent = text.len() - content.len();
        while above.last().is_some_and(|(i, _)| *i >= indent) {
            above.pop();
        }
        let Some((key, value)) = content.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if value.is_empty() {
            above.push((indent, key.to_string()));
            continue;
        }
        let here = above.iter().map(|(_, k)| k.as_str()).chain([key]);
        if here.eq(path.iter().copied()) {
            return Some(value.trim_matches('"').trim_matches('\'').to_string());
        }
    }
    None
}

/// `parallax doctor`: the Tailscale features Headscale's own configuration
/// turns on (ADR 0018): MagicDNS names, `tailscale cert` and HTTPS
/// `tailscale serve`, Taildrop. Parallax takes none of them away; they're
/// the operator's to turn on. Warns only when MagicDNS names would clash
/// with a network's zone. Only asked while a peer is on Tailscale.
pub fn check_features(model: &crate::Model<'_>, api: &dyn HeadscaleApi) -> Check {
    let config = model.config();
    let server = &config.server.headscale;
    const PATH: &str = "/api/v1/config?docs=false";
    let outcome = if !needed(config) {
        Outcome::Ok("not asked: no peer is on Tailscale".into())
    } else {
        match get(server, api, PATH) {
            Err(e) => Outcome::Warn(e.to_string()),
            Ok(yaml) => {
                // Each must read as true or false: anything else (a sign-in
                // page from a proxy in between, a renamed key) is unknown,
                // never off.
                let flag = |path: &[&str]| match config_scalar(&yaml, path).as_deref() {
                    Some("true") => Ok(true),
                    Some("false") => Ok(false),
                    _ => Err(path.join(".")),
                };
                let (magic, certificates, taildrop) = match (
                    flag(&["dns", "magic_dns"]),
                    flag(&["dns", "certificates", "enabled"]),
                    flag(&["taildrop", "enabled"]),
                ) {
                    (Ok(m), Ok(c), Ok(t)) => (m, c, t),
                    (m, c, t) => {
                        let unread: Vec<String> =
                            [m, c, t].into_iter().filter_map(|r| r.err()).collect();
                        return Check {
                            name: "headscale features".into(),
                            outcome: Outcome::Warn(format!(
                                "Headscale at {} answered {PATH} without a readable {}",
                                server.server_url,
                                unread.join(", ")
                            )),
                        };
                    }
                };
                let base = config_scalar(&yaml, &["dns", "base_domain"])
                    .unwrap_or_default()
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                let mut said = vec![if magic {
                    format!("MagicDNS names under {base}")
                } else {
                    "MagicDNS off".to_string()
                }];
                said.push(if certificates {
                    "certificates on (tailscale cert, HTTPS tailscale serve)".to_string()
                } else {
                    "certificates off (dns.certificates in Headscale's configuration)".to_string()
                });
                said.push(if taildrop {
                    "Taildrop on".to_string()
                } else {
                    "Taildrop off".to_string()
                });
                // A zone that is the MagicDNS domain, or inside it, takes
                // names from MagicDNS on devices (the longer suffix wins).
                // MagicDNS inside a zone is fine: its names win there.
                let clashes: Vec<&str> = if magic && !base.is_empty() {
                    model
                        .zones()
                        .into_iter()
                        .map(|(z, _)| z)
                        .filter(|z| {
                            let z = z.trim_end_matches('.').to_ascii_lowercase();
                            z == base || z.ends_with(&format!(".{base}"))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                if clashes.is_empty() {
                    Outcome::Ok(format!(
                        "Headscale at {}: {}",
                        server.server_url,
                        said.join(", ")
                    ))
                } else {
                    Outcome::Warn(format!(
                        "Headscale at {} puts MagicDNS names under {base}, and network zones {} are that domain or inside it: on Tailscale devices one hides the other. Give dns.base_domain a name of its own (a subdomain of a zone is fine). It has {}",
                        server.server_url,
                        clashes.join(", "),
                        said.join(", ")
                    ))
                }
            }
        }
    };
    Check {
        name: "headscale features".into(),
        outcome,
    }
}

/// Fields of Headscale's replies that Parallax reads. Unknown fields are
/// ignored, unlike in the configuration: Headscale adds fields between
/// releases, and that must not stop the gateway.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireNode {
    id: String,
    given_name: String,
    #[serde(default)]
    node_key: String,
    #[serde(default)]
    available_routes: Vec<String>,
    #[serde(default)]
    approved_routes: Vec<String>,
    #[serde(default)]
    ip_addresses: Vec<String>,
    /// A tagged node may have none.
    #[serde(default)]
    user: Option<WireUser>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    online: bool,
}

impl WireNode {
    fn into_node(self, server: &HeadscaleServer, path: &str) -> Result<Node> {
        let user_id = self
            .user
            .as_ref()
            .map(|u| id(server, path, &u.id))
            .transpose()?;
        // Headscale's IPv4 and IPv6 prefixes are configurable; the firewall
        // only takes Tailscale traffic from the Tailscale ranges.
        let address = self
            .ip_addresses
            .iter()
            .filter_map(|a| a.parse::<Ipv4Addr>().ok())
            .find(|a| TAILSCALE_CGNAT.contains(a));
        let address6 = self
            .ip_addresses
            .iter()
            .filter_map(|a| a.parse::<Ipv6Addr>().ok())
            .find(|a| TAILSCALE_ULA.contains(a));
        Ok(Node {
            id: id(server, path, &self.id)?,
            name: self.given_name,
            user: self.user.map(|u| u.name).unwrap_or_default(),
            user_id,
            tags: self.tags,
            address,
            address6,
            online: self.online,
            node_key: self.node_key,
            available_routes: self.available_routes,
            approved_routes: self.approved_routes,
        })
    }
}

#[derive(Deserialize)]
struct WireUser {
    id: String,
    name: String,
}

impl WireUser {
    fn into_user(self, server: &HeadscaleServer, path: &str) -> Result<User> {
        Ok(User {
            id: id(server, path, &self.id)?,
            name: self.name,
        })
    }
}

/// Ids come as decimal strings (protobuf's JSON mapping of a uint64).
fn id(server: &HeadscaleServer, path: &str, id: &str) -> Result<u64> {
    id.parse().map_err(|_| {
        Error::Headscale(format!(
            "Headscale at {} answered {path} with id '{id}', which isn't a number",
            server.server_url
        ))
    })
}

fn get(server: &HeadscaleServer, api: &dyn HeadscaleApi, path: &str) -> Result<String> {
    answer(server, "GET", path, api.get(path)?)
}

fn post(
    server: &HeadscaleServer,
    api: &dyn HeadscaleApi,
    path: &str,
    body: &serde_json::Value,
) -> Result<String> {
    answer(server, "POST", path, api.post(path, &body.to_string())?)
}

/// The body of a 200, or an error naming the request and Headscale's words.
fn answer(server: &HeadscaleServer, method: &str, path: &str, reply: HttpReply) -> Result<String> {
    if reply.status == 200 {
        return Ok(reply.body);
    }
    let hint = match reply.status {
        401 | 403 => format!(
            "; it refused the API key in {} (create one with `headscale apikeys create`)",
            server.api_key_file.display()
        ),
        _ => String::new(),
    };
    Err(Error::Headscale(format!(
        "Headscale at {} answered {method} {path} with {}{hint}",
        server.server_url,
        Problem(&reply)
    )))
}

fn parse<T: for<'de> Deserialize<'de>>(
    server: &HeadscaleServer,
    path: &str,
    body: &str,
) -> Result<T> {
    serde_json::from_str(body).map_err(|e| {
        Error::Headscale(format!(
            "Headscale at {} answered {path} with a reply Parallax can't read ({e}); is that a Headscale built from the commit docker/headscale pins?",
            server.server_url
        ))
    })
}

/// An error reply, as status and Headscale's own words. Headscale answers
/// with RFC 9457 problem details; their `value` fields can echo the
/// request, so only the title, the detail and the messages are shown.
struct Problem<'a>(&'a HttpReply);

impl fmt::Display for Problem<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        #[derive(Deserialize)]
        struct Details {
            #[serde(default)]
            title: String,
            #[serde(default)]
            detail: String,
            #[serde(default)]
            errors: Vec<Message>,
        }
        #[derive(Deserialize)]
        struct Message {
            #[serde(default)]
            message: String,
        }
        write!(f, "{}", self.0.status)?;
        let Ok(details) = serde_json::from_str::<Details>(&self.0.body) else {
            return Ok(());
        };
        let words: Vec<&str> = [details.title.as_str(), details.detail.as_str()]
            .into_iter()
            .chain(details.errors.iter().map(|e| e.message.as_str()))
            .filter(|w| !w.is_empty())
            .collect();
        if !words.is_empty() {
            write!(f, " ({})", words.join(": "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::memory::FakeHeadscale;

    /// Recorded from Headscale at the commit docker/headscale pins: one
    /// node logged in with a pre-auth key (key redacted), its route
    /// advertised but not approved.
    const NODES: &str = r#"{"nodes":[{"id":"1","machineKey":"mkey:887ae3cc96d01b4ec1f8058fbef5a4a46969a36bbdf3f4d0cb380e75a6fc7764","nodeKey":"nodekey:a93ccc9b8648498b9e074dd63e438110f9dcdb4778f43c14e296a4793a4b4d3f","discoKey":"discokey:40b95a2428ff8d3edf8162801513765cf0f8a12d908d3251bc88fbbdabe02c10","ipAddresses":["100.64.0.1","fd7a:115c:a1e0::1"],"name":"sister-phone","user":{"id":"1","name":"sister","createdAt":"2026-11-26T17:07:09.44141579-07:00","displayName":"","email":"","providerId":"","provider":"","profilePicUrl":""},"lastSeen":"2026-11-26T17:08:18.167626885-07:00","expiry":null,"preAuthKey":{"user":{"id":"1","name":"sister","createdAt":"2026-11-26T17:07:09.44141579-07:00","displayName":"","email":"","providerId":"","provider":"","profilePicUrl":""},"id":"5","key":"hskey-auth-redacted","reusable":true,"ephemeral":false,"used":false,"expiration":"2026-11-27T12:00:00Z","createdAt":"2026-11-27T00:08:15.116586286Z","aclTags":[]},"createdAt":"2026-11-26T17:08:17.134420392-07:00","registerMethod":"REGISTER_METHOD_AUTH_KEY","givenName":"sister-phone","online":true,"ephemeral":false,"approvedRoutes":[],"availableRoutes":["198.18.0.0/24"],"subnetRoutes":[],"tags":[]}]}"#;
    const USERS: &str = r#"{"users":[{"id":"1","name":"sister","createdAt":"2026-11-26T17:07:09.44141579-07:00","displayName":"","email":"","providerId":"","provider":"","profilePicUrl":""}]}"#;
    const VERSION: &str = r#"{"version":"v0.29.1-0.20261125200334-d9bf885c4911","commit":"d9bf885c4911bfd079842ba70165b809e7c52c6d","buildTime":"2026-11-25T20:03:34Z","go":{"version":"go1.27.4","os":"linux","arch":"amd64"},"dirty":false}"#;
    const UNAUTHORIZED: &str = r#"{"title":"Unauthorized","status":401,"detail":"Unauthorized"}"#;

    fn server() -> HeadscaleServer {
        HeadscaleServer {
            server_url: "https://headscale.mydomain.com".into(),
            ..HeadscaleServer::default()
        }
    }

    #[test]
    fn reads_nodes_users_and_the_version() {
        let api = FakeHeadscale::new()
            .reply("/api/v1/node", 200, NODES)
            .reply("/api/v1/user", 200, USERS)
            .reply("/version", 200, VERSION);
        let nodes = nodes(&server(), &api).unwrap();
        assert_eq!(
            nodes,
            vec![Node {
                id: 1,
                name: "sister-phone".into(),
                user: "sister".into(),
                user_id: Some(1),
                tags: vec![],
                address: Some(Ipv4Addr::new(100, 64, 0, 1)),
                address6: Some("fd7a:115c:a1e0::1".parse().unwrap()),
                online: true,
                node_key:
                    "nodekey:a93ccc9b8648498b9e074dd63e438110f9dcdb4778f43c14e296a4793a4b4d3f"
                        .into(),
                available_routes: vec!["198.18.0.0/24".into()],
                approved_routes: vec![],
            }]
        );
        assert_eq!(
            users(&server(), &api).unwrap(),
            vec![User {
                id: 1,
                name: "sister".into()
            }]
        );
        assert_eq!(
            version(&server(), &api).unwrap(),
            "v0.29.1-0.20261125200334-d9bf885c4911"
        );
        assert_eq!(
            tailnet(&nodes, &sister()),
            Tailnet::from([(
                1,
                Member {
                    name: "sister-phone".into(),
                    ..member(1, "sister", Ipv4Addr::new(100, 64, 0, 1))
                }
            )])
        );
    }

    #[test]
    fn an_address_outside_the_tailscale_range_is_not_the_nodes() {
        let body = NODES.replace("100.64.0.1", "10.99.0.1");
        let api = FakeHeadscale::new().reply("/api/v1/node", 200, &body);
        let nodes = nodes(&server(), &api).unwrap();
        assert_eq!(nodes[0].address, None);
        assert!(tailnet(&nodes, &sister()).is_empty());
    }

    #[test]
    fn a_node_without_a_user_is_still_read() {
        let body = NODES.replacen(r#""user":{"id":"1","name":"sister","createdAt":"2026-11-26T17:07:09.44141579-07:00","displayName":"","email":"","providerId":"","provider":"","profilePicUrl":""},"lastSeen""#, r#""user":null,"lastSeen""#, 1);
        assert!(body.contains(r#""user":null"#));
        let api = FakeHeadscale::new().reply("/api/v1/node", 200, &body);
        let nodes = nodes(&server(), &api).unwrap();
        assert_eq!(
            (nodes[0].id, nodes[0].user.as_str(), nodes[0].user_id),
            (1, "", None)
        );
        assert!(
            tailnet(&nodes, &sister()).is_empty(),
            "no user: never a peer"
        );
    }

    #[test]
    fn a_tagged_node_is_never_a_peer() {
        let body = NODES.replace(r#""tags":[]"#, r#""tags":["tag:server"]"#);
        let api = FakeHeadscale::new().reply("/api/v1/node", 200, &body);
        let nodes = nodes(&server(), &api).unwrap();
        assert_eq!(nodes[0].tags, vec!["tag:server"]);
        assert!(tailnet(&nodes, &sister()).is_empty());
    }

    /// The users in [`USERS`].
    #[test]
    fn a_route_a_node_outside_the_tailnet_also_serves_is_no_ones_own() {
        let node = |id, user: &str, tags: &[&str], routes: &[&str]| Node {
            id,
            name: format!("node-{id}"),
            user: user.into(),
            user_id: Some(1),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            address: Some(Ipv4Addr::new(100, 64, 0, id as u8)),
            address6: None,
            online: true,
            node_key: String::new(),
            available_routes: routes.iter().map(|r| r.to_string()).collect(),
            approved_routes: routes.iter().map(|r| r.to_string()).collect(),
        };
        let nodes = vec![
            node(
                1,
                "sister",
                &[],
                &["0.0.0.0/0", "192.168.50.0/24", "192.168.60.0/24"],
            ),
            // Tagged, so not in the tailnet, but Headscale may pick it.
            node(
                2,
                "sister",
                &["tag:lab"],
                &["192.168.50.128/25", "0.0.0.0/0"],
            ),
        ];
        let net = tailnet(&nodes, &sister());
        // An exit route is never contested: it's never given.
        assert_eq!(
            net[&1].routes,
            vec![
                "0.0.0.0/0".parse::<ipnet::IpNet>().unwrap(),
                "192.168.60.0/24".parse().unwrap()
            ]
        );
        assert_eq!(
            contested_routes(&nodes, &sister()),
            ["user sister's node \"node-1\" serves 192.168.50.0/24, which overlaps a route node \"node-2\" (tagged, of an ambiguous user or without an IPv4 address) serves, and Headscale sends a route to one node for everyone"]
        );
    }

    #[test]
    fn routes_are_judged_against_every_node_before_any_is_left_out() {
        let node = |id, user: &str, user_id, tags: &[&str], routes: &[&str]| Node {
            id,
            name: format!("node-{id}"),
            user: user.into(),
            user_id: Some(user_id),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            address: Some(Ipv4Addr::new(100, 64, 0, id as u8)),
            address6: None,
            online: true,
            node_key: String::new(),
            available_routes: routes.iter().map(|r| r.to_string()).collect(),
            approved_routes: routes.iter().map(|r| r.to_string()).collect(),
        };
        let users = vec![
            User {
                id: 1,
                name: "sister".into(),
            },
            User {
                id: 2,
                name: "grandma".into(),
            },
            User {
                id: 3,
                name: "parallax".into(),
            },
        ];
        // grandma's /24 covers sister's /25, and a tagged node takes the
        // other half: neither user's route is only theirs.
        let nodes = vec![
            node(1, "sister", 1, &[], &["192.168.50.0/25"]),
            node(2, "grandma", 2, &[], &["192.168.50.0/24"]),
            node(3, "sister", 1, &["tag:lab"], &["192.168.50.128/25"]),
            // The same user's other node: no contest.
            node(4, "sister", 1, &[], &["192.168.50.0/25", "192.168.70.0/24"]),
            // Parallax's router: generation judges its routes.
            node(5, "parallax", 3, &[], &["192.168.70.0/24"]),
        ];
        let net = tailnet(&nodes, &users);
        assert!(net[&1].routes.is_empty(), "{:?}", net[&1]);
        assert!(net[&2].routes.is_empty(), "{:?}", net[&2]);
        assert_eq!(
            net[&4].routes,
            vec!["192.168.70.0/24".parse::<ipnet::IpNet>().unwrap()]
        );
        let said = contested_routes(&nodes, &users);
        assert!(
            said.iter().any(|p| p.starts_with("user sister's node \"node-1\" serves 192.168.50.0/25, which overlaps a route user grandma's node \"node-2\" serves")),
            "{said:?}"
        );
        assert!(
            said.iter().any(|p| p.starts_with("user grandma's node \"node-2\" serves 192.168.50.0/24, which overlaps a route user sister's node")),
            "{said:?}"
        );
    }

    fn sister() -> Vec<User> {
        vec![User {
            id: 1,
            name: "sister".into(),
        }]
    }

    #[test]
    fn a_name_another_user_shares_has_no_nodes_even_if_that_one_has_none() {
        let api = FakeHeadscale::new().reply("/api/v1/node", 200, NODES);
        let nodes = nodes(&server(), &api).unwrap();
        let mut users = sister();
        users.push(User {
            id: 2,
            name: "sister".into(),
        });
        assert!(tailnet(&nodes, &users).is_empty());
    }

    fn member(user_id: u64, user: &str, address: Ipv4Addr) -> Member {
        Member {
            user_id,
            user: user.into(),
            address,
            name: "device".into(),
            routes: Vec::new(),
        }
    }

    #[test]
    fn a_users_nodes_unless_two_users_share_its_name() {
        let a = Ipv4Addr::new(100, 64, 0, 1);
        let b = Ipv4Addr::new(100, 64, 0, 2);
        let c = Ipv4Addr::new(100, 64, 0, 3);
        let mut tailnet = Tailnet::from([
            (1, member(4, "grandma", b)),
            (2, member(4, "grandma", a)),
            (3, member(5, "stranger", c)),
        ]);
        let ids: Vec<(u64, Ipv4Addr)> = nodes_of(&tailnet, "grandma")
            .into_iter()
            .map(|(id, m)| (id, m.address))
            .collect();
        assert_eq!(ids, vec![(1, b), (2, a)]);
        assert_eq!(addresses_of(&tailnet, "grandma"), vec![a, b]);
        assert!(addresses_of(&tailnet, "nobody").is_empty());
        // An OIDC login can make a second user of the same name.
        tailnet.insert(7, member(6, "grandma", c));
        assert!(addresses_of(&tailnet, "grandma").is_empty());
    }

    #[test]
    fn user_names_follow_headscales_rule_in_ascii() {
        for ok in ["grandma", "sister-phone", "a.b_c", "mom@home", "ab"] {
            assert_eq!(check_user_name(ok), Ok(()), "{ok}");
        }
        for bad in [
            "a", "1mom", "-mom", "mom dad", "mom@a@b", "måmma", "mom?x=1", "mom&a",
        ] {
            assert!(check_user_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_refused_key_names_the_key_file() {
        let api = FakeHeadscale::new().reply("/api/v1/node", 401, UNAUTHORIZED);
        let e = nodes(&server(), &api).unwrap_err().to_string();
        assert_eq!(
            e,
            "Headscale at https://headscale.mydomain.com answered GET /api/v1/node with 401 (Unauthorized: Unauthorized); it refused the API key in /etc/parallax/headscale-api.key (create one with `headscale apikeys create`)"
        );
    }

    #[test]
    fn an_error_never_shows_the_echoed_request() {
        let body = r#"{"title":"Bad Request","status":400,"detail":"validation failed","errors":[{"message":"expected string","location":"body.user","value":"secret-ish"}]}"#;
        let api = FakeHeadscale::new().reply("/api/v1/node", 400, body);
        let e = nodes(&server(), &api).unwrap_err().to_string();
        assert!(
            e.contains("400 (Bad Request: validation failed: expected string)"),
            "{e}"
        );
        assert!(!e.contains("secret-ish"), "{e}");
    }

    #[test]
    fn an_unreadable_reply_says_which_headscale_it_expects() {
        let api = FakeHeadscale::new().reply("/api/v1/node", 200, r#"{"nodes":[{"id":1}]}"#);
        let e = nodes(&server(), &api).unwrap_err().to_string();
        assert!(e.contains("a reply Parallax can't read"), "{e}");
        assert!(e.contains("docker/headscale"), "{e}");
    }

    #[test]
    fn changes_name_new_moved_and_gone_nodes() {
        let a = Ipv4Addr::new(100, 64, 0, 1);
        let b = Ipv4Addr::new(100, 64, 0, 2);
        let before = Tailnet::from([
            (1, member(4, "grandma", a)),
            (2, member(4, "grandma", b)),
            (4, member(4, "grandma", b)),
        ]);
        let after = Tailnet::from([
            (1, member(4, "grandma", b)),
            (3, member(5, "stranger", a)),
            (4, member(5, "stranger", b)),
        ]);
        assert_eq!(
            changes(Some(&before), &after),
            vec![
                "Headscale node 1 of user grandma moved from 100.64.0.1 to 100.64.0.2",
                "Headscale node 3 \"device\" of user stranger is 100.64.0.1",
                "Headscale node 4 moved from user grandma to user stranger, at 100.64.0.2",
                "Headscale node 2 \"device\" of user grandma is gone",
            ]
        );
        assert!(changes(Some(&after), &after).is_empty());
        let renamed = Tailnet::from([(1, member(4, "granny", a))]);
        assert_eq!(
            changes(
                Some(&Tailnet::from([(1, member(4, "grandma", a))])),
                &renamed
            ),
            vec!["Headscale node 1: its user grandma is now called granny"]
        );
        let mut phone = member(4, "grandma", a);
        phone.name = "phone".into();
        let before = Tailnet::from([(1, member(4, "grandma", a))]);
        assert!(same_access(&before, &Tailnet::from([(1, phone.clone())])));
        assert!(!same_access(&before, &renamed), "a user renamed");
        assert!(!same_access(&before, &Tailnet::new()));
        // A route its user's devices may reach (ADR 0018).
        let mut router = member(4, "grandma", a);
        router.routes = vec!["192.168.50.0/24".parse().unwrap()];
        let routed = Tailnet::from([(1, router)]);
        assert!(!same_access(&before, &routed), "a route served");
        assert_eq!(
            changes(Some(&before), &routed),
            vec!["Headscale node 1 of user grandma serves routes 192.168.50.0/24 (was none)"]
        );
        assert_eq!(
            changes(
                Some(&Tailnet::from([(1, member(4, "grandma", a))])),
                &Tailnet::from([(1, phone)])
            ),
            vec!["Headscale node 1 of user grandma: \"device\" is now called \"phone\""]
        );
    }

    /// The canonical scenario plus a Tailscale peer that is Headscale user
    /// `user`.
    fn with_user(user: &str) -> Config {
        let mut config = crate::testing::canonical_config();
        let mut peer = config.peers[0].clone();
        peer.name = "sister-tablet".into();
        peer.transport = TransportKind::Tailscale;
        peer.wireguard = None;
        peer.tailscale = Some(crate::model::TailscalePeer { user: user.into() });
        config.peers.push(peer);
        config.server.headscale = server();
        config
    }

    fn answering() -> FakeHeadscale {
        FakeHeadscale::new()
            .reply("/api/v1/node", 200, NODES)
            .reply("/api/v1/user", 200, USERS)
            .reply("/version", 200, VERSION)
    }

    #[test]
    fn status_says_which_peer_each_user_is() {
        let lines = status(&with_user("sister"), &answering()).unwrap();
        assert_eq!(
            lines,
            vec![
                "Headscale v0.29.1-0.20261125200334-d9bf885c4911 at https://headscale.mydomain.com",
                "user sister (id 1): peer sister-tablet, 1 node",
                "node 1 sister-phone: user sister, 100.64.0.1, online",
            ]
        );
        let lines = status(&with_user("brother"), &answering()).unwrap();
        assert_eq!(lines[1], "user sister (id 1): no peer, 1 node");
        assert_eq!(
            lines[3],
            "peer sister-tablet: Headscale has no user 'brother'"
        );
    }

    #[test]
    fn doctor_asks_only_when_a_peer_is_on_tailscale() {
        let api = FakeHeadscale::new();
        let quiet = check(&crate::testing::canonical_config(), &api);
        assert!(matches!(quiet.outcome, Outcome::Ok(_)), "{quiet:?}");
        assert!(api.asked.borrow().is_empty());

        assert!(matches!(
            check(&with_user("sister"), &answering()).outcome,
            Outcome::Ok(_)
        ));
        let Outcome::Warn(w) = check(&with_user("brother"), &answering()).outcome else {
            panic!("not a warning");
        };
        assert!(
            w.contains("peer sister-tablet: Headscale has no user 'brother'"),
            "{w}"
        );
        // Never a failure: doctor gates the gateway's start.
        let Outcome::Warn(f) = check(&with_user("sister"), &FakeHeadscale::new()).outcome else {
            panic!("not a warning");
        };
        assert!(f.contains("connection refused"), "{f}");
    }

    #[test]
    fn doctor_warns_about_a_name_two_users_share() {
        let users = r#"{"users":[{"id":"1","name":"sister"},{"id":"2","name":"sister","provider":"oidc"}]}"#;
        let api = answering().reply("/api/v1/user", 200, users);
        let Outcome::Warn(w) = check(&with_user("sister"), &api).outcome else {
            panic!("not a warning");
        };
        assert!(w.contains("2 Headscale users are called 'sister'"), "{w}");
    }

    #[test]
    fn an_existing_user_comes_with_its_device_count() {
        let api = answering();
        let (user, nodes) = existing_user(&server(), &api, "sister").unwrap().unwrap();
        assert_eq!((user.id, nodes), (1, 1));
        assert!(existing_user(&server(), &api, "brother").unwrap().is_none());
        let users = r#"{"users":[{"id":"1","name":"sister"},{"id":"2","name":"sister"}]}"#;
        let api = answering().reply("/api/v1/user", 200, users);
        let e = existing_user(&server(), &api, "sister")
            .unwrap_err()
            .to_string();
        assert!(e.contains("has 2 users called 'sister'"), "{e}");
    }

    /// The node in [`NODES`], as Headscale answers a registration.
    fn registered() -> String {
        let node = NODES
            .strip_prefix(r#"{"nodes":["#)
            .and_then(|n| n.strip_suffix("]}"))
            .unwrap();
        format!(r#"{{"node":{node}}}"#)
    }

    #[test]
    fn a_login_from_the_app_becomes_a_node_of_the_user() {
        let api = answering().reply("POST /api/v1/auth/register", 200, &registered());
        let id = "hskey-authreq-0123456789abcdef01234567";
        let node = register(&server(), &api, "sister", id).unwrap();
        assert_eq!((node.id, node.user_id), (1, Some(1)));
        let posted = api.posted.borrow();
        let body: serde_json::Value = serde_json::from_str(&posted[0].1).unwrap();
        assert_eq!(posted[0].0, "/api/v1/auth/register");
        assert_eq!(body, serde_json::json!({ "user": "sister", "authId": id }));
    }

    #[test]
    fn a_login_id_is_found_in_the_page_address() {
        let id = "hskey-authreq-0123456789abcdef01234567";
        assert_eq!(auth_id(id), Ok(id));
        let page = format!("https://headscale.mydomain.com/register/{id}");
        assert_eq!(auth_id(&page), Ok(id));
        assert_eq!(auth_id(&format!(" {page}/ ")), Ok(id));
        for bad in [
            "",
            "hskey-authreq-short",
            "hskey-auth-0123456789abcdef01234567",
            "hskey-authreq-0123456789abcdef0123456z",
        ] {
            assert!(auth_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_login_is_a_fresh_single_use_key_for_the_user() {
        const KEY: &str = r#"{"preAuthKey":{"id":"9","key":"hskey-auth-test-0123456789"}}"#;
        let api = answering().reply("POST /api/v1/preauthkey", 200, KEY);
        let today = crate::testing::today();
        let login = login(&server(), &api, "sister", today).unwrap();
        assert_eq!(login.expires.to_unix_days(), today.to_unix_days() + 2);
        let posted = api.posted.borrow();
        let body: serde_json::Value = serde_json::from_str(&posted[0].1).unwrap();
        assert_eq!(body["user"], "1");
        assert_eq!(body["reusable"], false);
        let text = login.instructions(&server(), "sister-tablet", "sister");
        assert!(
            text.contains("tailscale up --login-server https://headscale.mydomain.com --accept-routes --auth-key hskey-auth-test-0123456789"),
            "{text}"
        );
        assert!(
            text.contains(&format!("until {} 00:00 UTC", login.expires)),
            "{text}"
        );
        assert!(
            text.contains("parallax peer register sister-tablet <id>"),
            "{text}"
        );
        assert!(
            !format!("{login:?}").contains("hskey-auth-test"),
            "the key is redacted"
        );

        let e = super::login(&server(), &answering(), "brother", today)
            .unwrap_err()
            .to_string();
        assert!(e.contains("has no user 'brother'"), "{e}");
    }

    #[test]
    fn needed_with_any_tailscale_peer() {
        assert!(!needed(&crate::testing::canonical_config()));
        assert!(needed(&with_user("sister")));
    }

    fn with_policy(live: &str) -> FakeHeadscale {
        let body = serde_json::json!({ "policy": live, "updatedAt": "2026-11-29T00:00:00Z" });
        FakeHeadscale::new()
            .reply("/api/v1/policy", 200, &body.to_string())
            .reply("POST /api/v2/tailnet/-/acl", 200, live)
    }

    const WANTED: &str = "// Generated by Parallax from its grants.\n{\"grants\": []}\n";

    #[test]
    fn the_policy_is_written_over_an_empty_one_or_parallaxs_own() {
        let older = format!("{}\n{{}}\n", crate::generate::headscale::MARKER);
        for live in ["", "  \n", older.as_str()] {
            let api = with_policy(live);
            assert_eq!(
                keep_policy(&server(), &api, WANTED, false).unwrap(),
                PolicyState::Written
            );
            let posted = api.posted.borrow();
            assert_eq!(posted[0].0, "POST /api/v2/tailnet/-/acl");
            assert_eq!(posted[0].1, WANTED);
        }
    }

    #[test]
    fn a_policy_already_in_place_is_not_written_again() {
        let api = with_policy(WANTED);
        assert_eq!(
            keep_policy(&server(), &api, WANTED, false).unwrap(),
            PolicyState::InPlace
        );
        assert!(api.posted.borrow().is_empty());
    }

    #[test]
    fn someone_elses_policy_is_left_alone_unless_taken_over() {
        let theirs = "{\"acls\": [{\"action\": \"accept\", \"src\": [\"*\"], \"dst\": [\"*:*\"]}]}";
        let api = with_policy(theirs);
        assert_eq!(
            keep_policy(&server(), &api, WANTED, false).unwrap(),
            PolicyState::NotOurs
        );
        assert!(api.posted.borrow().is_empty());
        assert_eq!(
            keep_policy(&server(), &api, WANTED, true).unwrap(),
            PolicyState::Written
        );
    }

    #[test]
    fn a_policy_kept_in_a_file_says_how_to_let_parallax_write_it() {
        let api = FakeHeadscale::new()
            .reply("/api/v1/policy", 200, r#"{"policy": ""}"#)
            .reply(
                "POST /api/v2/tailnet/-/acl",
                400,
                r#"{"title":"Bad Request","status":400,"detail":"update is disabled for modes other than 'database'"}"#,
            );
        let e = keep_policy(&server(), &api, WANTED, false)
            .unwrap_err()
            .to_string();
        assert!(e.contains("policy.mode: database"), "{e}");
    }

    /// The dns section as `GET /api/v1/config?docs=false` renders it at the
    /// pinned commit, between its neighbours.
    const RUNNING: &str = "log:\n  level: info\ndns:\n  magic_dns: true\n  base_domain: ts.example.net\n  override_local_dns: false\n  nameservers:\n    global: []\n    split:\n      mydomain.com:\n        - 10.8.0.1\n      other.example:\n        - 10.8.0.1\n  search_domains: []\n  extra_records: []\nunix_socket: /var/run/headscale/headscale.sock\n";

    #[test]
    fn reads_the_running_dns_settings() {
        let dns = DnsSettings::from_config(RUNNING).unwrap();
        assert!(!dns.override_local_dns);
        assert!(dns.global.is_empty());
        assert_eq!(dns.split.len(), 2);
        assert_eq!(dns.split["mydomain.com"], vec!["10.8.0.1".to_string()]);
        let wide = "dns:\n  override_local_dns: true\n  nameservers:\n    global:\n      - 10.8.0.1\n    split: {}\n";
        let dns = DnsSettings::from_config(wide).unwrap();
        assert!(dns.override_local_dns);
        assert_eq!(dns.global, vec!["10.8.0.1".to_string()]);
        assert!(dns.split.is_empty());
        assert_eq!(DnsSettings::from_config("log:\n  level: info\n"), None);
    }

    #[test]
    fn reads_scalars_of_the_running_config() {
        let yaml = format!("{RUNNING}taildrop:\n  enabled: true\n");
        assert_eq!(
            config_scalar(&yaml, &["dns", "base_domain"]).as_deref(),
            Some("ts.example.net")
        );
        assert_eq!(
            config_scalar(&yaml, &["taildrop", "enabled"]).as_deref(),
            Some("true")
        );
        assert_eq!(config_scalar(&yaml, &["log", "enabled"]), None);
        // A key of the same name elsewhere isn't it.
        assert_eq!(config_scalar(&yaml, &["level"]), None);
    }

    #[test]
    fn doctor_names_the_tailscale_features_and_warns_on_a_magicdns_clash() {
        let config = with_user("sister");
        let model = crate::Model::resolve(&config, crate::testing::today()).unwrap();
        let with = |yaml: &str| FakeHeadscale::new().reply("/api/v1/config?docs=false", 200, yaml);
        let features = "dns:\n  magic_dns: true\n  base_domain: ts.mydomain.com\n  certificates:\n    enabled: true\n    zone: \"\"\ntaildrop:\n  enabled: true\n";
        // Below the scenario's zone mydomain.com: MagicDNS wins there.
        let Outcome::Ok(ok) = check_features(&model, &with(features)).outcome else {
            panic!()
        };
        assert!(ok.contains("MagicDNS names under ts.mydomain.com"), "{ok}");
        assert!(ok.contains("certificates on"), "{ok}");
        assert!(ok.contains("Taildrop on"), "{ok}");
        let same = features.replace("ts.mydomain.com", "mydomain.com");
        let Outcome::Warn(w) = check_features(&model, &with(&same)).outcome else {
            panic!()
        };
        assert!(w.contains("network zones mydomain.com"), "{w}");
        let off = "dns:\n  magic_dns: false\n  base_domain: mydomain.com\n  certificates:\n    enabled: false\ntaildrop:\n  enabled: false\n";
        let Outcome::Ok(ok) = check_features(&model, &with(off)).outcome else {
            panic!()
        };
        assert!(
            ok.contains("MagicDNS off")
                && ok.contains("certificates off")
                && ok.contains("Taildrop off"),
            "{ok}"
        );
        let Outcome::Warn(w) = check_features(&model, &with("<html>sign in</html>")).outcome else {
            panic!()
        };
        assert!(
            w.contains("dns.magic_dns, dns.certificates.enabled, taildrop.enabled"),
            "{w}"
        );
        let dotted = features.replace("ts.mydomain.com", "mydomain.com.");
        assert!(matches!(
            check_features(&model, &with(&dotted)).outcome,
            Outcome::Warn(_)
        ));
    }

    #[test]
    fn doctor_says_when_headscale_sends_lookups_elsewhere() {
        let config = with_user("sister");
        let model = crate::Model::resolve(&config, crate::testing::today()).unwrap();
        let api = FakeHeadscale::new().reply("/api/v1/config?docs=false", 200, RUNNING);
        let check = check_dns(&model, &api);
        // The scenario's one zone, not also other.example.
        let Outcome::Warn(w) = check.outcome else {
            panic!("{:?}", check.outcome)
        };
        assert!(w.contains("parallax headscale dns"), "{w}");
        let only = RUNNING.replace("      other.example:\n        - 10.8.0.1\n", "");
        let api = FakeHeadscale::new().reply("/api/v1/config?docs=false", 200, &only);
        assert!(matches!(check_dns(&model, &api).outcome, Outcome::Ok(_)));
    }

    #[test]
    fn doctor_warns_about_a_policy_parallax_did_not_write() {
        let config = with_user("sister");
        let model = crate::Model::resolve(&config, crate::testing::today()).unwrap();
        let wanted = crate::generate::headscale::policy(&model);
        let reply = |p: &str| serde_json::json!({ "policy": p }).to_string();
        let with = |p: &str| {
            FakeHeadscale::new()
                .reply("/api/v1/policy", 200, &reply(p))
                .reply("/api/v1/user", 200, r#"{"users": []}"#)
                .reply("/api/v1/node", 200, r#"{"nodes": []}"#)
        };
        assert!(matches!(
            check_policy(&model, &with(&wanted)).outcome,
            Outcome::Ok(_)
        ));
        let Outcome::Warn(w) = check_policy(&model, &with("{}")).outcome else {
            panic!()
        };
        assert!(w.contains("--take-over"), "{w}");
        assert!(matches!(
            check_policy(&model, &with("")).outcome,
            Outcome::Warn(_)
        ));
        // Parallax's own, but an older one.
        let older = format!("{}\n{{}}\n", crate::generate::headscale::MARKER);
        let Outcome::Warn(w) = check_policy(&model, &with(&older)).outcome else {
            panic!()
        };
        assert!(w.contains("not the one this configuration gives"), "{w}");
    }

    #[test]
    fn doctor_warns_when_another_node_serves_parallaxs_routes() {
        let config = with_user("sister");
        let model = crate::Model::resolve(&config, crate::testing::today()).unwrap();
        let wanted = crate::generate::headscale::policy(&model);
        let node = |id: u32, name: &str, route: &str| {
            serde_json::json!({
                "id": id.to_string(), "givenName": name, "ipAddresses": [],
                "user": {"id": "1", "name": "parallax"}, "approvedRoutes": [route]
            })
        };
        let nodes = serde_json::json!({ "nodes": [
            node(1, "parallax-gateway", "198.18.1.0/24"),
            node(2, "old-router", "198.18.1.0/25"),
        ]});
        let api = FakeHeadscale::new()
            .reply(
                "/api/v1/policy",
                200,
                &serde_json::json!({ "policy": wanted }).to_string(),
            )
            .reply("/api/v1/user", 200, r#"{"users": []}"#)
            .reply("/api/v1/node", 200, &nodes.to_string());
        let Outcome::Warn(w) = check_policy(&model, &api).outcome else {
            panic!()
        };
        assert!(w.contains("parallax-gateway, old-router"), "{w}");
    }

    #[test]
    fn a_write_holds_only_while_headscale_has_what_was_read() {
        // Headscale's ETag: the quoted SHA-256 of the stored text.
        assert_eq!(
            if_match("{}"),
            "\"44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a\""
        );
        assert_eq!(if_match(""), "\"ts-default\"");
        let api = with_policy("");
        keep_policy(&server(), &api, WANTED, false).unwrap();
        assert_eq!(api.matched.borrow()[0], "\"ts-default\"");
        // Changed under it every time: never written blind.
        let api = with_policy("").reply(
            "POST /api/v2/tailnet/-/acl If-Match \"ts-default\"",
            412,
            "",
        );
        let e = keep_policy(&server(), &api, WANTED, false)
            .unwrap_err()
            .to_string();
        assert!(e.contains("kept changing"), "{e}");
        assert_eq!(api.matched.borrow().len(), 3);
    }

    #[test]
    fn a_fresh_database_has_no_policy_yet() {
        let api = FakeHeadscale::new()
            .reply(
                "/api/v1/policy",
                500,
                r#"{"title":"Internal Server Error","status":500,"detail":"loading ACL from database","errors":[{"message":"acl policy not found"}]}"#,
            )
            .reply("POST /api/v2/tailnet/-/acl", 200, WANTED);
        assert_eq!(policy(&server(), &api).unwrap(), "");
        assert_eq!(
            keep_policy(&server(), &api, WANTED, false).unwrap(),
            PolicyState::Written
        );
    }

    #[test]
    fn only_an_exact_first_line_makes_a_policy_parallaxs() {
        let marker = crate::generate::headscale::MARKER;
        assert!(policy_is_ours(&format!("{marker}\n{{}}")));
        assert!(!policy_is_ours(&format!(
            "{marker} by hand, then mine\n{{}}"
        )));
        assert!(!policy_is_ours("{}"));
        assert!(policy_is_ours(""));
    }

    #[test]
    fn host_tailnet_limits_host_mode_to_the_routers_own_users_devices() {
        use crate::subnet_router::Client;

        let mk =
            |id, user: &str, user_id, tags: &[&str], v4: Option<&str>, v6: Option<&str>| Node {
                id,
                name: format!("node-{id}"),
                user: user.into(),
                user_id,
                tags: tags.iter().map(|t| t.to_string()).collect(),
                address: v4.map(|a| a.parse().unwrap()),
                address6: v6.map(|a| a.parse().unwrap()),
                online: true,
                node_key: format!("nodekey:{id:064x}"),
                available_routes: Vec::new(),
                approved_routes: Vec::new(),
            };
        let host = mk(
            10,
            "alice",
            Some(1),
            &[],
            Some("100.64.0.10"),
            Some("fd7a:115c:a1e0::10"),
        );
        let nodes = vec![
            host.clone(),
            // Same user (id 1): included (v4 + v6, v6-only, v4-only).
            mk(
                11,
                "alice",
                Some(1),
                &[],
                Some("100.64.0.12"),
                Some("fd7a:115c:a1e0::12"),
            ),
            mk(12, "alice", Some(1), &[], None, Some("fd7a:115c:a1e0::11")),
            mk(13, "alice", Some(1), &[], Some("100.64.0.11"), None),
            // Tagged node of same user: excluded.
            mk(
                14,
                "alice",
                Some(1),
                &["tag:server"],
                Some("100.64.0.14"),
                Some("fd7a:115c:a1e0::14"),
            ),
            // Different user with the same OIDC username (id 2): excluded.
            mk(
                15,
                "alice",
                Some(2),
                &[],
                Some("100.64.0.15"),
                Some("fd7a:115c:a1e0::15"),
            ),
            // Another user (sister, id 3): excluded.
            mk(
                16,
                "sister",
                Some(3),
                &[],
                Some("100.64.0.16"),
                Some("fd7a:115c:a1e0::16"),
            ),
            // Parallax's own router user: excluded even if host mode somehow runs it.
            mk(
                20,
                crate::subnet_router::USER,
                Some(9),
                &[],
                Some("100.64.0.20"),
                Some("fd7a:115c:a1e0::20"),
            ),
            mk(
                21,
                crate::subnet_router::USER,
                Some(9),
                &[],
                Some("100.64.0.21"),
                Some("fd7a:115c:a1e0::21"),
            ),
        ];

        let client_for = |n: &Node, own: bool, state: &str| Client {
            state: state.into(),
            node_key: Some(n.node_key.clone()),
            id: Some(n.id.to_string()),
            own,
        };

        // Host mode running as alice: only alice (id 1)'s other untagged devices, sorted.
        assert_eq!(
            host_tailnet(&client_for(&host, false, "Running"), &nodes),
            HostTailnet {
                v4: Some("100.64.0.10".parse().unwrap()),
                v6: Some("fd7a:115c:a1e0::10".parse().unwrap()),
                sources_v4: vec![
                    "100.64.0.11".parse().unwrap(),
                    "100.64.0.12".parse().unwrap(),
                ],
                sources_v6: vec![
                    "fd7a:115c:a1e0::11".parse().unwrap(),
                    "fd7a:115c:a1e0::12".parse().unwrap(),
                ],
            }
        );

        // Own-router mode (`own: true`) always fails closed, even if logged in as alice.
        assert!(host_tailnet(&client_for(&host, true, "Running"), &nodes).is_empty());

        // Stray `parallax` user node in host mode fails closed.
        assert!(host_tailnet(&client_for(&nodes[7], false, "Running"), &nodes).is_empty());

        // Tagged host node fails closed.
        assert!(host_tailnet(&client_for(&nodes[4], false, "Running"), &nodes).is_empty());

        // Stopped / NeedsLogin / unknown node fail closed.
        assert!(host_tailnet(&client_for(&host, false, "Stopped"), &nodes).is_empty());
        assert!(host_tailnet(&client_for(&host, false, "NeedsLogin"), &nodes).is_empty());
        let unknown = Client {
            state: "Running".into(),
            node_key: Some("nodekey:deadbeef".into()),
            id: Some("999".into()),
            own: false,
        };
        assert!(host_tailnet(&unknown, &nodes).is_empty());

        // Host user with no other devices: empty (no rules emitted).
        assert!(host_tailnet(&client_for(&host, false, "Running"), &[host]).is_empty());

        // Non-tailnet IPv6 addresses are ignored when reading Headscale's reply.
        let body = NODES.replace("fd7a:115c:a1e0::1", "2001:db8::1");
        let api = FakeHeadscale::new().reply("/api/v1/node", 200, &body);
        assert_eq!(nodes_from_api(&api)[0].address6, None);
    }

    fn nodes_from_api(api: &FakeHeadscale) -> Vec<Node> {
        nodes(&server(), api).unwrap()
    }
}
