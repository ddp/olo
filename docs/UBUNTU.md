# Ubuntu port by Gemini Neon 4

This is the **Gemini Neon 4 port of Olo to Ubuntu**.

These notes describe what the port carries, what is still Fedora's,
and how far it is verified.

## Status

- Ported for: Ubuntu 26.04.1 LTS, `x86_64` (glibc 2.43).
- `tools/setup.sh` sets an Ubuntu machine up as it sets a Fedora one:
  installs `tools/needs-ubuntu.txt` through apt, fetches Git LFS's
  files, takes the pinned Rust (`rust-toolchain.toml`) through rustup,
  then builds and installs through `tools/install-session.sh` —
  binaries into `~/.local/bin`, the session entry into
  `/usr/share/wayland-sessions` (GDM reads it), the udev rules into
  `/etc/udev/rules.d`.
- Verification (2026-12-10, both machines, Ubuntu 26.04.1 LTS,
  kernel 7.0.0-48-generic):
  - `tools/setup.sh` ran end to end on each: every check green, the
    workspace built (2,142 crates on Inferno; 0 errors on either), 78
    programs installed, the session entry and the udev rules in place.
  - The session runs: a headless one (`tools/dev/tsession` with
    `TSESSION_PROFILE=release`) starts app_server and Deskbar, and the
    desktop draws — Deskbar with its clock and tray, the desktop's
    icons, a wallpaper, the text — on both machines.
  - Both were rebooted after the port (their pending updates); the
    programs, the session entry and the rules survived, and Tempest's
    session was started and screenshotted again after the reboot.

## What was already distro-neutral

- The session and its install (`tools/install-session.sh`): GDM's
  session menu, the udev rules, in-place upgrades — no package manager
  in any of it.
- The build itself: the pinned Rust nightly through rustup, mold as the
  linker (Ubuntu's apt carries it), the vendored sources in the tree.
- Rex's host provisioning (`olo_rex_client::provision`): apt and dnf by
  design (Ben, 2026-11-25: "we should support both ubuntu and fedora").

## What is still Fedora's

- **The updates app** (`apps/updates`, `olo_system::dnf`): DNF5's own
  daemon over D-Bus (`org.rpm.dnf.v0`), and the upgrade to the next
  Fedora release. On Ubuntu there is no dnf5daemon, so the app says the
  package service isn't there and stays out of the way. An apt
  equivalent would go through PackageKit (`olo_system::packages`,
  distro-neutral D-Bus already); not done.
- **`olo_system::packages::bootstrap`**: where PackageKit and dnf5daemon
  are both missing it shells out to dnf to put them there. On Ubuntu it
  would shell out to apt. Ubuntu desktops carry PackageKit, so this is
  rare ground.
- **The kernel modules** (`kernel/`: bbr3, ec-storm, gpu-memory,
  gpu-pages, nvidia): built for the running kernel by Olo Doctor's
  services. None is needed for Olo to run; the Ubuntu kernels have not
  been tried.
- **The Installer** (`olo-installer-x86_64`, the release binary): a
  Fedora flow (PackageKit and dnf, the RPM Fusion option). On Ubuntu,
  build from source with `tools/setup.sh`. (The release's programs link
  glibc 2.43, the version Ubuntu 26.04 carries, so they may run as
  they are; nothing here verifies that.)

## Installing on an Ubuntu machine

```text
git clone --branch ubuntu-port https://github.com/ddp/olo
cd olo
tools/setup.sh
```

As yourself, with sudo where it asks (apt's packages, then the session
entry and the udev rules). Then log out and choose **Olo Desktop** at
GDM's session menu.

## The two machines this was ported for

- **Tempest** — Ubuntu 26.04.1, AMD RX 9070 with the Granite Ridge
  iGPU beside it: Mesa's amdgpu and radv drivers, no proprietary piece.
- **Inferno** — Ubuntu 26.04.1, NVIDIA RTX 5080 with the Granite Ridge
  iGPU beside it: NVIDIA's driver needs kernel mode setting for a
  Wayland session (`nvidia-drm.modeset=1` on the kernel command line);
  `tools/setup.sh` checks and says so when it isn't.
