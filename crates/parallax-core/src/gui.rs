//! Pure read-only view models for the web GUI (ADR 0019): "what can this
//! peer reach?" and the three-column access topology (`Peers | Grants | Targets`).
//!
//! Kept in `parallax-core` so every derivation is deterministic and unit-tested
//! without HTTP, Dioxus, or database state.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::generate::dns;
use crate::headscale;
use crate::logging;
use crate::model::{LogLevel, Peer, Rule, TransportKind};
use crate::tier;
use crate::validate::{Model, ReachKind};

/// Everything a single peer can reach, derived from its effective grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerAccess {
    pub peer: String,
    pub transport: TransportKind,
    pub active: bool,
    pub enabled: bool,
    pub expires: Option<String>,
    pub identity: String,
    pub addresses: Vec<String>,
    pub tier_label: Option<String>,
    pub grants: Vec<String>,
    pub everyone_grants: Vec<String>,
    pub log_level: LogLevel,
    pub log_dns: bool,
    pub can_reach_gui: bool,
    pub public_dns: bool,
    pub internet: bool,
    pub dns_zones: Vec<String>,
    pub dns_hostnames: Vec<String>,
    pub reaches: Vec<AccessEntry>,
}

/// One resolved destination a peer can reach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessEntry {
    pub label: String,
    pub target: String,
    pub real: Option<String>,
    pub ports: String,
    pub mode: AccessMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    Direct,
    Proxied,
    HomePublic,
    Internet,
}

