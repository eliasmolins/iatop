// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Configuración de los servidores que vigila iatop.
//!
//! El archivo vive en `~/.config/iatop/config.toml` (o
//! `$XDG_CONFIG_HOME/iatop/config.toml` si está definido). Si no existe, se
//! crea con un servidor de ejemplo (`llama-server` en localhost) y comentarios
//! explicativos. Ningún error provoca pánico: todo se devuelve como `String`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Un servidor: nombre corto y de dónde se leen sus datos. Basta con `url`
/// (un `llama-server` de llama.cpp o compatible) o con `director` (la API de
/// director: modos, servicios y cola de trabajos).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Servidor {
    /// Identificador corto del servidor (nombre de la pestaña y argumento de
    /// línea de comandos, p. ej. `gpu-box`).
    pub nombre: String,
    /// URL de un `llama-server` (llama.cpp o compatible), p. ej.
    /// `http://localhost:8080`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Motor del servidor de `url`: `llama.cpp`, `vllm` u `ollama`. Sin él se
    /// detecta solo al conectar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motor: Option<String>,
    /// URL base de una API de director, p. ej. `http://gpu-box:7575`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub director: String,
    /// URL del puente de chat de la API de director, opcional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
}

/// Configuración completa: la lista de servidores a vigilar.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    /// Bloques `[[servidor]]` del archivo TOML.
    #[serde(default)]
    pub servidor: Vec<Servidor>,
}

/// Contenido del archivo de configuración que se crea si no existe.
pub const CONFIG_POR_DEFECTO: &str = r#"# iatop configuration — the servers to watch
#
# Add one [[servidor]] block per server. The order is the tab order (keys 1–9).
#
#   nombre   · short name (tab name and command-line argument: iatop gpu-box)
#   url      · the server: llama.cpp `llama-server` (start it with --metrics),
#              vLLM (`vllm serve`) or Ollama (http://host:11434)
#   motor    · optional: llama.cpp, vllm or ollama (detected by default)
#   director · optional: a director API (modes, services, job queue)

[[servidor]]
nombre = "local"
url    = "http://localhost:8080"

# [[servidor]]
# nombre = "ollama"
# url    = "http://localhost:11434"

# [[servidor]]
# nombre = "gpu-box"
# url    = "http://gpu-box:8000"
# motor  = "vllm"
"#;

/// Ruta del archivo de configuración: `$XDG_CONFIG_HOME/iatop/config.toml` o,
/// si no está definido, `$HOME/.config/iatop/config.toml`.
pub fn ruta_config() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("iatop").join("config.toml")
}

/// Carga la configuración. Si el archivo no existe, lo crea con el servidor
/// de ejemplo y devuelve esa configuración.
pub fn cargar() -> Result<Config, String> {
    cargar_desde(&ruta_config())
}

/// Carga la configuración desde `ruta`; si no existe, la crea con el
/// contenido por defecto. Errores de sintaxis o campos faltantes se devuelven
/// como mensaje claro (con la línea cuando se puede saber); nunca hay pánico.
pub fn cargar_desde(ruta: &Path) -> Result<Config, String> {
    match fs::read_to_string(ruta) {
        Ok(texto) => parsear_config(&texto),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            crear_por_defecto(ruta)?;
            parsear_config(CONFIG_POR_DEFECTO)
        }
        Err(e) => Err(format!("no se puede leer {}: {e}", ruta.display())),
    }
}

/// Escribe la configuración por defecto en `ruta`, creando los directorios
/// intermedios si hacen falta.
fn crear_por_defecto(ruta: &Path) -> Result<(), String> {
    if let Some(dir) = ruta.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("no se puede crear {}: {e}", dir.display()))?;
    }
    fs::write(ruta, CONFIG_POR_DEFECTO).map_err(|e| format!("no se puede escribir {}: {e}", ruta.display()))
}

