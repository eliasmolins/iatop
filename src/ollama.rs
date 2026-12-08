// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Adaptador para Ollama. Lee dos rutas de solo lectura:
//!
//! - `/api/version`: la versión de Ollama.
//! - `/api/ps`: los modelos cargados en memoria, cuánto ocupan y su contexto.
//!
//! Ollama no publica contadores de tokens ni el estado de cada petición, así
//! que no hay velocidad en vivo ni conversaciones: iatop muestra los modelos
//! cargados (memoria, GPU o CPU, contexto, hora de descarga) y, si el servidor
//! es local, la máquina.

use crate::datos::{ChatApi, InfoChat, Instantanea, Memoria, ModeloCargado, ProcesoGpu, PuntoHistoria};
use crate::llamacpp::{HISTORIA_MAX_S, PASO_PROPS_S, ahora_epoch};
use crate::sistema;
use serde_json::Value;
use std::time::Instant;

/// Lo que el adaptador recuerda de un servidor Ollama entre sondeos.
#[derive(Default)]
pub struct EstadoOllama {
    version: Option<(Instant, Option<String>)>,
    historia: Vec<PuntoHistoria>,
    cpu: Option<sistema::MuestraCpu>,
}

/// Modelos cargados según `/api/ps`.
fn cargados_de(ps: &Value) -> Vec<ModeloCargado> {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let lista = ps.get("models").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    lista
        .iter()
        .filter_map(|m| {
            let nombre = m.get("name").or_else(|| m.get("model")).and_then(Value::as_str)?;
            Some(ModeloCargado {
                nombre: nombre.trim_end_matches(":latest").to_string(),
                gib: m.get("size").and_then(Value::as_f64).unwrap_or(0.0) / GIB,
                gib_gpu: m.get("size_vram").and_then(Value::as_f64).unwrap_or(0.0) / GIB,
                contexto: m.get("context_length").and_then(Value::as_u64),
                // «2026-12-08T12:29:50.93+01:00» → «12:29» (hora del servidor).
                expira: m.get("expires_at").and_then(Value::as_str).and_then(|e| e.get(11..16)).map(str::to_string),
            })
        })
        .collect()
}

/// Un sondeo completo de un servidor Ollama. `Err` si `/api/ps` no responde.
pub fn sondear(agente: &ureq::Agent, url: &str, est: &mut EstadoOllama) -> Result<Instantanea, String> {
    let base = url.trim_end_matches('/');
    let texto = |ruta: &str| -> Result<String, String> {
        let r = agente.get(&format!("{base}{ruta}")).call().map_err(|e| e.to_string())?;
        r.into_body().read_to_string().map_err(|e| e.to_string())
    };

    if est.version.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= PASO_PROPS_S) {
        let v = texto("/api/version")
            .ok()
            .and_then(|t| crate::limpio::parsear::<Value>(&t).ok())
            .and_then(|v| v.get("version").and_then(Value::as_str).map(str::to_string));
        est.version = Some((Instant::now(), v));
    }
    let build = est.version.as_ref().and_then(|(_, v)| v.clone());

    let ps: Value = crate::limpio::parsear(&texto("/api/ps")?)?;
    let cargados = cargados_de(&ps);

    let info = InfoChat {
        nombres: cargados.iter().map(|c| c.nombre.clone()).collect(),
        contexto: cargados.iter().filter_map(|c| c.contexto).max(),
        motor: Some("Ollama".into()),
        build,
    };

    // La máquina, si es local; la memoria del modelo cuenta como «modelo» en
    // el medidor de RAM (unidad «chat»).
    let (local, cpu, gpu) = sistema::maquina(base, &mut est.cpu);
    let estado = local.then(|| {
        let mut e = sistema::estado_local();
        let procesos = cargados
            .iter()
            .map(|c| ProcesoGpu { gib: Some(c.gib), unidad: Some("chat".into()), nombre: Some(c.nombre.clone()) })
            .collect();
        match e.memoria.as_mut() {
            Some(m) => m.gpu = procesos,
            None => e.memoria = Some(Memoria { total_gib: None, disponible_gib: None, gpu: procesos }),
        }
        e
    });

    let t = ahora_epoch();
    est.historia.push(PuntoHistoria { t: Some(t), escritura: None, lectura: None, gpu, cpu });
    est.historia.retain(|p| p.t.unwrap_or(0.0) >= t - HISTORIA_MAX_S);

    Ok(Instantanea {
        chat: Some(ChatApi {
            info: Some(info),
            ultima: None,
            totales: None,
            slots: Vec::new(),
            historia: est.historia.clone(),
            modelos: cargados,
        }),
        estado,
        puente: None,
        chat_conectado: true,
        estado_conectado: local,
        es_muestras: false,
        desfase_muestras: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modelos_cargados() {
        // Respuesta real de Ollama 0.33 (/api/ps).
        let v: Value = serde_json::from_str(
            r#"{"models":[{"name":"smollm2:latest","model":"smollm2:latest","size":210575030,
            "details":{"format":"gguf","family":"llama","parameter_size":"134.52M","quantization_level":"Q8_0"},
            "expires_at":"2026-12-08T12:29:50.934499651+01:00","size_vram":0,"context_length":4096}]}"#,
        )
        .unwrap();
        let c = cargados_de(&v);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].nombre, "smollm2");
        assert_eq!(c[0].contexto, Some(4096));
        assert!((c[0].gib - 0.196).abs() < 0.001 && c[0].gib_gpu == 0.0);
        assert_eq!(c[0].expira.as_deref(), Some("12:29"));
        assert!(cargados_de(&serde_json::json!({"models":[]})).is_empty());
    }
}
