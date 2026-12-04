// Realistic, stateful mock backend for previewing the UI in a normal browser.
// Never loaded inside Tauri (see api.ts). Nothing here touches the system.

import { describeAction } from "./format";
import type {
  Action,
  AppSettings,
  AutopilotStatus,
  Catalog,
  CleanupReport,
  CleanupTarget,
  GameProfile,
  GpuInfo,
  GpuSettings,
  GpuTelemetry,
  Guide,
  HistoryItem,
  BoostApp,
  BoostScan,
  BoostService,
  BoostStatus,
  CleanAreas,
  CleanReport,
  DnsBackup,
  DnsProvider,
  FiltersOverview,
  Finding,
  HealthReport,
  NetBinding,
  UnboundFilter,
  MemoryStatus,
  MsiDevice,
  MsiOverview,
  AppsReport,
  DisplayInfo,
  DriverItem,
  DriversReport,
  SetupStatus,
  Drawing,
  GamesOverview,
  StutterReport,
  FpsComparison,
  FpsRun,
  FrameStats,
  StartupItem,
  StartupOverview,
  NetOverview,
  OperationReport,
  PlannedChange,
  PurgeResult,
  SleepCheck,
  SystemInfo,
  Tweak,
  TweakStatus,
  SleepStatus,
} from "./types";

// ---------- catalog ----------

const guides: Guide[] = [
  {
    id: "calypto",
    name: "Calypto's Latency Guide",
    author: "Calypto",
    // Placeholder in mock data; the real URL comes from guides.toml.
    url: "https://example.com/mock/calypto-latency-guide",
    license: null,
    notes: "Latency-focused guide covering BIOS, timers, power and input.",
  },
  {
    id: "fr33thy",
    name: "FR33THY's Ultimate Windows Optimization Guide",
    author: "FR33THY",
    url: "https://github.com/FR33THYFR33THY/Ultimate-Windows-Optimization-Guide",
    license: null,
    notes: "Step-by-step guide with accompanying scripts.",
  },
  {
    id: "amitxv",
    name: "PC-Tuning",
    author: "amitxv",
    url: "https://github.com/amitxv/PC-Tuning",
    license: null,
    notes: "Research-oriented guide; documents which settings are measurable.",
  },
  {
    id: "microsoft",
    name: "Microsoft documentation",
    author: "Microsoft",
    url: "https://learn.microsoft.com/windows/",
    license: null,
    notes: null,
  },
];

type TweakInit = Partial<Tweak> & Pick<Tweak, "id" | "name" | "category" | "description" | "risk" | "evidence">;

function t(init: TweakInit): Tweak {
  return {
    recommended: false,
    requires_reboot: false,
    sources: [],
    notes: null,
    min_build: null,
    max_build: null,
    manual_steps: null,
    conflicts: [],
    actions: [],
    ...init,
  };
}

const reg = (path: string, name: string, value: number | string, type: "dword" | "string" = "dword"): Action => ({
  kind: "registry",
  path,
  name,
  type,
  value,
});

const MM = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management";
const SYSPROF = "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile";