/// Parsea el texto TOML a `Config` y valida lo mínimo (nombre y director
/// presentes y no vacíos).
fn parsear_config(texto: &str) -> Result<Config, String> {
    let cfg: Config = toml::from_str(texto).map_err(|e| traducir_error(&e, texto))?;
    for (i, s) in cfg.servidor.iter().enumerate() {
        if s.nombre.trim().is_empty() {
            return Err(format!("servidor {}: falta «nombre»", i + 1));
        }
        if s.director.trim().is_empty() && s.url.as_deref().is_none_or(|u| u.trim().is_empty()) {
            return Err(format!("servidor «{}»: falta «url» (o «director»)", s.nombre));
        }
        if let Some(m) = s.motor.as_deref()
            && normalizar_motor(m).is_none()
        {
            return Err(format!("servidor «{}»: motor «{m}» desconocido (usa llama.cpp, vllm u ollama)", s.nombre));
        }
    }
    Ok(cfg)
}

/// Nombre canónico de un motor (`llama.cpp`, `vllm`, `ollama`), o `None` si
/// no se reconoce.
pub fn normalizar_motor(m: &str) -> Option<&'static str> {
    match m.trim().to_lowercase().replace(['-', '_', ' '], "").as_str() {
        "llama.cpp" | "llamacpp" | "llama" | "llamaserver" | "halogen" => Some("llama.cpp"),
        "vllm" => Some("vllm"),
        "ollama" => Some("ollama"),
        _ => None,
    }
}

/// Convierte un error de TOML en un mensaje claro en español: la línea
/// cuando se conoce y qué falta en el caso de campos ausentes.
fn traducir_error(err: &toml::de::Error, texto: &str) -> String {
    let msg = err.message();
    let detalle = if let Some(campo) = msg.strip_prefix("missing field `").and_then(|m| m.strip_suffix('`')) {
        format!("falta el campo obligatorio «{campo}»")
    } else {
        msg.to_string()
    };
    match err.span() {
        Some(rango) => {
            let inicio = rango.start.min(texto.len());
            let linea = texto.as_bytes()[..inicio].iter().filter(|b| **b == b'\n').count() + 1;
            format!("config.toml: error de sintaxis en la línea {linea}: {detalle}")
        }
        None => format!("config.toml: {detalle}"),
    }
}

/// Elige qué servidores vigilar según los argumentos de línea de comandos:
///
/// - Sin argumentos: todos los de la configuración.
/// - `nombre…`: solo esos servidores (error claro, listando los disponibles,
///   si alguno no existe).
/// - `--director URL [--chat URL]`: un servidor suelto y temporal; el nombre
///   se toma del host de la URL.
pub fn seleccionar(args: &[String], cfg: &Config) -> Result<Vec<Servidor>, String> {
    if args.is_empty() {
        if cfg.servidor.is_empty() {
            return Err(
                "la configuración no define ningún servidor (añade un bloque [[servidor]] a config.toml)".to_string()
            );
        }
        return Ok(cfg.servidor.clone());
    }

    if let Some(pos) = args.iter().position(|a| a == "--url") {
        let url = args
            .get(pos + 1)
            .filter(|s| !s.starts_with("--"))
            .ok_or_else(|| "--url necesita una URL, p. ej. --url http://localhost:8080".to_string())?;
        let nombre = host_de(url).ok_or_else(|| format!("URL no válida «{url}»: no se puede extraer el host"))?;
        let motor = match args.iter().position(|a| a == "--motor") {
            Some(i) => {
                let m = args
                    .get(i + 1)
                    .ok_or_else(|| "--motor necesita un nombre: llama.cpp, vllm u ollama".to_string())?;
                Some(
                    normalizar_motor(m)
                        .ok_or_else(|| format!("motor «{m}» desconocido (usa llama.cpp, vllm u ollama)"))?
                        .to_string(),
                )
            }
            None => None,
        };
        return Ok(vec![Servidor { nombre, url: Some(url.clone()), motor, ..Servidor::default() }]);
    }
    if let Some(pos) = args.iter().position(|a| a == "--director") {
        return servidor_suelto(args, pos);
    }

    let mut seleccion = Vec::with_capacity(args.len());
    for nombre in args {
        match cfg.servidor.iter().find(|s| s.nombre == *nombre) {
            Some(s) => seleccion.push(s.clone()),
            None => {
                return Err(format!("el servidor «{nombre}» no existe. Disponibles: {}", disponibles(cfg)));
            }
        }
    }
    Ok(seleccion)
}

