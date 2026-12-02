//! Settings: a large modal over the app (Discord style) with its sections listed down the left.
//! Account and app settings act where the gateway already supports them; gateway settings are
//! shown read-only from the snapshot, since they are changed in the gateway's config.

use dioxus::prelude::*;

use crate::types::{AuthStatus, DashboardSnapshot, SessionRow};
use crate::ui::components::{FloatField, ToggleSwitch};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Section {
    Security,
    Sessions,
    Appearance,
    Logging,
    Backups,
    Headscale,
    Listeners,
    About,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Security => "Admin & security",
            Section::Sessions => "Sessions",
            Section::Appearance => "Appearance",
            Section::Logging => "Logging",
            Section::Backups => "Backups",
            Section::Headscale => "Headscale",
            Section::Listeners => "Listeners",
            Section::About => "About Parallax",
        }
    }
}

const GROUPS: &[(&str, &[Section])] = &[
    ("Account", &[Section::Security, Section::Sessions]),
    ("App", &[Section::Appearance]),
    (
        "Gateway",
        &[
            Section::Logging,
            Section::Backups,
            Section::Headscale,
            Section::Listeners,
        ],
    ),
];

#[component]
pub fn SettingsModal(
    auth: AuthStatus,
    snapshot: Option<DashboardSnapshot>,
    theme_mode: &'static str,
    on_theme: EventHandler<&'static str>,
    on_logout: EventHandler<MouseEvent>,
    on_close: EventHandler<()>,
) -> Element {
    let mut section = use_signal(|| Section::Security);
    let current = *section.read();
    rsx! {
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center p-6 bg-black/55 backdrop-blur-[2px] px-scrim",
            role: "dialog",
            "aria-modal": "true",
            "aria-label": "Settings",
            tabindex: "-1",
            onmounted: move |e| async move {
                let _ = e.set_focus(true).await;
            },
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Escape {
                    on_close.call(());
                }
            },
            onclick: move |_| on_close.call(()),
            div {
                class: "px-settings px-modal",
                onclick: move |e| e.stop_propagation(),
                nav { class: "px-settings-nav",
                    for (group , items) in GROUPS.iter() {
                        div { class: "mb-4",
                            div { class: "px-label px-2.5 pb-1.5", "{group}" }
                            for s in items.iter().copied() {
                                SectionLink { s, current, onclick: move |_| section.set(s) }
                            }
                        }
                    }
                    div { class: "h-px bg-px-border mx-2.5 mt-1 mb-3" }
                    SectionLink { s: Section::About, current, onclick: move |_| section.set(Section::About) }
                    button {
                        r#type: "button",
                        class: "px-settings-link text-px-crimson",
                        onclick: move |e| on_logout.call(e),
                        "Sign out"
                    }
                }
                div { class: "px-settings-body",
                    button {
                        r#type: "button",
                        class: "px-icon-btn absolute top-4 right-4 size-8",
                        "aria-label": "Close settings",
                        onclick: move |_| on_close.call(()),
                        svg { width: "14", height: "14", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.2", stroke_linecap: "round",
                            path { d: "M6 6l12 12M18 6L6 18" }
                        }
                    }
                    div { class: "px-settings-page",
                        h1 { class: "font-display text-xl font-[650] mb-5", "{current.title()}" }
                        {page(current, &auth, snapshot.as_ref(), theme_mode, on_theme, on_logout)}
                    }
                }
            }
        }
    }
}

#[component]
fn SectionLink(s: Section, current: Section, onclick: EventHandler<MouseEvent>) -> Element {
    let on = if s == current {
        " px-settings-link-on"
    } else {
        ""
    };
    rsx! {
        button {
            r#type: "button",
            class: "px-settings-link{on}",
            "aria-current": if s == current { "page" } else { "false" },
            onclick: move |e| onclick.call(e),
            "{s.title()}"
        }
    }
}