const tweaks: Tweak[] = [
  // ---- power ----
  t({
    id: "power.ultimate_performance_plan",
    name: "Use the Ultimate Performance power plan",
    category: "power",
    description:
      "Activates Windows' hidden Ultimate Performance plan, which keeps the CPU out of deep idle states and stops it from ramping clocks down aggressively.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    notes: "Uses more power at idle. On laptops, switch back when on battery.",
    sources: [
      { guide: "fr33thy", ref: "Power plan" },
      { guide: "calypto", ref: "Power > Power plan" },
    ],
    actions: [{ kind: "power_scheme", scheme: "ultimate" }],
  }),
  t({
    id: "power.disable_power_throttling",
    name: "Disable power throttling",
    category: "power",
    description:
      "Stops Windows from lowering CPU performance for background processes it considers unimportant.",
    risk: "moderate",
    evidence: "plausible",
    recommended: true,
    requires_reboot: true,
    notes: "Raises power use on laptops on battery.",
    sources: [
      { guide: "calypto", ref: "Power > Power throttling" },
      { guide: "fr33thy", ref: "Registry tweaks" },
    ],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\Power\\PowerThrottling", "PowerThrottlingOff", 1)],
  }),
  t({
    id: "power.disable_core_parking",
    name: "Disable core parking",
    category: "power",
    description: "Keeps every CPU core unparked so work can be scheduled on any core without a wake-up delay.",
    risk: "moderate",
    evidence: "disputed",
    notes:
      "On Ryzen X3D chips the AMD driver parks the non-V-Cache CCD on purpose during games; disabling parking can lower performance there.",
    sources: [
      { guide: "calypto", ref: "Power > Core parking" },
      { guide: "amitxv", ref: "Power options" },
    ],
    actions: [{ kind: "powercfg_setting", subgroup: "SUB_PROCESSOR", setting: "CPMINCORES", ac: 100, dc: 100 }],
  }),
  t({
    id: "power.disable_usb_selective_suspend",
    name: "Disable USB selective suspend",
    category: "power",
    description: "Prevents Windows from putting idle USB devices to sleep, which can cause a short delay when they wake.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    sources: [{ guide: "fr33thy", ref: "Power plan > USB settings" }],
    actions: [
      {
        kind: "powercfg_setting",
        subgroup: "2a737441-1930-4402-8d77-b2bebba308a3",
        setting: "48e6b7a6-50f5-4782-a5d4-53bb8f07e226",
        ac: 0,
        dc: 0,
      },
    ],
  }),
  t({
    id: "power.disable_hibernation",
    name: "Disable hibernation",
    category: "power",
    description: "Turns off hibernation and deletes hiberfil.sys, freeing disk space roughly the size of your RAM.",
    risk: "moderate",
    evidence: "measured",
    notes: "Also disables Fast Startup. Laptops can no longer hibernate when the battery runs low.",
    sources: [{ guide: "amitxv", ref: "Hibernation" }],
    actions: [{ kind: "command", program: "powercfg", apply: ["/hibernate", "off"], revert: ["/hibernate", "on"], check: null }],
  }),

  // ---- cpu ----
  t({
    id: "cpu.win32_priority_separation",
    name: "Favour the foreground app with short, fixed time slices",
    category: "cpu",
    description:
      "Changes how long threads run before the scheduler switches, giving the focused window a larger share of CPU time.",
    risk: "moderate",
    evidence: "disputed",
    notes: "Benchmarks disagree; the Windows default (2) is already tuned for desktop use.",
    sources: [
      { guide: "calypto", ref: "Scheduling > Win32PrioritySeparation" },
      { guide: "amitxv", ref: "Win32PrioritySeparation" },
    ],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\PriorityControl", "Win32PrioritySeparation", 38)],
  }),
  t({
    id: "cpu.disable_spectre_meltdown",
    name: "Disable Spectre and Meltdown mitigations",
    category: "cpu",
    description:
      "Turns off CPU side-channel mitigations. Can reduce overhead in some workloads at the cost of exposing the system to known attacks.",
    risk: "security",
    evidence: "disputed",
    requires_reboot: true,
    notes: "Modern CPUs have hardware fixes, so the gain is usually small. Any program you run could read memory it shouldn't.",
    sources: [
      { guide: "calypto", ref: "Security > Mitigations" },
      { guide: "fr33thy", ref: "Spectre Meltdown" },
      { guide: "microsoft", ref: "KB4073119" },
    ],
    actions: [reg(MM, "FeatureSettingsOverride", 3), reg(MM, "FeatureSettingsOverrideMask", 3)],
  }),
  t({
    id: "cpu.disable_dynamic_tick",
    name: "Disable dynamic tick",
    category: "cpu",
    description: "Keeps the system timer ticking at a fixed rate instead of skipping ticks when idle.",
    risk: "advanced",
    evidence: "disputed",
    requires_reboot: true,
    notes: "Raises idle power use. No consistent latency improvement on Windows 11.",
    sources: [{ guide: "calypto", ref: "Timers > Dynamic tick" }],
    actions: [{ kind: "bcdedit", name: "disabledynamictick", value: "yes" }],
  }),
  t({
    id: "cpu.force_hpet",
    name: "Force HPET as the platform clock",
    category: "cpu",
    description: "Makes Windows use the HPET timer instead of the CPU's invariant TSC.",
    risk: "advanced",
    evidence: "disputed",
    requires_reboot: true,
    notes: "HPET is slower to read than TSC, so this usually adds timer overhead rather than removing it.",
    sources: [
      { guide: "calypto", ref: "Timers > HPET" },
      { guide: "amitxv", ref: "Timer resolution" },
    ],
    actions: [{ kind: "bcdedit", name: "useplatformclock", value: "true" }],
  }),
  t({
    id: "cpu.global_timer_resolution_requests",
    name: "Make timer resolution requests global",
    category: "cpu",
    description: "Brings back the pre-2004 behaviour where one program raising the system timer resolution affects all programs.",
    risk: "moderate",
    evidence: "plausible",
    min_build: 20348,
    requires_reboot: true,
    notes: "Only works on Windows 11 and Server 2022 or later. On its own it changes nothing: some process must request a higher resolution.",
    sources: [{ guide: "amitxv", ref: "Timer resolution" }],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\kernel", "GlobalTimerResolutionRequests", 1)],
  }),
  t({
    id: "cpu.tsc_sync_enhanced",
    name: "Set TSC sync policy to enhanced",
    category: "cpu",
    description: "Changes how Windows synchronises the CPU timestamp counter across cores at boot.",
    risk: "moderate",
    evidence: "placebo",
    requires_reboot: true,
    notes: "Current CPUs have an invariant, synchronised TSC; this setting has no measurable effect.",
    sources: [{ guide: "fr33thy", ref: "BCD edits" }],
    actions: [{ kind: "bcdedit", name: "tscsyncpolicy", value: "enhanced" }],
  }),
  t({
    id: "cpu.disable_memory_compression",
    name: "Disable memory compression",
    category: "cpu",
    description: "Stops Windows compressing rarely used memory pages, trading RAM capacity for a little CPU time.",
    risk: "moderate",
    evidence: "disputed",
    notes: "With 16 GB or less, disabling it can cause more paging to disk.",
    sources: [{ guide: "fr33thy", ref: "Memory compression" }],
    actions: [
      {
        kind: "command",
        program: "powershell",
        apply: ["-NoProfile", "-Command", "Disable-MMAgent -MemoryCompression"],
        revert: ["-NoProfile", "-Command", "Enable-MMAgent -MemoryCompression"],
        check: { args: ["-NoProfile", "-Command", "Get-MMAgent"], expect_contains: "MemoryCompression   : False" },
      },
    ],
  }),

  // ---- gpu ----
  t({
    id: "gpu.hardware_accelerated_scheduling",
    name: "Enable hardware-accelerated GPU scheduling",
    category: "gpu",
    description: "Lets the graphics card manage its own memory and work queue, reducing CPU overhead and latency in some games.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    requires_reboot: true,
    min_build: 19041,
    notes: "Required for DLSS Frame Generation.",
    sources: [
      { guide: "microsoft", ref: "Hardware-accelerated GPU scheduling" },
      { guide: "fr33thy", ref: "Graphics settings" },
    ],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers", "HwSchMode", 2)],
  }),
  t({
    id: "gpu.msi_mode",
    name: "Use message-signaled interrupts for the graphics card",
    category: "gpu",
    description: "Switches the GPU from line-based to message-signaled interrupts, which have lower overhead.",
    risk: "moderate",
    evidence: "plausible",
    requires_reboot: true,
    notes: "Most current drivers already enable this. If the system fails to boot, use Safe Mode and undo.",
    sources: [
      { guide: "calypto", ref: "Interrupts > MSI mode" },
      { guide: "amitxv", ref: "Message signaled interrupts" },
    ],
    actions: [
      {
        kind: "device_registry",
        class: "display",
        key: "device_parameters",
        subkey: "Interrupt Management\\MessageSignaledInterruptProperties",
        name: "MSISupported",
        type: "dword",
        value: 1,
      },
    ],
  }),
  t({
    id: "gpu.disable_tdr",
    name: "Disable GPU timeout detection and recovery",
    category: "gpu",
    description: "Stops Windows resetting the graphics driver when the GPU stops responding for two seconds.",
    risk: "advanced",
    evidence: "disputed",
    requires_reboot: true,
    notes: "A hung driver will freeze the whole PC instead of recovering. Only useful for long compute jobs.",
    sources: [{ guide: "microsoft", ref: "TDR registry keys" }],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers", "TdrLevel", 0)],
  }),
  t({
    id: "gpu.windowed_optimizations",
    name: "Enable optimizations for windowed games",
    category: "gpu",
    description: "Uses the modern flip presentation model for older DirectX 10/11 games running in a window or borderless.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    min_build: 22000,
    sources: [{ guide: "microsoft", ref: "Optimizations for windowed games" }],
    actions: [
      reg(
        "HKCU\\Software\\Microsoft\\DirectX\\UserGpuPreferences",
        "DirectXUserGlobalSettings",
        "SwapEffectUpgradeEnable=1;",
        "string",
      ),
    ],
  }),

  // ---- input ----
  t({
    id: "input.disable_mouse_acceleration",
    name: "Disable mouse acceleration",
    category: "input",
    description: "Turns off 'Enhance pointer precision' so the cursor moves the same distance for the same hand movement.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [
      { guide: "fr33thy", ref: "Mouse settings" },
      { guide: "calypto", ref: "Input > Pointer precision" },
    ],
    actions: [
      reg("HKCU\\Control Panel\\Mouse", "MouseSpeed", "0", "string"),
      reg("HKCU\\Control Panel\\Mouse", "MouseThreshold1", "0", "string"),
      reg("HKCU\\Control Panel\\Mouse", "MouseThreshold2", "0", "string"),
    ],
  }),
  t({
    id: "input.keyboard_data_queue",
    name: "Shrink the keyboard input buffer",
    category: "input",
    description: "Lowers the number of key events the keyboard driver buffers.",
    risk: "advanced",
    evidence: "placebo",
    requires_reboot: true,
    notes: "The buffer size only matters when it overflows; it does not change input latency. Too small a value drops keystrokes.",
    sources: [{ guide: "fr33thy", ref: "Keyboard data queue size" }],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Services\\kbdclass\\Parameters", "KeyboardDataQueueSize", 20)],
  }),
  t({
    id: "input.mouse_data_queue",
    name: "Shrink the mouse input buffer",
    category: "input",
    description: "Lowers the number of mouse events the mouse driver buffers.",
    risk: "advanced",
    evidence: "placebo",
    requires_reboot: true,
    notes: "Like the keyboard buffer, this does not change latency; very small values can drop movement at high polling rates.",
    sources: [{ guide: "fr33thy", ref: "Mouse data queue size" }],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Services\\mouclass\\Parameters", "MouseDataQueueSize", 20)],
  }),
  t({
    id: "input.disable_sticky_keys_shortcut",
    name: "Disable the Sticky Keys shortcut",
    category: "input",
    description: "Stops pressing Shift five times from opening the Sticky Keys prompt in the middle of a game.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [{ guide: "fr33thy", ref: "Accessibility" }],
    actions: [reg("HKCU\\Control Panel\\Accessibility\\StickyKeys", "Flags", "506", "string")],
  }),

  // ---- network ----
  t({
    id: "network.msmq_tcp_no_delay",
    name: "Set TCPNoDelay for Message Queuing",
    category: "network",
    description: "Disables Nagle's algorithm for the Microsoft Message Queuing service.",
    risk: "safe",
    evidence: "placebo",
    notes: "Only affects MSMQ, which games don't use. Most games send their traffic over UDP anyway.",
    sources: [{ guide: "fr33thy", ref: "Network > Nagle" }],
    actions: [reg("HKLM\\SOFTWARE\\Microsoft\\MSMQ\\Parameters", "TCPNoDelay", 1)],
  }),
  t({
    id: "network.disable_network_throttling",
    name: "Remove multimedia network throttling",
    category: "network",
    description: "Stops Windows limiting non-multimedia network traffic while audio or video is playing.",
    risk: "moderate",
    evidence: "disputed",
    sources: [
      { guide: "fr33thy", ref: "Network > Throttling index" },
      { guide: "microsoft", ref: "Multimedia Class Scheduler Service" },
    ],
    actions: [reg(SYSPROF, "NetworkThrottlingIndex", 4294967295)],
  }),
  t({
    id: "network.disable_interrupt_moderation",
    name: "Disable interrupt moderation on network adapters",
    category: "network",
    description: "Makes the network card raise an interrupt for every packet instead of batching them.",
    risk: "advanced",
    evidence: "disputed",
    requires_reboot: true,
    notes: "Can lower latency by microseconds but increases CPU load, especially on fast connections.",
    sources: [
      { guide: "calypto", ref: "Network > Interrupt moderation" },
      { guide: "amitxv", ref: "Network adapter settings" },
    ],
    actions: [
      {
        kind: "device_registry",
        class: "net",
        key: "driver",
        subkey: "",
        name: "*InterruptModeration",
        type: "string",
        value: "0",
      },
    ],
  }),
  t({
    id: "network.rss_base_cpu",
    name: "Spread network work across cores, off CPU 0 (RSS)",
    category: "network",
    description: "Turns Receive Side Scaling on and starts it at CPU 2, so network work stays off CPU 0 where most other drivers run.",
    risk: "moderate",
    evidence: "plausible",
    requires_reboot: true,
    sources: [{ guide: "calypto", ref: "Interrupt affinity (Network controller, RssBaseCpu)" }],
    actions: [
      { kind: "device_registry", class: "net", key: "driver", subkey: "", name: "*RSS", type: "string", value: "1" },
      { kind: "device_registry", class: "net", key: "driver", subkey: "", name: "*RssBaseProcNumber", type: "string", value: "2" },
    ],
  }),
  t({
    id: "network.disable_lso",
    name: "Disable large send offload",
    category: "network",
    description: "Makes Windows split large TCP sends itself instead of handing that work to the network card.",
    risk: "moderate",
    evidence: "disputed",
    sources: [{ guide: "fr33thy", ref: "Network adapter > LSO" }],
    actions: [
      {
        kind: "command",
        program: "powershell",
        apply: ["-NoProfile", "-Command", "Set-NetAdapterAdvancedProperty -Name * -RegistryKeyword '*LsoV2IPv4' -RegistryValue 0"],
        revert: ["-NoProfile", "-Command", "Set-NetAdapterAdvancedProperty -Name * -RegistryKeyword '*LsoV2IPv4' -RegistryValue 1"],
        check: null,
      },
    ],
  }),
  t({
    id: "network.disable_teredo",
    name: "Disable Teredo tunnelling",
    category: "network",
    description: "Turns off the Teredo IPv6-over-IPv4 tunnel, which some games and VPNs route through unexpectedly.",
    risk: "moderate",
    evidence: "plausible",
    notes: "Xbox party chat on PC may report a 'Teredo unable to qualify' error.",
    sources: [{ guide: "fr33thy", ref: "Network > Teredo" }],
    actions: [
      {
        kind: "command",
        program: "netsh",
        apply: ["interface", "teredo", "set", "state", "disabled"],
        revert: ["interface", "teredo", "set", "state", "default"],
        check: { args: ["interface", "teredo", "show", "state"], expect_contains: "disabled" },
      },
    ],
  }),

  // ---- services ----
  t({
    id: "services.disable_sysmain",
    name: "Disable SysMain (Superfetch)",
    category: "services",
    description: "Stops the service that preloads frequently used programs into memory.",
    risk: "moderate",
    evidence: "disputed",
    notes: "On SSDs the benefit is small either way. App launches from a hard drive get slower.",
    sources: [
      { guide: "fr33thy", ref: "Services" },
      { guide: "amitxv", ref: "Services" },
    ],
    actions: [{ kind: "service", name: "SysMain", start: "disabled" }],
  }),
  t({
    id: "services.disable_diagtrack",
    name: "Disable the telemetry service",
    category: "services",
    description: "Stops Connected User Experiences and Telemetry (DiagTrack), which collects and uploads diagnostic data.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    sources: [{ guide: "fr33thy", ref: "Services" }],
    actions: [{ kind: "service", name: "DiagTrack", start: "disabled" }],
  }),
  t({
    id: "services.disable_windows_search",
    name: "Disable Windows Search indexing",
    category: "services",
    description: "Stops the indexer that keeps a database of file contents for instant search.",
    risk: "moderate",
    evidence: "disputed",
    notes: "Searching in Start and Explorer becomes much slower. Outlook search may stop working.",
    sources: [{ guide: "amitxv", ref: "Services" }],
    actions: [{ kind: "service", name: "WSearch", start: "disabled" }],
  }),
  t({
    id: "services.disable_print_spooler",
    name: "Disable the print spooler",
    category: "services",
    description: "Stops the printing service, which also closes off a history of spooler vulnerabilities.",
    risk: "moderate",
    evidence: "plausible",
    max_preset: true,
    notes: "You won't be able to print or use 'Print to PDF' until it's undone.",
    sources: [{ guide: "fr33thy", ref: "Services" }],
    actions: [{ kind: "service", name: "Spooler", start: "disabled" }],
  }),
  t({
    id: "services.disable_windows_update",
    name: "Disable Windows Update",
    category: "services",
    description: "Stops the Windows Update and Update Orchestrator services from running.",
    risk: "security",
    evidence: "disputed",
    notes: "You will stop receiving security fixes. Windows may re-enable the services on its own.",
    sources: [{ guide: "fr33thy", ref: "Windows Update" }],
    actions: [
      { kind: "service", name: "wuauserv", start: "disabled" },
      { kind: "service", name: "UsoSvc", start: "disabled" },
    ],
  }),

  // ---- privacy ----
  t({
    id: "privacy.disable_advertising_id",
    name: "Turn off the advertising ID",
    category: "privacy",
    description: "Stops apps from using a per-user ID to show personalised ads.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [{ guide: "microsoft", ref: "Privacy > General" }],
    actions: [reg("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo", "Enabled", 0)],
  }),
  t({
    id: "privacy.telemetry_minimum",
    name: "Set diagnostic data to the minimum",
    category: "privacy",
    description: "Sets the AllowTelemetry policy to its lowest value.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    notes: "On Home and Pro the lowest level Windows honours is 'Required' (1); 0 only applies to Enterprise and Education.",
    sources: [
      { guide: "microsoft", ref: "Configure Windows diagnostic data" },
      { guide: "fr33thy", ref: "Privacy" },
    ],
    actions: [reg("HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry", 0)],
  }),
  t({
    id: "privacy.disable_ceip_tasks",
    name: "Disable customer experience scheduled tasks",
    category: "privacy",
    description: "Turns off the scheduled tasks that gather compatibility and usage data in the background.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    sources: [{ guide: "fr33thy", ref: "Scheduled tasks" }],
    actions: [
      { kind: "scheduled_task", path: "\\Microsoft\\Windows\\Customer Experience Improvement Program\\Consolidator", enabled: false },
      { kind: "scheduled_task", path: "\\Microsoft\\Windows\\Application Experience\\Microsoft Compatibility Appraiser", enabled: false },
      { kind: "scheduled_task", path: "\\Microsoft\\Windows\\Autochk\\Proxy", enabled: false },
    ],
  }),
  t({
    id: "privacy.disable_activity_history",
    name: "Disable activity history",
    category: "privacy",
    description: "Stops Windows recording which apps and files you use for the Timeline and Recall-style features.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [{ guide: "microsoft", ref: "Activity history" }],
    actions: [reg("HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System", "PublishUserActivities", 0)],
  }),

  // ---- visual ----
  t({
    id: "visual.disable_transparency",
    name: "Disable transparency effects",
    category: "visual",
    description: "Makes the taskbar, Start and window backgrounds opaque.",
    risk: "safe",
    evidence: "plausible",
    max_preset: true,
    notes: "Saves a little GPU work on very weak integrated graphics; no difference on a dedicated GPU.",
    sources: [{ guide: "fr33thy", ref: "Personalisation" }],
    actions: [reg("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "EnableTransparency", 0)],
  }),
  t({
    id: "visual.disable_window_animations",
    name: "Disable minimise and maximise animations",
    category: "visual",
    description: "Windows appear and disappear instantly instead of animating.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [{ guide: "fr33thy", ref: "Visual effects" }],
    actions: [reg("HKCU\\Control Panel\\Desktop\\WindowMetrics", "MinAnimate", "0", "string")],
  }),
  t({
    id: "visual.menu_show_delay",
    name: "Remove the menu open delay",
    category: "visual",
    description: "Sub-menus open as soon as you hover instead of after a 400 ms pause.",
    risk: "safe",
    evidence: "measured",
    max_preset: true,
    sources: [{ guide: "fr33thy", ref: "Visual effects" }],
    actions: [reg("HKCU\\Control Panel\\Desktop", "MenuShowDelay", "0", "string")],
  }),

  // ---- storage ----
  t({
    id: "storage.disable_last_access",
    name: "Stop updating last-access timestamps",
    category: "storage",
    description: "NTFS stops writing a timestamp every time a file is read.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    notes: "Windows 10 1803 and later already manage this automatically on most systems.",
    sources: [{ guide: "amitxv", ref: "File system" }],
    actions: [
      {
        kind: "command",
        program: "fsutil",
        apply: ["behavior", "set", "disablelastaccess", "1"],
        revert: ["behavior", "set", "disablelastaccess", "2"],
        check: { args: ["behavior", "query", "disablelastaccess"], expect_contains: "= 1" },
      },
    ],
  }),
  t({
    id: "storage.disable_8dot3_names",
    name: "Disable 8.3 short file names",
    category: "storage",
    description: "Stops NTFS creating legacy DOS-style short names for new files.",
    risk: "moderate",
    evidence: "plausible",
    max_preset: true,
    notes: "Some very old installers rely on short names.",
    sources: [{ guide: "amitxv", ref: "File system" }],
    actions: [
      {
        kind: "command",
        program: "fsutil",
        apply: ["8dot3name", "set", "1"],
        revert: ["8dot3name", "set", "2"],
        check: { args: ["8dot3name", "query"], expect_contains: "1 (Disable 8dot3 name creation on all volumes)" },
      },
    ],
  }),
  t({
    id: "storage.large_system_cache",
    name: "Disable the large system cache",
    category: "storage",
    description: "Tells the memory manager to favour programs over the file cache.",
    risk: "safe",
    evidence: "placebo",
    notes: "This is already the default on every desktop edition of Windows.",
    sources: [{ guide: "fr33thy", ref: "Memory" }],
    actions: [reg(MM, "LargeSystemCache", 0)],
  }),

  // ---- gaming ----
  t({
    id: "gaming.disable_game_dvr",
    name: "Disable background game recording",
    category: "gaming",
    description: "Turns off Xbox Game Bar's background recording, which keeps a video encoder busy while you play.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [
      { guide: "fr33thy", ref: "Game Bar" },
      { guide: "microsoft", ref: "Game DVR policy" },
    ],
    actions: [
      reg("HKCU\\System\\GameConfigStore", "GameDVR_Enabled", 0),
      reg("HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\GameDVR", "AllowGameDVR", 0),
    ],
  }),
  t({
    id: "gaming.enable_game_mode",
    name: "Enable Game Mode",
    category: "gaming",
    description: "Lets Windows prioritise the active game and hold back Windows Update installs while it runs.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    sources: [{ guide: "microsoft", ref: "Game Mode" }],
    actions: [reg("HKCU\\Software\\Microsoft\\GameBar", "AutoGameModeEnabled", 1)],
  }),
  t({
    id: "gaming.mmcss_games_priority",
    name: "Raise the MMCSS priority for games",
    category: "gaming",
    description: "Gives threads registered as 'Games' a higher GPU and scheduling priority in the multimedia scheduler.",
    risk: "moderate",
    evidence: "disputed",
    notes: "Only affects games that register with MMCSS, which few do.",
    sources: [
      { guide: "fr33thy", ref: "MMCSS" },
      { guide: "calypto", ref: "Scheduling > MMCSS" },
    ],
    actions: [
      reg(`${SYSPROF}\\Tasks\\Games`, "GPU Priority", 8),
      reg(`${SYSPROF}\\Tasks\\Games`, "Priority", 6),
      reg(`${SYSPROF}\\Tasks\\Games`, "Scheduling Category", "High", "string"),
    ],
  }),
  t({
    id: "gaming.disable_fullscreen_optimizations",
    name: "Disable fullscreen optimizations globally",
    category: "gaming",
    description: "Makes exclusive-fullscreen games use true exclusive mode instead of an optimised borderless window.",
    risk: "moderate",
    evidence: "disputed",
    notes: "Alt-Tab gets slower and overlays may break. Modern flip-model presentation usually matches exclusive mode.",
    conflicts: ["gpu.windowed_optimizations"],
    sources: [{ guide: "fr33thy", ref: "Fullscreen optimizations" }],
    actions: [reg("HKCU\\System\\GameConfigStore", "GameDVR_FSEBehaviorMode", 2)],
  }),

  // ---- system ----
  t({
    id: "system.disable_fast_startup",
    name: "Disable Fast Startup",
    category: "system",
    description: "Makes shutdown a real shutdown, so drivers and the kernel start fresh every boot.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    notes: "Cold boots take a few seconds longer.",
    sources: [{ guide: "amitxv", ref: "Fast startup" }],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Power", "HiberbootEnabled", 0)],
  }),
  t({
    id: "system.disable_memory_integrity",
    name: "Disable memory integrity (HVCI)",
    category: "system",
    description: "Turns off hypervisor-protected code integrity, which checks drivers before they can run in the kernel.",
    risk: "security",
    evidence: "measured",
    requires_reboot: true,
    notes: "Small, measurable gains in some CPU-bound games. Malicious or vulnerable drivers become much easier to exploit.",
    sources: [
      { guide: "microsoft", ref: "Memory integrity" },
      { guide: "amitxv", ref: "Virtualization based security" },
    ],
    actions: [
      reg("HKLM\\SYSTEM\\CurrentControlSet\\Control\\DeviceGuard\\Scenarios\\HypervisorEnforcedCodeIntegrity", "Enabled", 0),
    ],
  }),
  t({
    id: "system.disable_uac",
    name: "Disable User Account Control",
    category: "system",
    description: "Runs every program with full administrator rights without asking.",
    risk: "security",
    evidence: "placebo",
    requires_reboot: true,
    notes: "No performance effect. Any program, including malware, gets admin rights silently. Store apps may stop working.",
    sources: [{ guide: "fr33thy", ref: "UAC" }],
    actions: [reg("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System", "EnableLUA", 0)],
  }),
  t({
    id: "system.svchost_split_threshold",
    name: "Group services into fewer svchost processes",
    category: "system",
    description: "Raises the RAM threshold above which Windows runs each service in its own svchost.exe.",
    risk: "moderate",
    evidence: "placebo",
    requires_reboot: true,
    notes: "Fewer processes in Task Manager, but no measurable change in memory use or performance. One crash can take down several services.",
    sources: [{ guide: "fr33thy", ref: "Svchost" }],
    actions: [reg("HKLM\\SYSTEM\\CurrentControlSet\\Control", "SvcHostSplitThresholdInKB", 33554432)],
  }),

  // ---- debloat ----
  t({
    id: "debloat.remove_bing_news",
    name: "Remove Microsoft News",
    category: "debloat",
    description: "Uninstalls the preinstalled News app for all users.",
    risk: "safe",
    evidence: "plausible",
    notes: "Leantune can't undo this. Reinstall it from the Microsoft Store if you want it back.",
    sources: [{ guide: "fr33thy", ref: "Bloatware" }],
    actions: [{ kind: "appx_remove", package: "Microsoft.BingNews" }],
  }),
  t({
    id: "debloat.remove_clipchamp",
    name: "Remove Clipchamp",
    category: "debloat",
    description: "Uninstalls the preinstalled Clipchamp video editor for all users.",
    risk: "safe",
    evidence: "plausible",
    notes: "Leantune can't undo this. Reinstall it from the Microsoft Store if you want it back.",
    sources: [{ guide: "fr33thy", ref: "Bloatware" }],
    actions: [{ kind: "appx_remove", package: "Clipchamp.Clipchamp" }],
  }),
  t({
    id: "debloat.disable_copilot",
    name: "Turn off Windows Copilot",
    category: "debloat",
    description: "Hides Copilot and stops it from starting through the policy setting.",
    risk: "safe",
    evidence: "plausible",
    recommended: true,
    min_build: 22621,
    sources: [{ guide: "microsoft", ref: "WindowsAI policy" }],
    actions: [reg("HKCU\\Software\\Policies\\Microsoft\\Windows\\WindowsCopilot", "TurnOffWindowsCopilot", 1)],
  }),
  t({
    id: "debloat.disable_start_suggestions",
    name: "Turn off Start menu suggestions",
    category: "debloat",
    description: "Stops Windows showing suggested apps and promotions in Start and Settings.",
    risk: "safe",
    evidence: "measured",
    recommended: true,
    sources: [{ guide: "fr33thy", ref: "Start menu" }],
    actions: [
      reg("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager", "SubscribedContent-338388Enabled", 0),
      reg("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager", "SystemPaneSuggestionsEnabled", 0),
    ],
  }),
  t({
    id: "debloat.disable_widgets",
    name: "Disable Widgets",
    category: "debloat",
    description: "Removes the Widgets board and its background process.",
    risk: "safe",
    evidence: "plausible",
    max_preset: true,
    min_build: 22000,
    sources: [{ guide: "microsoft", ref: "News and interests policy" }],
    actions: [reg("HKLM\\SOFTWARE\\Policies\\Microsoft\\Dsh", "AllowNewsAndInterests", 0)],
  }),
  t({
    id: "debloat.hide_cortana_button",
    name: "Hide the Cortana taskbar button",
    category: "debloat",
    description: "Removes the Cortana button from the Windows 10 taskbar.",
    risk: "safe",
    evidence: "measured",
    max_preset: true,
    max_build: 19045,
    sources: [{ guide: "fr33thy", ref: "Taskbar" }],
    actions: [reg("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced", "ShowCortanaButton", 0)],
  }),

  // ---- manual ----
  t({
    id: "bios.enable_xmp_expo",
    name: "Enable the XMP / EXPO memory profile",
    category: "bios",
    description: "Runs your RAM at its rated speed and timings instead of the slow JEDEC default.",
    risk: "moderate",
    evidence: "measured",
    sources: [
      { guide: "calypto", ref: "BIOS > Memory" },
      { guide: "amitxv", ref: "BIOS > RAM" },
    ],
    manual_steps:
      "Restart and enter the BIOS (usually Del or F2 during boot).\nFind the memory settings (often under 'AI Tweaker', 'OC' or 'Extreme Tweaker').\nSet the profile to XMP / EXPO Profile 1.\nSave and exit. Run a memory test such as TestMem5 or OCCT if the PC behaves oddly.",
  }),
  t({
    id: "bios.resizable_bar",
    name: "Enable Resizable BAR",
    category: "bios",
    description: "Lets the CPU access the whole graphics memory at once, which helps some games.",
    risk: "safe",
    evidence: "measured",
    sources: [{ guide: "fr33thy", ref: "BIOS > ReBAR" }],
    manual_steps:
      "In the BIOS, enable 'Above 4G Decoding'.\nEnable 'Re-Size BAR Support'.\nCSM must be disabled (UEFI boot).\nSave and exit, then check NVIDIA Control Panel > System Information shows Resizable BAR: Yes.",
  }),
  t({
    id: "bios.disable_csm",
    name: "Boot in pure UEFI mode (disable CSM)",
    category: "bios",
    description: "Turns off legacy BIOS compatibility. Needed for Resizable BAR and Secure Boot.",
    risk: "moderate",
    evidence: "plausible",
    sources: [{ guide: "amitxv", ref: "BIOS > CSM" }],
    manual_steps:
      "Make sure Windows is installed on a GPT disk (Disk Management > disk properties > Volumes).\nIn the BIOS boot section, set CSM / Legacy support to Disabled.\nSave and exit. If Windows doesn't boot, turn CSM back on.",
  }),
  t({
    id: "bios.pbo_curve_optimizer",
    name: "Tune PBO and Curve Optimizer",
    category: "bios",
    description: "Lowers per-core voltage so the CPU can boost higher within the same power and heat budget.",
    risk: "advanced",
    evidence: "measured",
    notes: "Unstable values cause crashes that may only show up at idle or in specific games. Test thoroughly.",
    sources: [{ guide: "calypto", ref: "BIOS > PBO" }],
    manual_steps:
      "In the BIOS, open Precision Boost Overdrive and set it to Advanced.\nSet Curve Optimizer to All Cores, Negative, magnitude 10.\nBoot and run a per-core stability test (for example CoreCycler) for several hours.\nIf stable, lower in steps of 5; if not, raise the magnitude back.",
  }),
  t({
    id: "bios.disable_c_states",
    name: "Disable CPU C-states",
    category: "bios",
    description: "Keeps cores out of deep sleep to avoid wake-up latency.",
    risk: "advanced",
    evidence: "disputed",
    notes: "Much higher idle power and heat. Can lower boost clocks on Ryzen, which rely on idle cores to boost others.",
    sources: [{ guide: "calypto", ref: "BIOS > C-states" }],
    manual_steps: "In the BIOS, find Global C-state Control (AMD) or C-States (Intel).\nSet it to Disabled.\nSave and exit. Watch idle temperatures afterwards.",
  }),
  t({
    id: "bios.update_firmware",
    name: "Update the BIOS",
    category: "bios",
    description: "Newer firmware fixes memory compatibility, boost behaviour and security issues.",
    risk: "moderate",
    evidence: "measured",
    sources: [{ guide: "amitxv", ref: "BIOS > Updating" }],
    manual_steps:
      "Download the latest BIOS for your exact motherboard model from the manufacturer's website.\nCopy it to a FAT32 USB drive.\nUse the BIOS's built-in flash tool (EZ Flash, Q-Flash, M-Flash).\nDon't turn off the PC during the update. Re-apply XMP/EXPO afterwards.",
  }),
  t({
    id: "gpu.clean_driver_install",
    name: "Clean-install the graphics driver",
    category: "gpu",
    description: "Removes leftovers from old drivers and installs only the driver, without optional extras.",
    risk: "moderate",
    evidence: "plausible",
    sources: [
      { guide: "fr33thy", ref: "Drivers > GPU" },
      { guide: "amitxv", ref: "GPU driver" },
    ],
    manual_steps:
      "Download the latest driver from NVIDIA, AMD or Intel.\nDisconnect from the internet so Windows Update doesn't install its own driver.\nBoot into Safe Mode and run Display Driver Uninstaller.\nReboot and install the downloaded driver (choose 'Custom' and only the driver component).",
  }),
  t({
    id: "input.mouse_polling_rate",
    name: "Set mouse polling rate to 1000 Hz",
    category: "input",
    description: "1000 Hz reports mouse movement every millisecond, lowering input delay compared with 125-500 Hz.",
    risk: "safe",
    evidence: "measured",
    notes: "Don't go above 1000 Hz: 2000 Hz and up breaks or stutters some games and costs CPU time.",
    sources: [{ guide: "calypto", ref: "Input > Polling rate" }],
    manual_steps: "Open your mouse vendor's software (or the button on the mouse).\nSet the polling rate to 1000 Hz.\nTest with a polling-rate checker to confirm it's stable.",
  }),
];

