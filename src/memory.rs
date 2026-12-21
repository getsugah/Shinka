use crate::{hardware::number, Result};
use std::fs;

#[derive(Clone, Copy, clap::Args)]
pub struct Limits {
    /// Réserve minimale de RAM disponible pour le système (Mio)
    #[arg(long,default_value_t=1024,value_parser=clap::value_parser!(u64).range(1..=16777216))]
    pub reserve_ram_mib: u64,
    /// Plafond strict d'espace virtuel du processus, mappings compris (Mio)
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..=16777216))]
    pub max_as_mib: Option<u64>,
    /// Numéro DRM cardN à surveiller, indépendant de l'index Vulkan
    #[arg(long, requires = "reserve_vram_mib")]
    pub drm_card: Option<u32>,
    /// Réserve VRAM minimale sur la carte indiquée (Mio)
    #[arg(long,requires="drm_card",value_parser=clap::value_parser!(u64).range(1..=16777216))]
    pub reserve_vram_mib: Option<u64>,
}
impl Limits {
    pub fn check(&self) -> Result<()> {
        require_ram(self.reserve_ram_mib << 20, 0)?;
        if let (Some(card), Some(min)) = (self.drm_card, self.reserve_vram_mib) {
            let root = format!("/sys/class/drm/card{card}/device");
            let total =
                number(format!("{root}/mem_info_vram_total")).ok_or("VRAM totale inaccessible")?;
            let used =
                number(format!("{root}/mem_info_vram_used")).ok_or("VRAM utilisée inaccessible")?;
            if total.saturating_sub(used) < min << 20 {
                return Err("réserve VRAM insuffisante".into());
            }
        }
        Ok(())
    }
}
pub(crate) const SYSTEM_RESERVE: u64 = 1 << 30;
pub(crate) fn require_ram(reserve: u64, loading: u64) -> Result<()> {
    let available = fs::read_to_string("/proc/meminfo")?
        .lines()
        .find_map(|s| {
            s.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .ok_or("MemAvailable indisponible")?
        .saturating_mul(1024);
    if available < reserve.saturating_add(loading) {
        return Err(format!(
            "réserve RAM insuffisante : {} Mio disponibles, {} Mio requis (réserve incluse)",
            available >> 20,
            reserve.saturating_add(loading).div_ceil(1 << 20)
        )
        .into());
    }
    Ok(())
}

pub fn oom_kills() -> Option<u64> {
    let group = fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = group.lines().find_map(|l| l.strip_prefix("0::/"))?;
    fs::read_to_string(format!("/sys/fs/cgroup/{path}/memory.events"))
        .ok()?
        .lines()
        .find_map(|s| s.strip_prefix("oom_kill ")?.parse().ok())
}

pub fn diagnostic(
    stderr: &str,
    killed: bool,
    before: Option<u64>,
    after: Option<u64>,
) -> Option<&'static str> {
    if killed && before.zip(after).is_some_and(|(a, b)| b > a) {
        return Some("OOM probable (SIGKILL et hausse du compteur oom_kill du cgroup)");
    }
    for line in stderr.lines().rev() {
        let line = line.to_ascii_lowercase();
        if line.contains("failed to map segment") {
            return Some("échec de mappage mémoire, vérifier la limite d’espace virtuel");
        }
        if line.contains("vk_error_out_of_device_memory") || line.contains("hiperroroutofmemory") {
            return Some("mémoire GPU insuffisante signalée par le backend");
        }
        if [
            "out of memory",
            "cannot allocate memory",
            "std::bad_alloc",
            "failed to allocate",
            "vk_error_out_of_host_memory",
        ]
        .iter()
        .any(|key| line.contains(key))
        {
            return Some("échec d’allocation signalé par le moteur");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_oom_from_signal() {
        assert_eq!(diagnostic("", true, Some(3), Some(3)), None);
        assert_eq!(diagnostic("", false, Some(3), Some(4)), None);
        assert!(diagnostic("", true, Some(3), Some(4))
            .unwrap()
            .contains("probable"));
        assert!(
            diagnostic("VK_ERROR_OUT_OF_DEVICE_MEMORY", false, None, None)
                .unwrap()
                .contains("GPU")
        );
        assert!(diagnostic("std::bad_alloc", false, None, None).is_some());
    }
}
