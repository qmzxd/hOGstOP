use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::config::AppConfig;
use crate::win_proc::{
    close_processes_gracefully, current_pid, get_free_ram_bytes, is_system_protected, launch_exe,
    list_processes, ProcInfo,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorStatus {
    Idle,
    Watching,
    Active,
    Paused,
}

#[derive(Debug, Clone)]
pub struct SharedState {
    pub config: AppConfig,
    pub status: MonitorStatus,
    pub paused: bool,
    pub active_game: Option<String>,
    pub free_ram_bytes: u64,
    pub restore_queue: Vec<String>,
}

impl SharedState {
    pub fn new(config: AppConfig) -> Self {
        let status = if config.targets.is_empty() {
            MonitorStatus::Idle
        } else {
            MonitorStatus::Watching
        };
        Self {
            config,
            status,
            paused: false,
            active_game: None,
            free_ram_bytes: get_free_ram_bytes(),
            restore_queue: Vec::new(),
        }
    }
}

fn matches_entry(proc: &ProcInfo, entry: &str) -> bool {
    let clean = entry.trim().trim_end_matches(['\\', '/']).to_lowercase();
    if clean.is_empty() {
        return false;
    }
    let name = proc.name.to_lowercase();
    let path = proc.exe_path.to_lowercase();

    if name == clean || path == clean {
        return true;
    }

    path.starts_with(&format!("{}\\", clean))
}

fn find_ram_hogs(procs: &[ProcInfo], config: &AppConfig, self_pid: u32) -> Vec<ProcInfo> {
    let limit = config.ram_threshold_mb * 1024 * 1024;

    let mut totals: HashMap<String, u64> = HashMap::new();
    for p in procs {
        *totals.entry(p.exe_path.to_lowercase()).or_insert(0) += p.ram_bytes;
    }

    procs
        .iter()
        .filter(|p| {
            if is_system_protected(p, self_pid) {
                return false;
            }
            if config.targets.iter().any(|t| matches_entry(p, t)) {
                return false;
            }
            if config.whitelist.iter().any(|w| matches_entry(p, w)) {
                return false;
            }

            let key = p.exe_path.to_lowercase();
            let group = totals.get(&key).copied().unwrap_or(p.ram_bytes);
            p.ram_bytes >= limit || group >= limit
        })
        .cloned()
        .collect()
}

pub fn start_monitor_thread(state: Arc<Mutex<SharedState>>, ctx: egui::Context) {
    thread::spawn(move || {
        let self_pid = current_pid();
        let mut active = false;

        loop {
            thread::sleep(Duration::from_millis(1200));

            let free_ram = get_free_ram_bytes();
            let (cfg, paused) = {
                let mut s = state.lock().unwrap();
                s.free_ram_bytes = free_ram;
                (s.config.clone(), s.paused)
            };

            if paused {
                state.lock().unwrap().status = MonitorStatus::Paused;
                ctx.request_repaint();
                continue;
            }

            if cfg.targets.is_empty() {
                let mut s = state.lock().unwrap();
                s.status = MonitorStatus::Idle;
                s.active_game = None;
                drop(s);
                ctx.request_repaint();
                continue;
            }

            let procs = list_processes();
            let running = procs
                .iter()
                .find(|p| cfg.targets.iter().any(|t| matches_entry(p, t)));

            if let Some(game) = running {
                if !active {
                    active = true;
                    let hogs = find_ram_hogs(&procs, &cfg, self_pid);

                    let mut unique: HashMap<String, String> = HashMap::new();
                    let mut pids = Vec::with_capacity(hogs.len());

                    for h in &hogs {
                        pids.push(h.pid);
                        unique
                            .entry(h.exe_path.to_lowercase())
                            .or_insert_with(|| h.exe_path.clone());
                    }

                    close_processes_gracefully(&pids);

                    let mut s = state.lock().unwrap();
                    s.status = MonitorStatus::Active;
                    s.active_game = Some(game.name.clone());
                    s.free_ram_bytes = get_free_ram_bytes();
                    s.restore_queue = unique.into_values().collect();
                    drop(s);
                    ctx.request_repaint();
                } else {
                    let mut s = state.lock().unwrap();
                    s.status = MonitorStatus::Active;
                    s.active_game = Some(game.name.clone());
                }
            } else if active {
                active = false;

                let (queue, restore) = {
                    let mut s = state.lock().unwrap();
                    let q = std::mem::take(&mut s.restore_queue);
                    let auto = s.config.auto_restore;
                    s.active_game = None;
                    s.status = MonitorStatus::Watching;
                    (q, auto)
                };

                if restore {
                    for exe in queue {
                        launch_exe(&exe);
                    }
                }
                ctx.request_repaint();
            } else {
                state.lock().unwrap().status = MonitorStatus::Watching;
            }
        }
    });
}