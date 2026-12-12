//! Every GPU the computer has, and how busy each is (Activity Monitor's
//! GPU section and Deskbar's GPU widgets): Apple's AGX
//! (Asahi's `agx_stats`), AMD's (`gpu_busy_percent`, VRAM), Intel's xe
//! (each GT's idle residency, its clock) and NVIDIA's (NVML, its own
//! library, in process: busy, memory, power and its limit, temperature,
//! clock, fan, performance state, what slows it). A GPU asleep
//! (runtime-suspended, as a hybrid laptop's NVIDIA one is while nothing
//! uses it) is shown asleep and never asked, which would wake it; one
//! its driver never powers down ([`kept_awake`], a desktop's card) is
//! asked at every look.

use std::path::{Path, PathBuf};

/// What kind of GPU, and what it is read through.
#[derive(Debug, Clone)]
pub enum Kind {
    Agx,
    Amd,
    /// Its GTs' idle residency files (render, then media).
    Xe {
        gts: Vec<PathBuf>,
    },
    /// Its PCI address as NVML names it ("00000000:01:00.0").
    Nvidia {
        bus: String,
    },
}

/// A GPU found, and the sources its samples go to: `prefix` is "gpu" for
/// the first (as before there were more), "gpu1", "gpu2" after.
#[derive(Debug, Clone)]
pub struct Probe {
    pub device: PathBuf,
    pub kind: Kind,
    pub prefix: String,
    pub name: String,
    pub driver: String,
}

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// The GPUs, with the preferred renderer first.
pub fn find() -> Vec<Probe> {
    find_in(Path::new("/sys"))
}

fn find_in(sys: &Path) -> Vec<Probe> {
    let inventory = olo_boot_gpu::Inventory::read(sys);
    let mut found: Vec<(bool, Probe)> = Vec::new();
    for card in inventory.cards {
        let device = card.device;
        if found.iter().any(|(_, p)| p.device == device) {
            continue;
        }
        let driver = std::fs::read_link(device.join("driver")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        let kind = if device.join("agx_stats").exists() {
            Kind::Agx
        } else if device.join("gpu_busy_percent").exists() {
            Kind::Amd
        } else if driver == "xe" {
            let mut gts: Vec<PathBuf> = std::fs::read_dir(device.join("tile0")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("gtidle/idle_residency_ms").exists()).collect();
            gts.sort();
            Kind::Xe { gts }
        } else if driver == "nvidia" {
            let bus = device.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Kind::Nvidia { bus: format!("0000{bus}") }
        } else {
            continue;
        };
        let preferred = inventory.choice.as_ref().is_some_and(|c| c.gpu.device == device);
        let name = name_of(&device, &kind, &driver);
        found.push((preferred, Probe { device, kind, prefix: String::new(), name, driver }));
    }
    found.sort_by_key(|(preferred, _)| !*preferred);
    found
        .into_iter()
        .enumerate()
        .map(|(i, (_, mut p))| {
            p.prefix = if i == 0 { "gpu".into() } else { format!("gpu{i}") };
            p
        })
        .collect()
}

/// What to call a GPU: its maker and the name its driver or the PCI
/// database gives, else the driver's name.
fn name_of(device: &Path, kind: &Kind, driver: &str) -> String {
    let compatible = read(device.join("uevent")).lines().find_map(|l| l.strip_prefix("OF_COMPATIBLE_0=").map(str::to_owned)).unwrap_or_default();
    // (Never NVIDIA's library here: asking a GPU asleep wakes it.)
    let maker = match kind {
        Kind::Nvidia { .. } => "NVIDIA",
        Kind::Xe { .. } => "Intel",
        Kind::Amd => "AMD",
        Kind::Agx => "Apple",
    };
    match kind {
        Kind::Agx if !compatible.is_empty() => compatible,
        Kind::Agx => driver.to_owned(),
        _ => {
            let id = |f: &str| u16::from_str_radix(read(device.join(f)).trim().trim_start_matches("0x"), 16).unwrap_or(0);
            crate::gpus::pci_name(id("vendor"), id("device")).map_or_else(|| format!("{maker} GPU"), |model| if model.starts_with(maker) { model } else { format!("{maker} {model}") })
        }
    }
}

/// NVIDIA's library, the process's one (`gpu_tuning`'s: started again
/// at each ask until it starts once; None without NVIDIA's driver).
pub fn nvml() -> Option<&'static nvml_wrapper::Nvml> {
    crate::gpu_tuning::nvml().ok()
}

