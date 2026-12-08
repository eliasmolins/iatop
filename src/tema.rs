// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Paleta de colores, temas y helpers de presentación para iatop.
//!
//! Todo el estilo vive aquí: la paleta es un [`Tema`] dinámico (cada tema es un
//! TOML en `temas/*.toml`, incluidos los del usuario en
//! `~/.config/iatop/temas/`), con color verdadero (RGB). El tema activo se
//! cambia en vivo con [`aplicar_tema`] y se lee con [`paleta`].
//!
//! Aquí viven también el degradado de los medidores y el formateo de números
//! (es/en según las preferencias): `ui.rs` nunca inventa un color ni un
//! formato, sino que pide un campo del tema o una función de este módulo.

use ratatui::style::Color;
use std::path::PathBuf;
use std::sync::RwLock;

use crate::preferencias::prefs;

// ---------------------------------------------------------------------------
// Tema dinámico
// ---------------------------------------------------------------------------

/// Paleta completa de un tema. Los campos reproducen las antiguas constantes.
#[derive(Debug, Clone, Copy)]
pub struct Tema {
    /// Fondo general.
    pub fondo: Color,
    /// Fondo de la barra de cabecera.
    pub fondo_cabecera: Color,
    /// Pista de las barras y pastillas del pie.
    pub pista: Color,
    /// Borde de los paneles.
    pub borde: Color,
    /// Texto principal.
    pub texto: Color,
    /// Texto secundario / unidades.
    pub atenuado: Color,
    /// Texto muy atenuado: ejes, marcas.
    pub terciario: Color,
    /// Acento de la marca `iatop` y de la selección.
    pub acento: Color,
    /// Modo Programación.
    pub modo_programacion: Color,
    /// Modo Fábrica.
    pub modo_fabrica: Color,
    /// Modo Omni.
    pub modo_omni: Color,
    /// Modo desconocido.
    pub modo_desconocido: Color,
    /// Gráfica de escritura (decode).
    pub escritura: Color,
    /// Gráfica de lectura (prefill).
    pub lectura: Color,
    /// Degradado de los medidores: valor bajo.
    pub med_bajo: Color,
    /// Degradado de los medidores: valor medio.
    pub med_medio: Color,
    /// Degradado de los medidores: valor alto.
    pub med_alto: Color,
    /// Tramo de RAM del chat.
    pub ram_chat: Color,
    /// Resto del sistema.
    pub ram_sistema: Color,
    /// Barra de contexto: caché.
    pub seg_cache: Color,
    /// Barra de contexto: prompt.
    pub seg_prompt: Color,
    /// Barra de contexto: escrito.
    pub seg_escrito: Color,
    /// Pista de la barra de contexto.
    pub pista_conv: Color,
    /// Relleno bajo la curva de escritura.
    pub relleno_escritura: Color,
    /// Relleno bajo la curva de lectura.
    pub relleno_lectura: Color,
    /// Estado escribiendo / servicio encendido.
    pub estado_escribiendo: Color,
    /// Estado leyendo.
    pub estado_leyendo: Color,
    /// Estado en reposo.
    pub estado_repozo: Color,
    /// Estado libre.
    pub estado_libre: Color,
    /// Alerta / sin conexión.
    pub rojo: Color,
    /// Fondo de la fila seleccionada.
    pub seleccion_fondo: Color,
}

