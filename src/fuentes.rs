// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Sondeo de varios servidores y agente HTTP con timeout.
//!
//! Cada servidor se sondea en **su propio hilo** (lo gestiona la librería
//! [`iatop_servidores`]): uno caído no afecta a los demás. El hilo de sondeo de
//! un servidor refresca `api/chat` + `puente/estado` cada 0,5 s y `api/estado`
//! cada 2 s (con caché), y va acumulando la historia de velocidad para que la
//! gráfica salga llena al arrancar:
//!
//! - La **primera** petición a `api/chat` (sin `desde`) trae los últimos 15 min
//!   de `historia`.
//! - Las siguientes piden solo lo nuevo con `?desde=<t del último punto>` y se
//!   fusionan con la historia acumulada (recortada a 15 min).
//!
//! La UI solo lee el último snapshot de cada servidor, así que la interfaz no se
//! congela jamás, ni aunque un servidor no responda.

use crate::datos::{ChatApi, EstadoApi, Instantanea, PuenteApi};
use iatop_servidores::config::Servidor;
use iatop_servidores::sondeo::{Estado, Sondeo};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Cadencia del director (s); la del chat sale de las preferencias.
const PASO_DIRECTOR: Duration = Duration::from_secs(2);
/// Segundos de historia que se conservan (la primera petición trae 15 min).
const HISTORIA_MAX_S: f64 = 15.0 * 60.0;

/// Construye el agente HTTP con timeout global de 3 s por petición.
fn crear_agente() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(3))).build().into()
}

/// GET bloqueante + deserialización tolerante. `Err` ante cualquier fallo de
/// red/parseo; jamás hace panic.
fn obtener<T: serde::de::DeserializeOwned>(agente: &ureq::Agent, url: &str) -> Result<T, String> {
    let respuesta = agente.get(url).call().map_err(|e| e.to_string())?;
    let mut cuerpo = respuesta.into_body();
    let texto = cuerpo.read_to_string().map_err(|e| e.to_string())?;
    crate::limpio::parsear(&texto)
}

// ===========================================================================
// Estado de sondeo de un servidor (fusión de historia, cachés, pausa)
// ===========================================================================

/// Datos mutantes de un servidor dentro del cierre de sondeo.
#[derive(Default)]
struct DatosServidor {
    /// Último snapshot completo correcto (se conserva tras un fallo y se usa al
    /// pausar). `None` hasta el primer sondeo correcto.
    inst: Option<Instantanea>,
    /// `t` del último punto de historia visto (para el parámetro `desde`).
    ultimo_t: Option<f64>,
    /// Instante del último sondeo al director (cadencia de 2 s).
    ultimo_dir: Option<Instant>,
    /// Estado del adaptador del servidor con `url` (llama.cpp, vLLM, Ollama).
    motor: crate::motores::EstadoMotor,
}

/// Estado compartido por todos los hilos de sondeo (un `Mutex` global; cada
/// servidor solo toca su entrada, y el cerrojo se suelta durante el HTTP).
#[derive(Default)]
struct EstadoSondeo {
    por_servidor: HashMap<String, DatosServidor>,
}

// ===========================================================================
// Gestor de sondeos (envuelve la librería iatop_servidores)
// ===========================================================================

/// Gestor del sondeo de varios servidores: mantiene vivos los hilos (el
/// `Sondeo` de la librería) y expone el estado compartido de cada servidor para
/// que la UI lo lea.
pub struct GestorSondeos {
    /// Estado compartido de cada servidor (clon del `Arc` de la librería).
    pub estados: Vec<Arc<Mutex<Estado<Instantanea>>>>,
    _sondeo: Sondeo<Instantanea>,
}

