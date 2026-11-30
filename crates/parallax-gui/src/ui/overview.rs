//! Overview view: summary metrics, runtime listeners, and logging/backup
//! status. Validation warnings and apply errors surface in the top-bar
//! notification bell.

use dioxus::prelude::*;

use crate::types::DashboardSnapshot;

use super::components::MetricCard;

#[component]
pub fn OverviewPanel(snap: DashboardSnapshot, on_open_logs: EventHandler<()>) -> Element {
    let ov = &snap.overview;
    rsx! {
        div { class: "space-y-5 max-w-5xl",
            // Metrics strip
            div { class: "grid grid-cols-2 lg:grid-cols-4 gap-3",
                MetricCard {
                    label: "Peers",
                    value: ov.peer_count.to_string(),
                    sub: format!("{} WG · {} Tailscale", ov.wg_peer_count, ov.ts_peer_count),
                }
                MetricCard {
                    label: "Grants & Tiers",
                    value: ov.grant_count.to_string(),
                    sub: format!("{} active tier(s)", ov.tier_count),
                }
                MetricCard {
                    label: "Networks & Services",
                    value: format!("{} / {}", ov.network_count, ov.service_count),
                    sub: ov.public_ip.clone().map(|ip| format!("Public IP {ip}")).unwrap_or_else(|| "Public IP n/a".into()),
                }
                MetricCard {
                    label: "Headscale",
                    value: if ov.headscale_connected { "Connected".to_string() } else { "Idle / Waiting".to_string() },
                    sub: format!("{} node(s) seen", snap.headscale_nodes.len()),
                }
            }

            div { class: "grid grid-cols-1 lg:grid-cols-2 gap-4",
                // Listeners table
                div { class: "bg-px-surface border border-px-border rounded-xl p-4",
                    div { class: "flex items-center justify-between mb-3",
                        h2 { class: "text-xs font-semibold uppercase tracking-wider text-px-muted", "Runtime Listeners" }
                        span { class: "text-[10px] tabular-mono px-2 py-0.5 rounded-full bg-px-wg-soft text-px-wg", "{ov.firewall_backend}" }
                    }
                    div { class: "divide-y divide-px-border",
                        for l in &ov.listeners {
                            div { class: "py-2.5 flex flex-wrap items-center justify-between text-xs gap-x-3 gap-y-1",
                                span { class: "tabular-mono text-px-ink-2", "{l.name}" }
                                div { class: "flex items-center gap-2 min-w-0",
                                    span { class: "tabular-mono text-px-ink break-all", "{l.address}" }
                                    span { class: "text-[10px] px-2 py-0.5 rounded-full bg-px-elevated border border-px-border text-px-ink-2 shrink-0", "{l.badge}" }
                                }
                            }
                        }
                    }
                }

                // Logging & Backups card
                div { class: "bg-px-surface border border-px-border rounded-xl p-4 flex flex-col justify-between gap-3",
                    div { class: "space-y-3",
                        h2 { class: "text-xs font-semibold uppercase tracking-wider text-px-muted", "Logging & Backups" }
                        div { class: "divide-y divide-px-border text-xs",
                            div { class: "py-2 flex items-center justify-between gap-3",
                                span { class: "text-px-ink-2 shrink-0", "Global log level" }
                                span { class: "tabular-mono text-px-ink text-right", "{ov.log_level}" }
                            }
                            div { class: "py-2 flex items-center justify-between gap-3",
                                span { class: "text-px-ink-2 shrink-0", "DNS query logging" }
                                span { class: "tabular-mono text-px-ink text-right", if ov.log_dns { "enabled" } else { "off" } }
                            }
                            div { class: "py-2 flex items-center justify-between gap-3",
                                span { class: "text-px-ink-2 shrink-0", "Headscale URL" }
                                span { class: "tabular-mono text-px-ink truncate max-w-[180px] sm:max-w-[220px] text-right", "{ov.headscale_url}" }
                            }
                            div { class: "py-2 flex items-center justify-between gap-3",
                                span { class: "text-px-ink-2 shrink-0", "Backups" }
                                span { class: "text-px-ink text-right", "{ov.backup_summary}" }
                            }
                        }
                    }
                    button {
                        r#type: "button",
                        class: "w-full min-h-[44px] md:min-h-0 py-2.5 md:py-1.5 px-3 rounded-lg bg-px-elevated border border-px-border text-xs font-medium text-px-ink hover:bg-px-hover transition cursor-pointer",
                        onclick: move |_| on_open_logs.call(()),
                        "Open Activity Logs →"
                    }
                }
            }
        }
    }
}
