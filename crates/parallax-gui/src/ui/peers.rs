//! Peers & Headscale Users view.

use dioxus::prelude::*;

use crate::types::{DashboardSnapshot, PeerRow};

use super::components::{CopyCommand, DeviceIcon, EmptyState, FilterChip};
use super::figures::FIG_DEVICE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let icons = use_context::<Signal<crate::types::PeerIcons>>();
    let filtered: Vec<&PeerRow> = snap
        .peers
        .iter()
        .filter(|p| match filter {
            PeerFilter::All => true,
            PeerFilter::WireGuard => p.transport == "wireguard",
            PeerFilter::Tailscale => p.transport == "tailscale",
        })
        .collect();

    rsx! {
        div { class: "space-y-5 px-page",
            div { class: "flex items-center justify-between gap-2 flex-wrap",
                div { class: "flex items-center gap-1 select-none",
                    FilterChip { label: "All", active: filter == PeerFilter::All, onclick: move |_| on_filter.call(PeerFilter::All) }
                    FilterChip { label: "WireGuard", active: filter == PeerFilter::WireGuard, onclick: move |_| on_filter.call(PeerFilter::WireGuard) }
                    FilterChip { label: "Tailscale", active: filter == PeerFilter::Tailscale, onclick: move |_| on_filter.call(PeerFilter::Tailscale) }
                }
            }

            if filtered.is_empty() {
                div { class: "px-panel overflow-hidden",
                    EmptyState {
                        title: if snap.peers.is_empty() { "No peers yet" } else { "No peers of this kind" },
                        detail: if snap.peers.is_empty() {
                            "Peers are added on the gateway itself. Run this there, with your own name and grant:"
                        } else {
                            "The other filter has the rest."
                        },
                        svg: FIG_DEVICE,
                        if snap.peers.is_empty() {
                            CopyCommand { cmd: "parallax peer add NAME --grant GRANT" }
                        } else {
                            button {
                                r#type: "button",
                                class: "px-empty-btn px-press",
                                onclick: move |_| on_filter.call(PeerFilter::All),
                                "Show all peers"
                            }
                        }
                    }
                }
            } else {
            div { class: "px-panel overflow-hidden",
                table { class: "px-table",
                    thead { class: "px-thead",
                        tr {
                            th { class: "px-th", "Peer" }
                            th { class: "px-th", "Transport" }
                            th { class: "px-th", "Identity / IP" }
                            th { class: "px-th", "Grants" }
                            th { class: "px-th", "Logging" }
                            th { class: "px-th", "Status" }
                        }
                    }
                    tbody { class: "divide-y divide-px-border",
                        for p in filtered {
                            {
                                let name = p.name.clone();
                                let active_row = selected_peer.as_deref() == Some(p.name.as_str());
                                let row_cls = if active_row {
                                    "bg-px-hover cursor-pointer"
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
                                        td { class: "px-td font-semibold text-px-ink",
                                            span { class: "flex items-center gap-2.5",
                                                DeviceIcon { icon: icons.read().get(&p.name).cloned() }
                                                "{p.name}"
                                            }
                                        }
                                        td { class: "px-td",
                                            span { class: "px-pill {t_cls}", "{p.transport}" }
                                        }
                                        td { class: "px-td tabular-mono text-px-ink-2", "{p.identity}" }
                                        td { class: "px-td",
                                            div { class: "flex flex-wrap gap-1",
                                                for g in &p.grants {
                                                    span { class: "px-pill px-pill-neutral ", "{g}" }
                                                }
                                            }
                                        }
                                        td { class: "px-td tabular-mono text-px-ink-2",
                                            if p.log_dns { "{p.log_level} + dns" } else { "{p.log_level}" }
                                        }
                                        td { class: "px-td",
                                            if p.active {
                                                span { class: "px-pill px-pill-ok",
                                                    if let Some(exp) = &p.expires { "exp {exp}" } else { "active" }
                                                }
                                            } else {
                                                span { class: "px-pill px-pill-accent ",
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
            }

            if !snap.headscale_nodes.is_empty() {
                div { class: "px-panel overflow-hidden",
                    div { class: "px-4 py-2.5 border-b border-px-border flex items-center justify-between",
                        h3 { class: "text-xs font-semibold uppercase tracking-wider text-px-muted", "Headscale Nodes" }
                        span { class: "text-xs tabular-mono text-px-muted", {crate::ui::components::plural(snap.headscale_nodes.len(), "node", "nodes")} }
                    }
                    table { class: "px-table",
                        thead { class: "px-thead",
                            tr {
                                th { class: "px-th", "Node" }
                                th { class: "px-th", "User" }
                                th { class: "px-th", "Tailnet IP" }
                                th { class: "px-th", "Parallax Peer" }
                                th { class: "px-th", "Routes" }
                            }
                        }
                        tbody { class: "divide-y divide-px-border",
                            for n in &snap.headscale_nodes {
                                tr { key: "node-{n.id}",
                                    td { class: "px-td font-medium text-px-ink", "{n.name}" }
                                    td { class: "px-td tabular-mono text-px-ink-2", "{n.user}@" }
                                    td { class: "px-td tabular-mono text-px-ink", "{n.address}" }
                                    td { class: "px-td text-px-ink-2",
                                        "{n.mapped_peer.as_deref().unwrap_or(\"unmanaged\")}"
                                    }
                                    td { class: "px-td tabular-mono text-px-muted",
                                        if n.routes.is_empty() { "—" } else { "{n.routes.join(\", \")}" }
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