/// Whether the GPU is asleep (runtime-suspended): asking it would wake it.
pub fn asleep(device: &Path) -> bool {
    read(device.join("power/runtime_status")).trim() == "suspended"
}

/// Whether the GPU's power management failed (the kernel's
/// `runtime_status` "error": a suspend or a resume its driver couldn't
/// finish). Its driver answers nothing then, until the computer
/// restarts, and **it isn't asked**: each question of NVIDIA's library
/// is refused in the kernel with a line in its log, a library started
/// then opens the card's device and holds it, and neither brings
/// anything back. With twelve Deskbars holding a dead card open, the
/// kernel's log took 168 lines a minute of refused calls
/// (2026-11-20). Olo Doctor says the card's state (`gpu_stuck`).
pub fn failed(device: &Path) -> bool {
    read(device.join("power/runtime_status")).trim() == "error"
}

/// Whether the GPU can be asked now without harm: awake and well
/// (`runtime_status` exactly "active": not asleep, not failed, not on
/// its way either way, and not unknown, its status unreadable), and no
/// module of NVIDIA's on its way out (`unloading`). What every question
/// of NVIDIA's library is asked behind.
pub fn askable(device: &Path) -> bool {
    read(device.join("power/runtime_status")).trim() == "active" && !unloading(Path::new("/sys"))
}

/// Whether NVIDIA's driver never powers this card down while it's idle,
/// by its own word ("Runtime D3 status" in its /proc file, read without
/// asking the card: `gpu_tuning::runtime_d3_said`; "Disabled by default"
/// on a desktop's card, "Not supported"): awake for as long as the
/// computer runs, so asking it costs it no sleep, and it is asked at
/// every look, its users too. A driver that says "Enabled", or nothing,
/// leaves the card one that may sleep. Read once a card: the driver
/// takes the setting as its module loads.
pub fn kept_awake(device: &Path) -> bool {
    static SAID: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<PathBuf, bool>>> = std::sync::LazyLock::new(Default::default);
    *SAID.lock().unwrap_or_else(|e| e.into_inner()).entry(device.to_owned()).or_insert_with(|| kept_awake_in(Path::new("/proc"), device))
}

fn kept_awake_in(proc: &Path, device: &Path) -> bool {
    let Some(pci) = device.file_name() else { return false };
    crate::gpu_tuning::runtime_d3_said(&read(proc.join("driver/nvidia/gpus").join(pci).join("power"))).is_some_and(|said| !said.starts_with("Enabled"))
}

/// Whether a kernel module of NVIDIA's is being unloaded, under `sys`
/// (a `/sys`; its `initstate` "going"): its driver is going away, or
/// stuck going (Olo Doctor's `gpu_stuck`), and isn't asked anything.
pub fn unloading(sys: &Path) -> bool {
    ["nvidia_drm", "nvidia_modeset", "nvidia_uvm", "nvidia_peermem", "nvidia"].iter().any(|m| read(sys.join("module").join(m).join("initstate")).trim() == "going")
}

/// How busy a GPU is, of how busy each of its engines is (%): as busy as
/// its busiest (they are separate hardware: a card encoding video with
/// its 3D engine idle is busy, and two at 60% aren't 120%). NaN where
/// none of them says.
pub fn busiest(engines: &[f64]) -> f64 {
    engines.iter().copied().filter(|v| v.is_finite()).fold(f64::NAN, f64::max)
}

