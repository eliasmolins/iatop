// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Adaptador para vLLM (`vllm serve`). Lee tres rutas de solo lectura:
//!
//! - `/v1/models`: el modelo servido y su contexto máximo (`max_model_len`).
//! - `/version`: la versión de vLLM.
//! - `/metrics`: contadores Prometheus (`vllm:*`), siempre activos.
//!
//! vLLM no da el detalle de cada petición como los slots de llama.cpp: cada
//! petición en curso (`num_requests_running`) se pinta como una conversación
//! escribiendo, sin barra de contexto. La velocidad sale de la diferencia de
//! tokens entre dos sondeos; la «última respuesta», de los histogramas por
//! petición (media de las que terminaron entre dos sondeos).

use crate::datos::{ChatApi, InfoChat, Instantanea, PuntoHistoria, Slot, TotalesChat, UltimaChat};
use crate::llamacpp::{HISTORIA_MAX_S, PASO_PROPS_S, ahora_epoch, parsear_metricas};
use crate::sistema;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Instant;

/// Lo que el adaptador recuerda de un servidor vLLM entre sondeos.
#[derive(Default)]
pub struct EstadoVllm {
    info: Option<(Instant, InfoChat)>,
    anterior: Option<(Instant, HashMap<String, f64>)>,
    historia: Vec<PuntoHistoria>,
    ultima: Option<UltimaChat>,
    cpu: Option<sistema::MuestraCpu>,
}

/// Modelo y contexto de `/v1/models` (el primero de la lista).
fn modelo_de(models: &Value) -> (Option<String>, Option<u64>) {
    let primero = models.get("data").and_then(Value::as_array).and_then(|a| a.first());
    let nombre = primero.and_then(|m| m.get("id")).and_then(Value::as_str).map(|id| {
        // Un id puede ser una ruta local o un repo de Hugging Face: se queda el
        // último trozo («Qwen/Qwen3-8B» → «Qwen3-8B»).
        id.trim_end_matches('/').rsplit('/').next().unwrap_or(id).to_string()
    });
    let ctx = primero.and_then(|m| m.get("max_model_len")).and_then(Value::as_u64);
    (nombre, ctx)
}

/// Última respuesta a partir de las diferencias de los histogramas por
/// petición entre dos sondeos (`None` si no terminó ninguna).
fn ultima_de(m: &HashMap<String, f64>, prev: &HashMap<String, f64>) -> Option<UltimaChat> {
    let d = |k: &str| match (m.get(k), prev.get(k)) {
        (Some(a), Some(b)) if a >= b => Some(a - b),
        (Some(a), None) => Some(*a),
        _ => None,
    };
    let n = d("vllm:request_success_total").filter(|n| *n >= 1.0)?;
    let leidos = d("vllm:request_prompt_tokens_sum");
    let escritos = d("vllm:request_generation_tokens_sum");
    let seg_dec = d("vllm:request_decode_time_seconds_sum").filter(|s| *s > 0.0);
    let seg_pre = d("vllm:request_prefill_time_seconds_sum").filter(|s| *s > 0.0);
    // Primer token de las peticiones que acaban de terminar: espera en cola +
    // prefill (se registran al terminar, igual que `request_success`; el
    // histograma de TTFT se registra antes y no casa con el mismo intervalo).
    let ttft = match (d("vllm:request_queue_time_seconds_sum"), seg_pre) {
        (cola, Some(pre)) => Some(((cola.unwrap_or(0.0) + pre) / n * 1000.0).round() as u64),
        _ => None,
    };
    let total = d("vllm:e2e_request_latency_seconds_sum").or_else(|| d("vllm:request_inference_time_seconds_sum"));
    Some(UltimaChat {
        t: Some(ahora_epoch()),
        prompt_tokens: leidos.map(|v| (v / n).round() as u64),
        completion_tokens: escritos.map(|v| (v / n).round() as u64),
        decode_tok_s: escritos.zip(seg_dec).map(|(e, s)| e / s),
        prefill_tok_s: leidos.zip(seg_pre).map(|(l, s)| l / s),
        ttft_ms: ttft,
        total_s: total.map(|s| s / n),
    })
}

