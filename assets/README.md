# Parallax Brand Assets

Parallax is a Linux VPN gateway in Rust that puts WireGuard and Tailscale (via self-hosted Headscale) behind one access model. It remaps home subnets to avoid address collisions, rewrites DNS to match, and enforces per-peer grants in the gateway firewall.

This folder holds Parallax's logo, icons, and README banner. Creative direction is completely yours: the look, colours, typeface, mood, and how the pieces relate. This brief only sets out what the project needs and the technical constraints.

## Products

Two products need to be told apart:

- **Gateway** — the Linux server (`parallax daemon`), a planned built-in web GUI (Dioxus), Docker images on GHCR, and `.deb` and Arch packages.
- **Desktop client** — a planned GPUI tray app for Linux, macOS, and Windows.

Whether those are two distinct icons or one mark with a colour variation is your call. Phones and TVs use the official Tailscale and WireGuard apps, so no mobile app icons are needed.

### Preferences (not rules)

- No letters or words in the mark.
- Reads at 16 px and works large.
- Avoid anything that looks like a crosshair, scope, or weapon sight.
- Works on dark backgrounds as well as light.

### Tagline (optional)

Use it, adapt it, or leave it out:

- Primary: "Collision-free networking and scoped guest access, without the headache."
- Secondary: "WireGuard + Headscale gateway · Rust · Docker"

## Deliverables

Expected layout is under `assets/` in three folders: `assets/brand/`, `assets/gateway/`, and `assets/client/` (including `assets/client/tray/`). Use lower-case, hyphenated names that state the asset and variant (e.g. `mark-mono.svg`, `banner-dark.svg`, `tray-connected-macos@2x.png`). If a different layout fits the files better, propose it in the PR.

Variant naming: `-dark` means for dark backgrounds or themes, and `-light` means for light backgrounds or themes.

### 1. Mark and logo (`assets/brand/`)

- [ ] `assets/brand/mark-dark.svg` and `assets/brand/mark-light.svg` — full-colour mark alone as master SVGs (use a single `assets/brand/mark.svg` if one file works on both backgrounds).
- [ ] `assets/brand/mark-mono.svg` — single-colour mark (add `mark-mono-dark.svg` and `mark-mono-light.svg` if you prefer fixed colours over `currentColor`).
- [ ] `assets/brand/lockup-dark.svg` and `assets/brand/lockup-light.svg` — mark plus `Parallax` wordmark for dark and light backgrounds.

### 2. README banner (`assets/brand/` and `README.md`)

- [ ] `assets/brand/banner-dark.svg` and `assets/brand/banner-light.svg` — wide banner (roughly 1280×320, exact ratio up to you) for GitHub dark and light themes. SVG is preferred; if the design uses effects GitHub's SVG renderer drops, supply 2x PNGs instead (`banner-dark.png` and `banner-light.png`, e.g. 2560×640).
- [ ] Edit `README.md` to replace the plain `# Parallax` heading at the top with the `<picture>` block below, leaving the rest of `README.md` unchanged:

~~~html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/banner-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/brand/banner-light.svg">
  <img alt="Parallax" src="assets/brand/banner-light.svg">
</picture>
~~~

### 3. GitHub social preview and avatar (`assets/brand/`)

- [ ] `assets/brand/social-preview.png` — 1280×640 PNG, under 1 MB, with important content inside a 40 px safe margin on all sides. The file lives in the repo and the maintainer uploads it in repo settings.
- [ ] `assets/brand/avatar.png` — square PNG, at least 500×500 (1024×1024 recommended), for the GitHub org and GHCR. Keep key shapes clear of the extreme corners in case a platform crops to a circle or rounded square.

### 4. Gateway web GUI favicons and icon (`assets/gateway/`)

- [ ] `assets/gateway/favicon.svg` — scalable SVG favicon.
- [ ] `assets/gateway/favicon.ico` — multi-size ICO containing 16, 32, and 48 px.
- [ ] `assets/gateway/apple-touch-icon.png` — 180×180 PNG with an opaque background and square corners (iOS turns transparency black and applies its own rounding).
- [ ] `assets/gateway/icon-192.png` and `assets/gateway/icon-512.png` — 192×192 and 512×512 PWA icons.
- [ ] `assets/gateway/icon-maskable-512.png` — 512×512 maskable PWA icon with a full-bleed opaque background and key artwork inside the centered 80% safe circle (~410 px diameter).
- [ ] `assets/gateway/gateway.svg` and `assets/gateway/gateway-512.png` — only if the gateway gets its own icon distinct from the main mark, for docs and the web GUI header (add `-dark`/`-light` variants if needed).

