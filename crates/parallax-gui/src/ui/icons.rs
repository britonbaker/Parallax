//! SVG logo and icon components for the Parallax Aperture UI.

use dioxus::prelude::*;

#[component]
pub fn BeadMark(size: u32) -> Element {
    // The Parallax mark (assets/brand/mark.svg): Bead high on the right, his two beams
    // swept toward you with an air gap between them, on the dark tile.
    rsx! {
        svg {
            width: "{size}",
            height: "{size}",
            view_box: "0 0 1024 1024",
            defs {
                clipPath { id: "px-mark-clip", rect { width: "1024", height: "1024", rx: "224" } }
            }
            g { clip_path: "url(#px-mark-clip)",
                rect { width: "1024", height: "1024", rx: "224", fill: "#1a1b1e" }
                rect { x: "465", y: "83", width: "492", height: "492", rx: "246", fill: "#D9D9D9" }
                rect { x: "496", y: "226", width: "44", height: "112", rx: "22", fill: "#D9D9D9" }
                rect { x: "667", y: "233", width: "70", height: "118", rx: "35", fill: "#D9D9D9" }
                path { d: "M667 268A35 35 0 0 1 737 268V316L512 1324L-22 1324Z", fill: "#D9D9D9", stroke: "#19191B", stroke_width: "14" }
                path { d: "M737 316L669 624L704 618L739 316Z", fill: "#19191B", stroke: "#19191B", stroke_width: "8" }
                path { d: "M518 338L300 450L312 520Z", fill: "#19191B", stroke: "#19191B", stroke_width: "8" }
                rect { x: "496", y: "226", width: "44", height: "112", rx: "22", fill: "#D9D9D9" }
                path { d: "M-300 491L518 226A22 22 0 0 1 540 248V316A22 22 0 0 1 518 338L-300 758Z", fill: "#D9D9D9", stroke: "#19191B", stroke_width: "14" }
            }
        }
    }
}

/// Bead on his own: the sphere and his two eyes, no tile and no beams. Takes the ink colour,
/// so it follows the theme.
#[component]
pub fn BeadSolo(size: u32) -> Element {
    rsx! {
        svg {
            width: "{size}",
            height: "{size}",
            view_box: "455 73 512 512",
            "aria-hidden": "true",
            class: "text-px-ink",
            circle { cx: "711", cy: "329", r: "246", fill: "currentColor" }
            rect { x: "496", y: "226", width: "44", height: "112", rx: "22", fill: "var(--px-rail)" }
            rect { x: "667", y: "233", width: "70", height: "118", rx: "35", fill: "var(--px-rail)" }
        }
    }
}

/// A Kubai line icon (icons.kubai.design, MIT) that acts out its object when its button is
/// hovered (`trigger="parent"`). Until the element script loads, the span holds its size.
#[component]
pub fn Kubai(name: &'static str, #[props(default)] active: bool) -> Element {
    // the current page's icon is solid; the rest are lines
    let variant = if active { "fill" } else { "outline" };
    let html = format!(
        r#"<kubai-icon name="{name}" icon-style="line" variant="{variant}" stroke-width="1.75" size="18" trigger="parent"></kubai-icon>"#
    );
    rsx! {
        span {
            class: "inline-flex size-[18px] items-center justify-center",
            "aria-hidden": "true",
            dangerous_inner_html: "{html}",
        }
    }
}

#[component]
pub fn IconGrid() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            rect { x: "3", y: "3", width: "7", height: "7", rx: "1.5" }
            rect { x: "14", y: "3", width: "7", height: "7", rx: "1.5" }
            rect { x: "3", y: "14", width: "7", height: "7", rx: "1.5" }
            rect { x: "14", y: "14", width: "7", height: "7", rx: "1.5" }
        }
    }
}

#[component]
pub fn IconTopology() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            circle { cx: "5", cy: "6", r: "2.5" }
            circle { cx: "5", cy: "18", r: "2.5" }
            circle { cx: "19", cy: "12", r: "2.5" }
            path { d: "M7.5 6 C12 6 12 12 16.5 12" }
            path { d: "M7.5 18 C12 18 12 12 16.5 12" }
        }
    }
}

#[component]
pub fn IconDevices() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            rect { x: "3", y: "4", width: "18", height: "12", rx: "2" }
            path { d: "M8 20h8M12 16v4" }
        }
    }
}

#[component]
pub fn IconShield() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            path { d: "M12 3l7 3v5c0 4.5-3 8.2-7 10-4-1.8-7-5.5-7-10V6l7-3z" }
        }
    }
}

#[component]
pub fn IconGlobe() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            circle { cx: "12", cy: "12", r: "9" }
            path { d: "M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" }
        }
    }
}

#[component]
pub fn IconActivity() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            path { d: "M3 12h4l3-7 4 14 3-7h4" }
        }
    }
}

#[component]
pub fn IconTheme() -> Element {
    rsx! {
        svg { width: "15", height: "15", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            circle { cx: "12", cy: "12", r: "4" }
            path { d: "M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" }
        }
    }
}

#[component]
pub fn IconLogout() -> Element {
    rsx! {
        svg { width: "15", height: "15", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            path { d: "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" }
            path { d: "M16 17l5-5-5-5M21 12H9" }
        }
    }
}

#[component]
pub fn IconClose() -> Element {
    rsx! {
        svg { width: "15", height: "15", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2",
            path { d: "M18 6L6 18M6 6l12 12" }
        }
    }
}

#[component]
pub fn IconCopy() -> Element {
    rsx! {
        svg { width: "13", height: "13", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8",
            rect { x: "9", y: "9", width: "13", height: "13", rx: "2" }
            path { d: "M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" }
        }
    }
}

#[component]
pub fn IconCheck() -> Element {
    rsx! {
        svg { width: "13", height: "13", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2.2",
            path { d: "M20 6L9 17l-5-5" }
        }
    }
}

#[component]
pub fn IconAlert() -> Element {
    rsx! {
        svg { width: "15", height: "15", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9",
            path { d: "M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" }
            path { d: "M12 9v4M12 17h.01" }
        }
    }
}

/// "Goes there": an arrow in the sidebar icons' line weight. It nudges right when its button is hovered.
#[component]
pub fn IconArrowRight() -> Element {
    rsx! {
        svg { class: "px-arrow", width: "14", height: "14", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
            path { d: "M5 12h14M13 6l6 6-6 6" }
        }
    }
}
