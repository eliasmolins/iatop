// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Estructuras de datos tolerantes (serde) para las tres fuentes de iatop y
//! el contenedor de instantánea que lee la UI.
//!
//! Regla de oro: **un campo que falte (o venga `null`) nunca rompe el parseo**.
//! Por eso todos los numéricos son `Option`, los flags son `bool` con
//! `#[serde(default)]`, y los objetos anidados son `Option`. La UI extrae los
//! valores con `unwrap_or`, jamás con `unwrap`.
//!
//! Estas estructuras declaran solo los campos que la UI muestra. El resto de
//! los campos de la API se ignoran al deserializar (serde los descarta), así
//! que ni un campo que falta ni uno que sobra rompen el parseo.

use serde::Deserialize;
use std::path::Path;

// ===========================================================================
// Fuente 1: http://<host>:7575/api/chat  (API del director)
// ===========================================================================

#[derive(Debug, Default, Deserialize, Clone)]
pub struct InfoChat {
    #[serde(default)]
    pub nombres: Vec<String>,
    #[serde(default)]
    pub contexto: Option<u64>,
    #[serde(default)]
    pub motor: Option<String>,
    #[serde(default)]
    pub build: Option<String>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct UltimaChat {
    #[serde(default)]
    pub t: Option<f64>,
    #[serde(default)]
    pub prompt_tokens: Option<u64>,
    #[serde(default)]
    pub completion_tokens: Option<u64>,
    #[serde(default)]
    pub decode_tok_s: Option<f64>,
    #[serde(default)]
    pub prefill_tok_s: Option<f64>,
    #[serde(default)]
    pub ttft_ms: Option<u64>,
    #[serde(default)]
    pub total_s: Option<f64>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct TotalesChat {
    #[serde(default)]
    pub peticiones: Option<u64>,
    #[serde(default)]
    pub prompt_tokens: Option<u64>,
    #[serde(default)]
    pub completion_tokens: Option<u64>,
    #[serde(default)]
    pub cache_aciertos: Option<u64>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct Slot {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub activa: bool,
    #[serde(default)]
    pub n_ctx: Option<u64>,
    #[serde(default)]
    pub prompt: Option<u64>,
    #[serde(default)]
    pub procesados: Option<u64>,
    #[serde(default)]
    pub cache: Option<u64>,
    #[serde(default)]
    pub generados: Option<u64>,
    /// tok/s de la conversación dado por el adaptador (vLLM: estimado como la
    /// velocidad total entre las peticiones en curso). Sin él, la UI lo
    /// calcula con la diferencia de `generados` entre fotogramas.
    #[serde(default)]
    pub tok_s: Option<f64>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct PuntoHistoria {
    #[serde(default)]
    pub t: Option<f64>,
    /// tok/s de escritura (decode). En el JSON se llama `gen` (palabra reservada en ed. 2024).
    #[serde(default)]
    #[serde(rename = "gen")]
    pub escritura: Option<f64>,
    /// tok/s de lectura (prefill). En el JSON se llama `pp`.
    #[serde(default)]
    #[serde(rename = "pp")]
    pub lectura: Option<f64>,
    #[serde(default)]
    pub gpu: Option<u32>,
    #[serde(default)]
    pub cpu: Option<u32>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct ChatApi {
    #[serde(default)]
    pub info: Option<InfoChat>,
    #[serde(default)]
    pub ultima: Option<UltimaChat>,
    #[serde(default)]
    pub totales: Option<TotalesChat>,
    #[serde(default)]
    pub slots: Vec<Slot>,
    #[serde(default)]
    pub historia: Vec<PuntoHistoria>,
    /// Modelos cargados (Ollama): se pintan en lugar de las conversaciones.
    #[serde(default)]
    pub modelos: Vec<ModeloCargado>,
}

/// Un modelo cargado en memoria (Ollama, `/api/ps`).
#[derive(Debug, Default, Deserialize, Clone, PartialEq)]
pub struct ModeloCargado {
    pub nombre: String,
    /// Memoria que ocupa, en GiB, y la parte que está en la GPU.
    pub gib: f64,
    pub gib_gpu: f64,
    pub contexto: Option<u64>,
    /// Hora local a la que se descarga si nadie lo usa («12:29»).
    pub expira: Option<String>,
}

// ===========================================================================
// Fuente 2: http://<host>:8732/puente/estado  (puente opcional por conversación)
// ===========================================================================

#[derive(Debug, Default, Deserialize, Clone)]
pub struct ConversacionPuente {
    #[serde(default)]
    pub inicio: Option<f64>,
    #[serde(default)]
    pub generados: Option<u64>,
    #[serde(default)]
    pub fin: Option<f64>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct PuenteApi {
    #[serde(default)]
    pub conversaciones: Vec<ConversacionPuente>,
}

// ===========================================================================
// Fuente 3: http://<host>:7575/api/estado  (director)
// ===========================================================================

#[derive(Debug, Default, Deserialize, Clone)]
pub struct ModoActual {
    #[serde(default)]
    pub modo: Option<String>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct InfoModo {
    #[serde(default)]
    pub nombre: Option<String>,
}

/// Paso de un cambio de modo: el director lo manda unas veces como objeto y
/// otras como línea de texto del registro; ambas formas se aceptan (un campo
/// raro nunca debe romper la fuente entera).
#[derive(Debug, Deserialize, Clone)]
#[serde(untagged)]
pub enum PasoCambio {
    Linea(String),
    Detalle {
        #[serde(default)]
        nombre: Option<String>,
        #[serde(default)]
        estado: Option<String>,
    },
}

impl PasoCambio {
    /// Texto legible del paso, si lo trae.
    #[must_use]
    pub fn texto(&self) -> Option<&str> {
        match self {
            PasoCambio::Linea(s) => Some(s.as_str()),
            PasoCambio::Detalle { nombre, estado } => nombre.as_deref().or(estado.as_deref()),
        }
    }
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct Cambio {
    #[serde(default)]
    pub en_curso: bool,
    #[serde(default)]
    pub pasos: Vec<PasoCambio>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct Servicio {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub nombre: Option<String>,
    #[serde(default)]
    pub estado: Option<String>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct ProcesoGpu {
    #[serde(default)]
    pub gib: Option<f64>,
    #[serde(default)]
    pub unidad: Option<String>,
    #[serde(default)]
    pub nombre: Option<String>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct Memoria {
    #[serde(default)]
    pub total_gib: Option<f64>,
    #[serde(default)]
    pub disponible_gib: Option<f64>,
    #[serde(default)]
    pub gpu: Vec<ProcesoGpu>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct Temperatura {
    #[serde(default)]
    pub cpu: Option<f64>,
    #[serde(default)]
    pub gpu: Option<f64>,
    #[serde(default)]
    pub vatios: Option<f64>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct Trabajo {
    #[serde(default)]
    pub tipo: Option<String>,
    #[serde(default)]
    pub gib: Option<f64>,
    #[serde(default)]
    pub estado: Option<String>,
    #[serde(default)]
    pub mensaje: Option<String>,
}

#[derive(Debug, Default, Deserialize, Clone)]
pub struct EstadoApi {
    #[serde(default)]
    pub modo: Option<ModoActual>,
    #[serde(default)]
    pub modos: std::collections::HashMap<String, InfoModo>,
    #[serde(default)]
    pub cambio: Option<Cambio>,
    #[serde(default)]
    pub servicios: Vec<Servicio>,
    #[serde(default)]
    pub memoria: Option<Memoria>,
    #[serde(default)]
    pub temperatura: Option<Temperatura>,
    #[serde(default)]
    pub trabajos: Vec<Trabajo>,
}

// ===========================================================================
// Instantánea compartida
// ===========================================================================

/// Foto del estado de todas las fuentes en un instante. La UI solo lee esto.
///
/// Cada fuente es `Option`: si nunca ha cargado (o la fuente no existe, como el
/// motor sin puente), vale `None` y la UI lo representará con guiones.
#[derive(Debug, Default, Clone)]
pub struct Instantanea {
    pub chat: Option<ChatApi>,
    pub estado: Option<EstadoApi>,
    pub puente: Option<PuenteApi>,
    /// `true` si el último sondeo a `api/chat` respondió con éxito.
    pub chat_conectado: bool,
    /// `true` si el último sondeo a `api/estado` respondió con éxito.
    pub estado_conectado: bool,
    /// `true` si los datos vienen de `--muestras`: no hay sondeo vivo que
    /// muestre, así que las minigráficas se siembran una sola vez.
    pub es_muestras: bool,
    /// Desfase sumado a la historia en modo muestras, para alinear los tiempos
    /// de las conversaciones del puente con la ventana desplazada.
    pub desfase_muestras: f64,
}

impl Instantanea {
    /// Crea una instantánea vacía (sin datos, sin conexión).
    pub fn vacia() -> Self {
        Self::default()
    }

    /// Carga las tres fuentes desde los JSON de `directorio` (modo --muestras).
    /// La historia de los JSON es de una captura antigua: se recorta a la
    /// ventana activa y se desplazan todos los tiempos para que el último punto
    /// sea «ahora» y la gráfica salga con datos en lugar de vacía.
    pub fn desde_muestras(directorio: &Path) -> Self {
        let mut chat = leer_json::<ChatApi>(&directorio.join("api-chat.json"));
        let estado = leer_json::<EstadoApi>(&directorio.join("api-estado.json"));
        let puente = leer_json::<PuenteApi>(&directorio.join("puente-estado.json"));
        let desfase = chat.as_mut().map_or(0.0, refrescar_historia);
        let chat_conectado = chat.is_some();
        let estado_conectado = estado.is_some();
        Instantanea {
            chat,
            estado,
            puente,
            // En modo muestras asumimos conectado: los datos son reales.
            chat_conectado,
            estado_conectado,
            es_muestras: true,
            desfase_muestras: desfase,
        }
    }
}

/// Segundos de la ventana por defecto de la gráfica (la de 60 s).
const VENTANA_MUESTRAS_S: f64 = 60.0;

/// Recorta la historia a la ventana de 60 s con más actividad de escritura o
/// lectura y desplaza todos los tiempos para que su último punto sea «ahora».
/// Devuelve el desfase aplicado (0 si no había historia).
fn refrescar_historia(chat: &mut ChatApi) -> f64 {
    let Some(fin) = ventana_activa(&chat.historia) else {
        return 0.0;
    };
    chat.historia.retain(|p| p.t.unwrap_or(0.0) <= fin);
    let ahora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let desfase = ahora - fin;
    for p in chat.historia.iter_mut() {
        if let Some(t) = p.t.as_mut() {
            *t += desfase;
        }
    }
    if let Some(u) = chat.ultima.as_mut()
        && let Some(t) = u.t.as_mut()
    {
        *t += desfase;
    }
    desfase
}

/// Fin (en `t`) de la ventana de 60 s con más suma de tok/s de la historia;
/// `None` si no hay historia.
fn ventana_activa(historia: &[PuntoHistoria]) -> Option<f64> {
    let ultimo = historia.last()?.t.unwrap_or(0.0);
    // Un punto cada 0,5 s: la ventana cubre como mucho 120 puntos.
    const PUNTOS: usize = (VENTANA_MUESTRAS_S / 0.5) as usize;
    let mut mejor = (f64::MIN, ultimo);
    for (i, punto) in historia.iter().enumerate() {
        let suma: f64 = historia
            .iter()
            .skip(i.saturating_sub(PUNTOS))
            .take(i + 1)
            .map(|p| (p.escritura.unwrap_or(0.0) + p.lectura.unwrap_or(0.0)).max(0.0))
            .sum();
        if suma > mejor.0 {
            mejor = (suma, punto.t.unwrap_or(0.0));
        }
    }
    Some(mejor.1)
}

/// Lee y deserializa un JSON tolerante; devuelve `None` si el fichero no existe
/// o el parseo falla (nunca hace panic).
pub fn leer_json<T: serde::de::DeserializeOwned>(ruta: &Path) -> Option<T> {
    let texto = std::fs::read_to_string(ruta).ok().or_else(|| muestra_incrustada(ruta))?;
    crate::limpio::parsear(&texto).ok()
}

/// Las muestras van también dentro del binario, para que `iatop --muestras`
/// funcione instalado, fuera de la carpeta del código.
fn muestra_incrustada(ruta: &Path) -> Option<String> {
    let texto = match ruta.file_name()?.to_str()? {
        "api-chat.json" => include_str!("../muestras/api-chat.json"),
        "api-estado.json" => include_str!("../muestras/api-estado.json"),
        "puente-estado.json" => include_str!("../muestras/puente-estado.json"),
        _ => return None,
    };
    Some(texto.to_string())
}