const catalog: Catalog = { guides, tweaks };

// ---------- mutable mock state ----------

const now = () => Math.floor(Date.now() / 1000);
const byId = new Map(tweaks.map((tw) => [tw.id, tw]));
const OS_BUILD = 26300;
const FAILING_TWEAK = "network.disable_lso";

const status: Record<string, TweakStatus> = {};
for (const tw of tweaks) {
  if (tw.actions.length === 0) status[tw.id] = "manual";
  else if ((tw.min_build && OS_BUILD < tw.min_build) || (tw.max_build && OS_BUILD > tw.max_build)) status[tw.id] = "unsupported";
  else status[tw.id] = "not_applied";
}

let history: HistoryItem[] = [];
function journal(id: string, appliedAt: number) {
  const tw = byId.get(id)!;
  status[id] = "applied";
  history.push({
    tweak_id: id,
    name: tw.name,
    applied_at: appliedAt,
    reversible: !tw.actions.some((a) => a.kind === "appx_remove"),
  });
}
journal("power.ultimate_performance_plan", now() - 86400 * 3);
journal("services.disable_diagtrack", now() - 86400 * 3);
journal("gaming.disable_game_dvr", now() - 86400 * 3 + 40);
journal("privacy.disable_advertising_id", now() - 86400 * 3 + 40);
journal("debloat.remove_bing_news", now() - 86400 * 2);
journal("visual.disable_window_animations", now() - 3600 * 5);
// Already in the target state, but not changed by Leantune (not in the journal).
status["input.disable_mouse_acceleration"] = "applied";
status["gpu.hardware_accelerated_scheduling"] = "applied";
// Something else re-enabled one of the tasks.
status["privacy.disable_ceip_tasks"] = "partial";

