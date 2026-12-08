// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Preferencias del usuario: la sección `[preferencias]`
//! de `~/.config/iatop/config.toml`.
//!
//! Reglas:
//! - Claves aceptadas **en inglés y en español** (`#[serde(alias)]`); al
//!   guardar se escriben en español.
//! - Un campo que falte o venga mal nunca rompe: `#[serde(default)]` +
//!   `Preferencias::default()`.
//! - El estado vivo es un global (`PREFS`) que la UI y el formateo de números
//!   consultan con [`prefs()`]; se cambia con [`set_prefs`].

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

/// Preferencias completas de iatop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferencias {
    /// Idioma de la interfaz: `es` o `en`.
    #[serde(default = "def_idioma", alias = "language")]
    pub idioma: String,
    /// Refresco del dibujo en fps: 5, 10 o 20.
    #[serde(default = "def_fps", alias = "fps", alias = "refresh")]
    pub refresco: u16,
    /// Intervalo de sondeo en segundos: 0,5 / 1 / 2.
    #[serde(default = "def_sondeo", alias = "poll", alias = "polling")]
    pub sondeo: f64,
    /// Formato de números: `en` (1,234.5, por defecto) o `es` (1.234.5). El
    /// separador decimal es siempre punto.
    #[serde(default = "def_formato", alias = "number_format")]
    pub formato: String,
    /// Mostrar el reloj en la cabecera.
    #[serde(default = "def_true", alias = "clock")]
    pub reloj: bool,
    /// Mostrar segundos en el reloj.
    #[serde(default = "def_true", alias = "clock_seconds")]
    pub reloj_segundos: bool,
    /// Ventana de la gráfica en minutos: 1, 5 o 15.
    #[serde(default = "def_uno", alias = "chart_window")]
    pub ventana_grafica: u16,
    /// Símbolo de la gráfica: `bloque` (por defecto), `relleno` (braille) o
    /// `linea`.
    #[serde(default = "def_bloque", alias = "chart_symbol")]
    pub simbolo_grafica: String,
    /// Relleno bajo la curva.
    #[serde(default = "def_true", alias = "chart_fill")]
    pub relleno_grafica: bool,
    /// Escala de la gráfica: `auto` o `fija`.
    #[serde(default = "def_auto", alias = "scale")]
    pub escala: String,
    /// Tope de la escala fija.
    #[serde(default = "def_cien", alias = "scale_value")]
    pub escala_valor: u16,
    /// Mostrar la gráfica de lectura.
    #[serde(default = "def_true", alias = "show_read")]
    pub mostrar_lectura: bool,
    /// Números grandes de tok/s.
    #[serde(default = "def_true", alias = "big_numbers")]
    pub numeros_grandes: bool,
    /// Mostrar las conversaciones libres.
    #[serde(default = "def_true", alias = "show_free")]
    pub mostrar_libres: bool,
    /// Orden de las conversaciones: `numero`, `actividad` o `contexto`.
    #[serde(default = "def_numero", alias = "order")]
    pub orden: String,
    /// Barra de contexto: `tramos` o `simple`.
    #[serde(default = "def_tramos", alias = "context_bar")]
    pub barra_contexto: String,
    /// Minigráfica de tok/s por fila de conversación.
    #[serde(default = "def_true", alias = "mini_chart")]
    pub mini_tok: bool,
    /// Medidor visible: CPU.
    #[serde(default = "def_true")]
    pub med_cpu: bool,
    /// Medidor visible: GPU.
    #[serde(default = "def_true")]
    pub med_gpu: bool,
    /// Medidor visible: RAM.
    #[serde(default = "def_true")]
    pub med_ram: bool,
    /// Medidores visibles: temperaturas.
    #[serde(default = "def_true")]
    pub med_temps: bool,
    /// Medidor visible: potencia.
    #[serde(default = "def_true")]
    pub med_potencia: bool,
    /// Unidad de temperatura: `c` o `f`.
    #[serde(default = "def_c", alias = "temperature_unit")]
    pub unidad_temperatura: String,
    /// Tema activo.
    #[serde(default = "def_iatop", alias = "theme")]
    pub tema: String,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            idioma: "es".into(),
            refresco: 10,
            sondeo: 0.5,
            formato: "en".into(),
            reloj: true,
            reloj_segundos: true,
            ventana_grafica: 1,
            simbolo_grafica: "bloque".into(),
            relleno_grafica: true,
            escala: "auto".into(),
            escala_valor: 100,
            mostrar_lectura: true,
            numeros_grandes: true,
            mostrar_libres: true,
            orden: "numero".into(),
            barra_contexto: "tramos".into(),
            mini_tok: true,
            med_cpu: true,
            med_gpu: true,
            med_ram: true,
            med_temps: true,
            med_potencia: true,
            unidad_temperatura: "c".into(),
            tema: "iatop".into(),
        }
    }
}

