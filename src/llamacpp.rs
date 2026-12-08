// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Adaptador para `llama-server` de llama.cpp y servidores compatibles
//! (halogen, por ejemplo). Lee tres rutas de solo lectura:
//!
//! - `/props`: nombre del modelo, versión y número de conversaciones (slots).
//! - `/slots`: por conversación, si está trabajando, tokens del prompt
//!   (procesados y reutilizados de la caché) y tokens escritos. Requiere
//!   arrancar el servidor con `--slots` (por defecto en las versiones nuevas).
//! - `/metrics`: contadores acumulados (Prometheus). Requiere `--metrics`.
//!
//! Con eso construye la misma [`Instantanea`] que pinta la interfaz: la
//! velocidad en vivo sale de la diferencia de tokens entre dos sondeos; si un
//! servidor no da el detalle por conversación, se usan los contadores de
//! `/metrics`. La historia de velocidad se acumula aquí (15 min).

use crate::datos::{ChatApi, InfoChat, Instantanea, PuntoHistoria, Slot, TotalesChat, UltimaChat};
use crate::sistema;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Segundos de historia que se conservan.
pub(crate) const HISTORIA_MAX_S: f64 = 15.0 * 60.0;
/// Cada cuánto se vuelve a pedir `/props` (cambia poco).
pub(crate) const PASO_PROPS_S: u64 = 30;

/// Lo que el adaptador recuerda de un servidor entre sondeos.
#[derive(Default)]
pub struct EstadoLlama {
    props: Option<(Instant, InfoChat, usize)>,
    anterior: Option<Lectura>,
    /// Último total de tokens escritos visto por conversación (para la
    /// columna «escritos» cuando la conversación ya terminó).
    ultimos_escritos: HashMap<u32, u64>,
    historia: Vec<PuntoHistoria>,
    ultima: Option<UltimaChat>,
    peticiones: u64,
    cpu: Option<sistema::MuestraCpu>,
}

/// Lectura de un sondeo, para comparar con el siguiente.
struct Lectura {
    t: Instant,
    /// (escritos, prompt procesado) por conversación activa.
    por_slot: HashMap<u32, (u64, u64)>,
    metricas: HashMap<String, f64>,
}

pub(crate) fn ahora_epoch() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Parsea el texto Prometheus de `/metrics`. Las etiquetas `{…}` se quitan
/// del nombre y las series con el mismo nombre se suman (una por slot, motor o
/// modelo). Los valores no finitos (`NaN`, `+Inf`) se ignoran.
pub fn parsear_metricas(texto: &str) -> HashMap<String, f64> {
    let mut m: HashMap<String, f64> = HashMap::new();
    for l in texto.lines().filter(|l| !l.starts_with('#')) {
        // El nombre acaba en `{` (etiquetas, que pueden llevar espacios) o en
        // el primer espacio; el valor es lo que sigue a la `}`.
        let (nombre, resto) = match l.find('{') {
            Some(i) => match l[i..].find('}') {
                Some(j) => (&l[..i], &l[i + j + 1..]),
                None => continue,
            },
            None => match l.split_once(char::is_whitespace) {
                Some(par) => par,
                None => continue,
            },
        };
        let Some(valor) = resto.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()) else {
            continue;
        };
        if valor.is_finite() && !nombre.is_empty() {
            *m.entry(nombre.to_string()).or_insert(0.0) += valor;
        }
    }
    m
}

/// Lee un número entero de `v[clave]`.
fn num(v: &Value, clave: &str) -> Option<u64> {
    v.get(clave).and_then(Value::as_u64)
}

/// Tokens escritos de una conversación: `next_token` es un objeto en las
/// versiones antiguas y una lista en las nuevas.
fn escritos_de(v: &Value) -> Option<u64> {
    match v.get("next_token")? {
        Value::Array(a) => a.first().and_then(|x| num(x, "n_decoded")),
        otro => num(otro, "n_decoded"),
    }
}