let settings: AppSettings = {
  background_enabled: true,
  start_with_windows: true,
  restore_point_before_apply: true,
  autopilot: true,
  always_on_top: false,
  experimental: false,
  simple_level: "balanced",
  memory: {
    standby_cleaner: false,
    standby_min_mb: 1024,
    free_below_mb: 1024,
    poll_ms: 1000,
    exclusions: [],
    timer_enabled: false,
    timer_100ns: 5000,
    clean_areas: { working_sets: true, system_cache: true, modified_list: true, standby_low: true, standby_all: false, combine_pages: false, registry_cache: true },
    auto_clean_pct: 0,
    auto_clean_minutes: 0,
    tray_usage: false,
  },
  boost: { apps: {}, services: {}, purge_standby: true, power_plan: true, timer: true, efficiency_mode: true },
  network: { game_qos: false },
  sleep: { auto_sleep: true, auto_boost_games: true, strength: "gentle", bedtime: false, bedtime_minutes: 30 },
};

// ---- network (mock) ----

const netProviders: DnsProvider[] = [
  { id: "cloudflare", name: "Cloudflare", v4: ["1.1.1.1", "1.0.0.1"], v6: ["2606:4700:4700::1111", "2606:4700:4700::1001"], note: "Fast almost everywhere; deletes query logs within 25 hours." },
  { id: "google", name: "Google Public DNS", v4: ["8.8.8.8", "8.8.4.4"], v6: ["2001:4860:4860::8888", "2001:4860:4860::8844"], note: "Very reliable; keeps some logs longer." },
  { id: "quad9", name: "Quad9", v4: ["9.9.9.9", "149.112.112.112"], v6: ["2620:fe::fe", "2620:fe::9"], note: "Non-profit; blocks known malware domains." },
  { id: "opendns", name: "OpenDNS", v4: ["208.67.222.222", "208.67.220.220"], v6: ["2620:119:35::35", "2620:119:53::53"], note: "Cisco; long-running and stable." },
];
let netDns: string[] = ["192.168.1.254"];
let netChanged: Record<string, DnsBackup> = {};
const jitterMs = (base: number, spread: number) => base + Math.random() * spread;

// Network filters on the mock "Ethernet 2": ExitLag's breaks RSS until it's off.
const ADAPTER = "Ethernet 2";
const NIC = "Realtek PCIe 5GbE Family Controller";
let filtersOn: NetBinding[] = [
  { component_id: "oracle_VBoxNetLwf", display_name: "VirtualBox NDIS6 Bridged Networking Driver" },
  { component_id: "nt_ndextlag", display_name: "ExitLag LightWeight Filter" },
];
let filtersOff: UnboundFilter[] = [];

function mockFilters(): FiltersOverview {
  return {
    adapters: [
      {
        adapter: ADAPTER,
        description: NIC,
        active: filtersOn.map((b) => ({ ...b })),
        off_by_leantune: filtersOff.map((f) => ({ ...f })),
        known_breakers: filtersOn.filter((b) => b.component_id === "nt_ndextlag").map((b) => b.component_id),
      },
    ],
    off_elsewhere: [],
    error: null,
    dry_run: false,
  };
}

function mockStutter(): StutterReport {
  const broken = filtersOn.some((b) => b.component_id === "nt_ndextlag");
  const rssApplied = status["network.rss_base_cpu"] === "applied";
  const findings: Finding[] = [];
  if (broken) {
    findings.push(
      {
        id: `rss_broken:${ADAPTER}`,
        severity: "high",
        title: `RSS isn't working on ${ADAPTER}: all network traffic lands on one core`,
        detail:
          "The ExitLag network filter attached to this adapter stops RSS from running, so all network traffic is processed on one CPU core. While something downloads (or an online game is busy) that core is swamped and mouse input queued behind it stutters. Turning the filter off brings RSS back immediately.",
        evidence: [
          `${NIC}: RSS is enabled with 8 queues but has no CPUs assigned`,
          "Third-party network filters attached: VirtualBox NDIS6 Bridged Networking Driver (oracle_VBoxNetLwf), ExitLag LightWeight Filter (nt_ndextlag)",
        ],
        fix: { kind: "unbind", adapter: ADAPTER, component_ids: ["nt_ndextlag"] },
        fix_label: "Turn off the ExitLag filter",
        caveat:
          "ExitLag may not route your games through its servers without its filter. If you need it, turn the filter back on from the Network page (Network filters) while you use it.",
      },
      {
        id: `nic_one_core:${NIC}`,
        severity: "high",
        title: `All of ${NIC}'s network work is on CPU 0`,
        detail:
          "Right now one core handles nearly every packet this adapter receives. When traffic is heavy that core can't keep up and input handled on it (mouse, keyboard) stutters. See the RSS finding for the fix.",
        evidence: ["CPU 0: 4260 network DPCs/s (100% of the adapter's)", "CPU 0 driver time: 93%"],
        fix: null,
        fix_label: null,
        caveat: null,
      },
      {
        id: "dpc_hot",
        severity: "high",
        title: "CPU 0 spends 93% of its time in driver work",
        detail:
          "Drivers (network, storage, USB, audio, graphics) do their urgent work in interrupts and DPCs, which run ahead of every program. A core this busy delays everything queued on it, which feels like mouse stutter and frame-time spikes. If a network finding is shown above, that's the cause; otherwise check for driver updates and what was busy while the check ran.",
        evidence: ["CPU 0: 90% DPC, 3% interrupts"],
        fix: null,
        fix_label: null,
        caveat: null,
      },
    );
  } else if (!rssApplied) {
    findings.push({
      id: `rss_cpu0:${ADAPTER}`,
      severity: "low",
      title: `${ADAPTER} processes network traffic on CPU 0`,
      detail:
        "CPU 0 already handles most other drivers' work, including many USB controllers. Starting RSS at CPU 2 keeps network work off CPU 0 and its Hyper-Threading sibling, so downloads can't delay mouse input there.",
      evidence: ["RSS CPUs now: 0, 4, 6, 8, 10"],
      fix: { kind: "tweaks", ids: ["network.rss_base_cpu"] },
      fix_label: "Move RSS off CPU 0",
      caveat: "The adapter restarts to apply it (a few seconds offline), or it applies at the next restart.",
    });
  }
  if (!broken) {
    findings.push({
      id: "live_ok",
      severity: "info",
      title: "Driver work is spread out well",
      detail: "Over 2 s of live network traffic no core was swamped by driver work.",
      evidence: [],
      fix: null,
      fix_label: null,
      caveat: null,
    });
  }
  const order: Record<string, number> = { high: 0, medium: 1, low: 2, info: 3 };
  findings.sort((a, b) => order[a.severity] - order[b.severity]);
  return { findings, is_admin: true, live_seconds: 2.1, filters: mockFilters(), errors: [] };
}

function mockNetOverview(): NetOverview {
  return {
    adapters: [
      { id: "{6B29FC40-CA47-1067-B31D-00DD010662DA}", name: "Ethernet 2", description: "Intel(R) Ethernet Controller I226-V", kind: "ethernet", link_speed_bps: 1_000_000_000, ipv4: ["192.168.1.252"], ipv6: [], gateways: ["192.168.1.254"], dns_servers: [...netDns] },
    ],
    adapters_error: null,
    providers: netProviders,
    dns_changed: { ...netChanged },
    qos_policies: settings.network.game_qos ? ["cs2.exe", "VALORANT-Win64-Shipping.exe"] : [],
    qos_error: null,
    dry_run: false,
  };
}

// ---- boost (mock) ----

