//! On-demand inspector showing "What can this peer reach?" or details for a
//! selected grant or target.
//!
//! Renders as a right-hand slide-over panel on desktop (`>= lg`) and a slide-up
//! bottom sheet with backdrop dismiss on phones and tablets (`< lg`). Never
//! auto-opens on initial load.

use dioxus::prelude::*;

use crate::types::DashboardSnapshot;

use super::icons::IconClose;

#[component]
pub fn InspectorDrawer(
    snap: DashboardSnapshot,
    selected_node: Option<String>,
    selected_peer: Option<String>,
    on_close: EventHandler<()>,
    on_jump_logs: EventHandler<String>,
) -> Element {
    let target_peer_name = selected_node
        .as_deref()
        .and_then(|id| id.strip_prefix("peer:"))
        .map(str::to_string)
        .or(selected_peer);

    // If a grant node is explicitly selected in Topology, inspect that grant.
    if let Some(grant_name) = selected_node
        .as_deref()
        .and_then(|id| id.strip_prefix("grant:"))
    {
        if let Some(g) = snap.grants.iter().find(|g| g.name == grant_name) {
            let badge = if g.has_gui {
                Some((
                    "GUI",
                    "bg-px-crimson-soft text-px-crimson border border-px-crimson-ring",
                ))
            } else if g.everyone {
                Some(("everyone", "bg-px-amber-soft text-px-amber"))
            } else if g.direct {
                Some(("direct", "bg-px-amber-soft text-px-amber"))
            } else {
                None
            };
            return rsx! {
                InspectorFrame {
                    title: g.name.clone(),
                    subtitle: "Grant bus".to_string(),
                    badge: badge.map(|(t, c)| (t.to_string(), c)),
                    on_close,
                    div { class: "space-y-1.5",
                        div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "Rules ({g.rules.len()})" }
                        if g.rules.is_empty() {
                            div { class: "text-xs text-px-muted", "No rules (grants nothing)." }
                        } else {
                            for r in &g.rules {
                                div { class: "text-xs tabular-mono px-2.5 py-1.5 rounded-md bg-px-canvas border border-px-border text-px-ink break-words", "{r}" }
                            }
                        }
                    }
                    div { class: "space-y-1.5",
                        div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "Attached Peers ({g.peers.len()})" }
                        if g.peers.is_empty() {
                            div { class: "text-xs text-px-muted", "No peer currently attached." }
                        } else {
                            for p in &g.peers {
                                div { class: "text-xs tabular-mono text-px-ink-2", "• {p}" }
                            }
                        }
                    }
                }
            };
        }
    }

    // If the GUI target node is selected, explain firewall gating.
    if selected_node.as_deref() == Some("target:gui") {
        let allowed: Vec<&str> = snap
            .peers
            .iter()
            .filter(|p| p.can_reach_gui)
            .map(|p| p.name.as_str())
            .collect();
        return rsx! {
            InspectorFrame {
                title: "Parallax GUI".to_string(),
                subtitle: "INPUT · explicit gui rule".to_string(),
                badge: Some(("GUI".to_string(), "bg-px-crimson-soft text-px-crimson border border-px-crimson-ring")),
                on_close,
                p { class: "text-xs text-px-ink-2 leading-relaxed",
                    "Tunnel peers on wg0 and tailscale0 are dropped on the GUI port unless one of their grants carries an explicit gui rule."
                }
                div { class: "space-y-1.5",
                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "Peers with tunnel GUI access ({allowed.len()})" }
                    if allowed.is_empty() {
                        div { class: "text-xs text-px-muted", "None (loopback / reverse proxy only, or no peer holds a gui rule)" }
                    } else {
                        for name in allowed {
                            div { class: "text-xs tabular-mono px-2.5 py-1 rounded-md bg-px-canvas border border-px-border text-px-ink", "{name}" }
                        }
                    }
                }
            }
        };
    }

    if let Some(tid) = selected_node
        .as_deref()
        .filter(|id| id.starts_with("target:"))
    {
        if let Some(target) = snap.topology.targets.iter().find(|t| t.id == tid) {
            let grant_ids: Vec<&str> = snap
                .topology
                .edges
                .iter()
                .filter(|e| e.to == tid)
                .map(|e| e.from.as_str())
                .collect();
            let reaching_grants: Vec<&str> = snap
                .topology
                .grants
                .iter()
                .filter(|g| grant_ids.contains(&g.id.as_str()))
                .map(|g| g.name.as_str())
                .collect();
            let reaching_peers: Vec<&str> = snap
                .topology
                .peers
                .iter()
                .filter(|p| {
                    snap.topology
                        .edges
                        .iter()
                        .any(|e| e.from == p.id && grant_ids.contains(&e.to.as_str()))
                })
                .map(|p| p.name.as_str())
                .collect();
            return rsx! {
                InspectorFrame {
                    title: target.name.clone(),
                    subtitle: target.subtitle.clone(),
                    badge: Some((target.kind.clone(), "uppercase bg-px-elevated border border-px-border text-px-ink-2")),
                    on_close,
                    div { class: "space-y-1.5",
                        div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "Grants reaching target ({reaching_grants.len()})" }
                        if reaching_grants.is_empty() {
                            div { class: "text-xs text-px-muted", "No grant currently points here." }
                        } else {
                            for gname in reaching_grants {
                                div { class: "text-xs tabular-mono px-2.5 py-1 rounded-md bg-px-canvas border border-px-border text-px-ink", "{gname}" }
                            }
                        }
                    }
                    div { class: "space-y-1.5",
                        div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "Peers reaching target ({reaching_peers.len()})" }
                        if reaching_peers.is_empty() {
                            div { class: "text-xs text-px-muted", "No active peer currently reaches this target." }
                        } else {
                            for pname in reaching_peers {
                                div { class: "text-xs tabular-mono px-2.5 py-1 rounded-md bg-px-canvas border border-px-border text-px-ink", "{pname}" }
                            }
                        }
                    }
                }
            };
        }
    }

    let Some(p) = target_peer_name
        .as_deref()
        .and_then(|name| snap.peers.iter().find(|p| p.name == name))
    else {
        return rsx! {};
    };

    let jump_name = p.name.clone();
    let (badge_txt, badge_cls) = if p.transport == "tailscale" {
        ("TS", "bg-px-ts-soft text-px-ts")
    } else {
        ("WG", "bg-px-wg-soft text-px-wg")
    };

    rsx! {
        InspectorFrame {
            title: p.name.clone(),
            subtitle: p.identity.clone(),
            badge: Some((badge_txt.to_string(), badge_cls)),
            on_close,
            // What can this peer reach?
            div { class: "space-y-1.5",
                div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "What can this peer reach?" }
                if p.reaches.is_empty() {
                    div { class: "text-xs text-px-muted bg-px-canvas border border-px-border rounded-lg p-2.5",
                        "Nothing granted (default deny)."
                    }
                } else {
                    div { class: "space-y-1.5",
                        for r in &p.reaches {
                            div { class: "bg-px-canvas border border-px-border rounded-lg p-2.5 space-y-0.5",
                                div { class: "flex items-center justify-between gap-1",
                                    span { class: "text-xs font-medium text-px-ink truncate", "{r.label}" }
                                    span { class: "text-[9.5px] uppercase px-1.5 py-0.5 rounded bg-px-elevated text-px-ink-2 shrink-0", "{r.mode}" }
                                }
                                div { class: "text-[10.5px] tabular-mono text-px-ink-2 break-all", "{r.target} · {r.ports}" }
                                if let Some(real) = &r.real {
                                    div { class: "text-[10px] tabular-mono text-px-muted break-all", "↳ real {real}" }
                                }
                            }
                        }
                    }
                }
            }

            // Gateway & DNS policy
            div { class: "space-y-1",
                div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted mb-1", "Gateway & DNS" }
                div { class: "flex items-center justify-between text-xs py-1 border-b border-px-border",
                    span { class: "text-px-ink-2", "Parallax GUI" }
                    if p.can_reach_gui {
                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-wg-soft text-px-wg", "allowed" }
                    } else {
                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson", "denied" }
                    }
                }
                div { class: "flex items-center justify-between text-xs py-1 border-b border-px-border",
                    span { class: "text-px-ink-2", "Public DNS" }
                    span { class: "tabular-mono text-px-ink", if p.public_dns { "allowed" } else { "refused" } }
                }
                div { class: "flex items-center justify-between text-xs py-1",
                    span { class: "text-px-ink-2", "Activity Log" }
                    span { class: "tabular-mono text-px-ink", "{p.log_level}" }
                }
            }

            if !p.dns_zones.is_empty() || !p.dns_hostnames.is_empty() {
                div { class: "space-y-1",
                    div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "DNS Names Answered" }
                    div { class: "flex flex-wrap gap-1",
                        for z in &p.dns_zones {
                            span { class: "text-[10.5px] tabular-mono px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "*.{z}" }
                        }
                        for h in &p.dns_hostnames {
                            span { class: "text-[10.5px] tabular-mono px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "{h}" }
                        }
                    }
                }
            }

            div { class: "space-y-1",
                div { class: "text-[10px] font-semibold uppercase tracking-wider text-px-muted", "Effective Grants" }
                div { class: "flex flex-wrap gap-1",
                    for g in &p.grants {
                        span { class: "text-[10.5px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2", "{g}" }
                    }
                }
            }

            div { class: "mt-auto pt-2",
                button {
                    r#type: "button",
                    class: "w-full min-h-[44px] lg:min-h-0 py-2.5 lg:py-2 px-3 rounded-lg bg-px-elevated border border-px-border text-xs font-medium text-px-ink hover:bg-px-hover transition cursor-pointer",
                    onclick: move |_| on_jump_logs.call(jump_name.clone()),
                    "Jump to Activity Logs →"
                }
            }
        }
    }
}

