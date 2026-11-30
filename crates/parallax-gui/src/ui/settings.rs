//! Settings view: Appearance (Dark / Light theme switcher and
//! desktop sidebar preference) plus read-only gateway summary. Full server
//! config editing, admin password rotation, and raw TOML import/export land in
//! the dedicated Settings PR.

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::types::DashboardSnapshot;

use super::components::{Badge, BadgeTone, ToggleSwitch};
use super::icons::IconTheme;

/// Viewport width breakpoint at which the desktop sidebar automatically expands,
/// following desktop-oriented breakpoints (`md` 960px, `lg` 1280px, `xl` 1920px,
/// `xxl` 2560px, as in MudBlazor / Vuetify).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarBreakpoint {
    /// Medium screens and up (`>= 960px`).
    Md,
    /// Large screens and up (`>= 1280px`).
    Lg,
    /// Extra-large screens and up (`>= 1920px`, default).
    #[default]
    Xl,
    /// Ultra-wide / 1440p+ screens and up (`>= 2560px`).
    Xxl,
}

impl SidebarBreakpoint {
    pub const ALL: [Self; 4] = [Self::Md, Self::Lg, Self::Xl, Self::Xxl];

    pub const fn min_width_px(self) -> u32 {
        match self {
            Self::Md => 960,
            Self::Lg => 1280,
            Self::Xl => 1920,
            Self::Xxl => 2560,
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Md => "MD",
            Self::Lg => "LG",
            Self::Xl => "XL",
            Self::Xxl => "XXL",
        }
    }

    pub const fn width_label(self) -> &'static str {
        match self {
            Self::Md => "960px+",
            Self::Lg => "1280px+",
            Self::Xl => "1920px+",
            Self::Xxl => "2560px+",
        }
    }
}

/// Persisted browser setting controlling automatic desktop sidebar expansion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SidebarAutoExpandConfig {
    pub enabled: bool,
    pub breakpoint: SidebarBreakpoint,
}

impl Default for SidebarAutoExpandConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            breakpoint: SidebarBreakpoint::Xl,
        }
    }
}