impl GestorSondeos {
    /// Arranca un hilo de sondeo por servidor. `pausa` se comparte con la UI
    /// (tecla `p`): el cierre lo consulta para congelar los sondeos.
    /// `intervalo` sale de las preferencias (0,5 / 1 / 2 s).
    pub fn nueva(servidores: Vec<Servidor>, pausa: Arc<AtomicBool>, intervalo: Duration) -> Self {
        let estado = Arc::new(Mutex::new(EstadoSondeo::default()));
        let agente = crear_agente();

        let est_chat = Arc::clone(&estado);
        let pausa_clon = Arc::clone(&pausa);
        let ag = agente.clone();
        let sondear = move |servidor: &Servidor| -> Result<Instantanea, String> {
            sondear_uno(&ag, &est_chat, &pausa_clon, servidor)
        };

        let sondeo = Sondeo::nuevo(&servidores, intervalo, sondear);
        let estados = (0..sondeo.num_servidores()).filter_map(|i| sondeo.estado(i)).collect();

        Self { estados, _sondeo: sondeo }
    }
}

/// Sondeo de un servidor: una pasada por fuente con la lógica `desde`, la caché
/// del director y la pausa. Devuelve `Err` si falla `api/chat` (el servidor
/// queda en rojo y se conservan los últimos datos).
fn sondear_uno(
    agente: &ureq::Agent,
    estado: &Arc<Mutex<EstadoSondeo>>,
    pausa: &AtomicBool,
    servidor: &Servidor,
) -> Result<Instantanea, String> {
    let nombre = servidor.nombre.clone();

    // Pausa: devuelve el último snapshot conocido sin tocar la red.
    if pausa.load(Ordering::Relaxed) {
        let g = estado.lock().unwrap_or_else(|e| e.into_inner());
        return Ok(g.por_servidor.get(&nombre).and_then(|d| d.inst.clone()).unwrap_or_default());
    }

    // Servidor con `url` (llama.cpp, vLLM u Ollama): su propio adaptador. El
    // estado se saca del mapa durante el HTTP y se devuelve después.
    if servidor.director.trim().is_empty()
        && let Some(url) = servidor.url.as_deref()
    {
        let mut motor = {
            let mut g = estado.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut g.por_servidor.entry(nombre.clone()).or_default().motor)
        };
        let res = crate::motores::sondear(agente, url, servidor.motor.as_deref(), &mut motor);
        let mut g = estado.lock().unwrap_or_else(|e| e.into_inner());
        let d = g.por_servidor.entry(nombre).or_default();
        d.motor = motor;
        if let Ok(inst) = &res {
            d.inst = Some(inst.clone());
        }
        return res;
    }

    // Lee el estado de fusión (cerrojo breve; se suelta antes del HTTP).
    let (ultimo_t, ultimo_dir, prev) = {
        let g = estado.lock().unwrap_or_else(|e| e.into_inner());
        let d = g.por_servidor.get(&nombre);
        (d.and_then(|d| d.ultimo_t), d.and_then(|d| d.ultimo_dir), d.and_then(|d| d.inst.clone()))
    };

    // --- api/chat: primera vez sin `desde` (trae 15 min); luego solo lo nuevo.
    let mut url_chat = format!("{}/api/chat", servidor.director);
    if let Some(t) = ultimo_t {
        url_chat.push_str(&format!("?desde={t}"));
    }
    let chat = obtener::<ChatApi>(agente, &url_chat)?; // Err => servidor en rojo

    // --- api/estado: cada 2 s; entre medias se reutiliza la caché.
    let debe_sondear_director = match ultimo_dir {
        Some(t) => t.elapsed() >= PASO_DIRECTOR,
        None => true,
    };
    let mut estado_api = prev.as_ref().and_then(|i| i.estado.clone());
    let mut estado_conectado = prev.as_ref().is_some_and(|i| i.estado_conectado);
    let mut nuevo_ultimo_dir = ultimo_dir;
    if debe_sondear_director {
        match obtener::<EstadoApi>(agente, &format!("{}/api/estado", servidor.director)) {
            Ok(est) => {
                estado_api = Some(est);
                estado_conectado = true;
                nuevo_ultimo_dir = Some(Instant::now());
            }
            Err(_) => {
                // Se conserva la caché anterior; no se actualiza el reloj.
            }
        }
    }

    // --- puente/estado: opcional (solo con motor halogen); si falla, caché.
    let mut puente = prev.as_ref().and_then(|i| i.puente.clone());
    if let Some(chat_url) = &servidor.chat
        && let Ok(p) = obtener::<PuenteApi>(agente, &format!("{}/puente/estado", chat_url))
    {
        puente = Some(p);
    }

    // --- Fusiona la historia nueva con la acumulada y recorta a 15 min.
    let mut inst = Instantanea {
        chat: Some(chat),
        estado: estado_api,
        puente,
        chat_conectado: true,
        estado_conectado,
        es_muestras: false,
        desfase_muestras: 0.0,
    };
    let mut ultimo_t_nuevo = ultimo_t;
    {
        let mut g = estado.lock().unwrap_or_else(|e| e.into_inner());
        let d = g.por_servidor.entry(nombre.clone()).or_default();
        if let Some(chat) = inst.chat.as_mut() {
            let nueva = std::mem::take(&mut chat.historia);
            let mut historia =
                d.inst.as_ref().and_then(|i| i.chat.as_ref()).map_or_else(Vec::new, |c| c.historia.clone());
            for p in nueva {
                let tp = p.t.unwrap_or(0.0);
                // `desde` es inclusivo: descarta el punto ya visto y conserva
                // solo los más nuevos (la historia viene ordenada por `t`).
                if ultimo_t_nuevo.is_none_or(|ut| tp > ut) {
                    historia.push(p);
                    ultimo_t_nuevo = Some(tp);
                }
            }
            if let Some(ut) = ultimo_t_nuevo {
                let corte = ut - HISTORIA_MAX_S;
                historia.retain(|p| p.t.unwrap_or(0.0) >= corte);
            }
            chat.historia = historia;
        }
        d.inst = Some(inst.clone());
        d.ultimo_t = ultimo_t_nuevo;
        if debe_sondear_director && nuevo_ultimo_dir.is_some() {
            d.ultimo_dir = nuevo_ultimo_dir;
        }
    }
    Ok(inst)
}