fn page(
    s: Section,
    auth: &AuthStatus,
    snap: Option<&DashboardSnapshot>,
    theme_mode: &'static str,
    on_theme: EventHandler<&'static str>,
    on_logout: EventHandler<MouseEvent>,
) -> Element {
    let ov = snap.map(|s| &s.overview);
    let user = auth.username.clone().unwrap_or_else(|| "admin".into());
    match s {
        Section::Security => rsx! {
            // one panel, no label of its own: the page title and each row already say what these are
            Group { label: "",
                ChangePassword {}
                Row { title: "Signed in as {user}", sub: "This browser",
                    button { r#type: "button", class: "px-settings-btn", onclick: move |e| on_logout.call(e), "Sign out" }
                }
            }
        },
        Section::Sessions => rsx! { SessionsList {} },
        Section::Appearance => rsx! {
            Group { label: "Theme",
                Row { title: "Theme", sub: "System follows your device's light or dark setting",
                    div { class: "px-seg", role: "radiogroup", "aria-label": "Theme",
                        for (mode , label) in [("system", "System"), ("dark", "Dark"), ("light", "Light")] {
                            button { r#type: "button", role: "radio",
                                "aria-checked": "{theme_mode == mode}",
                                class: if theme_mode == mode { "px-seg-on" } else { "" },
                                onclick: move |_| on_theme.call(mode), "{label}" }
                        }
                    }
                }
            }
            Group { label: "Motion",
                Row { title: "Reduce motion", sub: "Follows your system's Reduce motion setting",
                    span { class: "px-pill px-pill-neutral", "System" }
                }
            }
        },
        Section::Logging => match ov {
            Some(ov) => rsx! {
                Group { label: "",
                    Row { title: "Global log level", sub: "",
                        span { class: "px-chip-mono", "{ov.log_level}" } }
                    Row { title: "DNS query logging", sub: "",
                        span { class: "px-chip-mono", if ov.log_dns { "enabled" } else { "off" } } }
                }
                ReadOnlyNote {}
            },
            None => rsx! { Loading {} },
        },
        Section::Backups => match ov {
            Some(ov) => rsx! {
                Group { label: "",
                    Row { title: "Schedule", sub: "", span { class: "text-xs text-px-ink", "{ov.backup_summary}" } }
                }
                ReadOnlyNote {}
            },
            None => rsx! { Loading {} },
        },
        Section::Headscale => match (ov, snap) {
            (Some(ov), Some(snap)) => rsx! {
                Group { label: "",
                    Row { title: "Server", sub: "", span { class: "px-chip-mono", "{ov.headscale_url}" } }
                    Row { title: "Status", sub: "",
                        span { class: "text-xs text-px-ink", if ov.headscale_connected { "Connected" } else { "Not connected" } } }
                    Row { title: "Nodes seen", sub: "",
                        span { class: "text-xs text-px-ink", "{crate::ui::components::plural(snap.headscale_nodes.len(), \"node\", \"nodes\")}" } }
                }
                ReadOnlyNote {}
            },
            _ => rsx! { Loading {} },
        },
        Section::Listeners => match ov {
            Some(ov) => rsx! {
                Group { label: "Listening on",
                    for l in ov.listeners.iter() {
                        Row { title: "{l.name}", sub: "{l.address}",
                            span { class: "px-pill px-pill-neutral", "{l.badge}" } }
                    }
                }
                ReadOnlyNote {}
            },
            None => rsx! { Loading {} },
        },
        Section::About => rsx! {
            Group { label: "",
                Row { title: "Gateway GUI", sub: "", span { class: "px-chip-mono", "{auth.listen_label}" } }
                if let Some(ov) = ov {
                    Row { title: "Config revision", sub: "", span { class: "px-chip-mono", "{ov.revision}" } }
                    Row { title: "Firewall", sub: "", span { class: "px-chip-mono", "{ov.firewall_backend}" } }
                }
                Row { title: "Version", sub: "", span { class: "px-chip-mono", "{env!(\"CARGO_PKG_VERSION\")}" } }
            }
        },
    }
}

#[component]
fn Group(label: String, children: Element) -> Element {
    rsx! {
        if !label.is_empty() {
            div { class: "px-label mb-2 ml-0.5", "{label}" }
        }
        div { class: "px-panel px-4 mb-6 divide-y divide-px-border", {children} }
    }
}

#[component]
fn Row(title: String, sub: String, children: Element) -> Element {
    rsx! {
        div { class: "flex items-center justify-between gap-4 py-3.5",
            div { class: "min-w-0",
                div { class: "text-[13px] font-medium text-px-ink truncate", "{title}" }
                if !sub.is_empty() {
                    div { class: "text-xs text-px-ink-2 mt-0.5 truncate", "{sub}" }
                }
            }
            div { class: "shrink-0", {children} }
        }
    }
}

#[component]
fn ReadOnlyNote() -> Element {
    rsx! {
        p { class: "text-xs text-px-muted -mt-3",
            "Set in the gateway's config; shown here read-only."
        }
    }
}

#[component]
fn Loading() -> Element {
    rsx! { p { class: "text-xs text-px-muted", "Loading the gateway's settings…" } }
}

/// The password row; "Change password" opens the form in place. The server checks the current
/// password, so an open session alone can't take the account.
#[component]
fn ChangePassword() -> Element {
    let mut open = use_signal(|| false);
    let mut current = use_signal(String::new);
    let mut new_pw = use_signal(String::new);
    let mut confirm = use_signal(String::new);
    let mut sign_out_others = use_signal(|| true);
    #[allow(unused_mut)]
    let mut busy = use_signal(|| false);
    let mut err = use_signal(|| Option::<String>::None);
    let mut done = use_signal(|| false);

    let submit = move |ev: FormEvent| {
        ev.prevent_default();
        let (cur, pw, cf) = (
            current.read().clone(),
            new_pw.read().clone(),
            confirm.read().clone(),
        );
        if cur.is_empty() {
            err.set(Some("Enter your current password.".into()));
            return;
        }
        if pw.chars().count() < 8 {
            err.set(Some("The new password needs at least 8 characters.".into()));
            return;
        }
        if pw != cf {
            err.set(Some("The new passwords don't match.".into()));
            return;
        }
        #[cfg(feature = "web")]
        {
            let others = *sign_out_others.read();
            spawn(async move {
                busy.set(true);
                err.set(None);
                let body = crate::types::ChangePasswordRequest {
                    current_password: cur,
                    new_password: pw,
                    sign_out_others: others,
                };
                match crate::client::post_json::<_, AuthStatus>("/api/auth/password", &body).await {
                    Ok(_) => {
                        current.set(String::new());
                        new_pw.set(String::new());
                        confirm.set(String::new());
                        open.set(false);
                        done.set(true);
                    }
                    Err(e) => err.set(Some(e.message)),
                }
                busy.set(false);
            });
        }
        #[cfg(not(feature = "web"))]
        {
            let _ = (&busy, &done, &sign_out_others);
        }
    };

    rsx! {
        Row {
            title: "Password",
            sub: if *done.read() { "Changed just now".to_string() } else { "Used to sign in to this gateway".to_string() },
            if !*open.read() {
                button {
                    r#type: "button",
                    class: "px-settings-btn",
                    onclick: move |_| {
                        done.set(false);
                        err.set(None);
                        open.set(true);
                    },
                    "Change password"
                }
            }
        }
        if *open.read() {
            form { class: "py-4 space-y-3", onsubmit: submit,
                FloatField { id: "px-pw-current", label: "Current password", autocomplete: "current-password", mono: false,
                    value: current.read().clone(), on_input: move |v| current.set(v) }
                FloatField { id: "px-pw-new", label: "New password (at least 8 characters)", autocomplete: "new-password", mono: false,
                    value: new_pw.read().clone(), on_input: move |v| new_pw.set(v) }
                FloatField { id: "px-pw-confirm", label: "Confirm new password", autocomplete: "new-password", mono: false,
                    value: confirm.read().clone(), on_input: move |v| confirm.set(v) }
                ToggleSwitch {
                    checked: *sign_out_others.read(),
                    label: "Sign out other browsers",
                    hint: Some("Anywhere else signed in will need the new password".to_string()),
                    onchange: move |v| sign_out_others.set(v),
                }
                if let Some(e) = err.read().as_ref() {
                    p { role: "alert", class: "text-xs text-px-crimson", "{e}" }
                }
                div { class: "flex justify-end gap-2 pt-1",
                    button {
                        r#type: "button",
                        class: "px-settings-btn",
                        onclick: move |_| {
                            open.set(false);
                            err.set(None);
                        },
                        "Cancel"
                    }
                    button {
                        r#type: "submit",
                        disabled: *busy.read(),
                        class: "px-btn px-btn-sm font-semibold cursor-pointer disabled:opacity-50",
                        if *busy.read() { "Changing…" } else { "Change password" }
                    }
                }
            }
        }
    }
}

/// Every browser signed in as the admin. Others can be signed out one by one or all at once;
/// this browser signs out from the sidebar or the Admin & security page.
#[component]
fn SessionsList() -> Element {
    #[allow(unused_mut)]
    let mut rows = use_signal(|| Option::<Vec<SessionRow>>::None);
    #[allow(unused_mut)]
    let mut err = use_signal(|| Option::<String>::None);
    #[allow(unused_mut)]
    let mut reload = use_signal(|| 0u32);
    #[cfg(not(feature = "web"))]
    let _ = reload;

    #[cfg(feature = "web")]
    use_effect(move || {
        let _ = reload.read();
        spawn(async move {
            match crate::client::get_json::<crate::types::SessionsResponse>("/api/auth/sessions")
                .await
            {
                Ok(r) => {
                    rows.set(Some(r.sessions));
                    err.set(None);
                }
                Err(e) => err.set(Some(e.message)),
            }
        });
    });

    let revoke = move |id: String| {
        #[cfg(feature = "web")]
        spawn(async move {
            let body = crate::types::RevokeSessionRequest { id };
            match crate::client::post_json::<_, crate::types::SessionsResponse>(
                "/api/auth/sessions/revoke",
                &body,
            )
            .await
            {
                Ok(r) => rows.set(Some(r.sessions)),
                Err(e) => {
                    err.set(Some(e.message));
                    reload += 1;
                }
            }
        });
        #[cfg(not(feature = "web"))]
        let _ = id;
    };
    let revoke_others = move |_| {
        #[cfg(feature = "web")]
        spawn(async move {
            match crate::client::post_no_body_json::<crate::types::SessionsResponse>(
                "/api/auth/sessions/revoke-others",
            )
            .await
            {
                Ok(r) => rows.set(Some(r.sessions)),
                Err(e) => err.set(Some(e.message)),
            }
        });
    };

    let list = rows.read().clone();
    let others = list
        .as_ref()
        .map_or(0, |l| l.iter().filter(|s| !s.current).count());
    rsx! {
        if let Some(e) = err.read().as_ref() {
            p { role: "alert", class: "text-xs text-px-crimson mb-3", "{e}" }
        }
        match list {
            None => rsx! { p { class: "text-xs text-px-muted", "Loading sessions…" } },
            Some(list) => rsx! {
                Group { label: "Signed in",
                    for s in list {
                        Row {
                            key: "{s.id}",
                            title: "{s.device}",
                            sub: "Signed in {s.signed_in}",
                            if s.current {
                                span { class: "px-pill px-pill-neutral", "This browser" }
                            } else {
                                button {
                                    r#type: "button",
                                    class: "px-settings-btn",
                                    onclick: {
                                        let id = s.id.clone();
                                        move |_| revoke(id.clone())
                                    },
                                    "Sign out"
                                }
                            }
                        }
                    }
                }
                if others > 0 {
                    div { class: "flex justify-end -mt-2",
                        button {
                            r#type: "button",
                            class: "px-settings-btn text-px-crimson",
                            onclick: revoke_others,
                            "Sign out all other browsers"
                        }
                    }
                } else {
                    p { class: "text-xs text-px-muted -mt-3", "No other browsers are signed in." }
                }
            },
        }
    }
}