/// An NVIDIA GPU's figures now: how busy its graphics and compute engine
/// is (%), and its video encoder and decoder, which its library counts
/// apart (a screen recording or a call encoding on the card read as an
/// idle GPU while only the first was asked: Ben, 2026-11-10); memory
/// used and in all, watts, °C, MHz. None if it's asleep or its library
/// can't say.
#[derive(Clone, Copy)]
pub struct NvidiaNow {
    pub busy: f64,
    pub encode: f64,
    pub decode: f64,
    pub memory_used: u64,
    pub memory_total: u64,
    pub watts: f64,
    pub celsius: f64,
    pub mhz: f64,
    /// Its fans, of their full speed (%: the fastest of them); NaN for
    /// a card with none of its own (a laptop's) or that doesn't say.
    pub fan: f64,
    /// The most it is let draw (watts); 0 where it doesn't say.
    pub watts_limit: f64,
    /// Its performance state (P0, the fastest, to P15); None where it
    /// doesn't say.
    pub pstate: Option<u8>,
    /// What holds its clocks down now, if anything does.
    pub slowed: Option<Slowed>,
}

/// Why an NVIDIA GPU runs slower than it could (its library's "throttle
/// reasons", those that are a limit met: an idle card's low clocks and a
/// clock the person set aren't).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slowed {
    /// Too hot: its driver or the card itself holds the clocks down.
    Hot,
    /// At the power it is let draw (its limit, or the supply's brake).
    Power,
    /// The card halved its clocks or more for a reason it doesn't give.
    Hardware,
}

impl Slowed {
    /// For a caption: "slowed: too hot".
    pub fn said(self) -> &'static str {
        match self {
            Slowed::Hot => "slowed: too hot",
            Slowed::Power => "slowed: at its power limit",
            Slowed::Hardware => "slowed by the card itself",
        }
    }

    /// Of the library's reasons: heat first (it is the one to act on),
    /// then power, then the card's own unexplained slowdown.
    fn of(reasons: nvml_wrapper::bitmasks::device::ThrottleReasons) -> Option<Slowed> {
        use nvml_wrapper::bitmasks::device::ThrottleReasons as R;
        if reasons.intersects(R::HW_THERMAL_SLOWDOWN | R::SW_THERMAL_SLOWDOWN) {
            Some(Slowed::Hot)
        } else if reasons.intersects(R::SW_POWER_CAP | R::HW_POWER_BRAKE_SLOWDOWN) {
            Some(Slowed::Power)
        } else if reasons.contains(R::HW_SLOWDOWN) {
            Some(Slowed::Hardware)
        } else {
            None
        }
    }
}

impl NvidiaNow {
    /// How busy the card is: its busiest engine ([`busiest`]).
    pub fn total(&self) -> f64 {
        busiest(&[self.busy, self.encode, self.decode])
    }
}

/// How long an idle NVIDIA GPU is left unasked: each question counts as
/// use, and one asked every second never sleeps (it slept about ten
/// seconds after the last). While it's busy it's asked every time.
const IDLE_ASK_EVERY: std::time::Duration = std::time::Duration::from_secs(20);
/// The same for an idle one its driver never powers down
/// ([`kept_awake`]): there is no sleep to cost it, only the asking
/// itself (1.9 ms on an RTX 5080, driver 580), so it's asked every two
/// seconds however many look, and a model loaded on an idle card shows
/// within those and not twenty seconds late.
const IDLE_ASK_KEPT_AWAKE_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
/// How long after it was last seen asleep it's asked every time.
const JUST_WOKEN: std::time::Duration = std::time::Duration::from_secs(8);

