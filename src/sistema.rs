// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Lectura de la máquina local (Linux) para los servidores que corren en el
//! mismo equipo que iatop: uso de CPU (de `/proc/stat`), memoria
//! (`/proc/meminfo`), uso de GPU (`gpu_busy_percent` de amdgpu en `/sys` o
//! `nvidia-smi` para NVIDIA) y
//! temperaturas (`/sys/class/hwmon`). Todo es opcional: lo que no exista se
//! deja en `None` y la interfaz lo muestra vacío.

use crate::datos::{EstadoApi, Memoria, Temperatura};
use std::fs;

/// Contadores de `/proc/stat` (ocupado, total) para calcular el % de CPU por
/// diferencia entre dos lecturas.
#[derive(Clone, Copy, Default)]
pub struct MuestraCpu {
    ocupado: u64,
    total: u64,
}

/// Lee la línea `cpu` de `/proc/stat`.
pub fn leer_cpu() -> Option<MuestraCpu> {
    let texto = fs::read_to_string("/proc/stat").ok()?;
    let linea = texto.lines().next()?;
    let campos: Vec<u64> = linea.split_whitespace().skip(1).filter_map(|v| v.parse().ok()).collect();
    if campos.len() < 4 {
        return None;
    }
    let total: u64 = campos.iter().sum();
    // idle + iowait no cuentan como ocupado.
    let libre = campos[3] + campos.get(4).copied().unwrap_or(0);
    Some(MuestraCpu { ocupado: total.saturating_sub(libre), total })
}

/// % de CPU entre dos lecturas.
pub fn porcentaje_cpu(antes: MuestraCpu, ahora: MuestraCpu) -> Option<u32> {
    let dt = ahora.total.checked_sub(antes.total)?;
    if dt == 0 {
        return None;
    }
    let dob = ahora.ocupado.saturating_sub(antes.ocupado);
    Some(((dob as f64 / dt as f64) * 100.0).round().clamp(0.0, 100.0) as u32)
}

/// % de uso de la GPU: amdgpu (`gpu_busy_percent` en `/sys`) o, si no hay,
/// NVIDIA (`nvidia-smi`).
pub fn leer_gpu() -> Option<u32> {
    leer_gpu_amd().or_else(|| crate::nvidia::leer().and_then(|n| n.uso))
}

/// % de uso de las GPUs AMD; el máximo de las tarjetas que lo tengan.
fn leer_gpu_amd() -> Option<u32> {
    let mut mejor: Option<u32> = None;
    for entrada in fs::read_dir("/sys/class/drm").ok()?.flatten() {
        let ruta = entrada.path().join("device/gpu_busy_percent");
        if let Some(v) = fs::read_to_string(&ruta).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
            mejor = Some(mejor.map_or(v, |m| m.max(v)));
        }
    }
    mejor
}

/// Memoria total y disponible en GiB.
fn leer_memoria() -> Option<Memoria> {
    let texto = fs::read_to_string("/proc/meminfo").ok()?;
    let campo = |nombre: &str| -> Option<f64> {
        texto
            .lines()
            .find(|l| l.starts_with(nombre))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<f64>().ok())
            .map(|kib| kib / 1024.0 / 1024.0)
    };
    Some(Memoria { total_gib: campo("MemTotal:"), disponible_gib: campo("MemAvailable:"), gpu: Vec::new() })
}

/// Temperaturas de CPU y GPU y potencia de la GPU, de `/sys/class/hwmon`.
fn leer_temperaturas() -> Option<Temperatura> {
    let mut cpu: Option<f64> = None;
    let mut gpu: Option<f64> = None;
    let mut vatios: Option<f64> = None;
    for entrada in fs::read_dir("/sys/class/hwmon").ok()?.flatten() {
        let dir = entrada.path();
        let nombre = fs::read_to_string(dir.join("name")).unwrap_or_default();
        let nombre = nombre.trim();
        let leer = |archivo: &str| -> Option<f64> {
            fs::read_to_string(dir.join(archivo)).ok().and_then(|s| s.trim().parse::<f64>().ok())
        };
        match nombre {
            "k10temp" | "coretemp" | "zenpower" | "cpu_thermal" => {
                if let Some(v) = leer("temp1_input") {
                    cpu = Some(cpu.map_or(v / 1000.0, |c: f64| c.max(v / 1000.0)));
                }
            }
            "amdgpu" | "nouveau" | "radeon" => {
                if let Some(v) = leer("temp1_input") {
                    gpu = Some(gpu.map_or(v / 1000.0, |g: f64| g.max(v / 1000.0)));
                }
                if let Some(uw) = leer("power1_average").or_else(|| leer("power1_input")) {
                    vatios = Some(uw / 1_000_000.0);
                }
            }
            _ => {}
        }
    }
    // Sin amdgpu: temperatura y potencia de las NVIDIA, si las hay.
    if gpu.is_none()
        && let Some(n) = crate::nvidia::leer()
    {
        gpu = n.temperatura;
        vatios = vatios.or(n.vatios);
    }
    if cpu.is_none() && gpu.is_none() && vatios.is_none() {
        return None;
    }
    Some(Temperatura { cpu, gpu, vatios })
}

/// Estado de la máquina local con el formato que la interfaz ya sabe pintar.
pub fn estado_local() -> EstadoApi {
    EstadoApi { memoria: leer_memoria(), temperatura: leer_temperaturas(), ..EstadoApi::default() }
}

/// ¿La URL apunta a esta misma máquina?
pub fn es_local(url: &str) -> bool {
    let host = iatop_servidores::config::host_de(url).unwrap_or_default().to_lowercase();
    if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]" | "0.0.0.0") || host.starts_with("127.") {
        return true;
    }
    fs::read_to_string("/etc/hostname").is_ok_and(|h| h.trim().eq_ignore_ascii_case(&host))
}

/// Datos de la máquina para un servidor en `base`: si es local, el % de CPU
/// (por diferencia con la lectura anterior, que se guarda en `cpu_previa`) y
/// el % de GPU. Devuelve `(local, cpu, gpu)`.
pub fn maquina(base: &str, cpu_previa: &mut Option<MuestraCpu>) -> (bool, Option<u32>, Option<u32>) {
    if !es_local(base) {
        return (false, None, None);
    }
    let nueva = leer_cpu();
    let pct = cpu_previa.zip(nueva).and_then(|(a, b)| porcentaje_cpu(a, b));
    *cpu_previa = nueva;
    (true, pct, leer_gpu())
}