fn def_idioma() -> String {
    "es".into()
}
fn def_fps() -> u16 {
    10
}
fn def_sondeo() -> f64 {
    0.5
}
fn def_formato() -> String {
    "en".into()
}
fn def_true() -> bool {
    true
}
fn def_uno() -> u16 {
    1
}
fn def_bloque() -> String {
    "bloque".into()
}
fn def_auto() -> String {
    "auto".into()
}
fn def_cien() -> u16 {
    100
}
fn def_numero() -> String {
    "numero".into()
}
fn def_tramos() -> String {
    "tramos".into()
}
fn def_c() -> String {
    "c".into()
}
fn def_iatop() -> String {
    "iatop".into()
}

// ---------------------------------------------------------------------------
// Global vivo
// ---------------------------------------------------------------------------

static PREFS: std::sync::OnceLock<RwLock<Preferencias>> = std::sync::OnceLock::new();

fn slot() -> &'static RwLock<Preferencias> {
    PREFS.get_or_init(|| RwLock::new(Preferencias::default()))
}

/// Copia de las preferencias activas.
#[must_use]
pub fn prefs() -> Preferencias {
    slot().read().map(|p| p.clone()).unwrap_or_default()
}

/// Sustituye las preferencias activas.
pub fn set_prefs(p: Preferencias) {
    if let Ok(mut w) = slot().write() {
        *w = p;
    }
}

// ---------------------------------------------------------------------------
// Carga y guardado en config.toml
// ---------------------------------------------------------------------------

/// Carga las preferencias de `ruta` (sección `[preferencias]`); si no existen,
/// las devuelve por defecto y las instala como activas.
pub fn cargar(ruta: &Path) -> Preferencias {
    let p = std::fs::read_to_string(ruta).ok().map_or_else(Preferencias::default, |texto| {
        let valor: toml::Value = toml::from_str(&texto).unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
        valor.get("preferencias").and_then(|v| v.clone().try_into().ok()).unwrap_or_default()
    });
    set_prefs(p.clone());
    p
}

/// Guarda servidores y preferencias en `ruta`, conservando el resto del
/// archivo (comentarios se pierden sólo en la sección reescrita). Con
/// `servidores = None` (sesión con solo parte de la lista, p. ej. `--url`) la
/// lista de servidores del archivo no se toca.
pub fn guardar(ruta: &Path, servidores: Option<&[iatop_servidores::config::Servidor]>, p: &Preferencias) {
    let mut valor: toml::Value = std::fs::read_to_string(ruta)
        .ok()
        .and_then(|t| t.parse::<toml::Value>().ok())
        .unwrap_or_else(|| toml::Value::Table(toml::map::Map::new()));
    let tabla = valor.as_table_mut().expect("valor nuevo es tabla");
    // Nunca se guarda una lista de servidores vacía: se conserva la del archivo.
    if let Some(servidores) = servidores.filter(|s| !s.is_empty()) {
        let serv: Vec<toml::Value> = servidores
            .iter()
            .map(|s| {
                let mut t = toml::map::Map::new();
                t.insert("nombre".into(), toml::Value::String(s.nombre.clone()));
                if let Some(url) = &s.url {
                    t.insert("url".into(), toml::Value::String(url.clone()));
                }
                if let Some(motor) = &s.motor {
                    t.insert("motor".into(), toml::Value::String(motor.clone()));
                }
                if !s.director.is_empty() {
                    t.insert("director".into(), toml::Value::String(s.director.clone()));
                }
                if let Some(chat) = &s.chat {
                    t.insert("chat".into(), toml::Value::String(chat.clone()));
                }
                toml::Value::Table(t)
            })
            .collect();
        tabla.insert("servidor".into(), toml::Value::Array(serv));
    }
    if let Ok(pref) = toml::Value::try_from(p) {
        tabla.insert("preferencias".into(), pref);
    }
    if let Some(dir) = ruta.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(texto) = toml::to_string(&valor) {
        // La versión anterior queda en `config.toml.anterior` por si hay que
        // deshacer (solo si cambia algo).
        let previo = std::fs::read_to_string(ruta).ok();
        if previo.as_deref() != Some(texto.as_str()) {
            if previo.is_some() {
                let _ = std::fs::copy(ruta, ruta.with_extension("toml.anterior"));
            }
            let _ = std::fs::write(ruta, texto);
        }
    }
}

/// Ruta de configuración: la de `--config` o la de [`iatop_servidores`].
#[must_use]
pub fn ruta_config(ruta: Option<&Path>) -> PathBuf {
    ruta.map(PathBuf::from).unwrap_or_else(iatop_servidores::config::ruta_config)
}
