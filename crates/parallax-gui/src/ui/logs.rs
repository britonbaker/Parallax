//! Activity Logs view with responsive desktop table and stacked mobile cards.

use dioxus::prelude::*;

use crate::types::LogsResponse;

use super::components::ResponsiveList;
use super::icons::IconRefresh;

#[component]
pub fn LogsPanel(
    logs: Option<LogsResponse>,
    peer_filter: String,
    refreshing: bool,
    on_clear_filter: EventHandler<()>,
    on_refresh: EventHandler<()>,
) -> Element {
    let refresh_label = if refreshing {
        "Refreshing…"
    } else {
        "Refresh"
    };

    rsx! {
        div { class: "space-y-4 max-w-5xl",
            div { class: "flex items-center justify-between gap-2 flex-wrap",
                div { class: "flex items-center gap-2 text-xs text-px-ink-2 flex-wrap",
                    span { "Recent records from logs.db" }
                    if !peer_filter.is_empty() {
                        span { class: "inline-flex items-center gap-1.5 pl-2.5 pr-1 py-0.5 rounded-full bg-px-crimson-soft border border-px-crimson-ring text-px-ink tabular-mono",
                            "peer: {peer_filter}"
                            button {
                                r#type: "button",
                                "aria-label": "Clear peer filter",
                                class: "min-w-[28px] min-h-[28px] rounded-full text-px-crimson hover:bg-px-crimson-soft inline-flex items-center justify-center cursor-pointer",
                                onclick: move |_| on_clear_filter.call(()),
                                "×"
                            }
                        }
                    }
                }
                button {
                    r#type: "button",
                    title: "Reload recent activity logs",
                    "aria-label": "{refresh_label}",
                    class: "min-h-[36px] sm:min-h-0 inline-flex items-center gap-1.5 text-xs font-medium px-2.5 py-1 rounded-md bg-px-elevated border border-px-border text-px-ink hover:bg-px-hover transition cursor-pointer shrink-0",
                    onclick: move |_| on_refresh.call(()),
                    span { class: if refreshing { "animate-spin flex" } else { "flex" },
                        IconRefresh {}
                    }
                    span { "{refresh_label}" }
                }
            }

            match logs {
                None => rsx! {
                    div { class: "text-xs text-px-muted py-6", "Loading activity logs…" }
                },
                Some(res) => {
                    let logs_table = rsx! {
                        table { class: "w-full text-left border-collapse text-xs",
                            thead { class: "bg-px-elevated border-b border-px-border text-[10px] uppercase tracking-wider text-px-muted",
                                tr {
                                    th { class: "py-2 px-3", "Peer" }
                                    th { class: "py-2 px-3", "Kind" }
                                    th { class: "py-2 px-3", "Target" }
                                    th { class: "py-2 px-3", "Detail" }
                                    th { class: "py-2 px-3", "Verdict" }
                                }
                            }
                            tbody { class: "divide-y divide-px-border",
                                for r in &res.records {
                                    tr { key: "log-{r.id}",
                                        td { class: "py-2 px-3 font-medium text-px-ink",
                                            "{r.peer}"
                                            if let Some(dev) = &r.device {
                                                span { class: "text-[10px] text-px-muted ml-1 tabular-mono", "({dev})" }
                                            }
                                        }
                                        td { class: "py-2 px-3 tabular-mono text-px-ink-2", "{r.kind}" }
                                        td { class: "py-2 px-3 tabular-mono text-px-ink", "{r.target}" }
                                        td { class: "py-2 px-3 tabular-mono text-px-muted", "{r.detail}" }
                                        td { class: "py-2 px-3",
                                            span {
                                                class: if r.verdict.contains("denied") || r.verdict.contains("refused") {
                                                    "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson"
                                                } else {
                                                    "text-[10px] px-2 py-0.5 rounded-full bg-px-wg-soft text-px-wg"
                                                },
                                                "{r.verdict}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    };

                    let logs_cards = rsx! {
                        div { class: "divide-y divide-px-border",
                            for r in &res.records {
                                div { key: "log-card-{r.id}", class: "p-3.5 space-y-1 text-xs",
                                    div { class: "flex items-center justify-between gap-2",
                                        div { class: "min-w-0 truncate",
                                            span { class: "font-semibold text-px-ink", "{r.peer}" }
                                            if let Some(dev) = &r.device {
                                                span { class: "text-[10px] text-px-muted ml-1 tabular-mono", "({dev})" }
                                            }
                                        }
                                        span {
                                            class: if r.verdict.contains("denied") || r.verdict.contains("refused") {
                                                "text-[10px] px-2 py-0.5 rounded-full bg-px-crimson-soft text-px-crimson shrink-0"
                                            } else {
                                                "text-[10px] px-2 py-0.5 rounded-full bg-px-wg-soft text-px-wg shrink-0"
                                            },
                                            "{r.verdict}"
                                        }
                                    }
                                    div { class: "flex items-baseline gap-2 text-[11px] tabular-mono",
                                        span { class: "text-px-muted uppercase text-[10px] shrink-0", "{r.kind}" }
                                        span { class: "text-px-ink break-all", "{r.target}" }
                                    }
                                    if !r.detail.is_empty() {
                                        div { class: "text-[11px] tabular-mono text-px-muted break-all", "{r.detail}" }
                                    }
                                }
                            }
                        }
                    };

                    rsx! {
                        if let Some(note) = &res.note {
                            div { class: "p-3 rounded-lg bg-px-surface border border-px-border text-xs text-px-ink-2", "{note}" }
                        }
                        div { class: "bg-px-surface border border-px-border rounded-xl overflow-hidden",
                            ResponsiveList {
                                is_empty: res.records.is_empty(),
                                empty: Some(rsx! {
                                    div { class: "p-6 text-xs text-px-muted text-center",
                                        "No activity records yet. Enable logging on a peer, grant, or globally to see events here."
                                    }
                                }),
                                table: logs_table,
                                cards: logs_cards,
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(feature = "web")]
pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