impl Default for Tema {
    fn default() -> Self {
        Self {
            fondo: rgb(0x0B, 0x0F, 0x14),
            fondo_cabecera: rgb(0x11, 0x18, 0x27),
            pista: rgb(0x1F, 0x29, 0x37),
            borde: rgb(0x2A, 0x33, 0x40),
            texto: rgb(0xD6, 0xDE, 0xE8),
            atenuado: rgb(0x7D, 0x88, 0x96),
            terciario: rgb(0x4A, 0x54, 0x62),
            acento: rgb(0x2D, 0xD4, 0xBF),
            modo_programacion: rgb(0x38, 0xBD, 0xF8),
            modo_fabrica: rgb(0xF5, 0x9E, 0x0B),
            modo_omni: rgb(0xA7, 0x8B, 0xFA),
            modo_desconocido: rgb(0x9C, 0xA3, 0xAF),
            escritura: rgb(0xFB, 0xBF, 0x24),
            lectura: rgb(0x38, 0xBD, 0xF8),
            med_bajo: rgb(0x4A, 0xDE, 0x80),
            med_medio: rgb(0xFB, 0xBF, 0x24),
            med_alto: rgb(0xF8, 0x71, 0x71),
            ram_chat: rgb(0x38, 0xBD, 0xF8),
            ram_sistema: rgb(0x64, 0x74, 0x8B),
            seg_cache: rgb(0x3B, 0x6B, 0x8C),
            seg_prompt: rgb(0x38, 0xBD, 0xF8),
            seg_escrito: rgb(0xF5, 0x9E, 0x0B),
            pista_conv: rgb(0x11, 0x18, 0x27),
            relleno_escritura: rgb(0x1A, 0x14, 0x08),
            relleno_lectura: rgb(0x08, 0x14, 0x26),
            estado_escribiendo: rgb(0x4A, 0xDE, 0x80),
            estado_leyendo: rgb(0x38, 0xBD, 0xF8),
            estado_repozo: rgb(0x9C, 0xA3, 0xAF),
            estado_libre: rgb(0x4B, 0x55, 0x63),
            rojo: rgb(0xF8, 0x71, 0x71),
            seleccion_fondo: rgb(0x17, 0x21, 0x2E),
        }
    }
}

/// Construye un color verdadero.
const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

/// Interpreta «#rrggbb» en un color verdadero.
fn color_hex(s: &str) -> Option<Color> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(rgb(r, g, b))
}

/// Construye un tema desde el texto TOML de un archivo: sección `[tema]` con
/// `nombre` y colores hex. Los campos que falten quedan con el valor por
/// defecto.
#[must_use]
pub fn tema_desde_toml(texto: &str) -> Tema {
    let mut t = Tema::default();
    let Ok(valor) = toml::from_str::<toml::Value>(texto) else {
        return t;
    };
    let Some(tabla) = valor.get("tema").and_then(|v| v.as_table()) else {
        return t;
    };
    macro_rules! campo {
        ($clave:literal, $campo:ident) => {
            if let Some(s) = tabla.get($clave).and_then(|v| v.as_str())
                && let Some(c) = color_hex(s)
            {
                t.$campo = c;
            }
        };
    }
    campo!("fondo", fondo);
    campo!("fondo_cabecera", fondo_cabecera);
    campo!("pista", pista);
    campo!("borde", borde);
    campo!("texto", texto);
    campo!("atenuado", atenuado);
    campo!("terciario", terciario);
    campo!("acento", acento);
    campo!("modo_programacion", modo_programacion);
    campo!("modo_fabrica", modo_fabrica);
    campo!("modo_omni", modo_omni);
    campo!("modo_desconocido", modo_desconocido);
    campo!("escritura", escritura);
    campo!("lectura", lectura);
    campo!("med_bajo", med_bajo);
    campo!("med_medio", med_medio);
    campo!("med_alto", med_alto);
    campo!("ram_chat", ram_chat);
    campo!("ram_sistema", ram_sistema);
    campo!("seg_cache", seg_cache);
    campo!("seg_prompt", seg_prompt);
    campo!("seg_escrito", seg_escrito);
    campo!("pista_conv", pista_conv);
    campo!("relleno_escritura", relleno_escritura);
    campo!("relleno_lectura", relleno_lectura);
    campo!("estado_escribiendo", estado_escribiendo);
    campo!("estado_leyendo", estado_leyendo);
    campo!("estado_repozo", estado_repozo);
    campo!("estado_libre", estado_libre);
    campo!("rojo", rojo);
    campo!("seleccion_fondo", seleccion_fondo);
    t
}

// ---------------------------------------------------------------------------
// Temas incluidos y del usuario
// ---------------------------------------------------------------------------