const MB_ = 1024 * 1024;
const boostApps: Omit<BoostApp, "selected">[] = [
  { key: "chrome.exe", name: "chrome.exe", path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", processes: 18, private_bytes: 3665 * MB_, has_window: true, packaged: false, protected: null },
  { key: "steam.exe", name: "steam.exe", path: "C:\\Program Files (x86)\\Steam\\steam.exe", processes: 9, private_bytes: 1253 * MB_, has_window: false, packaged: false, protected: "launcher" },
  { key: "discord.exe", name: "Discord.exe", path: "C:\\Users\\you\\AppData\\Local\\Discord\\app-1.0\\Discord.exe", processes: 6, private_bytes: 1089 * MB_, has_window: false, packaged: false, protected: "voice" },
  { key: "ms-teams.exe", name: "ms-teams.exe", path: "C:\\Program Files\\WindowsApps\\MSTeams\\ms-teams.exe", processes: 5, private_bytes: 640 * MB_, has_window: false, packaged: true, protected: null },
  { key: "onedrive.exe", name: "OneDrive.exe", path: "C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe", processes: 2, private_bytes: 182 * MB_, has_window: false, packaged: false, protected: null },
  { key: "spotify.exe", name: "Spotify.exe", path: "C:\\Users\\you\\AppData\\Roaming\\Spotify\\Spotify.exe", processes: 6, private_bytes: 410 * MB_, has_window: false, packaged: false, protected: null },
  { key: "widgets.exe", name: "Widgets.exe", path: "C:\\Program Files\\WindowsApps\\WebExperience\\Widgets.exe", processes: 1, private_bytes: 96 * MB_, has_window: false, packaged: true, protected: null },
  { key: "adobecollabsync.exe", name: "AdobeCollabSync.exe", path: "C:\\Program Files\\Adobe\\Acrobat DC\\Acrobat\\AdobeCollabSync.exe", processes: 2, private_bytes: 38 * MB_, has_window: false, packaged: false, protected: null },
  { key: "obs64.exe", name: "obs64.exe", path: "C:\\Program Files\\obs-studio\\bin\\64bit\\obs64.exe", processes: 3, private_bytes: 311 * MB_, has_window: true, packaged: false, protected: "overlay" },
  { key: "lghub.exe", name: "lghub.exe", path: "C:\\Program Files\\LGHUB\\lghub.exe", processes: 4, private_bytes: 205 * MB_, has_window: false, packaged: false, protected: "peripheral" },
  { key: "powershell.exe", name: "powershell.exe", path: "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", processes: 2, private_bytes: 74 * MB_, has_window: true, packaged: false, protected: "work" },
  { key: "msi_lan_manager_tool.exe", name: "MSI_LAN_Manager_Tool.exe", path: "C:\\Program Files\\MSI\\LAN Manager\\MSI_LAN_Manager_Tool.exe", processes: 1, private_bytes: 102 * MB_, has_window: false, packaged: false, protected: "elevated" },
];
const KEEP_DEFAULT = new Set(["spotify.exe"]);
const boostServices: Omit<BoostService, "selected">[] = [
  { name: "SysMain", key: "sysmain", display_name: "SysMain", recommended: true, protected: null },
  { name: "WSearch", key: "wsearch", display_name: "Windows Search", recommended: true, protected: null },
  { name: "Spooler", key: "spooler", display_name: "Print Spooler", recommended: true, protected: null },
  { name: "DiagTrack", key: "diagtrack", display_name: "Connected User Experiences and Telemetry", recommended: true, protected: null },
  { name: "wuauserv", key: "wuauserv", display_name: "Windows Update", recommended: true, protected: null },
  { name: "LanmanServer", key: "lanmanserver", display_name: "Server", recommended: false, protected: null },
  { name: "QWAVE", key: "qwave", display_name: "Quality Windows Audio Video Experience", recommended: false, protected: null },
  { name: "Audiosrv", key: "audiosrv", display_name: "Windows Audio", recommended: false, protected: "audio" },
  { name: "Dnscache", key: "dnscache", display_name: "DNS Client", recommended: false, protected: "network" },
  { name: "vgc", key: "vgc", display_name: "vgc", recommended: false, protected: "anti_cheat" },
  { name: "NVDisplay.ContainerLocalSystem", key: "nvdisplay.containerlocalsystem", display_name: "NVIDIA Display Container LS", recommended: false, protected: "gpu" },
];
let boostStatus: BoostStatus = { active: false, busy: false, manual: false, profiles: [], session: null, dry_run: false };

function mockBoostScan(): BoostScan {
  const b = settings.boost;
  return {
    apps: boostApps.map((a) => ({
      ...a,
      selected: !a.protected && (b.apps[a.key] ?? (!a.has_window && !KEEP_DEFAULT.has(a.key))),
    })),
    services: boostServices.map((s) => ({ ...s, selected: !s.protected && (b.services[s.key] ?? s.recommended) })),
    status: { ...boostStatus },
  };
}

async function mockBoostStart(): Promise<BoostStatus> {
  if (!boostStatus.active) {
    await new Promise((r) => setTimeout(r, 900));
    const scan = mockBoostScan();
    const apps = scan.apps.filter((a) => a.selected);
    boostStatus = {
      active: true,
      busy: false,
      manual: true,
      profiles: [],
      dry_run: false,
      session: {
        started_at: Math.floor(Date.now() / 1000),
        dry_run: false,
        closed_apps: apps.map((a) => ({ name: a.name, path: a.path ?? "", command_line: null, relaunch: !a.packaged })),
        stopped_services: scan.services.filter((s) => s.selected).map((s) => s.name),
        freed_bytes: apps.reduce((n, a) => n + a.private_bytes, 0) + 2.1 * 1024 * MB_,
        problems: [],
        power_plan: settings.boost.power_plan ? "Ultimate Performance" : null,
        power_plan_guid: null,
        power_plan_before: null,
        throttled: settings.boost.efficiency_mode
          ? [
              { pid: 7101, name: "OneDrive.exe", created: 1, priority_class: 32 },
              { pid: 7102, name: "OneDrive.exe", created: 1, priority_class: 32 },
            ]
          : [],
        timer: settings.boost.timer,
      },
    };
  }
  boostStatus.manual = true;
  return { ...boostStatus };
}

// ---- sleep mode (mock) ----

const SLEEP_OFF: SleepStatus = {
  active: false,
  busy: false,
  manual: false,
  auto: false,
  reason: null,
  session: null,
  detected: { game: null, video: "YouTube", quiet_secs: 0 },
  note: null,
  bedtime_armed: false,
  dry_run: false,
};
let sleepStatus: SleepStatus = { ...SLEEP_OFF };

async function mockSleepStart(): Promise<SleepStatus> {
  if (!sleepStatus.active) {
    await new Promise((r) => setTimeout(r, 700));
    if (boostStatus.active) boostStatus = { active: false, busy: false, manual: false, profiles: [], session: null, dry_run: false };
    const strength = settings.sleep.strength;
    const set = (setting: string, before: number, value: number) => ({
      scheme: "381b4222-f694-41f0-9685-ff5bb260df2e",
      subgroup: "54533251-82be-4824-96c1-47b60b740d00",
      setting,
      before: [before, before] as [number, number],
      set: [value, value] as [number, number],
    });
    sleepStatus = {
      ...sleepStatus,
      active: true,
      bedtime_armed: true,
      session: {
        started_at: Math.floor(Date.now() / 1000),
        dry_run: false,
        strength,
        power: {
          plan_before: "e9a42b02-d5df-448d-aa00-03f14749eb61",
          plan: "381b4222-f694-41f0-9685-ff5bb260df2e",
          settings: [
            set("be337238-0d82-4146-a960-4f3749d470c7", 2, 0),
            ...(strength === "stronger" ? [set("bc5038f7-23e0-4960-96da-33abaf5935ec", 100, 70)] : []),
          ],
        },
        throttled: [
          { pid: 7101, name: "OneDrive.exe", created: 1, priority_class: 32 },
          { pid: 7203, name: "PhoneExperienceHost.exe", created: 1, priority_class: 32 },
        ],
        problems: [],
      },
    };
  }
  sleepStatus.manual = true;
  return { ...sleepStatus };
}

// ---- memory (mock) ----

const MBYTES = 1024 ** 2;
const MEM_GB = 1024 ** 3;
let memCleans = 0;
let memLastClean: number | null = null;
let memLastReport: CleanReport | null = null;
const mem = { free: 0.9 * MEM_GB, standby: 10.2 * MEM_GB, modified: 0.16 * MEM_GB, purges: 0, lastPurge: null as number | null, lastFreed: 0, freedTotal: 0 };

function mockMemoryStatus(): MemoryStatus {
  // The cache slowly refills, eating free memory, like a real PC under load.
  const grow = Math.min(mem.free - 0.3 * MEM_GB, Math.random() * 40 * MBYTES);
  if (grow > 0) {
    mem.free -= grow;
    mem.standby += grow;
  }
  const m = settings.memory;
  if (m.standby_cleaner && mem.standby >= m.standby_min_mb * MBYTES && mem.free < m.free_below_mb * MBYTES) mockPurge();
  const total = 31 * MEM_GB;
  const held = m.timer_enabled ? m.timer_100ns : null;
  return {
    stats: { total_bytes: total, free_bytes: mem.free, standby_bytes: mem.standby, modified_bytes: mem.modified, available_bytes: mem.free + mem.standby },
    stats_error: null,
    timer: { coarsest: 156250, finest: 5000, current: held ?? 10000 },
    timer_held: held,
    purges: mem.purges,
    last_purge: mem.lastPurge,
    last_freed_bytes: mem.lastFreed,
    freed_total_bytes: mem.freedTotal,
    paused_for: null,
    last_error: null,
    dry_run: false,
    cleans: memCleans,
    last_clean: memLastClean,
    last_clean_report: memLastReport,
  };
}

function mockClean(): CleanReport {
  const a = settings.memory.clean_areas;
  const names: [keyof CleanAreas, string][] = [
    ["working_sets", "working sets"],
    ["system_cache", "system file cache"],
    ["modified_list", "modified page list"],
    ["standby_all", "standby list"],
    ["combine_pages", "combine memory pages"],
    ["registry_cache", "registry cache"],
  ];
  const done = names.filter(([k]) => a[k]).map(([, n]) => n);
  if (a.standby_low && !a.standby_all) done.splice(3, 0, "low-priority standby list");
  const freed = (a.standby_all ? mem.standby * 0.9 : mem.standby * 0.2) + (a.working_sets ? 1.4 * MEM_GB : 0);
  mem.standby = Math.max(0.2 * MEM_GB, mem.standby - freed);
  mem.free += freed;
  memCleans++;
  memLastClean = Math.floor(Date.now() / 1000);
  memLastReport = { freed_bytes: freed, done, failed: [] };
  return memLastReport;
}

// ---- MSI (mock) ----

const msiDevices: MsiDevice[] = [
  { instance_id: "PCI\\VEN_10DE&DEV_2206\\4&1&0&0008", name: "NVIDIA GeForce RTX 3080", class: "display", msi_setting: 1, message_limit: 1, priority: "undefined", mode: "msi", interrupts: 1, locked: false },
  { instance_id: "PCI\\VEN_10EC&DEV_8126\\4&2&0&00E0", name: "Realtek PCIe 5GbE Family Controller", class: "net", msi_setting: 1, message_limit: 32, priority: "undefined", mode: "msi", interrupts: 32, locked: false },
  { instance_id: "PCI\\VEN_1022&DEV_15B6\\4&3&0&0041", name: "AMD USB 3.10 eXtensible Host Controller - 1.20 (Microsoft)", class: "usb", msi_setting: 1, message_limit: null, priority: "undefined", mode: "msi", interrupts: 8, locked: false },
  { instance_id: "PCI\\VEN_1022&DEV_15E3\\4&4&0&0641", name: "High Definition Audio Controller", class: "audio", msi_setting: 0, message_limit: null, priority: "undefined", mode: "line_based", interrupts: 1, locked: false },
  { instance_id: "PCI\\VEN_144D&DEV_A80A\\4&5&0&00E8", name: "Standard NVM Express Controller", class: "storage", msi_setting: 1, message_limit: 2048, priority: "high", mode: "msi", interrupts: 13, locked: true },
];
let msiChanged: string[] = [];
let msiRestart = false;
const msiOriginal = new Map<string, MsiDevice>();

function mockPurge(): number {
  const freed = mem.standby * 0.92;
  mem.standby -= freed;
  mem.free += freed;
  mem.purges++;
  mem.lastPurge = Math.floor(Date.now() / 1000);
  mem.lastFreed = freed;
  mem.freedTotal += freed;
  return freed;
}

// ---- autopilot (mock) ----

const nowSecs = () => Math.floor(Date.now() / 1000);
let autopilot: AutopilotStatus = {
  enabled: true,
  dry_run: false,
  running: false,
  last_run: nowSecs() - 2 * 3600,
  last_cleanup: nowSecs() - 3 * 86400,
  next_run: nowSecs() + 4 * 3600,
  managed_ids: [],
  applied_last_run: [],
  failed_last_run: [],
  freed_bytes_last_cleanup: 3_412_000_000,
  reboot_pending: true,
  battery_device: false,
  blocked: [{ id: "privacy.disable_ceip_tasks", error: "changing \\Microsoft\\Windows\\...: Access is denied." }],
  undoable_ids: [],
  excluded: [],
};
const autopilotListeners = new Set<(s: AutopilotStatus) => void>();

export function onMockAutopilot(handler: (s: AutopilotStatus) => void): () => void {
  autopilotListeners.add(handler);
  return () => autopilotListeners.delete(handler);
}

function mockAutopilotIds(): string[] {
  return tweaks.filter(
    (t) => t.recommended && t.actions.length > 0 && (t.risk === "safe" || t.risk === "moderate") && !t.actions.some((a) => a.kind === "appx_remove"),
  ).map((t) => t.id);
}

function autopilotSnapshot(): AutopilotStatus {
  if (!autopilot.managed_ids.length) {
    autopilot.managed_ids = mockAutopilotIds();
    autopilot.applied_last_run = autopilot.managed_ids.slice(0, 3);
  }
  const inJournal = (id: string) => history.some((h) => h.tweak_id === id);
  return {
    ...autopilot,
    enabled: settings.autopilot,
    next_run: settings.autopilot ? autopilot.next_run : null,
    managed_ids: autopilot.managed_ids.filter((id) => !autopilot.excluded.includes(id)),
    undoable_ids: mockAutopilotIds().filter(inJournal),
  };
}

function noteRevert(r: OperationReport): OperationReport {
  const set = mockAutopilotIds();
  for (const id of r.succeeded) if (set.includes(id) && !autopilot.excluded.includes(id)) autopilot.excluded.push(id);
  return r;
}

async function mockAutopilotPass() {
  autopilot.running = true;
  autopilotListeners.forEach((h) => h(autopilotSnapshot()));
  await delay(1800);
  const pending = autopilot.managed_ids.filter(
    (id) => status[id] !== "applied" && status[id] !== "unsupported" && !autopilot.excluded.includes(id),
  );
  for (const id of pending) journal(id, nowSecs());
  autopilot = { ...autopilot, running: false, last_run: nowSecs(), last_cleanup: nowSecs(), next_run: nowSecs() + 6 * 3600, applied_last_run: pending, freed_bytes_last_cleanup: 412_000_000 };
  autopilotListeners.forEach((h) => h(autopilotSnapshot()));
}
let restorePointMade = false;

let profiles: GameProfile[] = [
  {
    id: "p-cs2",
    name: "Counter-Strike 2",
    executables: ["cs2.exe"],
    tweak_ids: ["power.disable_core_parking", "gaming.mmcss_games_priority"],
    gpu: { core_offset_mhz: 90, mem_offset_mhz: 500, power_limit_pct: 105 },
    priority: "high",
    enabled: true, boost: false,
  },
];

const GB = 1024 ** 3;
const MB = 1024 ** 2;
let cleanup: CleanupTarget[] = [
  {
    id: "user_temp",
    name: "Your temporary files",
    description: "Files programs left in your temp folder. Files in use are skipped.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\Users\\Alex\\AppData\\Local\\Temp"],
    bytes: Math.round(2.31 * GB),
    files: 8412,
  },
  {
    id: "windows_temp",
    name: "Windows temporary files",
    description: "System-wide temp folder used by installers and services.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\Windows\\Temp"],
    bytes: Math.round(412 * MB),
    files: 1290,
  },
  {
    id: "directx_shader_cache",
    name: "DirectX shader cache",
    description: "Compiled shaders. Rebuilt automatically; the first launch of each game may stutter briefly.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\Users\\Alex\\AppData\\Local\\D3DSCache"],
    bytes: Math.round(684 * MB),
    files: 233,
  },
  {
    id: "nvidia_shader_cache",
    name: "NVIDIA shader caches",
    description: "DirectX, OpenGL and driver shader caches. Rebuilt automatically as you play.",
    risk: "safe",
    permanent: false,
    paths: [
      "C:\\Users\\Alex\\AppData\\Local\\NVIDIA\\DXCache",
      "C:\\Users\\Alex\\AppData\\Local\\NVIDIA\\GLCache",
      "C:\\ProgramData\\NVIDIA Corporation\\NV_Cache",
    ],
    bytes: Math.round(1.72 * GB),
    files: 3021,
  },
  {
    id: "windows_update_download",
    name: "Windows Update downloads",
    description: "Update packages that were already installed. Windows downloads them again if needed.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\Windows\\SoftwareDistribution\\Download"],
    bytes: Math.round(1.05 * GB),
    files: 512,
  },
  {
    id: "delivery_optimization",
    name: "Delivery Optimization cache",
    description: "Update pieces kept to share with other PCs.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\Windows\\ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache"],
    bytes: Math.round(318 * MB),
    files: 41,
  },
  {
    id: "error_reports",
    name: "Windows Error Reporting files",
    description: "Crash reports queued for or already sent to Microsoft.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\ProgramData\\Microsoft\\Windows\\WER\\ReportArchive", "C:\\ProgramData\\Microsoft\\Windows\\WER\\ReportQueue"],
    bytes: Math.round(96 * MB),
    files: 77,
  },
  {
    id: "thumbnail_cache",
    name: "Thumbnail cache",
    description: "Explorer's cached previews. Rebuilt when you open folders again.",
    risk: "safe",
    permanent: false,
    paths: ["C:\\Users\\Alex\\AppData\\Local\\Microsoft\\Windows\\Explorer"],
    bytes: Math.round(152 * MB),
    files: 18,
  },
  {
    id: "crash_dumps",
    name: "Crash dumps",
    description: "Memory dumps from crashed programs and blue screens. Useful only if you're debugging a crash.",
    risk: "moderate",
    permanent: false,
    paths: ["C:\\Users\\Alex\\AppData\\Local\\CrashDumps", "C:\\Windows\\Minidump"],
    bytes: Math.round(845 * MB),
    files: 9,
  },
  {
    id: "recycle_bin",
    name: "Recycle Bin",
    description: "Files you deleted earlier. Emptying it can't be undone.",
    risk: "moderate",
    permanent: true,
    paths: ["All drives"],
    bytes: Math.round(3.4 * GB),
    files: 1764,
  },
];

const gpus: GpuInfo[] = [
  {
    index: 0,
    vendor: "nvidia",
    name: "NVIDIA GeForce RTX 3080",
    driver_version: "591.44",
    oc_supported: true,
    limits: {
      core_offset_mhz: { min: -500, max: 250 },
      mem_offset_mhz: { min: -1000, max: 1500 },
      power_limit_pct: { min: 31, max: 115 },
    },
    unsupported_reason: null,
  },
  {
    index: 1,
    vendor: "amd",
    name: "AMD Radeon(TM) Graphics",
    driver_version: "32.0.21025.1010",
    oc_supported: false,
    limits: null,
    unsupported_reason: "Overclocking isn't available for integrated Radeon graphics.",
  },
];
const gpuSettings: GpuSettings[] = [
  { core_offset_mhz: 0, mem_offset_mhz: 0, power_limit_pct: 100 },
  { core_offset_mhz: 0, mem_offset_mhz: 0, power_limit_pct: null },
];
const tele = { core: 1410, mem: 9502, temp: 46, power: 92, usage: 14, fan: 34 };

