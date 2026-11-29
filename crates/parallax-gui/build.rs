//! Copies compiled Tailwind CSS and Dioxus WASM assets into `OUT_DIR` so the
//! server binary embeds them with `include_bytes!`.
//!
//! Run `./dev/build-gui-assets.sh` to build `crates/parallax-gui/dist/`. When
//! `PARALLAX_GUI_REQUIRE_BUNDLE=1` is set (CI packages, netns, Docker), missing
//! or empty assets fail the build loudly instead of falling back to empty stubs.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const FILES: [&str; 3] = ["app.css", "parallax_gui_web.js", "parallax_gui_web_bg.wasm"];

fn main() {
    println!("cargo:rerun-if-env-changed=PARALLAX_GUI_DIST");
    println!("cargo:rerun-if-env-changed=PARALLAX_GUI_REQUIRE_BUNDLE");
    println!("cargo:rustc-check-cfg=cfg(parallax_gui_bundle)");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let dist_dir = env::var_os("PARALLAX_GUI_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("dist"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let require = env::var("PARALLAX_GUI_REQUIRE_BUNDLE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    for name in FILES {
        println!("cargo:rerun-if-changed={}", dist_dir.join(name).display());
    }

    let all_present = FILES.iter().all(|name| {
        fs::metadata(dist_dir.join(name))
            .map(|m| m.len() > 0)
            .unwrap_or(false)
    });

    if require && !all_present {
        panic!(
            "PARALLAX_GUI_REQUIRE_BUNDLE=1 is set, but compiled GUI assets are missing from {}; \
             run ./dev/build-gui-assets.sh first",
            dist_dir.display()
        );
    }

    if all_present {
        println!("cargo:rustc-cfg=parallax_gui_bundle");
        for name in FILES {
            copy_asset(&dist_dir.join(name), &out_dir.join(name));
        }
    } else {
        for name in FILES {
            let dest = out_dir.join(name);
            if let Err(e) = fs::write(&dest, []) {
                panic!("writing stub asset {}: {e}", dest.display());
            }
        }
    }
}

fn copy_asset(src: &Path, dst: &Path) {
    if let Err(e) = fs::copy(src, dst) {
        panic!("copying {} to {}: {e}", src.display(), dst.display());
    }
}
