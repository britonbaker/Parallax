//! Three-column Loopback/PipeWire-style access topology on desktop (`>= md`)
//! with deterministic pixel-aligned SVG bezier wires, plus a mobile
//! tap-to-trace segmented view (`< md`) that requires no horizontal scrolling.

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::types::TopologyDto;

use super::components::plural;
use super::icons::IconChevronRight;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MobileStage {
    Peers,
    Grants,
    Targets,
}

#[component]
pub fn TopologyPanel(
    topology: TopologyDto,
    selected_node: Option<String>,
    #[props(default)] inspector_open: bool,
    on_select: EventHandler<Option<String>>,
    on_open_inspector: EventHandler<()>,
) -> Element {
    let icons = use_context::<Signal<crate::types::PeerIcons>>();
    const ROW_H: i32 = 62;
    const ROW_GAP: i32 = 10;
    const STEP: i32 = ROW_H + ROW_GAP;
    const HALF: i32 = ROW_H / 2;

    let mut mobile_stage = use_signal(|| MobileStage::Peers);

    let max_rows = topology
        .peers
        .len()
        .max(topology.grants.len())
        .max(topology.targets.len())
        .max(1);
    let svg_height = (max_rows as i32) * STEP - ROW_GAP;

    let connected = compute_connected(&topology, selected_node.as_deref());

    let peer_idx = |id: &str| topology.peers.iter().position(|p| p.id == id);
    let grant_idx = |id: &str| topology.grants.iter().position(|g| g.id == id);
    let target_idx = |id: &str| topology.targets.iter().position(|t| t.id == id);

    let left_wires: Vec<(String, &'static str, bool, bool, bool)> = topology
        .edges
        .iter()
        .filter_map(|e| {
            let y1 = (peer_idx(&e.from)? as i32) * STEP + HALF;
            let y2 = (grant_idx(&e.to)? as i32) * STEP + HALF;
            let path = format!("M 0 {y1} C 28 {y1}, 28 {y2}, 56 {y2}");
            let lit = connected
                .as_ref()
                .is_some_and(|s| s.contains(&e.from) && s.contains(&e.to));
            let dim = connected.is_some() && !lit;
            let dashed = e.kind == "direct" || e.kind == "everyone";
            let color = wire_color(lit);
            Some((path, color, lit, dim, dashed))
        })
        .collect();

    let right_wires: Vec<(String, &'static str, bool, bool, bool)> = topology
        .edges
        .iter()
        .filter_map(|e| {
            let y1 = (grant_idx(&e.from)? as i32) * STEP + HALF;
            let y2 = (target_idx(&e.to)? as i32) * STEP + HALF;
            let path = format!("M 0 {y1} C 28 {y1}, 28 {y2}, 56 {y2}");
            let lit = connected
                .as_ref()
                .is_some_and(|s| s.contains(&e.from) && s.contains(&e.to));
            let dim = connected.is_some() && !lit;
            let dashed = e.kind == "direct";
            let color = wire_color(lit);
            Some((path, color, lit, dim, dashed))
        })
        .collect();

    let trace_summary = selected_node
        .as_deref()
        .and_then(|sel| summarize_trace(&topology, sel, connected.as_ref()));

    let stage = *mobile_stage.read();
    let traced_peers_count = connected
        .as_ref()
        .map(|s| topology.peers.iter().filter(|p| s.contains(&p.id)).count());
    let traced_grants_count = connected
        .as_ref()
        .map(|s| topology.grants.iter().filter(|g| s.contains(&g.id)).count());
    let traced_targets_count = connected.as_ref().map(|s| {
        topology
            .targets
            .iter()
            .filter(|t| s.contains(&t.id))
            .count()
    });

    rsx! {
        // a click anywhere off the nodes clears the selection
        div { class: "space-y-3 min-h-full", onclick: move |_| on_select.call(None),
            // Toolbar / trace status strip
            div { class: "flex items-center justify-between gap-2 flex-wrap", onclick: move |e| e.stop_propagation(),
                if let Some((label, summary)) = trace_summary {
                    div { class: "flex items-center gap-2 min-w-0 flex-wrap",
                        span { class: "px-pill px-pill-accent",
                            "Tracing"
                        }
                        span { class: "text-xs font-medium text-px-ink truncate", "{label}" }
                        span { class: "text-xs text-px-muted", "· {summary}" }
                    }
                    div { class: "flex items-center gap-1.5 shrink-0",
                        if !inspector_open {
                            button {
                                r#type: "button",
                                class: "min-h-[40px] md:min-h-0 text-xs font-medium px-3 md:px-2.5 py-1.5 md:py-1 rounded-lg md:rounded-md bg-px-crimson text-white hover:brightness-110 transition cursor-pointer",
                                onclick: move |_| on_open_inspector.call(()),
                                "Inspect"
                            }
                        }
                        button {
                            r#type: "button",
                            class: "min-h-[40px] md:min-h-0 text-xs px-3 md:px-2.5 py-1.5 md:py-1 rounded-lg md:rounded-md bg-px-elevated border border-px-border text-px-ink-2 hover:text-px-ink cursor-pointer",
                            onclick: move |_| on_select.call(None),
                            "Clear"
                        }
                    }
                } else {
                    p { class: "text-xs text-px-ink-2",
                        "Tap or click any peer, grant, or target to trace effective access and open the inspector."
                    }
                }
            }

            // Mobile Tap-to-Trace segmented topology (< md)
            div { class: "md:hidden space-y-3", onclick: move |e| e.stop_propagation(),
                div {
                    class: "grid grid-cols-3 gap-1 p-1 rounded-xl bg-px-surface border border-px-border",
                    role: "tablist",
                    "aria-label": "Topology stages",
                    button {
                        r#type: "button",
                        role: "tab",
                        "aria-selected": if stage == MobileStage::Peers { "true" } else { "false" },
                        class: if stage == MobileStage::Peers {
                            "min-h-[44px] rounded-lg bg-px-crimson-soft border border-px-crimson-ring text-xs font-semibold text-px-ink px-2 transition cursor-pointer"
                        } else {
                            "min-h-[44px] rounded-lg border border-transparent text-xs font-medium text-px-ink-2 hover:text-px-ink px-2 transition cursor-pointer"
                        },
                        onclick: move |_| mobile_stage.set(MobileStage::Peers),
                        if let Some(n) = traced_peers_count {
                            "Peers ({n}/{topology.peers.len()})"
                        } else {
                            "Peers ({topology.peers.len()})"
                        }
                    }
                    button {
                        r#type: "button",
                        role: "tab",
                        "aria-selected": if stage == MobileStage::Grants { "true" } else { "false" },
                        class: if stage == MobileStage::Grants {
                            "min-h-[44px] rounded-lg bg-px-crimson-soft border border-px-crimson-ring text-xs font-semibold text-px-ink px-2 transition cursor-pointer"
                        } else {
                            "min-h-[44px] rounded-lg border border-transparent text-xs font-medium text-px-ink-2 hover:text-px-ink px-2 transition cursor-pointer"
                        },
                        onclick: move |_| mobile_stage.set(MobileStage::Grants),
                        if let Some(n) = traced_grants_count {
                            "Grants ({n}/{topology.grants.len()})"
                        } else {
                            "Grants ({topology.grants.len()})"
                        }
                    }
                    button {
                        r#type: "button",
                        role: "tab",
                        "aria-selected": if stage == MobileStage::Targets { "true" } else { "false" },
                        class: if stage == MobileStage::Targets {
                            "min-h-[44px] rounded-lg bg-px-crimson-soft border border-px-crimson-ring text-xs font-semibold text-px-ink px-2 transition cursor-pointer"
                        } else {
                            "min-h-[44px] rounded-lg border border-transparent text-xs font-medium text-px-ink-2 hover:text-px-ink px-2 transition cursor-pointer"
                        },
                        onclick: move |_| mobile_stage.set(MobileStage::Targets),
                        if let Some(n) = traced_targets_count {
                            "Targets ({n}/{topology.targets.len()})"
                        } else {
                            "Targets ({topology.targets.len()})"
                        }
                    }
                }

                match stage {
                    MobileStage::Peers => rsx! {
                        div { class: "space-y-2",
                            for p in &topology.peers {
                                {
                                    let id = p.id.clone();
                                    let is_sel = selected_node.as_deref() == Some(id.as_str());
                                    let is_linked = connected.as_ref().is_some_and(|s| s.contains(&id));
                                    let is_dim = connected.is_some() && !is_linked;
                                    let card_cls = if is_sel {
                                        "border-px-crimson bg-px-crimson-soft"
                                    } else if is_linked {
                                        "border-px-crimson-ring bg-px-surface"
                                    } else {
                                        "border-px-border bg-px-surface hover:bg-px-hover"
                                    };
                                    let opacity = if is_dim { "opacity-45" } else { "opacity-100" };
                                    let badge_cls = if p.transport == "tailscale" {
                                        "bg-px-ts-soft text-px-ts"
                                    } else {
                                        "bg-px-wg-soft text-px-wg"
                                    };
                                    let badge_txt = if p.transport == "tailscale" { "TS" } else { "WG" };
                                    let grant_count = topology.edges.iter().filter(|e| e.from == id).count();
                                    rsx! {
                                        button {
                                            key: "mp-{id}",
                                            r#type: "button",
                                            class: "w-full min-h-[60px] text-left rounded-xl border px-3.5 py-2.5 transition cursor-pointer flex items-center justify-between gap-3 {card_cls} {opacity}",
                                            onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                            div { class: "min-w-0 space-y-0.5",
                                                div { class: "flex items-center gap-2 min-w-0",
                                                    span { class: "text-sm font-semibold text-px-ink truncate", "{p.name}" }
                                                    span { class: "px-pill shrink-0 {badge_cls}", "{badge_txt}" }
                                                    if is_linked && !is_sel {
                                                        span { class: "px-pill px-pill-accent shrink-0", "traced" }
                                                    }
                                                }
                                                div { class: "text-xs tabular-mono text-px-muted truncate",
                                                    "{p.subtitle} · "
                                                    {plural(grant_count, "grant", "grants")}
                                                }
                                            }
                                            span { class: "text-px-muted shrink-0", IconChevronRight {} }
                                        }
                                    }
                                }
                            }
                        }
                    },
                    MobileStage::Grants => rsx! {
                        div { class: "space-y-2",
                            for g in &topology.grants {
                                {
                                    let id = g.id.clone();
                                    let is_sel = selected_node.as_deref() == Some(id.as_str());
                                    let is_linked = connected.as_ref().is_some_and(|s| s.contains(&id));
                                    let is_dim = connected.is_some() && !is_linked;
                                    let card_cls = if is_sel {
                                        "border-px-crimson bg-px-crimson-soft"
                                    } else if is_linked {
                                        "border-px-crimson-ring bg-px-surface"
                                    } else if g.direct {
                                        "border-dashed border-px-amber bg-px-surface hover:bg-px-hover"
                                    } else {
                                        "border-px-border bg-px-surface hover:bg-px-hover"
                                    };
                                    let opacity = if is_dim { "opacity-45" } else { "opacity-100" };
                                    rsx! {
                                        button {
                                            key: "mg-{id}",
                                            r#type: "button",
                                            class: "w-full min-h-[60px] text-left rounded-xl border px-3.5 py-2.5 transition cursor-pointer flex items-center justify-between gap-3 {card_cls} {opacity}",
                                            onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                            div { class: "min-w-0 space-y-0.5",
                                                div { class: "flex items-center gap-1.5 flex-wrap",
                                                    span { class: "text-sm font-semibold text-px-ink truncate", "{g.name}" }
                                                    if g.has_gui {
                                                        span { class: "px-pill px-pill-accent", "GUI" }
                                                    } else if g.everyone {
                                                        span { class: "px-pill bg-px-amber-soft text-px-amber", "everyone" }
                                                    } else if g.direct {
                                                        span { class: "px-pill bg-px-amber-soft text-px-amber", "direct" }
                                                    } else {
                                                        span { class: "px-pill px-pill-neutral", "{g.attached_count} peer(s)" }
                                                    }
                                                    if is_linked && !is_sel {
                                                        span { class: "px-pill px-pill-accent", "traced" }
                                                    }
                                                }
                                                div { class: "text-xs text-px-muted truncate", "{g.subtitle}" }
                                            }
                                            span { class: "text-px-muted shrink-0", IconChevronRight {} }
                                        }
                                    }
                                }
                            }
                        }
                    },
                    MobileStage::Targets => rsx! {
                        div { class: "space-y-2",
                            for t in &topology.targets {
                                {
                                    let id = t.id.clone();
                                    let is_sel = selected_node.as_deref() == Some(id.as_str());
                                    let is_linked = connected.as_ref().is_some_and(|s| s.contains(&id));
                                    let is_dim = connected.is_some() && !is_linked;
                                    let card_cls = if is_sel {
                                        "border-px-crimson bg-px-crimson-soft"
                                    } else if is_linked {
                                        "border-px-crimson-ring bg-px-surface"
                                    } else {
                                        "border-px-border bg-px-surface hover:bg-px-hover"
                                    };
                                    let opacity = if is_dim { "opacity-45" } else { "opacity-100" };
                                    let pill_cls = if t.kind == "gui" {
                                        "bg-px-crimson-soft text-px-crimson border border-px-crimson-ring"
                                    } else {
                                        "bg-px-elevated border border-px-border text-px-ink-2"
                                    };
                                    rsx! {
                                        button {
                                            key: "mt-{id}",
                                            r#type: "button",
                                            class: "w-full min-h-[60px] text-left rounded-xl border px-3.5 py-2.5 transition cursor-pointer flex items-center justify-between gap-3 {card_cls} {opacity}",
                                            onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                            div { class: "min-w-0 space-y-0.5",
                                                div { class: "flex items-center gap-1.5 flex-wrap",
                                                    span { class: "text-sm font-semibold text-px-ink truncate", "{t.name}" }
                                                    span { class: "px-pill {pill_cls}", "{t.kind}" }
                                                    if is_linked && !is_sel {
                                                        span { class: "px-pill px-pill-accent", "traced" }
                                                    }
                                                }
                                                div { class: "text-xs tabular-mono text-px-muted truncate", "{t.subtitle}" }
                                            }
                                            span { class: "text-px-muted shrink-0", IconChevronRight {} }
                                        }
                                    }
                                }
                            }
                        }
                    },
                }
            }

            // Desktop 3-column SVG patchbay (>= md)
            // straight on the page, not in a card of its own: the nodes are the cards
            div { class: "hidden md:block",
                div { class: "min-w-[660px] grid grid-cols-[minmax(0,1fr)_56px_minmax(0,1fr)_56px_minmax(0,1fr)] items-start",
                    // Column headers
                    div { class: "px-label mb-2.5 flex justify-between",
                        span { "Peers" }
                        span { class: "tabular-mono", "{topology.peers.len()}" }
                    }
                    div {}
                    div { class: "px-label mb-2.5 flex justify-between",
                        span { "Grants" }
                        span { class: "tabular-mono", "{topology.grants.len()}" }
                    }
                    div {}
                    div { class: "px-label mb-2.5 flex justify-between",
                        span { "Targets" }
                        span { class: "tabular-mono", "{topology.targets.len()}" }
                    }

                    // Peers column
                    div { class: "space-y-[10px]",
                        for p in &topology.peers {
                            {
                                let id = p.id.clone();
                                let is_sel = selected_node.as_deref() == Some(id.as_str());
                                let is_dim = connected.as_ref().is_some_and(|s| !s.contains(&id));
                                let border = if is_sel {
                                    "border-px-crimson bg-px-hover"
                                } else {
                                    "border-px-border bg-px-elevated hover:border-px-border-strong"
                                };
                                let opacity = if is_dim { "opacity-35" } else { "opacity-100" };
                                let badge_cls = if p.transport == "tailscale" {
                                    "bg-px-ts-soft text-px-ts"
                                } else {
                                    "bg-px-wg-soft text-px-wg"
                                };
                                let badge_txt = if p.transport == "tailscale" { "TS" } else { "WG" };
                                rsx! {
                                    button {
                                        r#type: "button",
                                        key: "{id}",
                                        class: "relative w-full h-[62px] text-left rounded-lg border px-3 py-2 transition cursor-pointer flex flex-col justify-center {border} {opacity}",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                        div { class: "flex items-center justify-between gap-2",
                                            span { class: "flex items-center gap-2 min-w-0",
                                                super::components::DeviceIcon { icon: icons.read().get(&p.name).cloned() }
                                                span { class: "font-semibold text-xs text-px-ink truncate", "{p.name}" }
                                            }
                                            span { class: "px-pill {badge_cls}", "{badge_txt}" }
                                        }
                                        div { class: "text-[10.5px] text-px-muted tabular-mono truncate mt-0.5", "{p.subtitle}" }
                                        span { class: "absolute -right-1 top-1/2 -translate-y-1/2 w-2 h-2 rounded-full bg-px-surface border-2 border-px-border-strong" }
                                    }
                                }
                            }
                        }
                    }

                    // SVG Gutter 1 (Peers -> Grants)
                    svg {
                        class: "w-[56px] overflow-visible",
                        width: "56",
                        height: "{svg_height}",
                        view_box: "0 0 56 {svg_height}",
                        for (i, (d, color, lit, dim, dashed)) in left_wires.iter().enumerate() {
                            path {
                                key: "lw-{i}",
                                d: "{d}",
                                fill: "none",
                                stroke: "{color}",
                                stroke_width: if *lit { "2.5" } else { "1.6" },
                                stroke_dasharray: if *dashed { "4 3" } else { "" },
                                opacity: if *dim { "0.14" } else { "1" },
                            }
                        }
                    }

                    // Grants column
                    div { class: "space-y-[10px]",
                        for g in &topology.grants {
                            {
                                let id = g.id.clone();
                                let is_sel = selected_node.as_deref() == Some(id.as_str());
                                let is_dim = connected.as_ref().is_some_and(|s| !s.contains(&id));
                                let border = if is_sel {
                                    "border-px-crimson bg-px-hover"
                                } else if g.direct {
                                    "border-dashed border-px-amber bg-px-elevated hover:bg-px-hover"
                                } else {
                                    "border-px-border bg-px-elevated hover:border-px-border-strong"
                                };
                                let opacity = if is_dim { "opacity-35" } else { "opacity-100" };
                                rsx! {
                                    button {
                                        r#type: "button",
                                        key: "{id}",
                                        class: "relative w-full h-[62px] text-left rounded-lg border px-3 py-2 transition cursor-pointer flex flex-col justify-center {border} {opacity}",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                        span { class: "absolute -left-1 top-1/2 -translate-y-1/2 w-2 h-2 rounded-full bg-px-surface border-2 border-px-border-strong" }
                                        div { class: "flex items-center justify-between gap-2",
                                            span { class: "font-semibold text-xs text-px-ink truncate", "{g.name}" }
                                            if g.has_gui {
                                                span { class: "px-pill px-pill-accent", "GUI" }
                                            } else if g.everyone {
                                                span { class: "px-pill bg-px-amber-soft text-px-amber", "everyone" }
                                            } else if g.direct {
                                                span { class: "px-pill bg-px-amber-soft text-px-amber", "direct" }
                                            } else {
                                                span { class: "px-pill px-pill-neutral tabular-mono", "{g.attached_count}" }
                                            }
                                        }
                                        div { class: "text-[10.5px] text-px-muted truncate mt-0.5", "{g.subtitle}" }
                                        span { class: "absolute -right-1 top-1/2 -translate-y-1/2 w-2 h-2 rounded-full bg-px-surface border-2 border-px-border-strong" }
                                    }
                                }
                            }
                        }
                    }

                    // SVG Gutter 2 (Grants -> Targets)
                    svg {
                        class: "w-[56px] overflow-visible",
                        width: "56",
                        height: "{svg_height}",
                        view_box: "0 0 56 {svg_height}",
                        for (i, (d, color, lit, dim, dashed)) in right_wires.iter().enumerate() {
                            path {
                                key: "rw-{i}",
                                d: "{d}",
                                fill: "none",
                                stroke: "{color}",
                                stroke_width: if *lit { "2.5" } else { "1.6" },
                                stroke_dasharray: if *dashed { "4 3" } else { "" },
                                opacity: if *dim { "0.14" } else { "1" },
                            }
                        }
                    }

                    // Targets column
                    div { class: "space-y-[10px]",
                        for t in &topology.targets {
                            {
                                let id = t.id.clone();
                                let is_sel = selected_node.as_deref() == Some(id.as_str());
                                let is_dim = connected.as_ref().is_some_and(|s| !s.contains(&id));
                                let border = if is_sel {
                                    "border-px-crimson bg-px-hover"
                                } else {
                                    "border-px-border bg-px-elevated hover:border-px-border-strong"
                                };
                                let opacity = if is_dim { "opacity-35" } else { "opacity-100" };
                                let pill_cls = if t.kind == "gui" {
                                    "bg-px-crimson-soft text-px-crimson border border-px-crimson-ring"
                                } else {
                                    "bg-px-surface border border-px-border text-px-ink-2"
                                };
                                rsx! {
                                    button {
                                        r#type: "button",
                                        key: "{id}",
                                        class: "relative w-full h-[62px] text-left rounded-lg border px-3 py-2 transition cursor-pointer flex flex-col justify-center {border} {opacity}",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                        span { class: "absolute -left-1 top-1/2 -translate-y-1/2 w-2 h-2 rounded-full bg-px-surface border-2 border-px-border-strong" }
                                        div { class: "flex items-center justify-between gap-2",
                                            span { class: "font-semibold text-xs text-px-ink truncate", "{t.name}" }
                                            span { class: "px-pill {pill_cls}", "{t.kind}" }
                                        }
                                        div { class: "text-[10.5px] text-px-muted tabular-mono truncate mt-0.5", "{t.subtitle}" }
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

fn summarize_trace(
    topology: &TopologyDto,
    selected: &str,
    connected: Option<&HashSet<String>>,
) -> Option<(String, String)> {
    let set = connected?;
    if let Some(p) = topology.peers.iter().find(|p| p.id == selected) {
        let grants = topology
            .grants
            .iter()
            .filter(|g| set.contains(&g.id))
            .count();
        let targets = topology
            .targets
            .iter()
            .filter(|t| set.contains(&t.id))
            .count();
        return Some((
            p.name.clone(),
            format!(
                "{} → {}",
                plural(grants, "grant", "grants"),
                plural(targets, "target", "targets")
            ),
        ));
    }
    if let Some(g) = topology.grants.iter().find(|g| g.id == selected) {
        let peers = topology
            .peers
            .iter()
            .filter(|p| set.contains(&p.id))
            .count();
        let targets = topology
            .targets
            .iter()
            .filter(|t| set.contains(&t.id))
            .count();
        return Some((
            g.name.clone(),
            format!(
                "{} → {}",
                plural(peers, "peer", "peers"),
                plural(targets, "target", "targets")
            ),
        ));
    }
    if let Some(t) = topology.targets.iter().find(|t| t.id == selected) {
        let grants = topology
            .grants
            .iter()
            .filter(|g| set.contains(&g.id))
            .count();
        let peers = topology
            .peers
            .iter()
            .filter(|p| set.contains(&p.id))
            .count();
        return Some((
            t.name.clone(),
            format!(
                "{} via {}",
                plural(peers, "peer", "peers"),
                plural(grants, "grant", "grants")
            ),
        ));
    }
    None
}

fn compute_connected(topology: &TopologyDto, selected: Option<&str>) -> Option<HashSet<String>> {
    let id = selected?;
    let mut set = HashSet::new();
    set.insert(id.to_string());
    if id.starts_with("peer:") {
        for e in &topology.edges {
            if e.from == id {
                set.insert(e.to.clone());
                for e2 in &topology.edges {
                    if e2.from == e.to {
                        set.insert(e2.to.clone());
                    }
                }
            }
        }
    } else if id.starts_with("grant:") {
        for e in &topology.edges {
            if e.to == id {
                set.insert(e.from.clone());
            }
            if e.from == id {
                set.insert(e.to.clone());
            }
        }
    } else if id.starts_with("target:") {
        for e in &topology.edges {
            if e.to == id {
                set.insert(e.from.clone());
                for e2 in &topology.edges {
                    if e2.to == e.from {
                        set.insert(e2.from.clone());
                    }
                }
            }
        }
    }
    Some(set)
}

fn wire_color(lit: bool) -> &'static str {
    // one colour for the selected path, grey otherwise; what kind of link it is shows in the line itself
    // (dashed for the routes that skip a grant), not in its colour
    if lit {
        "var(--px-crimson)"
    } else {
        "var(--px-wire-idle)"
    }
}