/// Temas que viajan con el binario (un TOML cada uno).
const TEMAS_INCLUIDOS: &[(&str, &str)] = &[
    ("iatop", include_str!("../temas/iatop.toml")),
    ("claro", include_str!("../temas/claro.toml")),
    ("btop", include_str!("../temas/btop.toml")),
    ("nord", include_str!("../temas/nord.toml")),
    ("dracula", include_str!("../temas/dracula.toml")),
    ("monocromo", include_str!("../temas/monocromo.toml")),
    ("alto contraste", include_str!("../temas/alto-contraste.toml")),
];

/// Directorio de temas del usuario: `~/.config/iatop/temas/`.
fn dir_temas_usuario() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("iatop").join("temas"))
}

/// Carga el tema `nombre` (incluido o del usuario); `None` si no existe.
#[must_use]
pub fn cargar_tema(nombre: &str) -> Option<Tema> {
    if let Some((_, texto)) = TEMAS_INCLUIDOS.iter().find(|(n, _)| *n == nombre) {
        return Some(tema_desde_toml(texto));
    }
    let dir = dir_temas_usuario()?;
    for entrada in std::fs::read_dir(dir).ok()? {
        let ruta = entrada.ok()?.path();
        if ruta.extension().is_some_and(|e| e == "toml")
            && ruta.file_stem().is_some_and(|s| s.to_string_lossy() == nombre)
            && let Ok(texto) = std::fs::read_to_string(&ruta)
        {
            return Some(tema_desde_toml(&texto));
        }
    }
    None
}

/// Nombres de todos los temas disponibles (incluidos + usuario), en orden.
#[must_use]
pub fn listar_temas() -> Vec<String> {
    let mut nombres: Vec<String> = TEMAS_INCLUIDOS.iter().map(|(n, _)| (*n).to_string()).collect();
    if let Some(dir) = dir_temas_usuario()
        && let Ok(entradas) = std::fs::read_dir(dir)
    {
        let mut usuario: Vec<String> = entradas
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()).filter(|s| !nombres.contains(s)))
            .collect();
        usuario.sort();
        nombres.append(&mut usuario);
    }
    nombres
}

// ---------------------------------------------------------------------------
// Tema activo (global)
// ---------------------------------------------------------------------------

static TEMA: std::sync::OnceLock<RwLock<Tema>> = std::sync::OnceLock::new();

fn slot() -> &'static RwLock<Tema> {
    TEMA.get_or_init(|| RwLock::new(Tema::default()))
}

/// Copia del tema activo.
#[must_use]
pub fn paleta() -> Tema {
    slot().read().map(|t| *t).unwrap_or_default()
}

/// Cambia el tema activo (vista previa en vivo del menú de opciones).
pub fn aplicar_tema(nombre: &str) {
    if let Some(t) = cargar_tema(nombre)
        && let Ok(mut w) = slot().write()
    {
        *w = t;
    }
}

// ---------------------------------------------------------------------------
// Helpers de color
// ---------------------------------------------------------------------------

/// Devuelve el color de un medidor según la fracción de valor (0..1): el color
/// «bajo» en 0, el «medio» en 0,5 y el «alto» en 1, interpolado.
#[must_use]
pub fn color_por_valor(fraccion: f64, t: &Tema) -> Color {
    let f = fraccion.clamp(0.0, 1.0);
    let (a, b, k) = if f <= 0.5 {
        (a_rgb(t.med_bajo), a_rgb(t.med_medio), f / 0.5)
    } else {
        (a_rgb(t.med_medio), a_rgb(t.med_alto), (f - 0.5) / 0.5)
    };
    let (r, g, b) = interpolar(a, b, k);
    rgb(r, g, b)
}

/// Descompone un color en (r, g, b) para interpolar.
fn a_rgb(c: Color) -> (u8, u8, u8) {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => (0x80, 0x80, 0x80),
    }
}