// ---------- helpers ----------

function delay(ms: number) {
  return new Promise((r) => setTimeout(r, ms));
}

function currentOf(a: Action): string {
  switch (a.kind) {
    case "registry":
      if (a.path.includes("\\Policies\\")) return "(not set)";
      if (typeof a.value === "number") return a.value === 0 ? "1 (dword)" : "(not set)";
      return a.value === "1" ? '"0" (string)' : '"1" (string)';
    case "device_registry":
      return "(not set) on 1 device";
    case "registry_delete":
      return "exists";
    case "service":
      return a.name === "wuauserv" || a.name === "WSearch" ? "automatic" : "manual";
    case "scheduled_task":
      return "enabled";
    case "bcdedit":
      return "(not set)";
    case "power_scheme":
      return "Balanced (381b4222-f694-41f0-9685-ff5bb260df2e)";
    case "powercfg_setting":
      return "AC 1, DC 1";
    case "command":
      return a.check ? "not detected" : "unknown (can't be checked)";
    case "appx_remove":
      return "installed";
  }
}

function targetOf(a: Action): string {
  switch (a.kind) {
    case "registry":
    case "device_registry":
      return `${typeof a.value === "string" ? JSON.stringify(a.value) : a.value} (${a.type})`;
    case "registry_delete":
      return "deleted";
    case "service":
      return a.start;
    case "scheduled_task":
      return a.enabled ? "enabled" : "disabled";
    case "bcdedit":
      return a.value ?? "(deleted)";
    case "power_scheme":
      return a.scheme === "ultimate" ? "Ultimate Performance (e9a42b02-d5df-448d-aa00-03f14749eb61)" : a.scheme;
    case "powercfg_setting":
      return `AC ${a.ac}${a.dc !== null ? `, DC ${a.dc}` : ""}`;
    case "command":
      return a.check ? `output contains "${a.check.expect_contains}"` : "applied";
    case "appx_remove":
      return "removed";
  }
}

function emptyReport(): OperationReport {
  return { succeeded: [], skipped: [], failed: [], reboot_required: false, restore_point_created: false, warnings: [] };
}

function revertIds(ids: string[]): OperationReport {
  const r = emptyReport();
  for (const id of ids) {
    const h = history.find((x) => x.tweak_id === id);
    if (!h) {
      r.skipped.push(id);
      continue;
    }
    if (!h.reversible) {
      r.failed.push({ id, error: "Removed Store apps can't be restored by Leantune. Reinstall it from the Microsoft Store." });
      continue;
    }
    history = history.filter((x) => x.tweak_id !== id);
    status[id] = "not_applied";
    r.succeeded.push(id);
    if (byId.get(id)?.requires_reboot) r.reboot_required = true;
  }
  return r;
}

function clamp(v: number, lo: number, hi: number) {
  return Math.min(hi, Math.max(lo, v));
}

function walk(v: number, target: number, jitter: number, lo: number, hi: number) {
  return clamp(v + (target - v) * 0.25 + (Math.random() - 0.5) * jitter, lo, hi);
}


// ---------- startup apps ----------

const startupItems: StartupItem[] = (
  [
    { id: "user_run:Discord", name: "Discord", source: "user_run", command: '"C:\\Users\\you\\AppData\\Local\\Discord\\Update.exe" --processStart Discord.exe', enabled: true, info: { path: "C:\\Users\\you\\AppData\\Local\\Discord\\Update.exe", exists: true, publisher: "Discord Inc.", description: "Discord" }, keep: null, locked: false },
    { id: "user_run:Steam", name: "Steam", source: "user_run", command: '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', enabled: true, info: { path: "C:\\Program Files (x86)\\Steam\\steam.exe", exists: true, publisher: "Valve Corporation", description: "Steam" }, keep: null, locked: false },
    { id: "user_run:OneDrive", name: "OneDrive", source: "user_run", command: '"C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe" /background', enabled: false, info: { path: "C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe", exists: true, publisher: "Microsoft Corporation", description: "Microsoft OneDrive" }, keep: null, locked: false },
    { id: "user_run:EpicGamesLauncher", name: "EpicGamesLauncher", source: "user_run", command: '"C:\\Program Files (x86)\\Epic Games\\Launcher\\Portal\\Binaries\\Win64\\EpicGamesLauncher.exe" -silent', enabled: true, info: { path: "C:\\Program Files (x86)\\Epic Games\\Launcher\\Portal\\Binaries\\Win64\\EpicGamesLauncher.exe", exists: true, publisher: "Epic Games, Inc.", description: "EpicGamesLauncher" }, keep: null, locked: false },
    { id: "machine_run:RtkAudUService", name: "RtkAudUService", source: "machine_run", command: '"C:\\Windows\\System32\\DriverStore\\FileRepository\\realtekservice.inf_amd64\\RtkAudUService64.exe" -background', enabled: true, info: { path: "C:\\Windows\\System32\\DriverStore\\FileRepository\\realtekservice.inf_amd64\\RtkAudUService64.exe", exists: true, publisher: "Realtek Semiconductor", description: "Realtek HD Audio Universal Service" }, keep: "audio", locked: false },
    { id: "machine_run:SecurityHealth", name: "SecurityHealth", source: "machine_run", command: "%windir%\\system32\\SecurityHealthSystray.exe", enabled: true, info: { path: "C:\\Windows\\system32\\SecurityHealthSystray.exe", exists: true, publisher: "Microsoft Corporation", description: "Windows Security notification icon" }, keep: "windows", locked: true },
    { id: "machine_run32:Logitech Download Assistant", name: "Logitech Download Assistant", source: "machine_run32", command: "C:\\Windows\\system32\\rundll32.exe C:\\Windows\\System32\\LogiLDA.dll,LogiFetch", enabled: true, info: { path: "C:\\Windows\\System32\\LogiLDA.dll", exists: true, publisher: "Logitech, Inc.", description: "Logitech Download Assistant" }, keep: "peripheral", locked: false },
    { id: "user_folder:OldTool.lnk", name: "OldTool.lnk", source: "user_folder", command: "C:\\Users\\you\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\OldTool.lnk", enabled: true, info: { path: "C:\\Program Files\\OldTool\\oldtool.exe", exists: false, publisher: null, description: null }, keep: null, locked: false },
  ] satisfies StartupItem[]
).sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
const startupOriginal = new Map<string, boolean>();
const startupOverview = (): StartupOverview => ({ items: structuredClone(startupItems), changed: [...startupOriginal.keys()], dry_run: false });



// ---------- new PC setup ----------

const mockApps = [
  ["Valve.Steam", "Steam", "launchers", null, true],
  ["EpicGames.EpicGamesLauncher", "Epic Games Launcher", "launchers", null, false],
  ["Blizzard.BattleNet", "Battle.net", "launchers", null, false],
  ["ElectronicArts.EADesktop", "EA app", "launchers", null, false],
  ["Discord.Discord", "Discord", "chat", null, false],
  ["Google.Chrome", "Google Chrome", "browsers", null, true],
  ["Mozilla.Firefox", "Mozilla Firefox", "browsers", null, false],
  ["OBSProject.OBSStudio", "OBS Studio", "streaming", "Record or stream your games.", false],
  ["Guru3D.Afterburner", "MSI Afterburner", "monitoring", "FPS and temperature overlay, fan curves. Works with any brand of card.", false],
  ["REALiX.HWiNFO", "HWiNFO", "monitoring", "Every sensor in the PC: temperatures, clocks, voltages.", false],
  ["Logitech.GHUB", "Logitech G HUB", "peripherals", null, false],
  ["Microsoft.VCRedist.2015+.x64", "Visual C++ Redistributable (x64)", "runtimes", "Many games need it.", true],
  ["7zip.7zip", "7-Zip", "utilities", null, false],
].map(([id, name, group, note, installed]) => ({ id, name, group, note, installed })) as AppsReport["apps"];

const mockDisplays: DisplayInfo[] = [
  { device: "\\\\.\\DISPLAY1", name: "Generic PnP Monitor", width: 2560, height: 1440, hz: 60, max_hz: 240 },
  { device: "\\\\.\\DISPLAY2", name: "Generic PnP Monitor", width: 1920, height: 1080, hz: 165, max_hz: 165 },
];

function mockDrivers(online: boolean): DriversReport {
  const msi = { name: "MSI", url: "https://www.msi.com/support/download", how: 'Search for "B850 GAMING PLUS WIFI (MS-7E56)" there and download the network (LAN / Wi-Fi) driver.' };
  const items: DriverItem[] = [
    { device: { class: "display", name: "Microsoft Basic Display Adapter", manufacturer: "(Standard display types)", driver_version: "10.0.26100.1", driver_date: "2006-06-21", hardware_id: "PCI\\VEN_1002&DEV_13C0" }, version: "10.0.26100.1", source: { name: "AMD", url: "https://www.amd.com/en/support/download/drivers.html", how: "Use AMD's auto-detect tool, or pick your Radeon card, and install AMD Software: Adrenalin Edition." }, latest: null, update_available: null, generic: true, windows_update: null, checked_with: null, check_note: null },
    { device: { class: "media", name: "High Definition Audio Device", manufacturer: "Microsoft", driver_version: "10.0.26100.9818", driver_date: "2026-10-25", hardware_id: "HDAUDIO\\FUNC_01&VEN_10EC&DEV_0897" }, version: "10.0.26100.9818", source: { ...msi, how: msi.how.replace("the network (LAN / Wi-Fi) driver", "the audio driver") }, latest: null, update_available: null, generic: true, windows_update: null, checked_with: null, check_note: null },
    { device: { class: "display", name: "NVIDIA GeForce RTX 3080", manufacturer: "NVIDIA", driver_version: "32.0.16.2114", driver_date: "2026-10-27", hardware_id: "PCI\\VEN_10DE&DEV_2206" }, version: "621.14", source: { name: "NVIDIA", url: "https://www.nvidia.com/en-us/drivers/", how: "Get the Game Ready driver for your card, or the NVIDIA app, which keeps it updated." },
      latest: online ? { name: "GeForce Game Ready Driver", version: "621.47", date: "2026-12-01", download_url: "https://us.download.nvidia.com/Windows/621.47/621.47-desktop-win10-win11-64bit-international-dch-whql.exe", details_url: "https://www.nvidia.com/en-us/drivers/details/288950/" } : null,
      update_available: online ? true : null, generic: false, windows_update: null, checked_with: online ? "NVIDIA" : null, check_note: null },
    { device: { class: "net", name: "Realtek PCIe 5GbE Family Controller", manufacturer: "Realtek", driver_version: "10.79.50.1003", driver_date: "2025-10-03", hardware_id: "PCI\\VEN_10EC&DEV_8126" }, version: "10.79.50.1003", source: msi, latest: null, update_available: null, generic: false, windows_update: null, checked_with: null, check_note: null },
    { device: { class: "bluetooth", name: "Qualcomm FastConnect 7800 Dual Bluetooth Adapter", manufacturer: "Qualcomm", driver_version: "3.0.0.909", driver_date: "2023-07-04", hardware_id: "USB\\VID_0489" }, version: "3.0.0.909", source: { ...msi, how: msi.how.replace("the network (LAN / Wi-Fi) driver", "the Bluetooth driver") }, latest: null, update_available: null, generic: false, windows_update: null, checked_with: null, check_note: null },
    { device: { class: "chipset", name: "Chipset", manufacturer: "", driver_version: "", driver_date: null, hardware_id: "" }, version: "", source: { name: "AMD", url: "https://www.amd.com/en/support/download/drivers.html", how: "Pick Chipsets, then your motherboard's chipset (e.g. AM5 / X870), and install the AMD Chipset Software." }, latest: null, update_available: null, generic: false, windows_update: null, checked_with: null, check_note: null },
  ];
  if (online) {
    const amd = { name: "AMD Software: Adrenalin Edition", version: "26.11.2", date: null, download_url: "https://www.amd.com/en/support/download/drivers.html", details_url: "https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-26-11-2.html" };
    Object.assign(items[0], { latest: amd, update_available: true, checked_with: "AMD" });
    Object.assign(items[1], { windows_update: { title: "Realtek Semiconductor Corp. - MEDIA - 6.0.9773.1", hardware_id: "HDAUDIO\\FUNC_01&VEN_10EC&DEV_0897", model: "Realtek High Definition Audio", manufacturer: "Realtek", provider: "Realtek", class: "MEDIA", date: "2026-08-14" }, update_available: true, checked_with: "Windows Update" });
    Object.assign(items[3], { checked_with: "Windows Update", check_note: "Windows Update has no newer driver for it. MSI doesn't let other apps read its newest version, so compare on its page." });
    Object.assign(items[4], { checked_with: "Windows Update", check_note: "Windows Update has no newer driver for it. MSI doesn't let other apps read its newest version, so compare on its page." });
    Object.assign(items[5], { version: "8.09.28.1124", latest: { name: "AMD Chipset Software", version: "8.09.28.1124", date: "2026-10-21", download_url: "https://www.amd.com/en/support/downloads/drivers.html/chipsets/am5/b850.html", details_url: null }, update_available: false, checked_with: "AMD" });
  }
  return {
    items,
    board: "Micro-Star International Co., Ltd. B850 GAMING PLUS WIFI (MS-7E56)",
    bios_version: "1.AA3",
    bios_date: "2026-09-03",
    laptop: false,
    other_updates: online ? [{ title: "Advanced Micro Devices, Inc. - System - 7.6.0.0", hardware_id: "ACPI\\AMDI0052", model: "AMD GPIO Controller", manufacturer: "AMD", provider: "AMD", class: "System", date: "2026-05-02" }] : [],
    checked: online,
    errors: [],
  };
}

// ---------- game settings ----------

