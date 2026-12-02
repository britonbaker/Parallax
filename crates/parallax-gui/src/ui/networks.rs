//! Networks & Services view.

use dioxus::prelude::*;

use crate::types::DashboardSnapshot;

#[component]
pub fn NetworksServicesPanel(snap: DashboardSnapshot) -> Element {
    rsx! {
        div { class: "space-y-5 px-page",
            div { class: "px-panel overflow-hidden",
                div { class: "px-4 py-2.5 border-b border-px-border flex items-center justify-between",
                    h2 { class: "px-label-lg", "Networks" }
                    span { class: "text-xs tabular-mono text-px-muted", "{snap.networks.len()}" }
                }
                table { class: "px-table",
                    thead { class: "px-thead",
                        tr {
                            th { class: "px-th", "Name" }
                            th { class: "px-th", "Interface" }
                            th { class: "px-th", "Real Subnet" }
                            th { class: "px-th", "Mapped Prefix" }
                            th { class: "px-th", "Domains" }
                            th { class: "px-th", "Mode" }
                        }
                    }
                    tbody { class: "divide-y divide-px-border",
                        for n in &snap.networks {
                            tr { key: "{n.name}",
                                td { class: "px-td font-semibold text-px-ink", "{n.name}" }
                                td { class: "px-td tabular-mono text-px-ink-2", "{n.interface}" }
                                td { class: "px-td tabular-mono text-px-ink", "{n.subnet}" }
                                td { class: "px-td tabular-mono text-px-wg",
                                    "{n.mapped_to.as_deref().unwrap_or(\"unmapped\")}"
                                }
                                td { class: "px-td tabular-mono text-px-ink-2",
                                    if n.domains.is_empty() { "—" } else { "{n.domains.join(\", \")}" }
                                }
                                td { class: "px-td",
                                    span { class: "px-pill px-pill-neutral ",
                                        if n.masquerade { "masquerade" } else { "routed" }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "px-panel overflow-hidden",
                div { class: "px-4 py-2.5 border-b border-px-border flex items-center justify-between",
                    h2 { class: "px-label-lg", "Services" }
                    span { class: "text-xs tabular-mono text-px-muted", "{snap.services.len()}" }
                }
                table { class: "px-table",
                    thead { class: "px-thead",
                        tr {
                            th { class: "px-th", "Name" }
                            th { class: "px-th", "Host" }
                            th { class: "px-th", "Ports" }
                            th { class: "px-th", "Hostnames / Proxy" }
                        }
                    }
                    tbody { class: "divide-y divide-px-border",
                        for s in &snap.services {
                            tr { key: "{s.name}",
                                td { class: "px-td font-semibold text-px-ink", "{s.name}" }
                                td { class: "px-td tabular-mono text-px-ink-2", "{s.host}" }
                                td { class: "px-td tabular-mono text-px-ink", "{s.ports.join(\", \")}" }
                                td { class: "px-td",
                                    if s.proxied {
                                        div { class: "flex flex-wrap gap-1 items-center",
                                            span { class: "px-pill px-pill-accent ", "HTTPS proxy" }
                                            for h in &s.hostnames {
                                                span { class: "text-xs tabular-mono text-px-ink", "{h}" }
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
            }
        }
    }
}