/// Interpola linealmente entre dos colores RGB con un factor `t` en [0, 1].
fn interpolar(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f64 + (b.0 as f64 - a.0 as f64) * t) as u8,
        (a.1 as f64 + (b.1 as f64 - a.1 as f64) * t) as u8,
        (a.2 as f64 + (b.2 as f64 - a.2 as f64) * t) as u8,
    )
}

/// Mezcla dos colores con un factor `t` en [0, 1] (0 = `a`, 1 = `b`).
#[must_use]
pub fn mezclar(a: Color, b: Color, t: f64) -> Color {
    let (ra, ga, ba) = a_rgb(a);
    let (rb, gb, bb) = a_rgb(b);
    let (r, g, b) = interpolar((ra, ga, ba), (rb, gb, bb), t);
    rgb(r, g, b)
}

/// Aplica un factor de brillo a un color (para el pulso/parpadeo suave y el
/// atenuado del menú). `factor` en [0, 1]: 0 = negro, 1 = color original.
#[must_use]
pub fn atenuar_color(c: Color, factor: f64) -> Color {
    if let Color::Rgb(r, g, b) = c {
        let f = factor.clamp(0.0, 1.0);
        rgb((r as f64 * f) as u8, (g as f64 * f) as u8, (b as f64 * f) as u8)
    } else {
        c
    }
}

/// Aclara un color mezclándolo `factor` con el blanco. Se usa para que la
/// cresta de las gráficas de bloques brille.
#[must_use]
pub fn aclarar(c: Color, factor: f64) -> Color {
    mezclar(c, rgb(0xFF, 0xFF, 0xFF), factor.clamp(0.0, 1.0))
}

// ---------------------------------------------------------------------------
// Formateo de números (es o en según las preferencias)
// ---------------------------------------------------------------------------

/// Separador de miles según la preferencia `formato`: «1,234.5» (por
/// defecto) usa coma y «1.234.5» usa punto. El separador decimal es **siempre
/// punto**.
fn separador_miles() -> char {
    if prefs().formato == "es" { '.' } else { ',' }
}

/// Formatea un entero con separador de miles: 18056 → «18.056» (es) o
/// «18,056» (en).
#[must_use]
pub fn miles(n: u64) -> String {
    let separador = separador_miles();
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut salida = String::with_capacity(s.len() + s.len() / 3);
    let primero = bytes.len() % 3;
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && i % 3 == primero {
            salida.push(separador);
        }
        salida.push(b as char);
    }
    salida
}

/// Formatea una velocidad en tok/s con una decimal siempre con punto:
/// 123.4 → «123.4». Los miles con su separador.
#[must_use]
pub fn tok_s(v: f64) -> String {
    formatea_uno(v)
}

/// Formatea un valor de GiB con una decimal siempre con punto.
#[must_use]
pub fn gib(v: f64) -> String {
    formatea_uno(v)
}

/// «N M» con una decimal siempre con punto y miles con su separador.
fn formatea_uno(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let signo = if v < 0.0 { "-" } else { "" };
    let s = format!("{:.1}", v.abs());
    let (entero, dec) = s.split_once('.').unwrap_or((s.as_str(), "0"));
    let entero_u64: u64 = entero.parse().unwrap_or(0);
    format!("{signo}{}.{dec}", miles(entero_u64))
}

/// Abrevia tokens grandes con unidades: 340000 → «340 k», 1000000 → «1 M».
#[must_use]
pub fn abreviar_tokens(n: u64) -> String {
    const K: f64 = 1e3;
    const M: f64 = 1e6;
    const G: f64 = 1e9;
    let v = n as f64;
    if v < K {
        miles(n)
    } else if v < M {
        abreviado(v / K, "k")
    } else if v < G {
        abreviado(v / M, "M")
    } else {
        abreviado(v / G, "G")
    }
}

