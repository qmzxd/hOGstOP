use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::System::ProcessStatus::{
    EnumProcesses, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, PROCESS_VM_READ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "hOGsTOP";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub ram_bytes: u64,
}

const PROTECTED_NAMES: &[&str] = &[
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "ctfmon.exe",
    "runtimebroker.exe",
    "msmpeng.exe",
    "nissrv.exe",
    "securityhealthservice.exe",
    "securityhealthsystray.exe",
    "audiodg.exe",
    "fontdrvhost.exe",
    "winlogon.exe",
    "sihost.exe",
    "taskhostw.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "applicationframehost.exe",
    "conhost.exe",
    "dllhost.exe",
    "wmiprvse.exe",
    "spoolsv.exe",
    "gamingservices.exe",
    "gamingservicesnet.exe",
    "hogstop.exe",
    // anti-cheats
    "easyanticheat.exe",
    "easyanticheat_eos.exe",
    "easyanticheat_launcher.exe",
    "beservice.exe",
    "beservice_x64.exe",
    "beclient.exe",
    "beclient_x64.exe",
    "vgc.exe",
    "vgtray.exe",
    "faceitservice.exe",
    "faceitclient.exe",
    "eaanticheat.gameservice.exe",
    "eaanticheat.gameservicelauncher.exe",
    "steamservice.exe",
    "sguard64.exe",
    "sguardsvc64.exe",
    "ace-tray.exe",
    "pnkbstra.exe",
    "pnkbstrb.exe",
    "gamemon.des",
    "gamemon64.des",
    "gameguard.des",
    "xxd-0.xem",
    "xcorona.xem",
    "xcorona_x64.xem",
    "equ8_anticheat.exe",
    "akros.exe",
    "eseaclient.exe",
    // display & audio services
    "nvdisplay.container.exe",
    "nvcontainer.exe",
    "atiesrxx.exe",
    "atieclxx.exe",
    "igfxcuiservice.exe",
    "igfxem.exe",
    "rtkauduservice64.exe",
];

const PROTECTED_PREFIXES: &[&str] = &[
    r"c:\programdata\microsoft\windows defender\",
    r"c:\program files\windows defender\",
];

const PROTECTED_DIRS: &[&str] = &[
    r"\easyanticheat\",
    r"\battleye\",
    r"\riot vanguard\",
    r"\faceit ac\",
    r"\ea\ac\",
    r"\anticheatexpert\",
];

fn windir_prefix() -> &'static str {
    static WINDIR: OnceLock<String> = OnceLock::new();
    WINDIR.get_or_init(|| {
        let raw = std::env::var("SystemRoot")
            .or_else(|_| std::env::var("WINDIR"))
            .unwrap_or_else(|_| r"C:\Windows".to_string());
        format!("{}\\", raw.trim_end_matches(['\\', '/']).to_lowercase())
    })
}

pub fn is_system_protected(proc: &ProcInfo, self_pid: u32) -> bool {
    if proc.pid == 0 || proc.pid == 4 || proc.pid == self_pid {
        return true;
    }

    let name = proc.name.to_lowercase();
    if PROTECTED_NAMES.contains(&name.as_str()) {
        return true;
    }

    let path = proc.exe_path.to_lowercase();
    path.starts_with(windir_prefix())
        || PROTECTED_PREFIXES.iter().any(|p| path.starts_with(p))
        || PROTECTED_DIRS.iter().any(|d| path.contains(d))
}

pub fn is_autostart_enabled() -> bool {
    Command::new("reg")
        .args(["query", RUN_KEY, "/v", RUN_VALUE])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn set_autostart(enable: bool) -> bool {
    if enable {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let value = format!("\"{}\" --tray", exe.to_string_lossy());
        Command::new("reg")
            .args(["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &value, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    } else {
        Command::new("reg")
            .args(["delete", RUN_KEY, "/v", RUN_VALUE, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

pub fn get_free_ram_bytes() -> u64 {
    unsafe {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut status).is_ok() {
            status.ullAvailPhys
        } else {
            0
        }
    }
}

pub fn list_processes() -> Vec<ProcInfo> {
    let mut pids = vec![0u32; 2048];
    let mut bytes_returned = 0u32;

    let ok = unsafe {
        EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * std::mem::size_of::<u32>()) as u32,
            &mut bytes_returned,
        )
    };
    if ok.is_err() {
        return Vec::new();
    }

    let count = (bytes_returned as usize) / std::mem::size_of::<u32>();
    pids.truncate(count);

    let mut out = Vec::with_capacity(count);
    for pid in pids {
        if pid != 0 && pid != 4 {
            if let Some(info) = inspect_process(pid) {
                out.push(info);
            }
        }
    }
    out
}

pub fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

fn inspect_process(pid: u32) -> Option<ProcInfo> {
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
            false,
            pid,
        )
        .ok()?;

        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let path_ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();

        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let mem_ok = GetProcessMemoryInfo(handle, &mut mem, mem.cb).is_ok();

        let _ = CloseHandle(handle);

        if !path_ok || !mem_ok || size == 0 {
            return None;
        }

        let exe_path = OsString::from_wide(&buf[..size as usize])
            .to_string_lossy()
            .into_owned();

        let name = Path::new(&exe_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        if name.is_empty() {
            return None;
        }

        Some(ProcInfo {
            pid,
            name,
            exe_path,
            ram_bytes: mem.WorkingSetSize as u64,
        })
    }
}

pub fn close_processes_gracefully(pids: &[u32]) {
    if pids.is_empty() {
        return;
    }

    let set: HashSet<u32> = pids.iter().copied().collect();
    send_wm_close(&set);

    thread::sleep(Duration::from_millis(2500));

    for &pid in pids {
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let target_pids = &*(lparam.0 as *const HashSet<u32>);
    let mut win_pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
    if target_pids.contains(&win_pid) {
        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    BOOL(1)
}

fn send_wm_close(pids: &HashSet<u32>) {
    unsafe {
        let ptr = pids as *const HashSet<u32> as isize;
        let _ = EnumWindows(Some(enum_windows_cb), LPARAM(ptr));
    }
}

pub fn launch_exe(exe_path: &str) {
    let path = Path::new(exe_path);
    if !path.exists() {
        return;
    }
    let mut cmd = Command::new(path);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    let _ = cmd.spawn();
}