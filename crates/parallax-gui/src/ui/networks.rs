//! Networks & Services view with responsive desktop tables and stacked mobile
//! cards.

use dioxus::prelude::*;

use crate::types::DashboardSnapshot;

use super::components::{EmptyState, ResponsiveList};

#[component]
pub fn NetworksServicesPanel(snap: DashboardSnapshot) -> Element {
    let networks_table = rsx! {
        table { class: "w-full text-left border-collapse text-xs",
            thead { class: "bg-px-elevated border-b border-px-border text-[10px] uppercase tracking-wider text-px-muted",
                tr {
                    th { class: "py-2 px-3.5", "Name" }
                    th { class: "py-2 px-3.5", "Interface" }
                    th { class: "py-2 px-3.5", "Real Subnet" }
                    th { class: "py-2 px-3.5", "Mapped Prefix" }
                    th { class: "py-2 px-3.5", "Domains" }
                    th { class: "py-2 px-3.5", "Mode" }
                }
            }
            tbody { class: "divide-y divide-px-border",
                for n in &snap.networks {
                    tr { key: "{n.name}",
                        td { class: "py-2.5 px-3.5 font-semibold text-px-ink", "{n.name}" }
                        td { class: "py-2.5 px-3.5 tabular-mono text-px-ink-2", "{n.interface}" }
                        td { class: "py-2.5 px-3.5 tabular-mono text-px-ink", "{n.subnet}" }
                        td { class: "py-2.5 px-3.5 tabular-mono text-px-wg",
                            "{n.mapped_to.as_deref().unwrap_or(\"unmapped\")}"
                        }
                        td { class: "py-2.5 px-3.5 tabular-mono text-px-ink-2",
                            if n.domains.is_empty() { "—" } else { "{n.domains.join(\", \")}" }
                        }
                        td { class: "py-2.5 px-3.5",
                            span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2",
                                if n.masquerade { "masquerade" } else { "routed" }
                            }
                        }
                    }
                }
            }
        }
    };

    let networks_cards = rsx! {
        div { class: "divide-y divide-px-border",
            for n in &snap.networks {
                div { key: "net-card-{n.name}", class: "p-3.5 space-y-1.5 text-xs",
                    div { class: "flex items-center justify-between gap-2",
                        div { class: "flex items-center gap-2 min-w-0",
                            span { class: "font-semibold text-px-ink truncate", "{n.name}" }
                            span { class: "text-[11px] tabular-mono text-px-muted shrink-0", "{n.interface}" }
                        }
                        span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2 shrink-0",
                            if n.masquerade { "masquerade" } else { "routed" }
                        }
                    }
                    div { class: "flex flex-wrap items-center gap-1.5 text-[11px] tabular-mono",
                        span { class: "text-px-ink", "{n.subnet}" }
                        span { class: "text-px-muted", "⇄" }
                        span { class: "text-px-wg", "{n.mapped_to.as_deref().unwrap_or(\"unmapped\")}" }
                    }
                    if !n.domains.is_empty() {
                        div { class: "text-[11px] tabular-mono text-px-ink-2 break-all",
                            "{n.domains.join(\", \")}"
                        }
                    }
                }
            }
        }
    };

    let services_table = rsx! {
        table { class: "w-full text-left border-collapse text-xs",
            thead { class: "bg-px-elevated border-b border-px-border text-[10px] uppercase tracking-wider text-px-muted",
                tr {
                    th { class: "py-2 px-3.5", "Name" }
                    th { class: "py-2 px-3.5", "Host" }
                    th { class: "py-2 px-3.5", "Ports" }
                    th { class: "py-2 px-3.5", "Hostnames / Proxy" }
                }
            }
            tbody { class: "divide-y divide-px-border",
                for s in &snap.services {
                    tr { key: "{s.name}",
                        td { class: "py-2.5 px-3.5 font-semibold text-px-ink", "{s.name}" }
                        td { class: "py-2.5 px-3.5 tabular-mono text-px-ink-2", "{s.host}" }
                        td { class: "py-2.5 px-3.5 tabular-mono text-px-ink", "{s.ports.join(\", \")}" }
                        td { class: "py-2.5 px-3.5",
                            if s.proxied {
                                div { class: "flex flex-wrap gap-1 items-center",
                                    span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson", "HTTPS proxy" }
                                    for h in &s.hostnames {
                                        span { class: "text-[11px] tabular-mono text-px-ink", "{h}" }
                                    }
                                }
                            } else {
                                span { class: "text-px-muted", "direct" }
                            }
                        }
                    }
                }
            }
        }
    };

    let services_cards = rsx! {
        div { class: "divide-y divide-px-border",
            for s in &snap.services {
                div { key: "svc-card-{s.name}", class: "p-3.5 space-y-1.5 text-xs",
                    div { class: "flex items-center justify-between gap-2",
                        span { class: "font-semibold text-px-ink truncate", "{s.name}" }
                        if s.proxied {
                            span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson shrink-0", "HTTPS proxy" }
                        } else {
                            span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-muted shrink-0", "direct" }
                        }
                    }
                    div { class: "text-[11px] tabular-mono text-px-ink-2 break-all",
                        "{s.host} · {s.ports.join(\", \")}"
                    }
                    if s.proxied && !s.hostnames.is_empty() {
                        div { class: "flex flex-wrap gap-1 pt-0.5",
                            for h in &s.hostnames {
                                span { class: "text-[11px] tabular-mono px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "{h}" }
                            }
                        }
                    }
                }
            }
        }
    };

    rsx! {
        div { class: "space-y-5 max-w-5xl",
            div { class: "bg-px-surface border border-px-border rounded-xl overflow-hidden",
                div { class: "px-4 py-2.5 border-b border-px-border flex items-center justify-between",
                    h2 { class: "text-xs font-semibold uppercase tracking-wider text-px-muted", "Networks" }
                    span { class: "text-xs tabular-mono text-px-muted", "{snap.networks.len()}" }
                }
                ResponsiveList {
                    is_empty: snap.networks.is_empty(),
                    empty: Some(rsx! {
                        EmptyState {
                            title: "No networks configured".to_string(),
                            detail: "Configure a LAN network to map and route home traffic.".to_string(),
                        }
                    }),
                    table: networks_table,
                    cards: networks_cards,
                }
            }

            div { class: "bg-px-surface border border-px-border rounded-xl overflow-hidden",
                div { class: "px-4 py-2.5 border-b border-px-border flex items-center justify-between",
                    h2 { class: "text-xs font-semibold uppercase tracking-wider text-px-muted", "Services" }
                    span { class: "text-xs tabular-mono text-px-muted", "{snap.services.len()}" }
                }
                ResponsiveList {
                    is_empty: snap.services.is_empty(),
                    empty: Some(rsx! {
                        EmptyState {
                            title: "No services configured".to_string(),
                            detail: "Add direct or HTTPS-proxied services to target specific hosts and ports.".to_string(),
                        }
                    }),
                    table: services_table,
                    cards: services_cards,
                }
            }
        }
    }
}