/// Construye el servidor suelto a partir de `--director URL [--chat URL]`.
fn servidor_suelto(args: &[String], pos: usize) -> Result<Vec<Servidor>, String> {
    let url = args
        .get(pos + 1)
        .filter(|s| !s.starts_with("--"))
        .ok_or_else(|| "--director necesita una URL, p. ej. --director http://gpu-box:7575".to_string())?;
    let nombre = host_de(url).ok_or_else(|| format!("URL no válida «{url}»: no se puede extraer el host"))?;

    let mut chat = None;
    let mut i = pos + 2;
    if args.get(i) == Some(&"--chat".to_string()) {
        chat = Some(
            args.get(i + 1)
                .filter(|s| !s.starts_with("--"))
                .ok_or_else(|| "--chat necesita una URL".to_string())?
                .clone(),
        );
        i += 2;
    }
    if i < args.len() {
        return Err(format!("argumentos no reconocidos tras --director/--chat: {}", args[i..].join(" ")));
    }

    Ok(vec![Servidor { nombre, director: url.clone(), chat, url: None, motor: None }])
}

/// Extrae el host de una URL (`http://gpu-box:7575` → `gpu-box`).
pub fn host_de(url: &str) -> Option<String> {
    let resto = url.split_once("://").map_or(url, |(_, r)| r);
    let host = resto.split(['/', '?', '#']).next().unwrap_or("").split(':').next().unwrap_or("");
    if host.is_empty() { None } else { Some(host.to_string()) }
}