type MockGame = { id: string; game_id: string; name: string; path: string; note: string | null; processes: string[]; settings: { key: string; label: string; current: string; target: string }[] };
const mockGames: MockGame[] = [
  {
    id: "cs2:c:\\program files (x86)\\steam\\userdata\\123\\730\\local\\cfg\\cs2_video.txt", game_id: "cs2", name: "Counter-Strike 2",
    path: "C:\\Program Files (x86)\\Steam\\userdata\\123\\730\\local\\cfg\\cs2_video.txt", note: "Dynamic shadows stay on: they show players around corners.", processes: ["cs2.exe"],
    settings: [
      { key: "setting.videocfg_shadow_quality", label: "Shadow quality", current: "3", target: "0" },
      { key: "setting.videocfg_particle_detail", label: "Particle detail", current: "3", target: "0" },
      { key: "setting.videocfg_ao_detail", label: "Ambient occlusion", current: "3", target: "0" },
      { key: "setting.shaderquality", label: "Shader detail", current: "1", target: "0" },
      { key: "setting.mat_vsync", label: "V-Sync", current: "0", target: "0" },
    ],
  },
  {
    id: "rust:c:\\program files (x86)\\steam\\steamapps\\common\\rust\\cfg\\client.cfg", game_id: "rust", name: "Rust",
    path: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Rust\\cfg\\client.cfg", note: "Draw distance, grass and field of view stay as they are.", processes: ["RustClient.exe"],
    settings: [
      { key: "graphics.shadowmode", label: "Shadow quality", current: "2", target: "0" },
      { key: "graphics.shadowlights", label: "Shadow-casting lights", current: "1", target: "0" },
      { key: "graphics.volumetric_clouds", label: "Volumetric clouds", current: "1", target: "0" },
      { key: "effects.ao", label: "Ambient occlusion", current: "False", target: "False" },
      { key: "tree.quality", label: "Tree quality", current: "94", target: "0" },
    ],
  },
  {
    id: "unreal.marvel:c:\\users\\you\\appdata\\local\\marvel\\saved\\config\\windows\\gameusersettings.ini", game_id: "unreal.marvel", name: "Marvel Rivals",
    path: "C:\\Users\\you\\AppData\\Local\\Marvel\\Saved\\Config\\Windows\\GameUserSettings.ini", note: "Textures, view distance, anti-aliasing and resolution stay as they are.", processes: ["Marvel-Win64-Shipping.exe"],
    settings: [
      { key: "[ScalabilityGroups]sg.ShadowQuality", label: "Shadows", current: "3", target: "0" },
      { key: "[ScalabilityGroups]sg.PostProcessQuality", label: "Post processing", current: "3", target: "0" },
      { key: "[ScalabilityGroups]sg.EffectsQuality", label: "Effects", current: "3", target: "0" },
      { key: "[ScalabilityGroups]sg.ReflectionQuality", label: "Reflections", current: "1", target: "0" },
      { key: "[*]bUseVSync", label: "V-Sync", current: "True", target: "False" },
    ],
  },
];
const mockGameOriginal = new Map<string, Map<string, string>>();
const sameVal = (a: string, b: string) => {
  const n = (s: string) => s.trim().replace(/^"|"$/g, "").toLowerCase();
  const x = Number(n(a)), y = Number(n(b));
  return Number.isFinite(x) && Number.isFinite(y) && n(a) !== "" && n(b) !== "" ? x === y : n(a) === n(b);
};
function mockGamesOverview(): GamesOverview {
  return {
    games: mockGames.map((g) => ({
      id: g.id, game_id: g.game_id, name: g.name, path: g.path, note: g.note,
      settings: g.settings.map((s) => ({ ...s, at_target: sameVal(s.current, s.target) })),
      running: g.processes.some((p) => p === "RustClient.exe"),
      changed: mockGameOriginal.has(g.id),
      changed_keys: [...(mockGameOriginal.get(g.id)?.keys() ?? [])],
    })),
    dry_run: false,
  };
}

// ---------- PC health ----------

function mockHealth(): HealthReport {
  const GB_ = 1024 ** 3;
  return {
    disks: [
      { name: "Samsung SSD 980 PRO 1TB", media: "SSD", health: "Healthy", size: 1000 * GB_, temperature: 44, wear: 4, read_errors: 0, power_on_hours: 3120 },
      { name: "ST2000DM008-2FR102", media: "HDD", health: "Healthy", size: 2000 * GB_, temperature: 36, wear: null, read_errors: 0, power_on_hours: 21000 },
    ],
    volumes: [
      { letter: "C", label: "", size: 930 * GB_, free: 17 * GB_ },
      { letter: "D", label: "Games", size: 1863 * GB_, free: 610 * GB_ },
    ],
    gpus: [{ name: "NVIDIA GeForce RTX 3080", driver: "32.0.15.5612", date: "2025-06-12" }],
    uptime_s: 9 * 86400 + 3600,
    restart_pending: false,
    startup_apps_on: startupItems.filter((i) => i.enabled).length,
    findings: [
      { level: "warn", title: "Drive C: is getting full (17 GB free)", detail: "Clear junk files, or move or uninstall a game you don't play.", page: "cleanup" },
      { level: "info", title: "Windows hasn't restarted in 9 days", detail: "A restart clears out leftovers. Shutting down isn't the same while Fast Startup is on.", page: null },
      { level: "info", title: "NVIDIA GeForce RTX 3080's driver is over a year old", detail: "New drivers often fix bugs and speed up recent games. Get it from NVIDIA, AMD or Intel.", page: null },
    ],
    checked_at: Math.floor(Date.now() / 1000),
  };
}

// ---------- FPS check ----------

function mockStats(avg: number, jitter: number, spikes: number, seconds: number): FrameStats {
  const n = Math.round(avg * seconds);
  const times: number[] = [];
  for (let i = 0; i < n; i++) {
    let t = 1000 / avg + (Math.random() - 0.5) * jitter;
    if (Math.random() < spikes / n) t *= 3 + Math.random() * 2;
    times.push(Math.max(1, t));
  }
  const sorted = [...times].sort((a, b) => a - b);
  const pick = (q: number) => sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil(q * sorted.length) - 1))];
  const median = pick(0.5);
  const total = times.reduce((a, b) => a + b, 0);
  const sample: number[] = [];
  const pts = Math.min(600, n);
  for (let i = 0; i < pts; i++) {
    const a = Math.floor((i * n) / pts);
    const b = Math.max(a + 1, Math.floor(((i + 1) * n) / pts));
    sample.push(Math.max(...times.slice(a, b)));
  }
  return {
    frames: n,
    seconds: total / 1000,
    avg_fps: n / (total / 1000),
    low1_fps: 1000 / pick(0.99),
    low01_fps: 1000 / pick(0.999),
    median_ms: median,
    p99_ms: pick(0.99),
    max_ms: sorted[sorted.length - 1],
    stutters: times.filter((t) => t > median * 2 && t > median + 4).length,
    vsync: false,
    sample_ms: sample,
  };
}

const nowS = () => Math.floor(Date.now() / 1000);
let fpsRuns: FpsRun[] = [
  { id: "run-b", label: "After Optimize my PC", process: "cs2.exe", at: nowS() - 1800, ended: "finished", stats: mockStats(268, 1.4, 14, 60), context: { boost_active: false, tweaks_applied: 31, level: "balanced", timer_held: false } },
  { id: "run-a", label: "Before optimizing", process: "cs2.exe", at: nowS() - 5400, ended: "finished", stats: mockStats(251, 2.6, 41, 60), context: { boost_active: false, tweaks_applied: 0, level: "balanced", timer_held: false } },
];
let fpsCancelled = false;

function mockCompare(a: FrameStats, b: FrameStats): FpsComparison {
  const pct = (x: number, y: number) => (x > 0 ? ((y - x) / x) * 100 : 0);
  const avg = pct(a.avg_fps, b.avg_fps);
  const low = pct(a.low1_fps, b.low1_fps);
  const s = (v: number, band: number) => (v > band ? 1 : v < -band ? -1 : 0);
  const [x, y] = [s(avg, 3), s(low, 6)];
  const verdict = x * y === -1 ? "mixed" : x + y > 0 ? "better" : x + y < 0 ? "worse" : "same";
  return { avg_pct: avg, low1_pct: low, low01_pct: pct(a.low01_fps, b.low01_fps), stutters_delta: b.stutters - a.stutters, verdict };
}

// ---------- command dispatch ----------