/// Construye la conversación que pinta la interfaz a partir de un elemento de
/// `/slots`.
fn slot_de(v: &Value, ultimos: &HashMap<u32, u64>) -> Slot {
    let id = num(v, "id").map(|i| i as u32);
    let activa = v.get("is_processing").and_then(Value::as_bool).unwrap_or(false);
    // `n_prompt_tokens` es el contexto total de la conversación (prompt más lo
    // escrito hasta ahora); el prompt leído es `n_prompt_tokens_processed` y lo
    // reutilizado de la caché, `n_prompt_tokens_cache`.
    let prompt = num(v, "n_prompt_tokens");
    let cache_p = num(v, "n_prompt_tokens_cache").unwrap_or(0);
    let leidos = num(v, "n_prompt_tokens_processed");
    let escritos = escritos_de(v).unwrap_or(0);
    let mut slot = Slot { id, activa, n_ctx: num(v, "n_ctx"), ..Slot::default() };
    match prompt {
        Some(p) if activa => {
            let leidos = leidos.unwrap_or_else(|| p.saturating_sub(cache_p + escritos));
            slot.prompt = Some(cache_p + leidos);
            slot.cache = Some(cache_p);
            slot.procesados = Some(leidos);
            slot.generados = Some(escritos);
        }
        Some(p) => {
            // En reposo, `n_prompt_tokens` ya incluye lo que se escribió: es el
            // contexto que la conversación conserva en caché.
            let ult = id.and_then(|i| ultimos.get(&i).copied()).unwrap_or(0).min(p);
            slot.prompt = Some(p);
            slot.cache = Some(p - ult);
            slot.procesados = Some(0);
            slot.generados = Some(ult);
        }
        None => {}
    }
    slot
}

