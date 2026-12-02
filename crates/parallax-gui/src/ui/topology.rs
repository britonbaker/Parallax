//! Three-column Loopback/PipeWire-style access topology with deterministic
//! pixel-aligned SVG bezier wires between Peers -> Grants -> Targets.

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::types::TopologyDto;

#[component]
pub fn TopologyPanel(
    topology: TopologyDto,
    selected_node: Option<String>,
    on_select: EventHandler<Option<String>>,
) -> Element {
    let icons = use_context::<Signal<crate::types::PeerIcons>>();
    const ROW_H: i32 = 62;
    const ROW_GAP: i32 = 10;
    const STEP: i32 = ROW_H + ROW_GAP;
    const HALF: i32 = ROW_H / 2;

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

    rsx! {
        // Fills the page body (its padding included), so a click anywhere off the nodes clears the selection.
        div {
            class: "-m-5 p-5 min-h-[calc(100%+2.5rem)]",
            onclick: move |_| on_select.call(None),
            // straight on the page, not in a card of its own: the nodes are the cards
            div { class: "overflow-x-auto",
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
                                        class: "px-node {border} {opacity}",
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
                                        div { class: "text-xs text-px-muted tabular-mono truncate mt-0.5", "{p.subtitle}" }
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
                                        class: "px-node {border} {opacity}",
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
                                        div { class: "text-xs text-px-muted truncate mt-0.5", "{g.subtitle}" }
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
                                    "px-pill-accent"
                                } else {
                                    "px-pill-neutral"
                                };
                                rsx! {
                                    button {
                                        r#type: "button",
                                        key: "{id}",
                                        class: "px-node {border} {opacity}",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            on_select.call(Some(id.clone()));
                                        },
                                        span { class: "absolute -left-1 top-1/2 -translate-y-1/2 w-2 h-2 rounded-full bg-px-surface border-2 border-px-border-strong" }
                                        div { class: "flex items-center justify-between gap-2",
                                            span { class: "font-semibold text-xs text-px-ink truncate", "{t.name}" }
                                            span { class: "px-pill {pill_cls}", "{t.kind}" }
                                        }
                                        div { class: "text-xs text-px-muted tabular-mono truncate mt-0.5", "{t.subtitle}" }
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

/// Wires are one colour: the accent on the selected path, grey otherwise. What kind of link it is shows in
/// the line itself (dashed for the routes that skip a grant), not in its colour.
fn wire_color(lit: bool) -> &'static str {
    if lit {
        "var(--px-crimson)"
    } else {
        "var(--px-wire-idle)"
    }
}