/// Three-column topology graph: Peers -> Grants -> Targets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyGraph {
    pub peers: Vec<TopologyPeer>,
    pub grants: Vec<TopologyGrant>,
    pub targets: Vec<TopologyTarget>,
    pub edges: Vec<TopologyEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyPeer {
    pub id: String,
    pub name: String,
    pub transport: TransportKind,
    pub active: bool,
    pub subtitle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyGrant {
    pub id: String,
    pub name: String,
    pub everyone: bool,
    pub direct: bool,
    pub has_gui: bool,
    pub attached_count: usize,
    pub subtitle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyTarget {
    pub id: String,
    pub name: String,
    pub kind: TargetKind,
    pub subtitle: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    Network,
    Service,
    Host,
    Internet,
    PublicDns,
    Gui,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    WireGuard,
    Tailscale,
    Direct,
    Everyone,
    Gui,
}

/// Compute effective access for every peer in configuration order.
pub fn peer_access_list(model: &Model<'_>) -> Vec<PeerAccess> {
    model
        .config()
        .peers
        .iter()
        .map(|p| peer_access(model, p))
        .collect()
}

/// Compute effective access ("what can this peer reach?") for one peer.
pub fn peer_access(model: &Model<'_>, peer: &Peer) -> PeerAccess {
    let cfg = model.config();
    let today = model.today();
    let active = peer.is_active(today);
    let tier = model
        .tiers()
        .iter()
        .find(|t| t.peers.iter().any(|p| p.name == peer.name));

    let (identity, addresses) = match peer.transport {
        TransportKind::WireGuard => {
            let addr = peer
                .wireguard
                .as_ref()
                .and_then(|w| w.address)
                .map(|a| a.to_string());
            let id = addr.clone().unwrap_or_else(|| "unallocated".into());
            (id, addr.into_iter().collect())
        }
        TransportKind::Tailscale => {
            let user = peer
                .tailscale
                .as_ref()
                .map(|t| t.user.as_str())
                .unwrap_or("?");
            let addrs: Vec<String> = model
                .tailnet()
                .map(|tn| {
                    headscale::nodes_of(tn, user)
                        .into_iter()
                        .map(|(_, n)| n.address.to_string())
                        .collect()
                })
                .unwrap_or_default();
            let id = if addrs.is_empty() {
                format!("{user}@ (no nodes)")
            } else {
                format!(
                    "{user}@ ({} node{})",
                    addrs.len(),
                    if addrs.len() == 1 { "" } else { "s" }
                )
            };
            (id, addrs)
        }
    };

    let everyone_grants: Vec<String> = cfg
        .grants
        .iter()
        .filter(|g| g.everyone)
        .map(|g| g.name.clone())
        .collect();
    let grants: Vec<String> = tier::grant_names(cfg, peer)
        .into_iter()
        .map(str::to_string)
        .collect();

    let (dns_zones, dns_hostnames) = tier
        .map(|t| {
            let routes = dns::build(model);
            let mut zones = BTreeSet::new();
            let mut hostnames = BTreeSet::new();
            for entry in &routes.tiers {
                if entry.tier == t.label() {
                    zones.extend(entry.zones.iter().cloned());
                    hostnames.extend(entry.names.iter().cloned());
                }
            }
            (
                zones.into_iter().collect::<Vec<_>>(),
                hostnames.into_iter().collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default();

    let reaches: Vec<AccessEntry> = tier
        .map(|t| {
            model
                .reaches(t)
                .into_iter()
                .map(|r| {
                    let client_net = r.client_net();
                    match r.kind {
                        ReachKind::Lan {
                            real,
                            ports,
                            proxied,
                            ..
                        } => {
                            let client = client_net.unwrap_or(real);
                            AccessEntry {
                                label: r.label,
                                target: client.to_string(),
                                real: (client != real).then(|| real.to_string()),
                                ports: format_ports(ports.as_deref()),
                                mode: if proxied {
                                    AccessMode::Proxied
                                } else {
                                    AccessMode::Direct
                                },
                            }
                        }
                        ReachKind::HomePublic {
                            address,
                            ports,
                            proxied,
                        } => AccessEntry {
                            label: r.label,
                            target: address.to_string(),
                            real: None,
                            ports: format_ports(Some(&ports)),
                            mode: if proxied {
                                AccessMode::Proxied
                            } else {
                                AccessMode::HomePublic
                            },
                        },
                        ReachKind::Internet => AccessEntry {
                            label: r.label,
                            target: "public internet".into(),
                            real: None,
                            ports: "any".into(),
                            mode: AccessMode::Internet,
                        },
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    PeerAccess {
        peer: peer.name.clone(),
        transport: peer.transport,
        active,
        enabled: peer.enabled,
        expires: peer.expires.map(|d| d.to_string()),
        identity,
        addresses,
        tier_label: tier.map(crate::Tier::label),
        grants,
        everyone_grants,
        log_level: logging::level(cfg, peer),
        log_dns: logging::dns(cfg, peer),
        can_reach_gui: tier.is_some_and(|t| t.has(&Rule::Gui))
            && model.gui_client_address().is_some(),
        public_dns: tier.is_some_and(|t| t.has(&Rule::PublicDns)),
        internet: tier.is_some_and(|t| t.has(&Rule::Internet)),
        dns_zones,
        dns_hostnames,
        reaches,
    }
}

/// Build the three-column topology graph (`Peers -> Grants -> Targets`) for the GUI.
pub fn topology(model: &Model<'_>) -> TopologyGraph {
    let cfg = model.config();
    let today = model.today();

    let peers: Vec<TopologyPeer> = cfg
        .peers
        .iter()
        .map(|p| {
            let subtitle = match p.transport {
                TransportKind::WireGuard => p
                    .wireguard
                    .as_ref()
                    .and_then(|w| w.address)
                    .map(|a| format!("{a} · {:?}", w_dns(p)))
                    .unwrap_or_else(|| "wireguard".into()),
                TransportKind::Tailscale => {
                    let user = p.tailscale.as_ref().map(|t| t.user.as_str()).unwrap_or("?");
                    let nodes = model
                        .tailnet()
                        .map(|tn| headscale::nodes_of(tn, user).len())
                        .unwrap_or(0);
                    format!(
                        "{user}@ · {nodes} node{}",
                        if nodes == 1 { "" } else { "s" }
                    )
                }
            };
            TopologyPeer {
                id: format!("peer:{}", p.name),
                name: p.name.clone(),
                transport: p.transport,
                active: p.is_active(today),
                subtitle,
            }
        })
        .collect();

    let mut targets_map: BTreeMap<String, TopologyTarget> = BTreeMap::new();
    for n in &cfg.networks {
        let subtitle = match n.mapped_to {
            Some(v) => format!("{v} → {}", n.subnet),
            None => n.subnet.to_string(),
        };
        targets_map.insert(
            format!("target:network:{}", n.name),
            TopologyTarget {
                id: format!("target:network:{}", n.name),
                name: n.name.clone(),
                kind: TargetKind::Network,
                subtitle,
            },
        );
    }
    for s in &cfg.services {
        let subtitle = if s.is_proxied() {
            s.hostnames.join(", ")
        } else {
            format!("{}", s.host)
        };
        targets_map.insert(
            format!("target:service:{}", s.name),
            TopologyTarget {
                id: format!("target:service:{}", s.name),
                name: s.name.clone(),
                kind: TargetKind::Service,
                subtitle,
            },
        );
    }
    if cfg.server.gui.enabled {
        targets_map.insert(
            "target:gui".into(),
            TopologyTarget {
                id: "target:gui".into(),
                name: "Parallax GUI".into(),
                kind: TargetKind::Gui,
                subtitle: gui_target_subtitle(model),
            },
        );
    }

    let mut edges = Vec::new();
    let mut grants = Vec::new();

    for g in &cfg.grants {
        let gid = format!("grant:{}", g.name);
        let direct = g.name.starts_with("direct:");
        let has_gui = g.rules.contains(&Rule::Gui);
        let attached_count = cfg
            .peers
            .iter()
            .filter(|p| g.everyone || p.grants.contains(&g.name))
            .count();

        let rule_summary: Vec<String> = g.rules.iter().take(3).map(ToString::to_string).collect();
        let subtitle = if g.rules.is_empty() {
            "no rules".into()
        } else if g.rules.len() > 3 {
            format!("{} +{}", rule_summary.join(" · "), g.rules.len() - 3)
        } else {
            rule_summary.join(" · ")
        };

        grants.push(TopologyGrant {
            id: gid.clone(),
            name: g.name.clone(),
            everyone: g.everyone,
            direct,
            has_gui,
            attached_count,
            subtitle,
        });

        for p in &cfg.peers {
            if g.everyone || p.grants.contains(&g.name) {
                let kind = if g.everyone {
                    EdgeKind::Everyone
                } else if direct {
                    EdgeKind::Direct
                } else if p.transport == TransportKind::Tailscale {
                    EdgeKind::Tailscale
                } else {
                    EdgeKind::WireGuard
                };
                edges.push(TopologyEdge {
                    from: format!("peer:{}", p.name),
                    to: gid.clone(),
                    kind,
                });
            }
        }

        let mut grant_targets = BTreeSet::new();
        for rule in &g.rules {
            match rule {
                Rule::AllNetworks => {
                    for n in &cfg.networks {
                        let tid = format!("target:network:{}", n.name);
                        if grant_targets.insert(tid.clone()) {
                            edges.push(TopologyEdge {
                                from: gid.clone(),
                                to: tid,
                                kind: if direct {
                                    EdgeKind::Direct
                                } else {
                                    EdgeKind::WireGuard
                                },
                            });
                        }
                    }
                }
                Rule::Network { name } => {
                    let tid = format!("target:network:{name}");
                    if grant_targets.insert(tid.clone()) {
                        edges.push(TopologyEdge {
                            from: gid.clone(),
                            to: tid,
                            kind: if direct {
                                EdgeKind::Direct
                            } else {
                                EdgeKind::WireGuard
                            },
                        });
                    }
                }
                Rule::Service { name } => {
                    let tid = format!("target:service:{name}");
                    if grant_targets.insert(tid.clone()) {
                        edges.push(TopologyEdge {
                            from: gid.clone(),
                            to: tid,
                            kind: if direct {
                                EdgeKind::Direct
                            } else {
                                EdgeKind::Tailscale
                            },
                        });
                    }
                }
                Rule::Host { host, ports } => {
                    let tid = format!("target:host:{host}");
                    targets_map
                        .entry(tid.clone())
                        .or_insert_with(|| TopologyTarget {
                            id: tid.clone(),
                            name: host.to_string(),
                            kind: TargetKind::Host,
                            subtitle: if ports.is_empty() {
                                "all ports".into()
                            } else {
                                ports
                                    .iter()
                                    .map(ToString::to_string)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            },
                        });
                    if grant_targets.insert(tid.clone()) {
                        edges.push(TopologyEdge {
                            from: gid.clone(),
                            to: tid,
                            kind: if direct {
                                EdgeKind::Direct
                            } else {
                                EdgeKind::WireGuard
                            },
                        });
                    }
                }
                Rule::Internet => {
                    let tid = "target:internet".to_string();
                    targets_map
                        .entry(tid.clone())
                        .or_insert_with(|| TopologyTarget {
                            id: tid.clone(),
                            name: "Internet".into(),
                            kind: TargetKind::Internet,
                            subtitle: "public WAN egress".into(),
                        });
                    if grant_targets.insert(tid.clone()) {
                        edges.push(TopologyEdge {
                            from: gid.clone(),
                            to: tid,
                            kind: EdgeKind::WireGuard,
                        });
                    }
                }
                Rule::PublicDns => {
                    let tid = "target:public_dns".to_string();
                    targets_map
                        .entry(tid.clone())
                        .or_insert_with(|| TopologyTarget {
                            id: tid.clone(),
                            name: "Public DNS".into(),
                            kind: TargetKind::PublicDns,
                            subtitle: cfg.server.dns.public_resolver.to_string(),
                        });
                    if grant_targets.insert(tid.clone()) {
                        edges.push(TopologyEdge {
                            from: gid.clone(),
                            to: tid,
                            kind: EdgeKind::WireGuard,
                        });
                    }
                }
                Rule::Gui => {
                    let tid = "target:gui".to_string();
                    targets_map
                        .entry(tid.clone())
                        .or_insert_with(|| TopologyTarget {
                            id: tid.clone(),
                            name: "Parallax GUI".into(),
                            kind: TargetKind::Gui,
                            subtitle: gui_target_subtitle(model),
                        });
                    if grant_targets.insert(tid.clone()) {
                        edges.push(TopologyEdge {
                            from: gid.clone(),
                            to: tid,
                            kind: EdgeKind::Gui,
                        });
                    }
                }
            }
        }
    }

    TopologyGraph {
        peers,
        grants,
        targets: targets_map.into_values().collect(),
        edges,
    }
}

fn gui_target_subtitle(model: &Model<'_>) -> String {
    let gui = &model.config().server.gui;
    if !gui.enabled {
        "disabled".to_string()
    } else if gui.listen.is_loopback() {
        format!("{}:{} (loopback only)", gui.listen, gui.port)
    } else if let Some(ip) = model.gui_client_address() {
        format!("{ip}:{}", gui.port)
    } else {
        format!("{}:{}", gui.listen, gui.port)
    }
}

fn w_dns(p: &Peer) -> crate::model::DnsMode {
    p.wireguard
        .as_ref()
        .map(|w| w.dns)
        .unwrap_or(crate::model::DnsMode::Split)
}

fn format_ports(ports: Option<&[crate::model::PortRange]>) -> String {
    let Some(ports) = ports else {
        return "all ports".into();
    };
    if ports.is_empty() {
        return "all ports".into();
    }
    ports
        .iter()
        .map(|p| {
            if p.first == p.last {
                format!("{}/{}", p.first, p.proto.as_str())
            } else {
                format!("{}-{}/{}", p.first, p.last, p.proto.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{canonical_config, today};

    #[test]
    fn peer_access_and_topology_reflect_grants() {
        let mut cfg = canonical_config();
        cfg.grants[0].rules.push(Rule::Gui);
        // Loopback-only default: grant exists, but tunnel peers cannot reach the GUI.
        let loopback_model = Model::resolve(&cfg, today()).unwrap();
        let laptop_loopback = peer_access_list(&loopback_model)
            .into_iter()
            .find(|p| p.peer == "laptop")
            .unwrap();
        assert!(!laptop_loopback.can_reach_gui);

        // Non-loopback listener: peer with `gui` rule can reach it; others cannot.
        cfg.server.gui.listen = std::net::Ipv4Addr::new(192, 168, 1, 5);
        let model = Model::resolve(&cfg, today()).unwrap();

        let access = peer_access_list(&model);
        let laptop = access.iter().find(|p| p.peer == "laptop").unwrap();
        let sister = access.iter().find(|p| p.peer == "sister-phone").unwrap();
        assert!(laptop.can_reach_gui);
        assert!(laptop.public_dns);
        assert!(!sister.can_reach_gui);
        assert!(!sister.public_dns);
        assert_eq!(sister.reaches.len(), 1);
        assert_eq!(sister.reaches[0].target, "198.18.1.5/32");

        let graph = topology(&model);
        assert_eq!(graph.peers.len(), 3);
        assert_eq!(graph.grants.len(), 2);
        assert!(graph.targets.iter().any(|t| t.id == "target:gui"));
        assert!(graph
            .edges
            .iter()
            .any(|e| e.from == "grant:personal" && e.to == "target:gui"));
        assert!(!graph
            .edges
            .iter()
            .any(|e| e.from == "grant:family" && e.to == "target:gui"));
    }
}