pub fn nvidia_now(device: &Path, bus: &str) -> Option<NvidiaNow> {
    use std::{collections::HashMap, sync::Mutex, time::Instant};
    static LAST: Mutex<Option<HashMap<String, (Instant, NvidiaNow)>>> = Mutex::new(None);
    static SLEPT: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let mut slept = SLEPT.lock().unwrap_or_else(|e| e.into_inner());
    let slept = slept.get_or_insert_with(HashMap::new);
    // (Read once: what `asleep` and `failed` each read.)
    let status = read(device.join("power/runtime_status"));
    if status.trim() == "suspended" {
        slept.insert(bus.to_owned(), Instant::now());
        return None;
    }
    // (Only one that says it's awake is asked: not one that stopped
    // answering, nor one going to sleep or waking, nor one whose state
    // can't be read, nor any while its driver is being unloaded:
    // `askable`.)
    if status.trim() != "active" || unloading(Path::new("/sys")) {
        return None;
    }
    // Just woken: something has begun to use it, and what it does shows
    // a moment after it wakes. Asked each time for a while, though it
    // says it's idle (a recording begun on a sleeping card read as
    // nothing for its first twenty seconds otherwise).
    let just_woken = slept.get(bus).is_some_and(|at| at.elapsed() < JUST_WOKEN);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let last = last.get_or_insert_with(HashMap::new);
    // Idle when last asked: what it said then, until it's time to ask
    // again (it may well be asleep by then).
    if !just_woken
        && let Some((at, was)) = last.get(bus)
        && was.total() < 1.0
        && at.elapsed() < if kept_awake(device) { IDLE_ASK_KEPT_AWAKE_EVERY } else { IDLE_ASK_EVERY }
    {
        return Some(NvidiaNow { ..*was });
    }
    let now = ask_nvidia(bus)?;
    // (Its users are asked for while it's busy; and, of a card that is
    // never powered down, whenever it's awake: an idle one holding a
    // program's memory, a model loaded and waiting, is the one to see.)
    NVIDIA_BUSY.lock().unwrap_or_else(|e| e.into_inner()).insert(bus.to_owned(), now.total() >= 1.0 || kept_awake(device));
    last.insert(bus.to_owned(), (Instant::now(), NvidiaNow { ..now }));
    Some(now)
}

/// Whether the NVIDIA GPU was busy when last asked ([`nvidia_now`]), or
/// is one its driver never powers down: only then are its users asked
/// for (each question keeps a card that may sleep awake).
pub fn nvidia_busy(bus: &str) -> bool {
    NVIDIA_BUSY.lock().unwrap_or_else(|e| e.into_inner()).get(bus).copied().unwrap_or(false)
}

static NVIDIA_BUSY: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, bool>>> = std::sync::LazyLock::new(Default::default);

fn ask_nvidia(bus: &str) -> Option<NvidiaNow> {
    use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
    let d = nvml()?.device_by_pci_bus_id(bus).ok()?;
    let memory = d.memory_info().ok();
    Some(NvidiaNow {
        busy: d.utilization_rates().map_or(0.0, |u| u.gpu as f64),
        encode: d.encoder_utilization().map_or(0.0, |u| u.utilization as f64),
        decode: d.decoder_utilization().map_or(0.0, |u| u.utilization as f64),
        memory_used: memory.as_ref().map_or(0, |m| m.used),
        memory_total: memory.as_ref().map_or(0, |m| m.total),
        watts: d.power_usage().map_or(0.0, |mw| mw as f64 / 1000.0),
        celsius: d.temperature(TemperatureSensor::Gpu).map_or(0.0, |c| c as f64),
        mhz: d.clock_info(Clock::Graphics).map_or(0.0, |c| c as f64),
        fan: busiest(&(0..d.num_fans().unwrap_or(0)).map(|i| d.fan_speed(i).map_or(f64::NAN, |p| p as f64)).collect::<Vec<_>>()),
        watts_limit: d.power_management_limit().map_or(0.0, |mw| mw as f64 / 1000.0),
        pstate: d.performance_state().ok().and_then(|p| u8::try_from(p.as_c()).ok()).filter(|p| *p <= 15),
        slowed: d.current_throttle_reasons().ok().and_then(Slowed::of),
    })
}

/// An xe GT's idle time so far (ms), and its clock now (MHz).
pub fn xe_idle_ms(gt: &Path) -> u64 {
    read(gt.join("gtidle/idle_residency_ms")).trim().parse().unwrap_or(0)
}