export async function mockInvoke(cmd: string, args: Record<string, unknown>): Promise<unknown> {
  const slow: Record<string, number> = { apply_tweaks: 1100, revert_tweaks: 700, revert_all: 900, cleanup_scan: 900, cleanup_run: 1400, plan_tweaks: 250 };
  await delay(slow[cmd] ?? 60);
  const ids = (args.ids as string[] | undefined) ?? [];

  switch (cmd) {
    case "system_info":
      return {
        os_name: "Windows 11 Pro",
        os_build: OS_BUILD,
        cpu: "AMD Ryzen 7 9850X3D 8-Core Processor",
        ram_gb: 32,
        gpus: gpus.map((g) => g.name),
        is_admin: true,
        app_version: "0.1.0",
      } satisfies SystemInfo;

    case "get_catalog":
      return structuredClone(catalog);

    case "get_status":
      return { ...status };

    case "plan_tweaks": {
      const out: PlannedChange[] = [];
      for (const id of ids) {
        const tw = byId.get(id);
        if (!tw) throw `Unknown tweak: ${id}`;
        for (const a of tw.actions) {
          out.push({ tweak_id: id, description: describeAction(a), current: currentOf(a), target: targetOf(a) });
        }
      }
      return out;
    }

    case "apply_tweaks": {
      const r = emptyReport();
      if (args.restore_point) {
        if (restorePointMade) {
          r.warnings.push("Windows only allows one restore point every 24 hours; the one created earlier today still covers this change.");
        }
        restorePointMade = true;
        r.restore_point_created = true;
      }
      for (const id of ids) {
        const tw = byId.get(id);
        const st = status[id];
        if (!tw || st === "applied" || st === "manual" || st === "unsupported") {
          r.skipped.push(id);
          continue;
        }
        if (id === FAILING_TWEAK) {
          r.failed.push({ id, error: "Set-NetAdapterAdvancedProperty: No matching keyword value found for '*LsoV2IPv4'. Rolled back." });
          continue;
        }
        journal(id, now());
        r.succeeded.push(id);
        autopilot.excluded = autopilot.excluded.filter((x) => x !== id);
        if (tw.requires_reboot) r.reboot_required = true;
      }
      return r;
    }

    case "revert_tweaks":
      return noteRevert(revertIds(ids));

    case "revert_all":
      return noteRevert(revertIds(history.filter((h) => h.reversible).map((h) => h.tweak_id)));

    case "autopilot_undo": {
      settings.autopilot = false;
      if (args.remove_startup) settings.start_with_windows = false;
      const undoIds = mockAutopilotIds().filter((id) => history.some((h) => h.tweak_id === id)).reverse();
      const r = revertIds(undoIds);
      autopilot = { ...autopilot, excluded: [], blocked: [], applied_last_run: [], failed_last_run: [] };
      autopilotListeners.forEach((h) => h(autopilotSnapshot()));
      return r;
    }

    case "get_history":
      return [...history].sort((a, b) => b.applied_at - a.applied_at);

    case "cleanup_scan":
      return structuredClone(cleanup);

    case "cleanup_run": {
      const rep: CleanupReport = { freed_bytes: 0, deleted_files: 0, skipped_files: 0, errors: [] };
      cleanup = cleanup.map((c) => {
        if (!ids.includes(c.id)) return c;
        const inUse = c.id === "user_temp" ? 23 : c.id === "windows_temp" ? 6 : 0;
        const keptBytes = inUse ? Math.round(c.bytes * 0.02) : 0;
        rep.freed_bytes += c.bytes - keptBytes;
        rep.deleted_files += c.files - inUse;
        rep.skipped_files += inUse;
        return { ...c, bytes: keptBytes, files: inUse };
      });
      if (ids.includes("windows_temp")) rep.errors.push("C:\\Windows\\Temp\\MpCmdRun.log: in use by another process");
      return rep;
    }

    case "profiles_list":
      return structuredClone(profiles);

    case "profiles_save": {
      const p = args.profile as GameProfile;
      if (!p?.name?.trim()) throw "Profile name is required.";
      const i = profiles.findIndex((x) => x.id === p.id);
      if (i >= 0) profiles[i] = structuredClone(p);
      else profiles.push(structuredClone(p));
      return structuredClone(profiles);
    }

    case "profiles_delete":
      profiles = profiles.filter((p) => p.id !== args.id);
      return structuredClone(profiles);

    case "list_processes":
      return [
        "Discord.exe",
        "EpicGamesLauncher.exe",
        "Spotify.exe",
        "cs2.exe",
        "chrome.exe",
        "explorer.exe",
        "obs64.exe",
        "r5apex.exe",
        "steam.exe",
        "steamwebhelper.exe",
        "VALORANT-Win64-Shipping.exe",
        "FortniteClient-Win64-Shipping.exe",
        "msedgewebview2.exe",
        "Code.exe",
      ];

    case "get_settings":
      return { ...settings };

    case "set_settings": {
      const turnedOn = (args.settings as AppSettings).autopilot && !settings.autopilot;
      settings = { ...(args.settings as AppSettings) };
      if (turnedOn) void mockAutopilotPass();
      return { ...settings };
    }

    case "autopilot_status":
      return autopilotSnapshot();

    case "autopilot_run_now":
      if (!settings.autopilot) throw "Autopilot is off";
      void mockAutopilotPass();
      return null;

    case "gpu_list":
      return structuredClone(gpus);

    case "gpu_telemetry": {
      const index = args.index as number;
      if (index === 1) {
        return { core_clock_mhz: 600, mem_clock_mhz: null, temp_c: 41 + Math.random() * 2, power_w: null, usage_pct: Math.round(Math.random() * 3), fan_pct: null } satisfies GpuTelemetry;
      }
      const busy = Math.random() < 0.15;
      const oc = gpuSettings[0];
      tele.usage = walk(tele.usage, busy ? 70 : 12, 10, 0, 100);
      tele.core = walk(tele.core, (tele.usage > 40 ? 1905 : 1410) + oc.core_offset_mhz, 40, 210, 2100);
      tele.mem = walk(tele.mem, 9502 + oc.mem_offset_mhz, 2, 405, 11000);
      tele.power = walk(tele.power, 60 + tele.usage * 2.4, 8, 20, 370);
      tele.temp = walk(tele.temp, 42 + tele.usage * 0.32, 0.8, 30, 90);
      tele.fan = walk(tele.fan, tele.temp > 55 ? 52 : 34, 1, 0, 100);
      return {
        core_clock_mhz: Math.round(tele.core),
        mem_clock_mhz: Math.round(tele.mem),
        temp_c: Math.round(tele.temp * 10) / 10,
        power_w: Math.round(tele.power * 10) / 10,
        usage_pct: Math.round(tele.usage),
        fan_pct: Math.round(tele.fan),
      } satisfies GpuTelemetry;
    }

    case "gpu_current":
      return { ...gpuSettings[args.index as number] };

    case "gpu_apply": {
      if (!settings.experimental) throw "GPU overclocking is experimental: turn on experimental features in Settings first";
      const index = args.index as number;
      const s = args.settings as GpuSettings;
      const lim = gpus[index]?.limits;
      if (!gpus[index]?.oc_supported || !lim) throw "Overclocking isn't supported on this GPU.";
      const inRange = (v: number, r: { min: number; max: number }) => v >= r.min && v <= r.max;
      if (!inRange(s.core_offset_mhz, lim.core_offset_mhz)) throw "Core offset is outside the allowed range.";
      if (!inRange(s.mem_offset_mhz, lim.mem_offset_mhz)) throw "Memory offset is outside the allowed range.";
      if (s.power_limit_pct !== null && lim.power_limit_pct && !inRange(s.power_limit_pct, lim.power_limit_pct)) {
        throw "Power limit is outside the allowed range.";
      }
      gpuSettings[index] = { ...s };
      return null;
    }

    case "gpu_reset": {
      const index = args.index as number;
      gpuSettings[index] = { core_offset_mhz: 0, mem_offset_mhz: 0, power_limit_pct: gpus[index]?.limits?.power_limit_pct ? 100 : null };
      return null;
    }

    case "open_url":
      return null;

    case "memory_clean_now":
      return mockClean();

    case "msi_list":
      return { devices: structuredClone(msiDevices), changed: [...msiChanged], restart_needed: msiRestart, dry_run: false } satisfies MsiOverview;

    case "msi_set": {
      const d = msiDevices.find((x) => x.instance_id === args.instance_id);
      if (!d) throw "that device isn't present any more";
      if (d.locked) throw `${d.name} is a storage controller; Leantune doesn't change those`;
      if (!msiOriginal.has(d.instance_id)) msiOriginal.set(d.instance_id, { ...d });
      if (args.msi !== null && args.msi !== undefined) d.msi_setting = args.msi ? 1 : 0;
      if (args.priority) d.priority = args.priority as MsiDevice["priority"];
      if (!msiChanged.includes(d.instance_id)) msiChanged.push(d.instance_id);
      msiRestart = true;
      return { devices: structuredClone(msiDevices), changed: [...msiChanged], restart_needed: true, dry_run: false } satisfies MsiOverview;
    }

    case "msi_restore": {
      const names: string[] = [];
      for (const [id, orig] of msiOriginal) {
        const i = msiDevices.findIndex((x) => x.instance_id === id);
        if (i >= 0) {
          msiDevices[i] = { ...orig };
          names.push(orig.name);
        }
      }
      msiOriginal.clear();
      msiChanged = [];
      return names;
    }

    case "net_overview":
      return mockNetOverview();

    case "net_ping_test": {
      await new Promise((r) => setTimeout(r, 1500));
      const row = (host: string, base: number) => {
        const avg = jitterMs(base, 0.6);
        return { host, sent: 30, received: 30, min_ms: base, avg_ms: avg, max_ms: avg + 1.4, jitter_ms: jitterMs(0.2, 0.3), loss_pct: 0 };
      };
      return [row("Your router (192.168.1.254)", 1), row("Cloudflare (1.1.1.1)", 7), row("Google (8.8.8.8)", 7)];
    }

    case "net_bufferbloat":
      await new Promise((r) => setTimeout(r, 2500));
      return {
        idle: { latency_ms: 6.6, jitter_ms: 0.4, loss_pct: 0, mbps: null },
        download: { latency_ms: 17.1, jitter_ms: 2.1, loss_pct: 0, mbps: 809 },
        upload: { latency_ms: 9.4, jitter_ms: 0.9, loss_pct: 0, mbps: 113 },
        grade: "A",
        data_bytes: 960_000_000,
      };

    case "net_dns_benchmark":
      await new Promise((r) => setTimeout(r, 1200));
      return [
        { id: "opendns", name: "OpenDNS", server: "208.67.222.222", cached_ms: 5.0, uncached_ms: 12, failures: 0, queries: 15 },
        { id: "current", name: "Current (your router)", server: "192.168.1.254", cached_ms: 6.0, uncached_ms: 12, failures: 0, queries: 15 },
        { id: "cloudflare", name: "Cloudflare", server: "1.1.1.1", cached_ms: 6.0, uncached_ms: 13, failures: 0, queries: 15 },
        { id: "google", name: "Google Public DNS", server: "8.8.8.8", cached_ms: 7.0, uncached_ms: 15, failures: 0, queries: 15 },
        { id: "quad9", name: "Quad9", server: "9.9.9.9", cached_ms: 7.0, uncached_ms: 112, failures: 0, queries: 15 },
      ];

    case "net_dns_apply": {
      const p = netProviders.find((x) => x.id === args.provider);
      if (!p) throw "unknown DNS provider";
      const id = "{6B29FC40-CA47-1067-B31D-00DD010662DA}";
      if (!netChanged[id]) netChanged[id] = { name: "Ethernet 2", v4: "", v6: "" };
      netDns = [...p.v4];
      return ["Ethernet 2"];
    }

    case "net_dns_restore":
      netChanged = {};
      netDns = ["192.168.1.254"];
      return ["Ethernet 2"];

    case "net_flush_dns":
      return null;

    case "net_filters":
      return mockFilters();

    case "net_filter_off": {
      const off = filtersOn.filter((b) => (args.component_ids as string[]).includes(b.component_id));
      filtersOn = filtersOn.filter((b) => !off.includes(b));
      filtersOff = [...filtersOff, ...off.map((b) => ({ adapter: ADAPTER, ...b }))];
      return off.map((b) => b.display_name);
    }

    case "net_filter_on": {
      const on = filtersOff.filter((f) => (!args.adapter || f.adapter === args.adapter) && (!args.component_id || f.component_id === args.component_id));
      filtersOff = filtersOff.filter((f) => !on.includes(f));
      filtersOn = [...filtersOn, ...on.map(({ component_id, display_name }) => ({ component_id, display_name }))];
      return on.map((f) => f.display_name);
    }

    case "health_scan":
      await new Promise((r) => setTimeout(r, 2200));
      return mockStutter();

    case "boost_scan":
      return mockBoostScan();

    case "boost_status":
      return { ...boostStatus };

    case "boost_start":
      return await mockBoostStart();

    case "sleep_status":
      return { ...sleepStatus };

    case "sleep_start":
      return await mockSleepStart();

    case "sleep_stop":
      sleepStatus = { ...SLEEP_OFF };
      return [];

    case "boost_stop": {
      const s = boostStatus.session;
      boostStatus = { active: false, busy: false, manual: false, profiles: [], session: null, dry_run: false };
      return {
        ended: true,
        restarted_apps: s ? s.closed_apps.filter((a) => a.relaunch).length : 0,
        restarted_services: s ? s.stopped_services.length : 0,
        problems: [],
      };
    }

    case "memory_status":
      return mockMemoryStatus();

    case "memory_purge_now":
      return { freed_bytes: mockPurge(), dry_run: false } satisfies PurgeResult;

    case "memory_measure_sleep": {
      await new Promise((r) => setTimeout(r, 400));
      const held = settings.memory.timer_enabled ? settings.memory.timer_100ns / 10000 : 1;
      const mean = 1 + held * 0.5 + Math.random() * 0.05;
      return {
        sleep: { samples: 100, mean_ms: mean, min_ms: 1.0, max_ms: mean + held * 0.5 },
        timer: { coarsest: 156250, finest: 5000, current: settings.memory.timer_enabled ? settings.memory.timer_100ns : 10000 },
      } satisfies SleepCheck;
    }

    case "setup_status":
      return { windows_installed: Math.floor(Date.now() / 1000) - 3 * 86400, fresh: true, dry_run: false } satisfies SetupStatus;

    case "setup_drivers":
      await delay(args.online ? 1800 : 900);
      return mockDrivers(!!args.online);

    case "setup_apps":
      await delay(700);
      return { winget: true, apps: structuredClone(mockApps) } satisfies AppsReport;

    case "setup_install": {
      await delay(1500);
      const a = mockApps.find((x) => x.id === args.id);
      if (!a) throw "that app isn't on Leantune's list";
      if (a.id === "Blizzard.BattleNet") throw "the installer failed (code 0x8A150006)";
      a.installed = true;
      return null;
    }

    case "setup_displays":
      return structuredClone(mockDisplays);

    case "setup_set_refresh": {
      const d = mockDisplays.find((x) => x.device === args.device);
      if (!d) throw "that screen isn't attached any more";
      const before = d.hz;
      d.hz = args.hz as number;
      return before;
    }

    case "setup_open":
      return null;

    case "health_check":
      await delay(1500);
      return mockHealth();

    case "games_list":
      return mockGamesOverview();

    case "games_apply": {
      const g = mockGames.find((x) => x.id === args.id);
      if (!g) throw "that game's settings file isn't there any more";
      if (g.processes.includes("RustClient.exe")) throw `Close ${g.name} first: it saves its settings when it exits and would undo the change`;
      const orig = mockGameOriginal.get(g.id) ?? new Map<string, string>();
      for (const s of g.settings) {
        if (!(args.keys as string[]).includes(s.key) || sameVal(s.current, s.target)) continue;
        if (!orig.has(s.key)) orig.set(s.key, s.current);
        s.current = s.target;
      }
      if (orig.size) mockGameOriginal.set(g.id, orig);
      return mockGamesOverview();
    }

    case "games_restore": {
      const g = mockGames.find((x) => x.id === args.id);
      const orig = mockGameOriginal.get(args.id as string);
      if (!g || !orig) throw "Leantune hasn't changed this game's settings";
      for (const s of g.settings) if (orig.has(s.key)) s.current = orig.get(s.key)!;
      mockGameOriginal.delete(g.id);
      return mockGamesOverview();
    }

    case "startup_list":
      return startupOverview();

    case "startup_set": {
      const i = startupItems.find((x) => x.id === args.id);
      if (!i) throw "that startup entry isn't there any more";
      if (i.locked && !args.enabled) throw `${i.name} is part of Windows or keeps your PC safe, so Leantune leaves it on`;
      if (!startupOriginal.has(i.id)) startupOriginal.set(i.id, i.enabled);
      i.enabled = !!args.enabled;
      return startupOverview();
    }

    case "startup_restore": {
      const names: string[] = [];
      for (const [id, on] of startupOriginal) {
        const i = startupItems.find((x) => x.id === id);
        if (i) {
          i.enabled = on;
          names.push(i.name);
        }
      }
      startupOriginal.clear();
      return names;
    }

    case "fps_apps":
      await delay(2000);
      return [
        { pid: 4120, name: "cs2.exe", fps: 262 + Math.random() * 10, api: "dxgi" },
        { pid: 9032, name: "chrome.exe", fps: 60, api: "dxgi" },
      ] satisfies Drawing[];

    case "fps_measure": {
      fpsCancelled = false;
      const total = ((args.delay as number) + (args.seconds as number)) * 1000;
      for (let t = 0; t < total; t += 200) {
        if (fpsCancelled) throw "Cancelled";
        await delay(200);
      }
      const boost = boostStatus.active;
      const run: FpsRun = {
        id: `run-${Date.now().toString(16)}`,
        label: (args.label as string).trim() || (boost ? "Boost on" : "Run"),
        process: args.process as string,
        at: nowS(),
        ended: "finished",
        stats: mockStats(boost ? 274 : 266, boost ? 1.2 : 1.5, boost ? 8 : 12, args.seconds as number),
        context: { boost_active: boost, tweaks_applied: history.length, level: settings.simple_level, timer_held: settings.memory.timer_enabled },
      };
      fpsRuns = [run, ...fpsRuns].slice(0, 50);
      return run;
    }

    case "fps_cancel":
      fpsCancelled = true;
      return null;

    case "fps_busy":
      return false;

    case "fps_runs":
      return structuredClone(fpsRuns);

    case "fps_delete":
      fpsRuns = fpsRuns.filter((r) => r.id !== args.id);
      return structuredClone(fpsRuns);

    case "fps_rename": {
      const r = fpsRuns.find((x) => x.id === args.id);
      if (!r) throw "that run isn't there any more";
      const l = (args.label as string).trim();
      if (l) r.label = l.slice(0, 60);
      return structuredClone(fpsRuns);
    }

    case "fps_compare": {
      const a = fpsRuns.find((r) => r.id === args.a);
      const b = fpsRuns.find((r) => r.id === args.b);
      if (!a || !b) throw "that run isn't there any more";
      return mockCompare(a.stats, b.stats);
    }

    default:
      throw `Mock: unknown command ${cmd}`;
  }
}
