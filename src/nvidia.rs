// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! GPUs NVIDIA de la máquina local, leídas con `nvidia-smi`. El binario de
//! iatop es estático (musl) y no puede cargar `libnvidia-ml.so`, así que se
//! pregunta a `nvidia-smi`, como mucho cada 2 s y con un tiempo límite de
//! 1.5 s. Si no está instalado (o falla), no se vuelve a intentar.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Lo que se lee de las GPUs NVIDIA (con varias: uso y temperatura máximos,
/// potencia sumada).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LecturaNvidia {
    pub uso: Option<u32>,
    pub temperatura: Option<f64>,
    pub vatios: Option<f64>,
}

enum Cache {
    SinProbar,
    NoDisponible,
    Leida(Instant, Option<LecturaNvidia>),
}

static CACHE: Mutex<Cache> = Mutex::new(Cache::SinProbar);
const VIGENCIA: Duration = Duration::from_secs(2);
const LIMITE: Duration = Duration::from_millis(1500);

/// Parsea la salida de `nvidia-smi --query-gpu=utilization.gpu,temperature.gpu,
/// power.draw --format=csv,noheader,nounits` (una línea por GPU; los campos que
/// la tarjeta no da salen como `[N/A]`).
fn parsear(texto: &str) -> Option<LecturaNvidia> {
    let mut l = LecturaNvidia::default();
    let mut alguna = false;
    for linea in texto.lines().filter(|x| !x.trim().is_empty()) {
        let campos: Vec<&str> = linea.split(',').map(str::trim).collect();
        let num = |i: usize| campos.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        alguna = true;
        if let Some(u) = num(0) {
            l.uso = Some(l.uso.unwrap_or(0).max(u.clamp(0.0, 100.0).round() as u32));
        }
        if let Some(t) = num(1) {
            l.temperatura = Some(l.temperatura.map_or(t, |x| x.max(t)));
        }
        if let Some(w) = num(2) {
            l.vatios = Some(l.vatios.unwrap_or(0.0) + w);
        }
    }
    alguna.then_some(l)
}

/// Ejecuta `nvidia-smi` con tiempo límite. `None` si no existe, falla o tarda.
fn consultar() -> Option<String> {
    let mut hijo = Command::new("nvidia-smi")
        .args(["--query-gpu=utilization.gpu,temperature.gpu,power.draw", "--format=csv,noheader,nounits"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let inicio = Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(estado)) => {
                let mut salida = String::new();
                hijo.stdout.take()?.read_to_string(&mut salida).ok()?;
                return estado.success().then_some(salida);
            }
            Ok(None) if inicio.elapsed() < LIMITE => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return None;
            }
        }
    }
}

/// Uso, temperatura y potencia de las GPUs NVIDIA locales (`None` si no hay).
pub fn leer() -> Option<LecturaNvidia> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*cache {
        Cache::NoDisponible => return None,
        Cache::Leida(t, l) if t.elapsed() < VIGENCIA => return *l,
        _ => {}
    }
    let primera = matches!(*cache, Cache::SinProbar);
    let lectura = consultar().as_deref().and_then(parsear);
    // Si la primera vez no responde, no hay NVIDIA (o no hay nvidia-smi).
    *cache = if primera && lectura.is_none() { Cache::NoDisponible } else { Cache::Leida(Instant::now(), lectura) };
    lectura
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_y_varias_gpus() {
        assert_eq!(
            parsear("11, 35, 11.32\n"),
            Some(LecturaNvidia { uso: Some(11), temperatura: Some(35.0), vatios: Some(11.32) })
        );
        let dos = parsear("90, 71, 250.5\n40, 64, [N/A]\n").unwrap();
        assert_eq!((dos.uso, dos.temperatura, dos.vatios), (Some(90), Some(71.0), Some(250.5)));
        assert_eq!(parsear(""), None);
    }
}