pub fn xe_mhz(gt: &Path) -> f64 {
    read(gt.join("freq0/act_freq")).trim().parse().unwrap_or(0.0)
}

/// What a GT does, by its name ("gt0-rc": render and compute; "gt1-mc":
/// media).
pub fn xe_gt_name(gt: &Path) -> &'static str {
    if read(gt.join("gtidle/name")).trim().ends_with("-mc") { "media" } else { "render" }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_preferred_gpu_keeps_the_first_meter() {
        let scratch = tempfile::tempdir().unwrap();
        let sys = scratch.path();
        let drm = sys.join("class/drm");
        for (name, pci, vendor, driver) in [("card0", "0000:01:00.0", "0x10de", "nvidia"), ("card1", "0000:02:00.0", "0x1002", "amdgpu")] {
            let card = drm.join(name);
            let device = sys.join("bus/pci/devices").join(pci);
            std::fs::create_dir_all(&card).unwrap();
            std::fs::create_dir_all(&device).unwrap();
            std::os::unix::fs::symlink(&device, card.join("device")).unwrap();
            std::os::unix::fs::symlink(sys.join("bus/pci/drivers").join(driver), device.join("driver")).unwrap();
            std::fs::write(device.join("class"), "0x030000").unwrap();
            std::fs::write(device.join("vendor"), vendor).unwrap();
            if driver == "nvidia" {
                std::fs::write(device.join("boot_vga"), "0").unwrap();
            } else {
                std::fs::write(device.join("gpu_busy_percent"), "0").unwrap();
            }
        }
        let probes = super::find_in(sys);
        assert_eq!(probes.iter().map(|p| (p.driver.as_str(), p.prefix.as_str())).collect::<Vec<_>>(), [("amdgpu", "gpu"), ("nvidia", "gpu1")]);
        std::fs::write(drm.join("card0/boot_display"), "1").unwrap();
        let probes = super::find_in(sys);
        assert_eq!(probes.iter().map(|p| (p.driver.as_str(), p.prefix.as_str())).collect::<Vec<_>>(), [("nvidia", "gpu"), ("amdgpu", "gpu1")]);
    }

    /// A GPU is as busy as its busiest engine: one encoding with its 3D
    /// engine idle is busy, and what an engine doesn't say isn't counted.
    #[test]
    fn as_busy_as_its_busiest_engine() {
        use super::{NvidiaNow, busiest};
        assert_eq!(busiest(&[3.0, 41.0, 0.0]), 41.0);
        assert_eq!(busiest(&[60.0, 60.0]), 60.0);
        assert_eq!(busiest(&[f64::NAN, 12.0]), 12.0);
        assert!(busiest(&[f64::NAN]).is_nan() && busiest(&[]).is_nan());
        let recording =
            NvidiaNow { busy: 2.0, encode: 38.0, decode: 0.0, memory_used: 0, memory_total: 0, watts: 0.0, celsius: 0.0, mhz: 0.0, fan: f64::NAN, watts_limit: 0.0, pstate: None, slowed: None };
        assert_eq!(recording.total(), 38.0);
    }

    /// A card whose power management failed is told from one asleep
    /// and one awake, and isn't asked: `nvidia_now` says nothing of it
    /// (before NVIDIA's library is touched: a made-up card has none).
    #[test]
    fn a_card_whose_power_management_failed_isnt_asked() {
        let dir = std::env::temp_dir().join(format!("olo-gpu-failed-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("power")).unwrap();
        let status = dir.join("power/runtime_status");
        for (said, asleep, failed) in [("active", false, false), ("suspended", true, false), ("error", false, true), ("suspending", false, false), ("resuming", false, false)] {
            std::fs::write(&status, format!("{said}\n")).unwrap();
            assert_eq!((super::asleep(&dir), super::failed(&dir)), (asleep, failed), "{said}");
            // (Only "active" is asked; a made-up card has no library to
            // ask, so none of these may get as far as asking.)
            if said != "active" {
                assert!(super::nvidia_now(&dir, "00000000:ff:1f.7").is_none(), "{said}");
            }
        }
        // Its status unreadable: not asked.
        std::fs::remove_file(&status).unwrap();
        assert!(super::nvidia_now(&dir, "00000000:ff:1f.7").is_none());
        // A module of NVIDIA's on its way out, in a made-up /sys.
        let sys = dir.join("sys");
        std::fs::create_dir_all(sys.join("module/nvidia_uvm")).unwrap();
        std::fs::write(sys.join("module/nvidia_uvm/initstate"), "live\n").unwrap();
        assert!(!super::unloading(&sys));
        std::fs::write(sys.join("module/nvidia_uvm/initstate"), "going\n").unwrap();
        assert!(super::unloading(&sys));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// This computer's GPUs (`cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn live() {
        for g in super::find() {
            eprintln!("{} {} ({}) {:?} asleep={}", g.prefix, g.name, g.driver, g.kind, super::asleep(&g.device));
        }
    }

    /// Only a card its driver says it never powers down is asked at
    /// every look: one that sleeps while idle ("Enabled"), and one whose
    /// driver says nothing, keep the twenty seconds between questions
    /// that let a laptop's card sleep.
    #[test]
    fn only_a_card_never_powered_down_is_asked_at_every_look() {
        let proc = std::env::temp_dir().join(format!("olo-gpu-kept-awake-{}", std::process::id()));
        let said = |pci: &str, text: Option<&str>| {
            let dir = proc.join("driver/nvidia/gpus").join(pci);
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(text) = text {
                std::fs::write(dir.join("power"), text).unwrap();
            }
            super::kept_awake_in(&proc, &std::path::Path::new("/sys/devices/pci0000:00").join(pci))
        };
        assert!(said("0000:01:00.0", Some("Runtime D3 status:          Disabled by default\nVideo Memory:               Active\n")));
        assert!(said("0000:02:00.0", Some("Runtime D3 status:          Not supported\n")));
        assert!(!said("0000:03:00.0", Some("Runtime D3 status:          Enabled (fine-grained)\nVideo Memory:               Off\n")));
        assert!(!said("0000:04:00.0", None));
        let _ = std::fs::remove_dir_all(&proc);
    }

    /// An NVIDIA GPU's engines, a line a second for `OLO_GPU_WATCH`
    /// seconds (10), while it's awake: run it beside something that
    /// encodes or decodes on the card (olo-video's ignored NVENC tests)
    /// to see the encoder's and decoder's figures move. It never wakes
    /// a sleeping card (`--ignored --nocapture`).
    #[test]
    #[ignore]
    fn watch_nvidia() {
        let seconds: u32 = std::env::var("OLO_GPU_WATCH").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
        let Some((g, bus)) = super::find().into_iter().find_map(|g| match &g.kind {
            super::Kind::Nvidia { bus } => Some((g.clone(), bus.clone())),
            _ => None,
        }) else {
            return eprintln!("no NVIDIA GPU here");
        };
        for _ in 0..seconds {
            // (Asked every time, as `nvidia_now` asks a busy card: it
            // leaves an idle one alone for twenty seconds, which here
            // would be the whole watch.)
            match Some(()).filter(|()| !super::asleep(&g.device)).and_then(|()| super::ask_nvidia(&bus)) {
                Some(n) => eprintln!(
                    "graphics {:3.0}%  encoder {:3.0}%  decoder {:3.0}%  as busy as {:3.0}%  ({:.0} W of {:.0}, fan {:.0}%, P{}, {})",
                    n.busy,
                    n.encode,
                    n.decode,
                    n.total(),
                    n.watts,
                    n.watts_limit,
                    n.fan,
                    n.pstate.map_or("?".to_owned(), |p| p.to_string()),
                    n.slowed.map_or("not slowed", super::Slowed::said)
                ),
                None => eprintln!("asleep (or its library doesn't answer)"),
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}
