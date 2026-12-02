//! Activity Logs view.

use dioxus::prelude::*;

use crate::types::LogsResponse;

use super::components::{CopyCommand, EmptyState};
use super::figures::FIG_ROUTER;

#[component]
pub fn LogsPanel(
    logs: Option<LogsResponse>,
    peer_filter: String,
    on_clear_filter: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "space-y-4 px-page",
            div { class: "flex items-center justify-between gap-2",
                div { class: "flex items-center gap-2 text-xs text-px-ink-2",
                    if !peer_filter.is_empty() {
                        span { class: "inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-px-crimson-soft border border-px-crimson-ring text-px-ink tabular-mono",
                            "peer: {peer_filter}"
                            button {
                                r#type: "button",
                                class: "px-link",
                                onclick: move |_| on_clear_filter.call(()),
                                "×"
                            }
                        }
                    }
                }
            }

            match logs {
                None => rsx! {
                    div { class: "text-xs text-px-muted py-6", "Loading activity logs…" }
                },
                Some(res) => rsx! {
                    if let Some(note) = &res.note {
                        div { class: "p-3 rounded-lg bg-px-surface border border-px-border text-xs text-px-ink-2", "{note}" }
                    }
                    div { class: "px-panel overflow-hidden",
                        if res.records.is_empty() {
                            EmptyState {
                                title: "No activity yet",
                                detail: "Logging is turned on at the gateway itself. This records every connection, for everyone:",
                                svg: FIG_ROUTER,
                                CopyCommand { cmd: "parallax log level connections" }
                                if !peer_filter.is_empty() {
                                    button {
                                        r#type: "button",
                                        class: "px-empty-btn px-press",
                                        onclick: move |_| on_clear_filter.call(()),
                                        "Show all peers' activity"
                                    }
                                }
                            }
                        } else {
                            table { class: "px-table",
                                thead { class: "px-thead",
                                    tr {
                                        th { class: "px-th", "Peer" }
                                        th { class: "px-th", "Kind" }
                                        th { class: "px-th", "Target" }
                                        th { class: "px-th", "Detail" }
                                        th { class: "px-th", "Verdict" }
                                    }
                                }
                                tbody { class: "divide-y divide-px-border",
                                    for r in &res.records {
                                        tr { key: "log-{r.id}",
                                            td { class: "px-td font-medium text-px-ink",
                                                "{r.peer}"
                                                if let Some(dev) = &r.device {
                                                    span { class: "text-xs text-px-muted ml-1 tabular-mono", "({dev})" }
                                                }
                                            }
                                            td { class: "px-td tabular-mono text-px-ink-2", "{r.kind}" }
                                            td { class: "px-td tabular-mono text-px-ink", "{r.target}" }
                                            td { class: "px-td tabular-mono text-px-muted", "{r.detail}" }
                                            td { class: "px-td",
                                                span {
                                                    class: if r.verdict.contains("denied") || r.verdict.contains("refused") {
                                                        "px-pill px-pill-accent "
                                                    } else {
                                                        "px-pill px-pill-ok"
                                                    },
                                                    "{r.verdict}"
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