#[component]
pub fn SettingsPanel(
    snap: DashboardSnapshot,
    listen_label: String,
    light_mode: bool,
    sidebar_expanded: bool,
    sidebar_auto_expand: SidebarAutoExpandConfig,
    on_set_light_mode: EventHandler<bool>,
    on_set_sidebar_expanded: EventHandler<bool>,
    on_set_sidebar_auto_expand: EventHandler<SidebarAutoExpandConfig>,
) -> Element {
    let dark_card = if !light_mode {
        "border-px-crimson bg-px-crimson-soft"
    } else {
        "border-px-border bg-px-canvas hover:border-px-border-strong"
    };
    let light_card = if light_mode {
        "border-px-crimson bg-px-crimson-soft"
    } else {
        "border-px-border bg-px-canvas hover:border-px-border-strong"
    };

    rsx! {
        div { class: "space-y-5 max-w-3xl",
            // Appearance card
            section { class: "bg-px-surface border border-px-border rounded-xl p-4 sm:p-5 space-y-4",
                div { class: "flex items-center justify-between gap-2",
                    div {
                        h2 { class: "text-sm font-semibold text-px-ink flex items-center gap-2",
                            span { class: "text-px-ink-2", IconTheme {} }
                            "Appearance"
                        }
                        p { class: "text-xs text-px-muted mt-0.5",
                            "Saved in this browser and applied before first paint."
                        }
                    }
                    Badge {
                        label: if light_mode { "Light".to_string() } else { "Dark".to_string() },
                        tone: BadgeTone::Neutral,
                    }
                }

                div { class: "grid grid-cols-1 sm:grid-cols-2 gap-3",
                    button {
                        r#type: "button",
                        "aria-pressed": if !light_mode { "true" } else { "false" },
                        class: "min-h-[84px] text-left rounded-xl border p-3.5 transition cursor-pointer flex items-start gap-3 {dark_card}",
                        onclick: move |_| on_set_light_mode.call(false),
                        div { class: "w-11 h-11 rounded-lg border border-[#26272b] bg-[#0b0c0e] shrink-0 p-1.5 flex flex-col justify-between",
                            div { class: "flex items-center gap-1",
                                span { class: "w-1.5 h-1.5 rounded-full bg-[#ff3b26]" }
                                span { class: "h-1 flex-1 rounded bg-[#26272b]" }
                            }
                            div { class: "space-y-1",
                                span { class: "block h-1.5 w-3/4 rounded bg-[#1c1d1f]" }
                                span { class: "block h-1.5 w-1/2 rounded bg-[#26272b]" }
                            }
                        }
                        div { class: "min-w-0",
                            div { class: "text-xs font-semibold text-px-ink", "Dark" }
                            div { class: "text-[11px] text-px-muted mt-0.5", "Near-black plate palette with Laser red accents." }
                        }
                    }

                    button {
                        r#type: "button",
                        "aria-pressed": if light_mode { "true" } else { "false" },
                        class: "min-h-[84px] text-left rounded-xl border p-3.5 transition cursor-pointer flex items-start gap-3 {light_card}",
                        onclick: move |_| on_set_light_mode.call(true),
                        div { class: "w-11 h-11 rounded-lg border border-[#d9dce2] bg-[#f4f5f7] shrink-0 p-1.5 flex flex-col justify-between",
                            div { class: "flex items-center gap-1",
                                span { class: "w-1.5 h-1.5 rounded-full bg-[#e02815]" }
                                span { class: "h-1 flex-1 rounded bg-[#d9dce2]" }
                            }
                            div { class: "space-y-1",
                                span { class: "block h-1.5 w-3/4 rounded bg-[#ffffff]" }
                                span { class: "block h-1.5 w-1/2 rounded bg-[#d9dce2]" }
                            }
                        }
                        div { class: "min-w-0",
                            div { class: "text-xs font-semibold text-px-ink", "Light" }
                            div { class: "text-[11px] text-px-muted mt-0.5", "High-contrast light surfaces for bright rooms." }
                        }
                    }
                }

                div { class: "pt-3 border-t border-px-border hidden md:block space-y-3.5",
                    ToggleSwitch {
                        checked: sidebar_auto_expand.enabled,
                        label: "Auto-expand sidebar on wide screens".to_string(),
                        hint: Some(
                            "Automatically expands at the selected screen width and collapses below it. When disabled, remembers your last sidebar state."
                                .to_string(),
                        ),
                        onchange: move |enabled| {
                            on_set_sidebar_auto_expand.call(SidebarAutoExpandConfig {
                                enabled,
                                breakpoint: sidebar_auto_expand.breakpoint,
                            });
                        },
                    }

                    div { class: if sidebar_auto_expand.enabled { "space-y-1.5" } else { "space-y-1.5 opacity-50" },
                        div { class: "flex items-center justify-between gap-2",
                            span { class: "text-xs font-medium text-px-ink", "Auto-expand breakpoint" }
                            span { class: "text-[11px] tabular-mono text-px-muted",
                                "{sidebar_auto_expand.breakpoint.short_label()} ({sidebar_auto_expand.breakpoint.width_label()})"
                            }
                        }
                        div { class: "grid grid-cols-4 gap-1.5",
                            for bp in SidebarBreakpoint::ALL {
                                {
                                    let active = sidebar_auto_expand.breakpoint == bp;
                                    let btn_cls = if active && sidebar_auto_expand.enabled {
                                        "bg-px-crimson-soft border-px-crimson-ring text-px-ink"
                                    } else if active {
                                        "bg-px-elevated border-px-border-strong text-px-ink-2"
                                    } else {
                                        "bg-px-canvas border-px-border text-px-ink-2 hover:bg-px-hover hover:text-px-ink"
                                    };
                                    rsx! {
                                        button {
                                            key: "bp-{bp.short_label()}",
                                            r#type: "button",
                                            disabled: !sidebar_auto_expand.enabled,
                                            "aria-pressed": if active { "true" } else { "false" },
                                            class: "px-2.5 py-2 rounded-lg border text-center transition cursor-pointer disabled:cursor-not-allowed {btn_cls}",
                                            onclick: move |_| {
                                                on_set_sidebar_auto_expand.call(SidebarAutoExpandConfig {
                                                    enabled: true,
                                                    breakpoint: bp,
                                                });
                                            },
                                            div { class: "text-xs font-semibold", "{bp.short_label()}" }
                                            div { class: "text-[10px] tabular-mono text-px-muted", "{bp.width_label()}" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "pt-2.5 border-t border-px-border/70",
                        ToggleSwitch {
                            checked: sidebar_expanded,
                            label: "Expanded desktop sidebar".to_string(),
                            hint: Some(if sidebar_auto_expand.enabled {
                                "Toggle immediately for this session; resizing across the breakpoint will auto-adjust.".to_string()
                            } else {
                                "Remembered across sessions while auto-expand is off.".to_string()
                            }),
                            onchange: move |v| on_set_sidebar_expanded.call(v),
                        }
                    }
                }
            }

            // Workspace shortcuts reference
            section { class: "bg-px-surface border border-px-border rounded-xl p-4 sm:p-5 space-y-3 hidden md:block",
                div {
                    h2 { class: "text-sm font-semibold text-px-ink", "Workspace Tabs & Splits" }
                    p { class: "text-xs text-px-muted mt-0.5",
                        "Open any view multiple times with independent filters and nest splits freely."
                    }
                }
                div { class: "divide-y divide-px-border text-xs",
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "Open view in a new tab (duplicates allowed)" }
                        span { class: "tabular-mono text-[11px] px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "Middle-click menu item" }
                    }
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "Open view in a new split right" }
                        span { class: "tabular-mono text-[11px] px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "Alt / Ctrl / Cmd + Click" }
                    }
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "Open view in a new split down" }
                        span { class: "tabular-mono text-[11px] px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "Shift + Alt / Ctrl + Click" }
                    }
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "Drop into any edge or pane" }
                        span { class: "tabular-mono text-[11px] px-2 py-0.5 rounded bg-px-elevated border border-px-border text-px-ink", "Drag menu item or tab" }
                    }
                }
            }

            // Gateway runtime summary
            section { class: "bg-px-surface border border-px-border rounded-xl p-4 sm:p-5 space-y-3",
                div { class: "flex items-center justify-between gap-2",
                    h2 { class: "text-sm font-semibold text-px-ink", "Gateway Summary" }
                    Badge { label: format!("rev {}", snap.overview.revision), tone: BadgeTone::Neutral }
                }
                div { class: "divide-y divide-px-border text-xs",
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "GUI listener" }
                        span { class: "tabular-mono text-px-ink", "{listen_label}" }
                    }
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "Firewall backend" }
                        span { class: "tabular-mono text-px-ink", "{snap.overview.firewall_backend}" }
                    }
                    div { class: "py-2 flex items-center justify-between gap-3",
                        span { class: "text-px-ink-2", "Backups" }
                        span { class: "text-px-ink", "{snap.overview.backup_summary}" }
                    }
                }
                p { class: "text-[11px] text-px-muted",
                    "Server settings, admin password rotation, and raw TOML import/export will appear here in the Settings milestone."
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_auto_expand_defaults_to_xl_and_round_trips() {
        let cfg = SidebarAutoExpandConfig::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.breakpoint, SidebarBreakpoint::Xl);
        assert_eq!(cfg.breakpoint.min_width_px(), 1920);

        for bp in SidebarBreakpoint::ALL {
            let sample = SidebarAutoExpandConfig {
                enabled: bp != SidebarBreakpoint::Md,
                breakpoint: bp,
            };
            let json = serde_json::to_string(&sample).expect("serialize");
            let parsed: SidebarAutoExpandConfig = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(parsed, sample);
        }
    }
}