/// Un sondeo completo de un servidor vLLM. `Err` si `/metrics` no responde.
pub fn sondear(agente: &ureq::Agent, url: &str, est: &mut EstadoVllm) -> Result<Instantanea, String> {
    let base = url.trim_end_matches('/');
    let texto = |ruta: &str| -> Result<String, String> {
        let r = agente.get(&format!("{base}{ruta}")).call().map_err(|e| e.to_string())?;
        r.into_body().read_to_string().map_err(|e| e.to_string())
    };

    // Modelo y versión (cambian poco: cada 30 s).
    if est.info.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= PASO_PROPS_S) {
        let models: Value = crate::limpio::parsear(&texto("/v1/models")?)?;
        let (nombre, contexto) = modelo_de(&models);
        let build = texto("/version")
            .ok()
            .and_then(|t| crate::limpio::parsear::<Value>(&t).ok())
            .and_then(|v| v.get("version").and_then(Value::as_str).map(str::to_string));
        let info = InfoChat { nombres: nombre.into_iter().collect(), contexto, motor: Some("vLLM".into()), build };
        est.info = Some((Instant::now(), info));
    }
    let info = est.info.as_ref().map(|(_, i)| i.clone()).unwrap_or_default();

    let metricas = parsear_metricas(&texto("/metrics")?);
    let m = |k: &str| metricas.get(k).copied();
    let ahora = Instant::now();

    // Velocidad: tokens escritos y prompt calculado (sin lo que vino de la
    // caché de prefijos) entre dos sondeos.
    let (mut escritura, mut lectura) = (0.0, 0.0);
    if let Some((t0, prev)) = &est.anterior {
        let dt = ahora.duration_since(*t0).as_secs_f64().max(1e-3);
        let d = |k: &str| match (m(k), prev.get(k)) {
            (Some(a), Some(b)) if a >= *b => a - b,
            _ => 0.0,
        };
        escritura = d("vllm:generation_tokens_total") / dt;
        let cacheados = d("vllm:prompt_tokens_cached_total");
        lectura = (d("vllm:prompt_tokens_total") - cacheados).max(0.0) / dt;
        if let Some(u) = ultima_de(&metricas, prev) {
            est.ultima = Some(u);
        }
    }

    // Peticiones en curso: una fila escribiendo por cada una.
    let en_curso = m("vllm:num_requests_running").unwrap_or(0.0).max(0.0) as u32;
    // vLLM decodifica en lote: cada petición avanza un token por paso, así que
    // su velocidad es la total repartida entre las que están en curso.
    let por_peticion = (en_curso > 0 && est.anterior.is_some()).then(|| escritura / en_curso as f64);
    let slots: Vec<Slot> = (0..en_curso.min(64))
        .map(|i| Slot { id: Some(i), activa: true, n_ctx: info.contexto, tok_s: por_peticion, ..Slot::default() })
        .collect();

    let (local, cpu, gpu) = sistema::maquina(base, &mut est.cpu);
    let t = ahora_epoch();
    if est.anterior.is_some() {
        est.historia.push(PuntoHistoria { t: Some(t), escritura: Some(escritura), lectura: Some(lectura), gpu, cpu });
        est.historia.retain(|p| p.t.unwrap_or(0.0) >= t - HISTORIA_MAX_S);
    }

    let aciertos = match (m("vllm:prefix_cache_hits_total"), m("vllm:prefix_cache_queries_total")) {
        (Some(h), Some(q)) if q > 0.0 => Some((h / q * 100.0).round() as u64),
        _ => None,
    };
    let totales = TotalesChat {
        peticiones: m("vllm:request_success_total").map(|v| v as u64),
        prompt_tokens: m("vllm:prompt_tokens_total").map(|v| v as u64),
        completion_tokens: m("vllm:generation_tokens_total").map(|v| v as u64),
        cache_aciertos: aciertos,
    };
    est.anterior = Some((ahora, metricas));

    Ok(Instantanea {
        chat: Some(ChatApi {
            info: Some(info),
            ultima: est.ultima.clone(),
            totales: Some(totales),
            slots,
            historia: est.historia.clone(),
            modelos: Vec::new(),
        }),
        estado: local.then(sistema::estado_local),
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
    fn modelo_y_contexto() {
        let v: Value = serde_json::from_str(
            r#"{"object":"list","data":[{"id":"Qwen/Qwen3-8B","object":"model","max_model_len":32768}]}"#,
        )
        .unwrap();
        assert_eq!(modelo_de(&v), (Some("Qwen3-8B".to_string()), Some(32768)));
    }

    #[test]
    fn ultima_respuesta_de_histogramas() {
        let prev = parsear_metricas("vllm:request_success_total{finished_reason=\"stop\"} 1\n");
        let m = parsear_metricas(
            "vllm:request_success_total{finished_reason=\"stop\"} 2\n\
             vllm:request_success_total{finished_reason=\"length\"} 1\n\
             vllm:request_prompt_tokens_sum 200\nvllm:request_generation_tokens_sum 100\n\
             vllm:request_decode_time_seconds_sum 2\nvllm:request_prefill_time_seconds_sum 0.5\n\
             vllm:request_queue_time_seconds_sum 0.3\n",
        );
        let u = ultima_de(&m, &prev).unwrap();
        // Dos peticiones nuevas: medias por petición y velocidades globales.
        assert_eq!((u.prompt_tokens, u.completion_tokens, u.ttft_ms), (Some(100), Some(50), Some(400)));
        assert_eq!((u.decode_tok_s, u.prefill_tok_s), (Some(50.0), Some(400.0)));
        assert!(ultima_de(&m, &m).is_none());
    }
}