/// Un sondeo completo de un servidor llama.cpp. `Err` si no responde
/// (el servidor queda en rojo y la interfaz conserva lo último).
pub fn sondear(agente: &ureq::Agent, url: &str, est: &mut EstadoLlama) -> Result<Instantanea, String> {
    let base = url.trim_end_matches('/');
    let texto = |ruta: &str| -> Result<String, String> {
        let r = agente.get(&format!("{base}{ruta}")).call().map_err(|e| e.to_string())?;
        r.into_body().read_to_string().map_err(|e| e.to_string())
    };

    // /props: modelo, versión, número de conversaciones (cada 30 s).
    let refrescar = est.props.as_ref().is_none_or(|(t, _, _)| t.elapsed().as_secs() >= PASO_PROPS_S);
    if refrescar {
        let props: Value = crate::limpio::parsear(&texto("/props")?)?;
        let modelo = props
            .get("model_alias")
            .and_then(Value::as_str)
            .or_else(|| props.get("model_path").and_then(Value::as_str))
            .map(|m| m.rsplit('/').next().unwrap_or(m).trim_end_matches(".gguf").to_string());
        let n_ctx = props.pointer("/default_generation_settings/n_ctx").and_then(Value::as_u64);
        let total = props.get("total_slots").and_then(Value::as_u64).unwrap_or(1) as usize;
        let build = props.get("build_info").and_then(Value::as_str).map(str::to_string);
        // Servidores compatibles (halogen) ponen su nombre en build_info:
        // «halogen 0.22.2» → motor «halogen», versión «0.22.2».
        let (motor, build) = match build.as_deref().and_then(|b| b.split_once(' ')) {
            Some((nombre, version)) if nombre.chars().all(|c| c.is_ascii_alphabetic()) => {
                (nombre.to_string(), Some(version.to_string()))
            }
            _ => ("llama.cpp".to_string(), build),
        };
        let info = InfoChat { nombres: modelo.into_iter().collect(), contexto: n_ctx, motor: Some(motor), build };
        est.props = Some((Instant::now(), info, total));
    }
    let (info, total_slots) = est.props.as_ref().map(|(_, i, n)| (i.clone(), *n)).unwrap_or_default();

    // /slots y /metrics: opcionales (el servidor puede no exponerlos).
    let slots_json: Vec<Value> = texto("/slots").ok().and_then(|t| crate::limpio::parsear(&t).ok()).unwrap_or_default();
    let metricas = texto("/metrics").map(|t| parsear_metricas(&t)).unwrap_or_default();

    let mut slots: Vec<Slot> = slots_json.iter().map(|v| slot_de(v, &est.ultimos_escritos)).collect();
    if slots.is_empty() {
        slots =
            (0..total_slots).map(|i| Slot { id: Some(i as u32), n_ctx: info.contexto, ..Slot::default() }).collect();
    }
    for (v, s) in slots_json.iter().zip(&slots) {
        if s.activa
            && let (Some(id), Some(e)) = (s.id, escritos_de(v))
        {
            est.ultimos_escritos.insert(id, e);
        }
    }

    // Velocidad: diferencia con el sondeo anterior.
    let ahora = Instant::now();
    let por_slot: HashMap<u32, (u64, u64)> = slots
        .iter()
        .filter(|s| s.activa)
        .filter_map(|s| Some((s.id?, (s.generados.unwrap_or(0), s.procesados.unwrap_or(0)))))
        .collect();
    let m = |k: &str| metricas.get(k).copied();
    let (mut escritura, mut lectura) = (0.0, 0.0);
    if let Some(prev) = &est.anterior {
        let dt = ahora.duration_since(prev.t).as_secs_f64().max(1e-3);
        let detalle = slots_json.iter().any(|v| v.get("is_processing").is_some());
        if detalle {
            for (id, (e, p)) in &por_slot {
                let (e0, p0) = prev.por_slot.get(id).copied().unwrap_or((0, 0));
                // Si el contador baja, empezó una tarea nueva: cuenta desde 0.
                escritura += (if *e >= e0 { e - e0 } else { *e }) as f64 / dt;
                lectura += (if *p >= p0 { p - p0 } else { *p }) as f64 / dt;
            }
        } else {
            let d = |k: &str| match (m(k), prev.metricas.get(k)) {
                (Some(a), Some(b)) if a >= *b => a - b,
                _ => 0.0,
            };
            escritura = d("llamacpp:tokens_predicted_total") / dt;
            lectura = d("llamacpp:prompt_tokens_total") / dt;
        }

        // Última respuesta: al terminar una petición suben los acumulados.
        let d = |k: &str| match (m(k), prev.metricas.get(k)) {
            (Some(a), Some(b)) if a > *b => Some(a - b),
            _ => None,
        };
        if let Some(escritos) = d("llamacpp:tokens_predicted_total") {
            let seg_e = d("llamacpp:tokens_predicted_seconds_total");
            let leidos = d("llamacpp:prompt_tokens_total");
            let seg_l = d("llamacpp:prompt_seconds_total");
            est.ultima = Some(UltimaChat {
                t: Some(ahora_epoch()),
                prompt_tokens: leidos.map(|v| v as u64),
                completion_tokens: Some(escritos as u64),
                decode_tok_s: seg_e.filter(|s| *s > 0.0).map(|s| escritos / s),
                prefill_tok_s: leidos.zip(seg_l).filter(|(_, s)| *s > 0.0).map(|(l, s)| l / s),
                ttft_ms: seg_l.map(|s| (s * 1000.0) as u64),
                total_s: seg_e.zip(seg_l).map(|(a, b)| a + b),
            });
            est.peticiones += 1;
        }
    }

    // Máquina local: CPU, GPU, memoria y temperaturas.
    let (local, cpu, gpu) = sistema::maquina(base, &mut est.cpu);

    let t = ahora_epoch();
    if est.anterior.is_some() {
        est.historia.push(PuntoHistoria { t: Some(t), escritura: Some(escritura), lectura: Some(lectura), gpu, cpu });
        est.historia.retain(|p| p.t.unwrap_or(0.0) >= t - HISTORIA_MAX_S);
    }

    let leidos = m("llamacpp:prompt_tokens_total").map(|v| v as u64);
    let cacheados =
        m("llamacpp:prompt_tokens_cached_total").or_else(|| m("halogen:prompt_tokens_cached_total")).map(|v| v as u64);
    let aciertos = match (m("halogen:cache_hits_total"), m("halogen:cache_misses_total")) {
        (Some(h), Some(f)) if h + f > 0.0 => Some((h / (h + f) * 100.0).round() as u64),
        _ => cacheados
            .zip(leidos)
            .filter(|(c, l)| c + l > 0)
            .map(|(c, l)| (c as f64 / (c + l) as f64 * 100.0).round() as u64),
    };
    let peticiones = m("halogen:requests_total").map(|v| v as u64).unwrap_or(est.peticiones);

    est.anterior = Some(Lectura { t: ahora, por_slot, metricas: metricas.clone() });

    let chat = ChatApi {
        info: Some(info),
        ultima: est.ultima.clone(),
        totales: Some(TotalesChat {
            peticiones: Some(peticiones),
            prompt_tokens: leidos,
            completion_tokens: m("llamacpp:tokens_predicted_total").map(|v| v as u64),
            cache_aciertos: aciertos,
        }),
        slots,
        historia: est.historia.clone(),
        modelos: Vec::new(),
    };
    Ok(Instantanea {
        chat: Some(chat),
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
    fn metricas_prometheus() {
        let m =
            parsear_metricas("# HELP x\nllamacpp:prompt_tokens_total 38\nllamacpp:n_decode_total{slot=\"0\"} 198\n");
        assert_eq!(m.get("llamacpp:prompt_tokens_total"), Some(&38.0));
        assert_eq!(m.get("llamacpp:n_decode_total"), Some(&198.0));
    }

    #[test]
    fn metricas_con_etiquetas_se_suman() {
        let m = parsear_metricas(
            "vllm:prompt_tokens_total{engine=\"0\",model_name=\"a b\"} 10.0\n\
             vllm:prompt_tokens_total{engine=\"1\",model_name=\"a b\"} 5.0\n\
             vllm:ttft_seconds_bucket{le=\"+Inf\"} 3\nraro NaN\n",
        );
        assert_eq!(m.get("vllm:prompt_tokens_total"), Some(&15.0));
        assert_eq!(m.get("vllm:ttft_seconds_bucket"), Some(&3.0));
        assert!(!m.contains_key("raro"));
    }

    #[test]
    fn slot_activo_y_en_reposo() {
        let activo: Value = serde_json::from_str(
            r#"{"id":0,"n_ctx":4096,"is_processing":true,"n_prompt_tokens":228,"n_prompt_tokens_cache":28,
                "n_prompt_tokens_processed":10,"next_token":[{"n_decoded":190}]}"#,
        )
        .unwrap();
        let s = slot_de(&activo, &HashMap::new());
        assert!(s.activa);
        assert_eq!((s.cache, s.procesados, s.generados), (Some(28), Some(10), Some(190)));

        let reposo: Value =
            serde_json::from_str(r#"{"id":0,"n_ctx":4096,"is_processing":false,"n_prompt_tokens":637}"#).unwrap();
        let ult = HashMap::from([(0u32, 409u64)]);
        let s = slot_de(&reposo, &ult);
        assert!(!s.activa);
        assert_eq!((s.cache, s.generados), (Some(228), Some(409)));
    }

    #[test]
    fn next_token_antiguo_como_objeto() {
        let v: Value = serde_json::from_str(r#"{"next_token":{"n_decoded":7}}"#).unwrap();
        assert_eq!(escritos_de(&v), Some(7));
    }
}