/// Nombres de los servidores disponibles, para mensajes de error.
fn disponibles(cfg: &Config) -> String {
    cfg.servidor.iter().map(|s| s.nombre.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ruta de un archivo de configuración temporal, único por test.
    fn ruta_temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("iatop-servidores-test-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("config.toml")
    }

    fn servidor(nombre: &str, director: &str, chat: Option<&str>) -> Servidor {
        Servidor {
            url: None,
            motor: None,
            nombre: nombre.to_string(),
            director: director.to_string(),
            chat: chat.map(str::to_string),
        }
    }

    #[test]
    fn si_no_existe_se_crea_con_ejemplo() {
        let ruta = ruta_temporal("ausente");
        assert!(!ruta.exists());

        let cfg = cargar_desde(&ruta).expect("debería crear la configuración por defecto");

        assert!(ruta.exists(), "el archivo debería haberse creado");
        assert_eq!(cfg.servidor.len(), 1);
        assert_eq!(cfg.servidor[0].nombre, "local");
        assert_eq!(cfg.servidor[0].url.as_deref(), Some("http://localhost:8080"));

        let texto = fs::read_to_string(&ruta).unwrap();
        assert!(texto.contains('#'), "el archivo debería llevar comentarios");

        fs::remove_dir_all(ruta.parent().unwrap()).unwrap();
    }

    #[test]
    fn carga_varios_servidores() {
        let ruta = ruta_temporal("varios");
        fs::write(
            &ruta,
            "[[servidor]]\nnombre = \"gpu-box\"\ndirector = \"http://gpu-box:7575\"\nchat = \"http://gpu-box:8732\"\n\n[[servidor]]\nnombre = \"estudio\"\ndirector = \"http://estudio:7575\"\n",
        )
        .unwrap();

        let cfg = cargar_desde(&ruta).unwrap();
        assert_eq!(cfg.servidor.len(), 2);
        assert_eq!(cfg.servidor[1].nombre, "estudio");
        assert_eq!(cfg.servidor[1].chat, None);

        fs::remove_dir_all(ruta.parent().unwrap()).unwrap();
    }

    #[test]
    fn error_de_sintaxis_indica_la_linea() {
        let ruta = ruta_temporal("sintaxis");
        fs::write(&ruta, "# comentario\n\n[[servidor]]\nnombre = \"sin cerrar\n").unwrap();

        let err = cargar_desde(&ruta).unwrap_err();
        assert!(err.contains("línea"), "el mensaje debería indicar la línea: {err}");

        fs::remove_dir_all(ruta.parent().unwrap()).unwrap();
    }

    #[test]
    fn error_campo_faltante_dice_que_falta() {
        let ruta = ruta_temporal("faltante");
        fs::write(&ruta, "[[servidor]]\nnombre = \"x\"\n").unwrap();

        let err = cargar_desde(&ruta).unwrap_err();
        assert!(err.contains("director"), "el mensaje debería decir qué falta: {err}");

        fs::remove_dir_all(ruta.parent().unwrap()).unwrap();
    }

    #[test]
    fn servidor_con_nombre_vacio_es_error() {
        let ruta = ruta_temporal("vacio");
        fs::write(&ruta, "[[servidor]]\nnombre = \"\"\ndirector = \"http://x:1\"\n").unwrap();

        assert!(cargar_desde(&ruta).is_err());

        fs::remove_dir_all(ruta.parent().unwrap()).unwrap();
    }

    #[test]
    fn sin_argumento_elige_todos() {
        let cfg = Config { servidor: vec![servidor("a", "http://a:1", None), servidor("b", "http://b:2", None)] };
        let sel = seleccionar(&[], &cfg).unwrap();
        assert_eq!(sel.len(), 2);
    }

    #[test]
    fn por_nombre_elige_solo_esos() {
        let cfg = Config { servidor: vec![servidor("a", "http://a:1", None), servidor("b", "http://b:2", None)] };
        let sel = seleccionar(&["b".to_string()], &cfg).unwrap();
        assert_eq!(sel.len(), 1);
        assert_eq!(sel[0].nombre, "b");
    }

    #[test]
    fn nombre_inexistente_lista_los_disponibles() {
        let cfg = Config { servidor: vec![servidor("a", "http://a:1", None), servidor("b", "http://b:2", None)] };
        let err = seleccionar(&["z".to_string()], &cfg).unwrap_err();
        assert!(err.contains('z'), "el error debería nombrar el servidor pedido: {err}");
        assert!(err.contains('a') && err.contains('b'), "el error debería listar los disponibles: {err}");
    }

    #[test]
    fn director_suelto_usa_el_host_como_nombre() {
        let cfg = Config::default();
        let args = vec!["--director".to_string(), "http://gpu-box:7575".to_string()];
        let sel = seleccionar(&args, &cfg).unwrap();
        assert_eq!(sel.len(), 1);
        assert_eq!(sel[0].nombre, "gpu-box");
        assert_eq!(sel[0].director, "http://gpu-box:7575");
        assert_eq!(sel[0].chat, None);
    }

    #[test]
    fn director_suelto_acepta_chat() {
        let cfg = Config::default();
        let args = vec![
            "--director".to_string(),
            "http://gpu-box:7575".to_string(),
            "--chat".to_string(),
            "http://gpu-box:8732".to_string(),
        ];
        let sel = seleccionar(&args, &cfg).unwrap();
        assert_eq!(sel[0].chat.as_deref(), Some("http://gpu-box:8732"));
    }

    #[test]
    fn director_sin_url_es_error() {
        let cfg = Config::default();
        let args = vec!["--director".to_string()];
        assert!(seleccionar(&args, &cfg).is_err());
    }

    #[test]
    fn host_de_url() {
        assert_eq!(host_de("http://gpu-box:7575").as_deref(), Some("gpu-box"));
        assert_eq!(host_de("https://ejemplo.com/ruta").as_deref(), Some("ejemplo.com"));
        assert_eq!(host_de("192.0.2.10:7575").as_deref(), Some("192.0.2.10"));
        assert_eq!(host_de("http://"), None);
    }

    #[test]
    fn motor_en_config_y_en_argumentos() {
        let cfg = parsear_config("[[servidor]]\nnombre = \"v\"\nurl = \"http://h:8000\"\nmotor = \"vLLM\"\n").unwrap();
        assert_eq!(cfg.servidor[0].motor.as_deref(), Some("vLLM"));
        assert!(parsear_config("[[servidor]]\nnombre = \"v\"\nurl = \"http://h\"\nmotor = \"tgi\"\n").is_err());
        let args: Vec<String> =
            ["--url", "http://h:11434", "--motor", "ollama"].iter().map(|s| s.to_string()).collect();
        let sel = seleccionar(&args, &Config::default()).unwrap();
        assert_eq!(sel[0].motor.as_deref(), Some("ollama"));
        assert_eq!(normalizar_motor("llama-cpp"), Some("llama.cpp"));
    }
}
