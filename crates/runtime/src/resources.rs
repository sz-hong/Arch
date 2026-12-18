//! Host pressure and explicit Owner ceilings are independent gates.
use serde::Serialize;

#[derive(Clone, Copy, Default, Serialize)]
pub struct Sample {
    pub cpu_percent: Option<i32>,
    pub ram_mib: Option<i64>,
    pub total_mib: Option<i64>,
    pub gpu_percent: Option<i32>,
    pub sampled_ms: Option<i64>,
}

#[derive(Clone, Copy, Default)]
pub struct Pressure {
    pub sample: Sample,
    pub reason: Option<&'static str>,
    cool: u8,
}

impl Pressure {
    pub fn observe(&mut self, sample: Sample) {
        self.sample = sample;
        let ram = sample
            .ram_mib
            .zip(sample.total_mib)
            .map(|(used, total)| 100 * used / total.max(1));
        let hot = if ram >= Some(95) {
            Some("memory_pressure")
        } else if sample.cpu_percent >= Some(95) {
            Some("cpu_pressure")
        } else if sample.gpu_percent >= Some(95) {
            Some("gpu_pressure")
        } else {
            None
        };
        if let Some(reason) = hot {
            self.cool = 0;
            self.reason = Some(reason);
        } else if self.reason.is_some() {
            if ram < Some(90) && sample.cpu_percent < Some(85) && sample.gpu_percent < Some(85) {
                self.cool += 1;
                if self.cool >= 2 {
                    self.reason = None;
                }
            } else {
                self.cool = 0;
            }
        }
    }

    pub fn gate(
        self,
        max: i32,
        cpu: Option<i32>,
        ram: Option<i32>,
        gpu: Option<i32>,
    ) -> Option<&'static str> {
        if max == 0 {
            return Some("slots_disabled");
        }
        let s = self.sample;
        for (limit, value, high, unknown) in [
            (
                cpu.map(i64::from),
                s.cpu_percent.map(i64::from),
                "cpu_limit",
                "cpu_unavailable",
            ),
            (
                ram.map(i64::from),
                s.ram_mib,
                "ram_limit",
                "ram_unavailable",
            ),
            (
                gpu.map(i64::from),
                s.gpu_percent.map(i64::from),
                "gpu_limit",
                "gpu_unavailable",
            ),
        ] {
            if let Some(cap) = limit {
                match value {
                    None => return Some(unknown),
                    Some(n) if n >= cap => return Some(high),
                    _ => {}
                }
            }
        }
        self.reason
    }
}

#[test]
fn pressure_requires_two_cool_samples_and_respects_caps() {
    let mut p = Pressure::default();
    let sample = |cpu| Sample {
        cpu_percent: Some(cpu),
        ram_mib: Some(700),
        total_mib: Some(1000),
        ..Default::default()
    };
    p.observe(sample(98));
    p.observe(sample(60));
    assert_eq!(p.gate(1, None, None, None), Some("cpu_pressure"));
    p.observe(sample(55));
    assert_eq!(p.gate(1, None, None, None), None);
    assert_eq!(p.gate(1, None, None, Some(80)), Some("gpu_unavailable"));
    assert_eq!(p.gate(1, None, Some(500), None), Some("ram_limit"));
    assert_eq!(p.gate(1, Some(50), None, None), Some("cpu_limit"));
    assert_eq!(p.gate(0, None, None, None), Some("slots_disabled"));
    p.observe(Sample {
        ram_mib: Some(970),
        ..sample(0)
    });
    assert_eq!(p.reason, Some("memory_pressure"));
}
