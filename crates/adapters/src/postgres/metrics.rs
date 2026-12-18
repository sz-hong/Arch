use arch_runtime::resources::{Pressure, Sample};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::System;
use tokio::sync::watch;

#[cfg(target_os = "linux")]
fn gpu() -> Option<i32> {
    std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_prefix("card")
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .filter_map(|e| {
            std::fs::read_to_string(e.path().join("device/gpu_busy_percent"))
                .ok()?
                .trim()
                .parse::<i32>()
                .ok()
        })
        .filter(|v| (0..=100).contains(v))
        .max()
}
#[cfg(not(target_os = "linux"))]
fn gpu() -> Option<i32> {
    None
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn monitor() -> watch::Receiver<Pressure> {
    let (sender, receiver) = watch::channel(Pressure::default());
    tokio::spawn(async move {
        let mut system = System::new();
        let mut first = true;
        let mut pressure = Pressure::default();
        while !sender.is_closed() {
            let Ok((updated, sample)) = tokio::task::spawn_blocking(move || {
                system.refresh_memory();
                system.refresh_cpu_usage();
                let total = system.total_memory() / 1048576;
                let cpu = system.global_cpu_usage();
                let sample = Sample {
                    cpu_percent: (!first && !system.cpus().is_empty() && cpu.is_finite())
                        .then(|| cpu.ceil().clamp(0., 100.) as i32),
                    ram_mib: (total > 0).then(|| (system.used_memory() / 1048576) as i64),
                    total_mib: (total > 0).then_some(total as i64),
                    gpu_percent: gpu(),
                    sampled_ms: Some(now_ms()),
                };
                (system, sample)
            })
            .await
            else {
                break;
            };
            system = updated;
            pressure.observe(sample);
            sender.send_replace(pressure);
            let delay = if first { 300 } else { 1000 };
            first = false;
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
    });
    receiver
}

pub fn current(receiver: &watch::Receiver<Pressure>) -> Pressure {
    let sample = *receiver.borrow();
    if sample
        .sample
        .sampled_ms
        .is_some_and(|at| now_ms().abs_diff(at) < 5000)
    {
        sample
    } else {
        Pressure::default()
    }
}