// ===========================================================================
// Carga puntual (modo --captura sin --muestras)
// ===========================================================================

/// Sondea un servidor una sola vez (sin fusión de historia: la primera
/// petición ya trae 15 min). Se usa en el modo captura.
pub fn cargar_red_servidor(servidor: &Servidor) -> Instantanea {
    let agente = crear_agente();
    if servidor.director.trim().is_empty()
        && let Some(url) = servidor.url.as_deref()
    {
        // Dos sondeos separados medio segundo, para tener velocidad.
        let mut est = crate::motores::EstadoMotor::default();
        let motor = servidor.motor.as_deref();
        let _ = crate::motores::sondear(&agente, url, motor, &mut est);
        std::thread::sleep(Duration::from_millis(500));
        return crate::motores::sondear(&agente, url, motor, &mut est).unwrap_or_else(|_| Instantanea::vacia());
    }
    let mut inst = Instantanea::vacia();
    if let Ok(chat) = obtener::<ChatApi>(&agente, &format!("{}/api/chat", servidor.director)) {
        inst.chat_conectado = true;
        inst.chat = Some(chat);
    }
    if let Ok(est) = obtener::<EstadoApi>(&agente, &format!("{}/api/estado", servidor.director)) {
        inst.estado_conectado = true;
        inst.estado = Some(est);
    }
    if let Some(chat_url) = &servidor.chat {
        inst.puente = obtener::<PuenteApi>(&agente, &format!("{}/puente/estado", chat_url)).ok();
    }
    inst
}

/// Construye los estados compartidos para el modo captura (una pasada por
/// servidor). Devuelve un `Vec` parallel al de `servidores`.
pub fn estados_captura(servidores: &[Servidor]) -> Vec<Arc<Mutex<Estado<Instantanea>>>> {
    servidores
        .iter()
        .map(|servidor| {
            let inst = cargar_red_servidor(servidor);
            let ok = inst.chat_conectado;
            let estado =
                Estado { ultimo: Some(inst), ok, error: None, desde_ultimo_ok: Instant::now(), fallos_seguidos: 0 };
            Arc::new(Mutex::new(estado))
        })
        .collect()
}