/// Formato corto de una marca de escala de las gráficas:
/// 500 → «500», 1000 → «1 k», 12000 → «12 k».
#[must_use]
pub fn escala_corta(v: f64) -> String {
    if v < 1e3 {
        miles(v.round() as u64)
    } else if v < 1e6 {
        abreviado(v / 1e3, "k")
    } else if v < 1e9 {
        abreviado(v / 1e6, "M")
    } else {
        abreviado(v / 1e9, "G")
    }
}

/// Formatea `valor` con una decimal siempre con punto y sufijo, omitiendo la
/// decimal «0».
fn abreviado(valor: f64, sufijo: &str) -> String {
    let redondeado = (valor * 10.0).round() / 10.0;
    let entero = redondeado.floor() as u64;
    let decimal = ((redondeado - entero as f64) * 10.0).round() as u64;
    let mut s = miles(entero);
    if decimal != 0 {
        s.push('.');
        s.push_str(&decimal.to_string());
    }
    s.push(' ');
    s.push_str(sufijo);
    s
}

/// Trunca `texto` a `max` caracteres visibles, añadiendo «…» si se corta.
#[must_use]
pub fn truncar(texto: &str, max: usize) -> String {
    let caracteres: Vec<char> = texto.chars().collect();
    if caracteres.len() <= max {
        return texto.to_string();
    }
    if max == 0 {
        return "…".to_string();
    }
    let mut s: String = caracteres[..max.saturating_sub(1)].iter().collect();
    s.push('…');
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// El separador de miles sale del global de preferencias y los tests
    /// corren en paralelo: un cerrojo los serializa.
    static LOCK: Mutex<()> = Mutex::new(());

    /// Fija el formato de números del global y devuelve el cerrojo (se suelta
    /// al final del test).
    fn formato(f: &str) -> std::sync::MutexGuard<'static, ()> {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let p = crate::preferencias::Preferencias { formato: f.to_string(), ..Default::default() };
        crate::preferencias::set_prefs(p);
        g
    }

    #[test]
    fn miles_con_separador_de_miles() {
        let _g = formato("en");
        assert_eq!(miles(0), "0");
        assert_eq!(miles(57), "57");
        assert_eq!(miles(1234), "1,234");
        assert_eq!(miles(20574), "20,574");
    }

    #[test]
    fn miles_en_formato_espanol() {
        let _g = formato("es");
        assert_eq!(miles(1234), "1.234");
        assert_eq!(miles(20574), "20.574");
    }

    #[test]
    fn tok_s_decimal_siempre_con_punto() {
        let _g = formato("en");
        assert_eq!(tok_s(0.0), "0.0");
        assert_eq!(tok_s(98.4), "98.4");
        assert_eq!(tok_s(1234.5), "1,234.5");
        assert_eq!(tok_s(20574.0), "20,574.0");
    }

    #[test]
    fn tok_s_en_formato_espanol_el_decimal_sigue_con_punto() {
        let _g = formato("es");
        assert_eq!(tok_s(98.4), "98.4");
        assert_eq!(tok_s(1234.5), "1.234.5");
    }

    #[test]
    fn gib_con_una_decimal() {
        let _g = formato("en");
        assert_eq!(gib(106.5), "106.5");
        assert_eq!(gib(1234.5), "1,234.5");
    }

    #[test]
    fn valores_no_finitos_son_guion() {
        let _g = formato("en");
        assert_eq!(tok_s(f64::NAN), "—");
        assert_eq!(gib(f64::INFINITY), "—");
    }

    #[test]
    fn abreviaturas_de_tokens() {
        let _g = formato("en");
        assert_eq!(abreviar_tokens(57), "57");
        assert_eq!(abreviar_tokens(38_600), "38.6 k");
        assert_eq!(abreviar_tokens(1_000_000), "1 M");
        assert_eq!(abreviar_tokens(1_500_000), "1.5 M");
    }

    #[test]
    fn marcas_de_escala_corta() {
        let _g = formato("en");
        assert_eq!(escala_corta(50.0), "50");
        assert_eq!(escala_corta(500.0), "500");
        assert_eq!(escala_corta(1000.0), "1 k");
        assert_eq!(escala_corta(12_000.0), "12 k");
    }
}