#[component]
fn InspectorFrame(
    title: String,
    subtitle: String,
    badge: Option<(String, &'static str)>,
    on_close: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        div {
            class: "fixed inset-0 z-40 flex flex-col justify-end bg-black/60 backdrop-blur-[2px] lg:static lg:inset-auto lg:z-auto lg:flex lg:flex-col lg:justify-start lg:bg-transparent lg:backdrop-blur-none lg:w-80 lg:shrink-0 lg:pr-1.5 lg:pb-1.5",
            role: "dialog",
            "aria-label": "Inspector: {title}",
            onclick: move |_| on_close.call(()),
            aside {
                class: "w-full max-h-[85dvh] rounded-t-2xl bg-px-surface border-t border-px-border shadow-2xl flex flex-col overflow-hidden pb-safe lg:max-h-none lg:flex-1 lg:rounded-md lg:border lg:shadow-none lg:pb-0",
                onclick: move |e| e.stop_propagation(),
                div { class: "lg:hidden flex justify-center pt-2.5 pb-0.5 shrink-0",
                    span { class: "w-9 h-1 rounded-full bg-px-border-strong" }
                }
                div { class: "px-4 py-3 border-b border-px-border flex items-start justify-between gap-2 shrink-0",
                    div { class: "min-w-0",
                        div { class: "flex items-center gap-2 min-w-0",
                            div { class: "text-sm font-semibold text-px-ink truncate", "{title}" }
                            if let Some((badge_txt, badge_cls)) = badge {
                                span { class: "text-[10px] font-medium px-2 py-0.5 rounded-full shrink-0 {badge_cls}", "{badge_txt}" }
                            }
                        }
                        div { class: "text-[11px] text-px-muted tabular-mono truncate mt-0.5", "{subtitle}" }
                    }
                    button {
                        r#type: "button",
                        "aria-label": "Close inspector",
                        class: "min-w-[44px] min-h-[44px] lg:min-w-[32px] lg:min-h-[32px] -mr-2 -mt-1.5 lg:-mr-1 lg:-mt-1 rounded-lg text-px-muted hover:text-px-ink hover:bg-px-hover flex items-center justify-center transition cursor-pointer shrink-0",
                        onclick: move |_| on_close.call(()),
                        IconClose {}
                    }
                }
                div { class: "p-4 flex-1 overflow-y-auto overscroll-contain flex flex-col gap-4",
                    {children}
                }
            }
        }
    }
}
