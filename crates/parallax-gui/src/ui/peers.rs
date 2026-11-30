//! Peers & Headscale Users view with responsive desktop tables and stacked
//! mobile cards.

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::types::{DashboardSnapshot, PeerRow};

use super::components::{EmptyState, FilterChip, ResponsiveList};
use super::icons::IconChevronRight;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerFilter {
    All,
    WireGuard,
    Tailscale,
}

#[component]
pub fn PeersPanel(
    snap: DashboardSnapshot,
    filter: PeerFilter,
    selected_peer: Option<String>,
    on_filter: EventHandler<PeerFilter>,
    on_select_peer: EventHandler<String>,
) -> Element {
    let filtered: Vec<&PeerRow> = snap
        .peers
        .iter()
        .filter(|p| match filter {
            PeerFilter::All => true,
            PeerFilter::WireGuard => p.transport == "wireguard",
            PeerFilter::Tailscale => p.transport == "tailscale",
        })
        .collect();

    let peers_table = rsx! {
        div { class: "bg-px-surface border border-px-border rounded-xl overflow-hidden",
            table { class: "w-full text-left border-collapse text-xs",
                thead { class: "bg-px-elevated border-b border-px-border text-[10px] uppercase tracking-wider text-px-muted",
                    tr {
                        th { class: "py-2.5 px-3.5", "Peer" }
                        th { class: "py-2.5 px-3.5", "Transport" }
                        th { class: "py-2.5 px-3.5", "Identity / IP" }
                        th { class: "py-2.5 px-3.5", "Grants" }
                        th { class: "py-2.5 px-3.5", "Logging" }
                        th { class: "py-2.5 px-3.5", "Status" }
                    }
                }
                tbody { class: "divide-y divide-px-border",
                    for p in &filtered {
                        {
                            let name = p.name.clone();
                            let active_row = selected_peer.as_deref() == Some(p.name.as_str());
                            let row_cls = if active_row {
                                "bg-px-crimson-soft cursor-pointer"
                            } else {
                                "hover:bg-px-hover cursor-pointer"
                            };
                            let t_cls = if p.transport == "tailscale" {
                                "bg-px-ts-soft text-px-ts"
                            } else {
                                "bg-px-wg-soft text-px-wg"
                            };
                            rsx! {
                                tr {
                                    key: "{p.name}",
                                    class: "{row_cls}",
                                    onclick: move |_| on_select_peer.call(name.clone()),
                                    td { class: "py-2.5 px-3.5 font-semibold text-px-ink", "{p.name}" }
                                    td { class: "py-2.5 px-3.5",
                                        span { class: "text-[10px] font-medium px-2 py-0.5 rounded-full {t_cls}", "{p.transport}" }
                                    }
                                    td { class: "py-2.5 px-3.5 tabular-mono text-px-ink-2", "{p.identity}" }
                                    td { class: "py-2.5 px-3.5",
                                        div { class: "flex flex-wrap gap-1",
                                            for g in &p.grants {
                                                span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2", "{g}" }
                                            }
                                        }
                                    }
                                    td { class: "py-2.5 px-3.5 tabular-mono text-px-ink-2",
                                        if p.log_dns { "{p.log_level} + dns" } else { "{p.log_level}" }
                                    }
                                    td { class: "py-2.5 px-3.5",
                                        if p.active {
                                            span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-wg-soft text-px-wg",
                                                if let Some(exp) = &p.expires { "exp {exp}" } else { "active" }
                                            }
                                        } else {
                                            span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson",
                                                if !p.enabled { "disabled" } else { "expired" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    let peers_cards = rsx! {
        div { class: "space-y-2.5",
            for p in &filtered {
                {
                    let name = p.name.clone();
                    let active_card = selected_peer.as_deref() == Some(p.name.as_str());
                    let card_cls = if active_card {
                        "border-px-crimson bg-px-crimson-soft"
                    } else {
                        "border-px-border bg-px-surface hover:bg-px-hover"
                    };
                    let t_cls = if p.transport == "tailscale" {
                        "bg-px-ts-soft text-px-ts"
                    } else {
                        "bg-px-wg-soft text-px-wg"
                    };
                    let t_short = if p.transport == "tailscale" { "TS" } else { "WG" };
                    rsx! {
                        button {
                            key: "card-{p.name}",
                            r#type: "button",
                            class: "w-full min-h-[64px] text-left rounded-xl border p-3.5 transition cursor-pointer flex flex-col gap-2 {card_cls}",
                            onclick: move |_| on_select_peer.call(name.clone()),
                            div { class: "flex items-center justify-between gap-2 w-full",
                                div { class: "flex items-center gap-2 min-w-0",
                                    span { class: "text-sm font-semibold text-px-ink truncate", "{p.name}" }
                                    span { class: "text-[10px] font-medium px-2 py-0.5 rounded-full shrink-0 {t_cls}", "{t_short}" }
                                }
                                div { class: "flex items-center gap-1.5 shrink-0",
                                    if p.active {
                                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-wg-soft text-px-wg",
                                            if let Some(exp) = &p.expires { "exp {exp}" } else { "active" }
                                        }
                                    } else {
                                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson",
                                            if !p.enabled { "disabled" } else { "expired" }
                                        }
                                    }
                                    span { class: "text-px-muted", IconChevronRight {} }
                                }
                            }
                            div { class: "flex flex-wrap items-center justify-between gap-2 text-[11px] tabular-mono text-px-ink-2 w-full",
                                span { class: "truncate", "{p.identity}" }
                                span { class: "text-px-muted shrink-0",
                                    if p.log_dns { "log: {p.log_level} + dns" } else { "log: {p.log_level}" }
                                }
                            }
                            if !p.grants.is_empty() {
                                div { class: "flex flex-wrap gap-1 pt-0.5",
                                    for g in &p.grants {
                                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2", "{g}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    let nodes_table = rsx! {
        table { class: "w-full text-left border-collapse text-xs",
            thead { class: "bg-px-elevated border-b border-px-border text-[10px] uppercase tracking-wider text-px-muted",
                tr {
                    th { class: "py-2 px-3.5", "Node" }
                    th { class: "py-2 px-3.5", "User" }
                    th { class: "py-2 px-3.5", "Tailnet IP" }
                    th { class: "py-2 px-3.5", "Parallax Peer" }
                    th { class: "py-2 px-3.5", "Routes" }
                }
            }
            tbody { class: "divide-y divide-px-border",
                for n in &snap.headscale_nodes {
                    tr { key: "node-{n.id}",
                        td { class: "py-2 px-3.5 font-medium text-px-ink", "{n.name}" }
                        td { class: "py-2 px-3.5 tabular-mono text-px-ink-2", "{n.user}@" }
                        td { class: "py-2 px-3.5 tabular-mono text-px-ink", "{n.address}" }
                        td { class: "py-2 px-3.5 text-px-ink-2",
                            "{n.mapped_peer.as_deref().unwrap_or(\"unmanaged\")}"
                        }
                        td { class: "py-2 px-3.5 tabular-mono text-px-muted",
                            if n.routes.is_empty() { "—" } else { "{n.routes.join(\", \")}" }
                        }
                    }
                }
            }
        }
    };

    let nodes_cards = rsx! {
        div { class: "divide-y divide-px-border",
            for n in &snap.headscale_nodes {
                div { key: "node-card-{n.id}", class: "p-3.5 space-y-1.5 text-xs",
                    div { class: "flex items-center justify-between gap-2",
                        span { class: "font-semibold text-px-ink truncate", "{n.name}" }
                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2 shrink-0",
                            "{n.mapped_peer.as_deref().unwrap_or(\"unmanaged\")}"
                        }
                    }
                    div { class: "flex flex-wrap items-center justify-between gap-2 text-[11px] tabular-mono",
                        span { class: "text-px-ink-2", "{n.user}@" }
                        span { class: "text-px-ink", "{n.address}" }
                    }
                    if !n.routes.is_empty() {
                        div { class: "text-[11px] tabular-mono text-px-muted break-all",
                            "Routes: {n.routes.join(\", \")}"
                        }
                    }
                }
            }
        }
    };

    rsx! {
        div { class: "space-y-5",
            div { class: "flex items-center justify-between gap-2 flex-wrap",
                div { class: "flex items-center gap-1.5 flex-wrap",
                    FilterChip { label: "All", active: filter == PeerFilter::All, onclick: move |_| on_filter.call(PeerFilter::All) }
                    FilterChip { label: "WireGuard", active: filter == PeerFilter::WireGuard, onclick: move |_| on_filter.call(PeerFilter::WireGuard) }
                    FilterChip { label: "Tailscale", active: filter == PeerFilter::Tailscale, onclick: move |_| on_filter.call(PeerFilter::Tailscale) }
                }
                span { class: "text-xs text-px-muted", "Tap or click any peer to inspect effective reach." }
            }

            ResponsiveList {
                is_empty: filtered.is_empty(),
                empty: Some(rsx! {
                    EmptyState {
                        title: "No matching peers".to_string(),
                        detail: "Try another transport filter or add a peer to see it here.".to_string(),
                    }
                }),
                table: peers_table,
                cards: peers_cards,
            }

            if !snap.headscale_nodes.is_empty() {
                div { class: "bg-px-surface border border-px-border rounded-xl overflow-hidden",
                    div { class: "px-4 py-2.5 border-b border-px-border flex items-center justify-between",
                        h3 { class: "text-[11px] font-semibold uppercase tracking-wider text-px-muted", "Headscale Nodes" }
                        span { class: "text-[11px] tabular-mono text-px-muted", "{snap.headscale_nodes.len()} node(s)" }
                    }
                    ResponsiveList {
                        table: nodes_table,
                        cards: nodes_cards,
                    }
                }
            }
        }
    }
}
