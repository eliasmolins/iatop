// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Servidores con `url`: elige el adaptador (llama.cpp, vLLM u Ollama). Si la
//! configuración no dice el motor, se detecta al conectar mirando qué rutas
//! responde el servidor, y se recuerda mientras siga respondiendo.

use crate::datos::Instantanea;
use crate::{llamacpp, ollama, vllm};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motor {
    LlamaCpp,
    Vllm,
    Ollama,
}

impl Motor {
    fn de_nombre(m: &str) -> Option<Self> {
        match iatop_servidores::config::normalizar_motor(m)? {
            "vllm" => Some(Motor::Vllm),
            "ollama" => Some(Motor::Ollama),
            _ => Some(Motor::LlamaCpp),
        }
    }
}

/// Estado de un servidor con `url`, sea cual sea su motor.
#[derive(Default)]
pub struct EstadoMotor {
    motor: Option<Motor>,
    llama: llamacpp::EstadoLlama,
    vllm: vllm::EstadoVllm,
    ollama: ollama::EstadoOllama,
}

/// ¿`ruta` responde 200 con un JSON que tiene `clave`?
fn responde(agente: &ureq::Agent, base: &str, ruta: &str, clave: &str) -> bool {
    agente
        .get(&format!("{base}{ruta}"))
        .call()
        .ok()
        .and_then(|r| r.into_body().read_to_string().ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v.get(clave).is_some())
}

/// Detecta el motor: `/props` es de llama.cpp, `/api/version` de Ollama y
/// `/v1/models` sin las anteriores, de vLLM (que además tiene `/version`).
fn detectar(agente: &ureq::Agent, base: &str) -> Result<Motor, String> {
    if responde(agente, base, "/props", "default_generation_settings") || responde(agente, base, "/slots", "0") {
        return Ok(Motor::LlamaCpp);
    }
    if responde(agente, base, "/api/version", "version") {
        return Ok(Motor::Ollama);
    }
    if responde(agente, base, "/v1/models", "data") {
        return Ok(Motor::Vllm);
    }
    // Ni siquiera responde: el mismo error que daría el sondeo.
    agente.get(&format!("{base}/v1/models")).call().map_err(|e| e.to_string())?;
    Err("motor desconocido: no es llama.cpp, vLLM ni Ollama (fíjalo con motor = \"…\")".into())
}

/// Un sondeo del servidor de `url` con el adaptador que le toca.
pub fn sondear(
    agente: &ureq::Agent,
    url: &str,
    motor: Option<&str>,
    est: &mut EstadoMotor,
) -> Result<Instantanea, String> {
    let base = url.trim_end_matches('/');
    let motor = match (motor.and_then(Motor::de_nombre), est.motor) {
        (Some(m), _) | (None, Some(m)) => m,
        (None, None) => detectar(agente, base)?,
    };
    est.motor = Some(motor);
    let res = match motor {
        Motor::LlamaCpp => llamacpp::sondear(agente, base, &mut est.llama),
        Motor::Vllm => vllm::sondear(agente, base, &mut est.vllm),
        Motor::Ollama => ollama::sondear(agente, base, &mut est.ollama),
    };
    // Si deja de responder, al volver se detecta de nuevo (puede ser otro
    // servidor en el mismo puerto).
    if res.is_err() {
        est.motor = None;
    }
    res
}