### 5. Desktop client app icon (`assets/client/`)

- [ ] **SVG master(s):** `assets/client/app.svg` (plus `assets/client/app-macos.svg` if the macOS plate differs from Linux/Windows).
- [ ] **macOS:** `assets/client/app-macos-1024.png` (1024×1024 master PNG) and `assets/client/app-macos.icns` (16, 32, 64, 128, 256, 512, 1024 px). Follow Apple's macOS icon grid (~824×824 rounded square centered on a transparent 1024×1024 canvas, ~100 px padding) so it matches other Dock icons. Optional: dark and tinted appearances as separate 1024×1024 PNGs (e.g. `app-macos-dark-1024.png`, `app-macos-tinted-1024.png`), since `.icns` only holds one appearance.
- [ ] **Windows:** `assets/client/app-windows.ico` containing 16, 20, 24, 32, 40, 48, 64, and 256 px (PNG-compressed at 256 px).
- [ ] **Linux (`hicolor`):** `assets/client/app-linux.svg` (scalable SVG; omit if identical to `app.svg`), PNGs `assets/client/app-linux-<size>.png` at 16, 22, 24, 32, 48, 64, 128, 256, and 512 px, and `assets/client/app-linux-symbolic.svg` (single-colour symbolic icon on a 16×16 `viewBox`).

### 6. Desktop client tray and menu bar icons (`assets/client/tray/`)

Required states: `connected`, `disconnected`, and `attention` (error or login needed). Optional: `connecting`, if the design allows. How states are shown is your call.

Replace `<state>` below with each state name:

- [ ] **SVG masters:** `assets/client/tray/tray-<state>.svg` (plus `-dark`/`-light` masters where needed).
- [ ] **macOS menu bar:** `assets/client/tray/tray-<state>-macos.png` (18×18 px, 1x) and `tray-<state>-macos@2x.png` (36×36 px, 2x). Export as template images using black (`#000000`) and alpha only so macOS can tint them for light and dark menu bars. Because template images ignore RGB colour, distinguish `attention` by shape in template mode — or provide non-template `-dark` and `-light` PNGs if `attention` uses colour.
- [ ] **Windows notification area:** `assets/client/tray/tray-<state>-windows-dark.ico` and `tray-<state>-windows-light.ico`, each containing 16, 20, 24, 32, 40, and 48 px (100%–300% DPI).
- [ ] **Linux system tray:** `assets/client/tray/tray-<state>-linux-dark.svg` and `tray-<state>-linux-light.svg` (or `tray-<state>-linux-symbolic.svg` on a 16×16 `viewBox`), plus PNGs `tray-<state>-linux-dark-<size>.png` and `tray-<state>-linux-light-<size>.png` at 16, 22, 24, 32, and 48 px.

## Technical rules

- **SVGs:** hand-off clean. Set `viewBox`, convert text to paths, and strip editor metadata. No embedded raster images, external references, or external fonts. Optimise with `svgo` or similar while keeping the file readable.
- **PNGs:** run lossless optimisation (`oxipng` or similar). Keep the whole set lean, a few MB at most.
- **Masters and scripts:** every raster file (PNG, ICO, ICNS) must come from an SVG master in the repo. If you generate them with a script, commit it (e.g. `assets/build.sh`) and list what tools it needs; exporting by hand is fine too.
- **Fonts:** any font used in the wordmark or banner must have an open licence (SIL OFL or similar). Name the font and its licence in this README.
- **Licence:** this repository is dual-licensed `MIT OR Apache-2.0`. By opening the PR you agree to contribute the artwork under those terms. If you want different terms for the logo (for example, a trademark-style note against implying endorsement), raise it in the PR.
- **Public repo:** include nothing about a real deployment (no hostnames, IPs, or domains) and no links to private design files.
- **Scope:** no code changes beyond the `README.md` banner. Wiring the icons into packages, the web GUI, and the desktop client will happen in later PRs.

## Pull request

- Open one PR with the files under `assets/` and the banner edit in `README.md`.
- Commit subject style (from `AGENTS.md`): `area: what changed`, lower case, e.g. `assets: add logo, icons and readme banner`.
- In the same PR, rewrite this `assets/README.md` from a brief into an index of the final assets covering:
  - What each file or folder is for.
  - The colours used (hex values).
  - The wordmark font and its licence.
  - Build script dependencies and usage, if you committed one.
  - A credit line for yourself.
