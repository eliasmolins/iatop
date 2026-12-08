// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Menú principal, ventana de opciones y ayuda.
//!
//! El menú se abre con `Esc` o `m` sobre la pantalla atenuada: logo **IATOP**
//! grande con degradado vertical y las entradas Opciones / Ayuda / Salir en
//! letras de bloque. Las opciones son una ventana centrada con pestañas
//! numeradas, lista a la izquierda (cambiar con `←` `→`) y explicación a la
//! derecha. Los cambios se ven al momento detrás.

use crate::bloques;
use crate::preferencias::Preferencias;
use crate::tema::{Tema, atenuar_color, mezclar, truncar};
use iatop_servidores::config::Servidor;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType, Widget};

// ===========================================================================
// Traducciones
// ===========================================================================

/// Texto según el idioma de las preferencias.
pub fn tr(p: &Preferencias, es: &str, en: &str) -> String {
    if p.idioma == "en" { en.to_string() } else { es.to_string() }
}

/// Como [`tr`], pero con literales estáticos: devuelve una referencia
/// prestada sin asignar memoria, para los textos que se dibujan en cada
/// fotograma (pie, cabeceras de columnas, estados de fila).
#[must_use]
pub fn tr_ref(p: &Preferencias, es: &'static str, en: &'static str) -> &'static str {
    if p.idioma == "en" { en } else { es }
}

// ===========================================================================
// Definición de las opciones
// ===========================================================================

/// Identificadores de opciones de cada pestaña.
pub const PESTANAS: usize = 6;

/// Nombres de las pestañas (es, en).
#[must_use]
pub fn nombres_pestanas(p: &Preferencias) -> Vec<String> {
    vec![
        tr(p, "general", "general"),
        tr(p, "velocidad", "speed"),
        tr(p, "conversaciones", "chats"),
        tr(p, "máquina", "machine"),
        tr(p, "servidores", "servers"),
        tr(p, "tema", "theme"),
    ]
}

/// Opciones de cada pestaña (las de servidores y tema son especiales).
#[must_use]
pub fn ids_de(pestaña: usize) -> &'static [&'static str] {
    match pestaña {
        0 => &["idioma", "refresco", "sondeo", "formato", "reloj", "reloj_segundos"],
        1 => &[
            "ventana_grafica",
            "simbolo_grafica",
            "relleno_grafica",
            "escala",
            "escala_valor",
            "mostrar_lectura",
            "numeros_grandes",
        ],
        2 => &["mostrar_libres", "orden", "barra_contexto", "mini_tok"],
        3 => &["med_cpu", "med_gpu", "med_ram", "med_temps", "med_potencia", "unidad_temperatura"],
        _ => &[],
    }
}

/// Nombre legible de una opción.
#[must_use]
pub fn nombre_de(p: &Preferencias, id: &str) -> String {
    let (es, en) = match id {
        "idioma" => ("idioma", "language"),
        "refresco" => ("refresco del dibujo", "redraw rate"),
        "sondeo" => ("intervalo de sondeo", "poll interval"),
        "formato" => ("formato de números", "number format"),
        "reloj" => ("mostrar reloj", "show clock"),
        "reloj_segundos" => ("segundos en el reloj", "clock seconds"),
        "ventana_grafica" => ("ventana de la gráfica", "chart window"),
        "simbolo_grafica" => ("símbolo de gráfica", "chart symbol"),
        "relleno_grafica" => ("relleno bajo la curva", "fill under curve"),
        "escala" => ("escala", "scale"),
        "escala_valor" => ("valor de la escala", "scale value"),
        "mostrar_lectura" => ("mostrar lectura", "show read"),
        "numeros_grandes" => ("números grandes", "big numbers"),
        "mostrar_libres" => ("mostrar las libres", "show free"),
        "orden" => ("orden", "order"),
        "barra_contexto" => ("barra de contexto", "context bar"),
        "mini_tok" => ("minigráfica de tok/s por fila", "per-row tok/s chart"),
        "med_cpu" => ("medidor CPU", "CPU meter"),
        "med_gpu" => ("medidor GPU", "GPU meter"),
        "med_ram" => ("medidor RAM", "RAM meter"),
        "med_temps" => ("medidor temperaturas", "temperature meters"),
        "med_potencia" => ("medidor potencia", "power meter"),
        "unidad_temperatura" => ("unidades de temperatura", "temperature unit"),
        _ => (id, id),
    };
    tr(p, es, en)
}

/// Explicación de una opción (con sus valores posibles).
#[must_use]
pub fn descripcion_de(p: &Preferencias, id: &str) -> String {
    let (es, en) = match id {
        "idioma" => ("Idioma de los menús y la ayuda.", "Language of menus and help."),
        "refresco" => ("Fotogramas por segundo del dibujo.", "Redraw frames per second."),
        "sondeo" => ("Cada cuánto se consulta a los servidores.", "How often servers are polled."),
        "formato" => (
            "Separador de miles; el decimal va siempre con punto.",
            "Thousands separator; the decimal is always a dot.",
        ),
        "reloj" => ("Reloj de la cabecera.", "Header clock."),
        "reloj_segundos" => ("Segundos en el reloj.", "Seconds on the clock."),
        "ventana_grafica" => ("Periodo de la gráfica de velocidad.", "Speed chart period."),
        "simbolo_grafica" => (
            "Glifos de la gráfica: relleno (áreas estilo btop), línea (puntos) o bloque (barras).",
            "Chart glyphs: fill (btop-style areas), line (dots) or blocks (bars).",
        ),
        "relleno_grafica" => ("Sombreado sutil bajo la curva.", "Subtle shading under the curve."),
        "escala" => ("Automática según el pico, o fija al valor elegido.", "Auto from the peak, or fixed to a value."),
        "escala_valor" => ("Tope de la escala fija.", "Top of the fixed scale."),
        "mostrar_lectura" => ("Segunda gráfica con la lectura (prefill).", "Second chart with read (prefill)."),
        "numeros_grandes" => ("Números grandes de 3×3 junto a las gráficas.", "Big 3×3 numbers next to the charts."),
        "mostrar_libres" => ("Filas de los slots libres en conversaciones.", "Free slot rows in chats."),
        "orden" => ("Orden de las filas: número, actividad o contexto.", "Row order: number, activity or context."),
        "barra_contexto" => {
            ("Barra por tramos (caché/prompt/escrito) o simple.", "Bar in segments (cache/prompt/written) or simple.")
        }
        "mini_tok" => ("Minigráfica de tok/s de cada conversación (60 s).", "Per-chat tok/s mini chart (60 s)."),
        "med_cpu" => ("Barra de uso de CPU.", "CPU usage bar."),
        "med_gpu" => ("Barra de uso de GPU.", "GPU usage bar."),
        "med_ram" => ("Barra de RAM (chat + sistema).", "RAM bar (chat + system)."),
        "med_temps" => ("Temperaturas de CPU y GPU.", "CPU and GPU temperatures."),
        "med_potencia" => ("Potencia del sistema en W.", "System power in W."),
        "unidad_temperatura" => ("Grados Celsius o Fahrenheit.", "Celsius or Fahrenheit."),
        _ => ("", ""),
    };
    tr(p, es, en).to_string()
}

/// Número con una decimal siempre con punto.
fn num1(v: f64) -> String {
    format!("{:.1}", v)
}

/// Valores posibles de una opción y el índice del actual, para pintar la
/// lista con el actual marcado con «●».
#[must_use]
pub fn valores_y_actual(p: &Preferencias, id: &str) -> (Vec<String>, Option<usize>) {
    let si = |b: bool| if b { tr(p, "sí", "yes") } else { tr(p, "no", "no") };
    let bools = |b: bool| (vec![si(true), si(false)], Some(usize::from(!b)));
    let enuma = |actual: &str, lista: &[&str]| {
        (lista.iter().map(|v| v.to_string()).collect::<Vec<String>>(), lista.iter().position(|v| *v == actual))
    };
    match id {
        "idioma" => enuma(&p.idioma, &["es", "en"]),
        "formato" => (vec!["1,234.5".to_string(), "1.234.5".to_string()], Some(usize::from(p.formato == "es"))),
        "refresco" => {
            let lista = ["5 fps", "10 fps", "20 fps"];
            (lista.iter().map(|v| v.to_string()).collect(), [5u16, 10, 20].iter().position(|v| *v == p.refresco))
        }
        "sondeo" => (
            vec![format!("{} s", num1(0.5)), format!("{} s", num1(1.0)), format!("{} s", num1(2.0))],
            if p.sondeo <= 0.6 {
                Some(0)
            } else if p.sondeo <= 1.1 {
                Some(1)
            } else {
                Some(2)
            },
        ),
        "reloj" => bools(p.reloj),
        "reloj_segundos" => bools(p.reloj_segundos),
        "ventana_grafica" => {
            let lista = ["1 min", "5 min", "15 min"];
            (lista.iter().map(|v| v.to_string()).collect(), [1u16, 5, 15].iter().position(|v| *v == p.ventana_grafica))
        }
        "simbolo_grafica" => {
            let lista = [tr(p, "relleno", "fill"), tr(p, "línea", "line"), tr(p, "bloque", "block")];
            let actual = match p.simbolo_grafica.as_str() {
                "linea" | "braille" => Some(1),
                "bloque" => Some(2),
                _ => Some(0),
            };
            (lista.iter().map(|v| v.to_string()).collect(), actual)
        }
        "relleno_grafica" => bools(p.relleno_grafica),
        "escala" => (vec![tr(p, "automática", "auto"), tr(p, "fija", "fixed")], Some(usize::from(p.escala == "fija"))),
        "escala_valor" => {
            const VALORES: [u16; 9] = [10, 25, 50, 100, 150, 200, 500, 1000, 2000];
            (VALORES.iter().map(|v| v.to_string()).collect(), VALORES.iter().position(|v| *v == p.escala_valor))
        }
        "mostrar_lectura" => bools(p.mostrar_lectura),
        "numeros_grandes" => bools(p.numeros_grandes),
        "mostrar_libres" => bools(p.mostrar_libres),
        "orden" => {
            let lista = [tr(p, "número", "number"), tr(p, "actividad", "activity"), tr(p, "contexto", "context")];
            (lista.to_vec(), ["numero", "actividad", "contexto"].iter().position(|v| *v == p.orden))
        }
        "barra_contexto" => (
            vec![tr(p, "tramos", "segments"), tr(p, "simple", "simple")],
            Some(usize::from(p.barra_contexto == "simple")),
        ),
        "mini_tok" => bools(p.mini_tok),
        "med_cpu" => bools(p.med_cpu),
        "med_gpu" => bools(p.med_gpu),
        "med_ram" => bools(p.med_ram),
        "med_temps" => bools(p.med_temps),
        "med_potencia" => bools(p.med_potencia),
        "unidad_temperatura" => {
            (vec!["°C".to_string(), "°F".to_string()], Some(usize::from(p.unidad_temperatura == "f")))
        }
        _ => (Vec::new(), None),
    }
}

/// Valor actual de una opción, como texto.
#[must_use]
pub fn valor_de(p: &Preferencias, id: &str) -> String {
    let si = |b: bool| if b { tr(p, "sí", "yes") } else { tr(p, "no", "no") };
    match id {
        "idioma" => p.idioma.clone(),
        "refresco" => format!("{} fps", p.refresco),
        "sondeo" => format!("{} s", num1(p.sondeo)),
        "formato" => {
            if p.formato == "es" {
                "1.234.5".into()
            } else {
                "1,234.5".into()
            }
        }
        "reloj" => si(p.reloj),
        "reloj_segundos" => si(p.reloj_segundos),
        "ventana_grafica" => format!("{} min", p.ventana_grafica),
        "simbolo_grafica" => match p.simbolo_grafica.as_str() {
            "linea" | "braille" => tr(p, "línea", "line"),
            "bloque" => tr(p, "bloque", "block"),
            _ => tr(p, "relleno", "fill"),
        },
        "relleno_grafica" => si(p.relleno_grafica),
        "escala" => {
            if p.escala == "fija" {
                tr(p, "fija", "fixed")
            } else {
                tr(p, "automática", "auto")
            }
        }
        "escala_valor" => p.escala_valor.to_string(),
        "mostrar_lectura" => si(p.mostrar_lectura),
        "numeros_grandes" => si(p.numeros_grandes),
        "mostrar_libres" => si(p.mostrar_libres),
        "orden" => match p.orden.as_str() {
            "actividad" => tr(p, "actividad", "activity"),
            "contexto" => tr(p, "contexto", "context"),
            _ => tr(p, "número", "number"),
        },
        "barra_contexto" => {
            if p.barra_contexto == "simple" {
                tr(p, "simple", "simple")
            } else {
                tr(p, "tramos", "segments")
            }
        }
        "mini_tok" => si(p.mini_tok),
        "med_cpu" => si(p.med_cpu),
        "med_gpu" => si(p.med_gpu),
        "med_ram" => si(p.med_ram),
        "med_temps" => si(p.med_temps),
        "med_potencia" => si(p.med_potencia),
        "unidad_temperatura" => {
            if p.unidad_temperatura == "f" {
                "°F".into()
            } else {
                "°C".into()
            }
        }
        _ => "—".into(),
    }
}

/// Aplica `←`/`→` a una opción: recorre sus valores posibles.
pub fn aplicar(p: &mut Preferencias, id: &str, dir: i32) {
    let ciclado = |actual: usize, n: usize, dir: i32| (actual as i64 + i64::from(dir)).rem_euclid(n as i64) as usize;
    match id {
        "idioma" => {
            let i = if p.idioma == "en" { 1 } else { 0 };
            p.idioma = if ciclado(i, 2, dir) == 1 { "en" } else { "es" }.into();
        }
        "refresco" => {
            let i = [5u16, 10, 20].iter().position(|v| *v == p.refresco).unwrap_or(1);
            p.refresco = [5u16, 10, 20][ciclado(i, 3, dir)];
        }
        "sondeo" => {
            let i = if p.sondeo <= 0.6 {
                0
            } else if p.sondeo <= 1.1 {
                1
            } else {
                2
            };
            p.sondeo = [0.5f64, 1.0, 2.0][ciclado(i, 3, dir)];
        }
        "formato" => {
            let i = if p.formato == "en" { 1 } else { 0 };
            p.formato = if ciclado(i, 2, dir) == 1 { "en" } else { "es" }.into();
        }
        "reloj" => p.reloj = !p.reloj,
        "reloj_segundos" => p.reloj_segundos = !p.reloj_segundos,
        "ventana_grafica" => {
            let i = [1u16, 5, 15].iter().position(|v| *v == p.ventana_grafica).unwrap_or(0);
            p.ventana_grafica = [1u16, 5, 15][ciclado(i, 3, dir)];
        }
        "simbolo_grafica" => {
            let i = match p.simbolo_grafica.as_str() {
                "linea" | "braille" => 1,
                "bloque" => 2,
                _ => 0,
            };
            p.simbolo_grafica = ["relleno", "linea", "bloque"][ciclado(i, 3, dir)].into();
        }
        "relleno_grafica" => p.relleno_grafica = !p.relleno_grafica,
        "escala" => {
            let i = if p.escala == "fija" { 1 } else { 0 };
            p.escala = if ciclado(i, 2, dir) == 1 { "fija" } else { "auto" }.into();
        }
        "escala_valor" => {
            const VALORES: [u16; 9] = [10, 25, 50, 100, 150, 200, 500, 1000, 2000];
            let i = VALORES.iter().position(|v| *v == p.escala_valor).unwrap_or(3);
            p.escala_valor = VALORES[ciclado(i, 9, dir)];
        }
        "mostrar_lectura" => p.mostrar_lectura = !p.mostrar_lectura,
        "numeros_grandes" => p.numeros_grandes = !p.numeros_grandes,
        "mostrar_libres" => p.mostrar_libres = !p.mostrar_libres,
        "orden" => {
            let i = ["numero", "actividad", "contexto"].iter().position(|v| *v == p.orden).unwrap_or(0);
            p.orden = ["numero", "actividad", "contexto"][ciclado(i, 3, dir)].into();
        }
        "barra_contexto" => {
            let i = if p.barra_contexto == "simple" { 1 } else { 0 };
            p.barra_contexto = if ciclado(i, 2, dir) == 1 { "simple" } else { "tramos" }.into();
        }
        "mini_tok" => p.mini_tok = !p.mini_tok,
        "med_cpu" => p.med_cpu = !p.med_cpu,
        "med_gpu" => p.med_gpu = !p.med_gpu,
        "med_ram" => p.med_ram = !p.med_ram,
        "med_temps" => p.med_temps = !p.med_temps,
        "med_potencia" => p.med_potencia = !p.med_potencia,
        "unidad_temperatura" => {
            let i = if p.unidad_temperatura == "f" { 1 } else { 0 };
            p.unidad_temperatura = if ciclado(i, 2, dir) == 1 { "f" } else { "c" }.into();
        }
        _ => {}
    }
}

// ===========================================================================
// Dibujo del menú principal
// ===========================================================================

/// Atenuar un color por la aparición suave (fade) del menú.
fn con_fade(c: Color, fade: f64) -> Color {
    atenuar_color(c, fade.max(0.05))
}

/// Fuente fina de 3 filas con trazos de caja (╭─╮ │ ╰─╯), al estilo de las
/// entradas del menú de btop: letras de línea, ligeras y elegantes. Cada glifo
/// tiene 3 columnas; las letras que faltan se dibujan como espacio.
fn glifo_fino(c: char) -> [&'static str; 3] {
    match c.to_ascii_uppercase() {
        'A' => ["╭─╮", "├─┤", "╵ ╵"],
        'C' => ["╭─╴", "│  ", "╰─╴"],
        'D' => ["┌─╮", "│ │", "└─╯"],
        'E' => ["┌─╴", "├─ ", "└─╴"],
        'H' => ["╷ ╷", "├─┤", "╵ ╵"],
        'I' => ["╶┬╴", " │ ", "╶┴╴"],
        'L' => ["╷  ", "│  ", "└─╴"],
        'N' => ["┌╮╷", "│││", "╵╰┘"],
        'O' => ["╭─╮", "│ │", "╰─╯"],
        'P' => ["┌─╮", "├─╯", "╵  "],
        'Q' => ["╭─╮", "│ │", "╰─╳"],
        'R' => ["┌─╮", "├┬╯", "╵╰╴"],
        'S' => ["╭─╴", "╰─╮", "╶─╯"],
        'T' => ["╶┬╴", " │ ", " ╵ "],
        'U' => ["╷ ╷", "│ │", "╰─╯"],
        'Y' => ["╷ ╷", "╰┬╯", " ╵ "],
        _ => ["   ", "   ", "   "],
    }
}

/// Ancho en columnas de `texto` en la fuente fina (3 + 1 de aire por letra).
fn ancho_fino(texto: &str) -> u16 {
    (texto.chars().count() as u16 * 4).saturating_sub(1)
}

/// Dibuja `texto` en la fuente fina. Solo pinta los trazos: los huecos dejan
/// ver el fondo atenuado de detrás, como en btop.
fn dibujar_fino(buf: &mut Buffer, area: Rect, x0: u16, y0: u16, texto: &str, color: Color, negrita: bool) {
    let mut x = x0;
    for c in texto.chars() {
        for (fila, linea) in glifo_fino(c).iter().enumerate() {
            let y = y0 + fila as u16;
            for (k, ch) in linea.chars().enumerate() {
                let cx = x + k as u16;
                if ch == ' ' || cx >= area.right() || y >= area.bottom() {
                    continue;
                }
                let celda = &mut buf[(cx, y)];
                let mut estilo = celda.style();
                estilo.fg = Some(color);
                if negrita {
                    estilo = estilo.add_modifier(Modifier::BOLD);
                }
                celda.set_symbol(&ch.to_string()).set_style(estilo);
            }
        }
        x = x.saturating_add(4);
    }
}

/// Foco suave: oscurece aún más el fondo dentro de una elipse centrada en el
/// menú, con un borde en degradado (sin cajas ni bordes duros), para que el
/// logo y las entradas floten sobre la pantalla.
#[allow(clippy::too_many_arguments)]
fn foco_eliptico(buf: &mut Buffer, area: Rect, cx: f64, cy: f64, rx: f64, ry: f64, minimo: f64, fondo: Color) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let dx = (x as f64 + 0.5 - cx) / rx;
            let dy = (y as f64 + 0.5 - cy) / ry;
            let d = (dx * dx + dy * dy).sqrt();
            if d >= 1.0 {
                continue;
            }
            // 0 en el centro → 1 en el borde, con transición suave.
            let s = ((d - 0.6) / 0.4).clamp(0.0, 1.0);
            let s = s * s * (3.0 - 2.0 * s);
            let mut factor = minimo + (1.0 - minimo) * s;
            // Líneas de barrido (CRT): una fila de cada dos algo más oscura.
            if y % 2 == 1 {
                factor *= 0.7 + 0.3 * s;
            }
            let celda = &mut buf[(x, y)];
            let estilo = celda.style();
            let mut nuevo = Style::default().add_modifier(estilo.add_modifier);
            nuevo.fg = estilo.fg.map(|c| mezclar(fondo, c, factor));
            nuevo.bg = estilo.bg.map(|c| mezclar(fondo, c, factor));
            celda.set_style(nuevo);
        }
    }
}

/// Neón del menú: cian y magenta. En temas claros se hunden un poco para que
/// sigan leyéndose sobre fondo blanco.
fn neones(t: &Tema) -> (Color, Color, Color) {
    let claro = match t.fondo {
        Color::Rgb(r, g, b) => (r as u32 + g as u32 + b as u32) > 384,
        _ => false,
    };
    let cian = Color::Rgb(0x00, 0xE5, 0xFF);
    let magenta = Color::Rgb(0xFF, 0x2B, 0xD6);
    let amarillo = Color::Rgb(0xF9, 0xF0, 0x02);
    if claro {
        (
            mezclar(cian, Color::Rgb(0, 0, 0), 0.35),
            mezclar(magenta, Color::Rgb(0, 0, 0), 0.25),
            mezclar(amarillo, Color::Rgb(0, 0, 0), 0.45),
        )
    } else {
        (cian, magenta, amarillo)
    }
}

/// Desplaza `n` columnas a la derecha el contenido de la fila `y` entre `x0`
/// y `x1` (corte de «glitch» del logo).
fn desplazar_fila(buf: &mut Buffer, area: Rect, y: u16, x0: u16, x1: u16, n: u16) {
    if y >= area.bottom() || n == 0 {
        return;
    }
    let x1 = x1.min(area.right());
    let mut xx = x1;
    while xx > x0 + n {
        xx -= 1;
        let origen = buf[(xx - n, y)].clone();
        buf[(xx, y)] = origen;
    }
}

/// Dibuja el menú principal en clave cyberpunk sobre `area` (ya atenuado por
/// quien llama): foco elíptico con líneas de barrido, logo IATOP en neón
/// cian → magenta con aberración cromática (copias desplazadas en magenta y
/// cian) y un corte de glitch, una línea de firma bajo el logo y tres entradas
/// en la fuente fina; la seleccionada en neón entre corchetes de esquina.
pub fn dibujar_menu(buf: &mut Buffer, area: Rect, sel: usize, fade: f64, p: &Preferencias, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let (cian, magenta, amarillo) = neones(t);
    let nombres = [tr(p, "Opciones", "Options"), tr(p, "Ayuda", "Help"), tr(p, "Salir", "Quit")];

    // Grande: píxel de 2 columnas × 1 fila. Pequeño: 1 columna × media fila
    // (medios bloques). Los dos son cuadrados: la forma no se estira.
    let grande = area.width >= 90 && area.height >= 30;
    let escala = if grande { 2u16 } else { 1 };
    let logo_w = bloques::ancho("IATOP") as u16 * escala;
    let logo_h = if grande { 6u16 } else { 3 };
    let alto_menu = logo_h + 2 + 2 + nombres.len() as u16 * 4 - 1 + 2;
    let y0 = area.top() + area.height.saturating_sub(alto_menu) / 2;
    let x_logo = area.left() + area.width.saturating_sub(logo_w) / 2;

    let cx = area.left() as f64 + area.width as f64 / 2.0;
    let cy = y0 as f64 + alto_menu as f64 / 2.0;
    let rx = (logo_w as f64 / 2.0 + 30.0).min(area.width as f64 * 0.48);
    let ry = (alto_menu as f64 / 2.0 + 8.0).min(area.height as f64 * 0.5);
    foco_eliptico(buf, area, cx, cy, rx, ry, 1.0 - 0.9 * fade, t.fondo);

    let logo = |buf: &mut Buffer, x: u16, color: &dyn Fn(usize) -> Color| {
        if grande {
            bloques::dibujar_chunky(buf, area, x, y0, "IATOP", escala, color);
        } else {
            bloques::dibujar_medio_degradado(buf, area, x, y0, "IATOP", color);
        }
    };
    // Logo limpio en degradado neón cian → magenta.
    let grad = |fila: usize| mezclar(cian, magenta, fila as f64 / 5.0);

    // Minidistorsión: cada ~4.5 s, durante ~0.25 s, el logo se parte en
    // copias magenta y cian desplazadas y una o dos filas saltan de lado.
    // IATOP_GLITCH=1 la fuerza (capturas).
    let ahora_ms =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let fase = ahora_ms % 4500;
    let forzado = std::env::var_os("IATOP_GLITCH").is_some();
    let glitch = fade >= 1.0 && (forzado || fase < 250);
    if glitch {
        let fantasma = |c: Color| con_fade(mezclar(t.fondo, c, 0.75), fade);
        logo(buf, x_logo.saturating_sub(1), &|_| fantasma(magenta));
        if grande {
            logo(buf, x_logo + 1, &|_| fantasma(cian));
        }
    }
    logo(buf, x_logo, &|fila| con_fade(grad(fila), fade));
    if glitch {
        let semilla = (ahora_ms / 4500).wrapping_mul(2654435761) ^ (fase / 80);
        let fila1 = (semilla % logo_h as u64) as u16;
        let fila2 = ((semilla / 7) % logo_h as u64) as u16;
        desplazar_fila(
            buf,
            area,
            y0 + fila1,
            x_logo.saturating_sub(4),
            x_logo + logo_w + 6,
            if grande { 4 } else { 1 },
        );
        if fila2 != fila1 && grande {
            desplazar_fila(buf, area, y0 + fila2, x_logo.saturating_sub(4), x_logo + logo_w + 6, 2);
        }
    }

    // Firma bajo el logo: «▚▚ monitor de IA ── v0.1.0 ▞▞».
    let lema = tr(p, "MONITOR DE IA", "AI MONITOR");
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    let firma_w = 3 + lema.chars().count() as u16 + 4 + version.chars().count() as u16 + 3;
    let mut xf = area.left() + area.width.saturating_sub(firma_w) / 2;
    let yf = y0 + logo_h + 1;
    xf = escribir_sobre(buf, area, xf, yf, "▚▚ ", con_fade(magenta, fade));
    xf = escribir_sobre(buf, area, xf, yf, &lema, con_fade(mezclar(t.fondo, cian, 0.85), fade));
    xf = escribir_sobre(buf, area, xf, yf, " ── ", con_fade(mezclar(t.fondo, cian, 0.45), fade));
    xf = escribir_sobre(buf, area, xf, yf, &version, con_fade(amarillo, fade));
    let _ = escribir_sobre(buf, area, xf, yf, " ▞▞", con_fade(magenta, fade));

    // Entradas en la fuente fina, centradas.
    let mut y = yf + 3;
    for (i, nombre) in nombres.iter().enumerate() {
        let w = ancho_fino(nombre);
        let x = area.left() + area.width.saturating_sub(w) / 2;
        let seleccionado = i == sel;
        if seleccionado {
            // Copia magenta desplazada detrás (neón con eco) y corchetes de
            // esquina en cian alrededor.
            dibujar_fino(buf, area, x + 1, y, nombre, con_fade(mezclar(t.fondo, magenta, 0.3), fade), false);
            dibujar_fino(buf, area, x, y, nombre, con_fade(cian, fade), true);
            let c = con_fade(cian, fade);
            let xi = x.saturating_sub(4);
            let xd = x.saturating_add(w).saturating_add(3);
            let _ = escribir_sobre(buf, area, xi, y, "┏━", c);
            let _ = escribir_sobre(buf, area, xi, y + 2, "┗━", c);
            let _ = escribir_sobre(buf, area, xd.saturating_sub(1), y, "━┓", c);
            let _ = escribir_sobre(buf, area, xd.saturating_sub(1), y + 2, "━┛", c);
            let _ = escribir_sobre(buf, area, xi.saturating_sub(3), y + 1, "▶", con_fade(magenta, fade));
        } else {
            dibujar_fino(buf, area, x, y, nombre, con_fade(mezclar(t.fondo, t.texto, 0.5), fade), false);
        }
        y = y.saturating_add(4);
    }

    // Pista de teclas bajo las entradas.
    let pista = tr(p, "[↑↓] elegir   [Enter] abrir   [Esc] cerrar", "[↑↓] select   [Enter] open   [Esc] close");
    let wp = pista.chars().count() as u16;
    let xp = area.left() + area.width.saturating_sub(wp) / 2;
    let yp = y.saturating_add(1);
    if yp < area.bottom() {
        for xx in xp.saturating_sub(4)..xp.saturating_add(wp + 4).min(area.right()) {
            let celda = &mut buf[(xx, yp)];
            let estilo = celda.style();
            celda.set_symbol(" ").set_style(estilo);
        }
    }
    let mut xx = xp;
    for (k, parte) in pista.split(['[', ']']).enumerate() {
        // Las teclas (entre corchetes) en magenta; el resto atenuado.
        let color = if k % 2 == 1 { magenta } else { mezclar(t.fondo, t.texto, 0.45) };
        if k % 2 == 1 {
            xx = escribir_sobre(buf, area, xx, yp, "[", con_fade(mezclar(t.fondo, magenta, 0.5), fade));
        }
        xx = escribir_sobre(buf, area, xx, yp, parte, con_fade(color, fade));
        if k % 2 == 1 {
            xx = escribir_sobre(buf, area, xx, yp, "]", con_fade(mezclar(t.fondo, magenta, 0.5), fade));
        }
    }
}

/// Escribe `texto` cambiando solo el color de primer plano (el fondo atenuado
/// de detrás se conserva). Devuelve la columna siguiente.
fn escribir_sobre(buf: &mut Buffer, area: Rect, x: u16, y: u16, texto: &str, color: Color) -> u16 {
    let mut cx = x;
    if y >= area.bottom() {
        return cx;
    }
    for ch in texto.chars() {
        if cx >= area.right() {
            break;
        }
        let celda = &mut buf[(cx, y)];
        let mut estilo = celda.style();
        estilo.fg = Some(color);
        celda.set_symbol(&ch.to_string()).set_style(estilo);
        cx = cx.saturating_add(1);
    }
    cx
}

// ===========================================================================
// Ventana de opciones
// ===========================================================================

/// Datos que el menú de opciones necesita de la UI.
pub struct DatosOpciones<'a> {
    /// Pestaña activa (0..6).
    pub pestana: usize,
    /// Entrada seleccionada de la pestaña.
    pub sel: usize,
    /// Servidores vigilados (para la pestaña «servidores»).
    pub servidores: &'a [Servidor],
    /// Lista de temas disponibles.
    pub temas: &'a [String],
    /// Servidor pendiente de confirmar su borrado (pestaña «servidores»).
    pub confirmar_borrado: Option<&'a str>,
    /// Aviso de la pestaña «servidores».
    pub aviso: Option<&'a str>,
}

/// Añadir un servidor desde la pestaña «servidores» (→ sobre «+ añadir»).
/// `sel` indexa la lista + «añadir». Borrar va aparte, con confirmación
/// ([`borrar_servidor`]).
pub fn aplicar_servidores(servidores: &mut Vec<Servidor>, sel: usize, dir: i32) {
    let n = servidores.len();
    if sel == n && dir > 0 {
        // «+ añadir»: servidor nuevo con URLs típicas.
        let num = (1..=99).find(|i| !servidores.iter().any(|s| s.nombre == format!("server{i}"))).unwrap_or(100);
        servidores.push(Servidor {
            nombre: format!("server{num}"),
            url: Some(format!("http://server{num}:8080")),
            ..Servidor::default()
        });
    }
}

/// Resultado de pulsar Supr sobre un servidor.
#[derive(Debug, PartialEq, Eq)]
pub enum Supr {
    /// Primera pulsación: queda pendiente de confirmar.
    Confirmar(String),
    /// Segunda pulsación sobre el mismo servidor: borrado.
    Borrado(String),
    /// Es el único servidor: no se borra.
    Ultimo,
    /// La selección no es un servidor.
    Nada,
}

/// Supr sobre el servidor `sel`: la primera vez pide confirmación y la
/// segunda (con el mismo servidor pendiente) lo borra. Nunca borra el último.
pub fn borrar_servidor(servidores: &mut Vec<Servidor>, sel: usize, pendiente: Option<&str>) -> Supr {
    let Some(s) = servidores.get(sel) else { return Supr::Nada };
    if servidores.len() <= 1 {
        return Supr::Ultimo;
    }
    let nombre = s.nombre.clone();
    if pendiente == Some(nombre.as_str()) {
        servidores.remove(sel);
        Supr::Borrado(nombre)
    } else {
        Supr::Confirmar(nombre)
    }
}

/// Envuelve `texto` en líneas de `ancho` columnas.
fn envolver(texto: &str, ancho: usize) -> Vec<String> {
    let mut salida = Vec::new();
    let mut linea = String::new();
    let mut largo = 0;
    for palabra in texto.split_whitespace() {
        let largo_palabra = palabra.chars().count();
        if largo > 0 && largo + 1 + largo_palabra > ancho {
            salida.push(std::mem::take(&mut linea));
            largo = 0;
        }
        if largo > 0 {
            linea.push(' ');
            largo += 1;
        }
        linea.push_str(palabra);
        largo += largo_palabra;
    }
    if !linea.is_empty() {
        salida.push(linea);
    }
    salida
}

/// Dibuja la ventana de opciones centrada en `area` (el terminal completo).
pub fn dibujar_opciones(buf: &mut Buffer, area: Rect, datos: &DatosOpciones, p: &Preferencias, t: &Tema) {
    let w = (area.width * 7 / 10).clamp(64, area.width.saturating_sub(4));
    // Alto ajustado al contenido (la pestaña más larga, para que la ventana no
    // salte al cambiar de pestaña), con un máximo del 80 % de la pantalla.
    let filas_max = (0..4).map(|k| ids_de(k).len() * 2).max().unwrap_or(12).max(14) as u16;
    let h = (filas_max + 5).min(area.height * 8 / 10).max(12.min(area.height));
    let x = area.left() + area.width.saturating_sub(w) / 2;
    let y = area.top() + area.height.saturating_sub(h) / 2;
    let ventana = Rect::new(x, y, w, h);

    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(ratatui::text::Line::from(ratatui::text::Span::styled(
            format!(" {} ", tr(p, "Opciones", "Options")),
            Style::default().fg(t.acento).bg(t.fondo).add_modifier(Modifier::BOLD),
        )))
        .title_alignment(ratatui::layout::Alignment::Center)
        .border_style(Style::default().fg(t.borde).bg(t.fondo))
        .style(Style::default().bg(t.fondo));
    let inner = block.inner(ventana);
    block.render(ventana, buf);
    if inner.is_empty() {
        return;
    }
    rellenar(buf, inner, t.fondo);

    // Fila de pestañas: `1general 2velocidad …` con la activa en acento.
    let nombres = nombres_pestanas(p);
    let mut x = inner.left() + 1;
    for (i, nombre) in nombres.iter().enumerate() {
        if x >= inner.right().saturating_sub(4) {
            break;
        }
        let activa = i == datos.pestana;
        let color_num = if activa { t.acento } else { t.terciario };
        let color_nom = if activa { t.texto } else { t.atenuado };
        let digito = (i + 1).to_string();
        x = escribir(buf, x, inner.top(), digito.chars().count() as u16, &digito, color_num, t.fondo, activa);
        x = escribir(buf, x, inner.top(), 1, "", t.fondo, t.fondo, false);
        let ancho_nom = nombre.chars().count() as u16;
        x = escribir(buf, x, inner.top(), ancho_nom, nombre, color_nom, t.fondo, activa);
        x = escribir(buf, x, inner.top(), 2, "  ", t.fondo, t.fondo, false);
    }

    // Línea separadora bajo las pestañas.
    let y_sep = inner.top() + 1;
    for xx in inner.left()..inner.right() {
        let celda = &mut buf[(xx, y_sep)];
        celda.set_symbol("─").set_style(Style::default().fg(t.borde).bg(t.fondo));
    }

    // Lista de la izquierda + explicación de la derecha.
    let ancho_izq = (inner.width * 45 / 100).clamp(24, inner.width.saturating_sub(24));
    let [lista, detalle] = ratatui::layout::Layout::horizontal([
        ratatui::layout::Constraint::Length(ancho_izq),
        ratatui::layout::Constraint::Min(8),
    ])
    .areas(Rect::new(inner.left(), y_sep + 1, inner.width, inner.height.saturating_sub(2)));

    dibujar_lista(buf, lista, datos, p, t);
    dibujar_detalle(buf, detalle, datos, p, t);
}

/// Lista de opciones (o servidores/temas) a la izquierda de la ventana.
fn dibujar_lista(buf: &mut Buffer, area: Rect, datos: &DatosOpciones, p: &Preferencias, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let mut y = area.top();
    // La franja seleccionada mezcla el acento al 22 % con el fondo, con texto
    // claro: nada de turquesa saturado que ciega.
    let franja = mezclar(t.fondo, t.acento, 0.22);
    match datos.pestana {
        0..=3 => {
            for (i, id) in ids_de(datos.pestana).iter().enumerate() {
                if y + 1 >= area.bottom() {
                    break;
                }
                let sel = i == datos.sel;
                let fondo = if sel { franja } else { t.fondo };
                let fg_nombre = t.texto;
                let fg_valor = t.atenuado;
                // Nombre en negrita y valor debajo.
                let _ = escribir(
                    buf,
                    area.left() + 1,
                    y,
                    ancho_izq_de(area).saturating_sub(3),
                    &nombre_de(p, id),
                    fg_nombre,
                    fondo,
                    true,
                );
                if sel {
                    // Flechas «‹ valor ›» pegadas al valor.
                    let mut cx = escribir(buf, area.left() + 1, y + 1, 2, "‹ ", t.acento, fondo, true);
                    cx = escribir(
                        buf,
                        cx,
                        y + 1,
                        ancho_izq_de(area).saturating_sub(7),
                        &valor_de(p, id),
                        t.texto,
                        fondo,
                        false,
                    );
                    escribir(buf, cx, y + 1, 2, " ›", t.acento, fondo, true);
                } else {
                    let _ = escribir(
                        buf,
                        area.left() + 1,
                        y + 1,
                        ancho_izq_de(area).saturating_sub(3),
                        &valor_de(p, id),
                        fg_valor,
                        fondo,
                        false,
                    );
                }
                if sel {
                    // La franja se completa a todo el ancho de la lista.
                    for xx in area.left()..area.right() {
                        for yy in [y, y + 1] {
                            let celda = &mut buf[(xx, yy)];
                            let estilo = celda.style();
                            if estilo.bg != Some(franja) {
                                celda.set_style(Style::default().bg(franja));
                            }
                        }
                    }
                }
                y = y.saturating_add(2);
            }
        }
        4 => {
            for (i, s) in datos.servidores.iter().enumerate() {
                if y + 1 >= area.bottom() {
                    break;
                }
                let sel = i == datos.sel;
                let borrando = sel && datos.confirmar_borrado == Some(s.nombre.as_str());
                let fondo = if borrando {
                    mezclar(t.fondo, t.rojo, 0.3)
                } else if sel {
                    franja
                } else {
                    t.fondo
                };
                let fg = t.texto;
                let fg2 = if borrando { t.texto } else { t.atenuado };
                let _ = escribir(buf, area.left() + 1, y, 20, &s.nombre, fg, fondo, true);
                let detalle = if borrando {
                    tr(
                        p,
                        "¿Borrarlo? Supr otra vez · otra tecla cancela",
                        "Remove it? Del again · any other key cancels",
                    )
                    .to_string()
                } else {
                    let base = s.url.clone().unwrap_or_else(|| s.director.clone());
                    match (&s.chat, &s.motor) {
                        (Some(c), _) => format!("{base} · {c}"),
                        (None, Some(m)) => format!("{base} · {m}"),
                        (None, None) => base,
                    }
                };
                let _ = escribir(
                    buf,
                    area.left() + 1,
                    y + 1,
                    ancho_izq_de(area).saturating_sub(3),
                    &truncar(&detalle, ancho_izq_de(area) as usize - 4),
                    fg2,
                    fondo,
                    false,
                );
                if sel {
                    escribir(buf, area.left(), y, 1, "←", t.acento, fondo, true);
                    escribir(buf, area.right().saturating_sub(1), y, 1, "→", t.acento, fondo, true);
                }
                y = y.saturating_add(2);
            }
            if y < area.bottom() {
                let sel = datos.sel == datos.servidores.len();
                pintar_fila_entrada(buf, area, y, sel, &format!("+ {}", tr(p, "añadir servidor", "add server")), t);
                y = y.saturating_add(2);
            }
            if let Some(aviso) = datos.aviso
                && y < area.bottom()
            {
                let _ = escribir(buf, area.left() + 1, y, ancho_izq_de(area), aviso, t.rojo, t.fondo, false);
            }
        }
        _ => {
            for (i, nombre) in datos.temas.iter().enumerate() {
                if y >= area.bottom() {
                    break;
                }
                let sel = i == datos.sel;
                let fondo = if sel { franja } else { t.fondo };
                if sel {
                    // Franja a todo el ancho de la lista, igual que en las
                    // demás pestañas (se pinta antes para que el chip del tema
                    // quede visible encima).
                    for xx in area.left()..area.right() {
                        buf[(xx, y)].set_style(Style::default().bg(franja));
                    }
                }
                let _ = escribir(
                    buf,
                    area.left() + 1,
                    y,
                    ancho_izq_de(area).saturating_sub(3),
                    nombre,
                    t.texto,
                    fondo,
                    sel,
                );
                // Muestra de color del tema: chip con su fondo y su acento.
                if let Some(tm) = crate::tema::cargar_tema(nombre) {
                    let x_chip = area.right().saturating_sub(2);
                    let celda = &mut buf[(x_chip, y)];
                    celda.set_symbol("█").set_style(Style::default().fg(tm.acento).bg(tm.fondo));
                    let celda = &mut buf[(x_chip.saturating_sub(1), y)];
                    celda.set_symbol("█").set_style(Style::default().fg(tm.fondo).bg(tm.escritura));
                }
                y = y.saturating_add(1);
            }
        }
    }
}

/// Ancho útil de la lista (para truncar textos).
fn ancho_izq_de(area: Rect) -> u16 {
    area.width.saturating_sub(2)
}

/// Fila de una sola línea (añadir/borrar servidor).
fn pintar_fila_entrada(buf: &mut Buffer, area: Rect, y: u16, sel: bool, texto: &str, t: &Tema) {
    let fondo = if sel { mezclar(t.fondo, t.acento, 0.35) } else { t.fondo };
    let fg = t.texto;
    let _ = escribir(buf, area.left() + 1, y, ancho_izq_de(area), texto, fg, fondo, sel);
    if sel {
        escribir(buf, area.left(), y, 1, "←", t.acento, fondo, true);
        escribir(buf, area.right().saturating_sub(1), y, 1, "→", t.acento, fondo, true);
    }
}

/// Panel de la derecha: explicación de la opción (o del servidor/tema).
fn dibujar_detalle(buf: &mut Buffer, area: Rect, datos: &DatosOpciones, p: &Preferencias, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let mut y = area.top();
    let texto: String;
    match datos.pestana {
        0..=3 => {
            // Solo la explicación y la lista de valores posibles con el
            // actual marcado con «●»; el nombre y el valor no se repiten.
            if let Some(id) = ids_de(datos.pestana).get(datos.sel) {
                let (valores, actual) = valores_y_actual(p, id);
                let mut t_expl = descripcion_de(p, id).trim().to_string();
                if !valores.is_empty() {
                    t_expl.push_str("\n\n");
                    for (i, v) in valores.iter().enumerate() {
                        let marca = if actual == Some(i) { "●" } else { "○" };
                        t_expl.push_str(&format!("{marca} {v}\n"));
                    }
                }
                texto = t_expl;
            } else {
                texto = String::new();
            }
        }
        4 => {
            let ayuda = tr(
                p,
                "Supr borra el servidor elegido (pide confirmación; el último no se borra). → sobre «+ añadir» crea uno nuevo que luego se edita en config.toml. Al cerrar se guarda y la versión anterior queda en config.toml.anterior.",
                "Del removes the selected server (asks first; the last one is kept). → on «+ add» creates a new one to edit in config.toml. Closing saves, keeping the previous version in config.toml.anterior.",
            );
            if let Some(s) = datos.servidores.get(datos.sel) {
                let mut lineas = vec![format!("{}: {}", tr(p, "nombre", "name"), s.nombre)];
                if let Some(u) = &s.url {
                    lineas.push(format!("url: {u}"));
                }
                if let Some(m) = &s.motor {
                    lineas.push(format!("{}: {m}", tr(p, "motor", "engine")));
                }
                if !s.director.is_empty() {
                    lineas.push(format!("director: {}", s.director));
                }
                if let Some(c) = &s.chat {
                    lineas.push(format!("chat: {c}"));
                }
                texto = format!("{}\n\n{ayuda}", lineas.join("\n"));
            } else {
                texto = ayuda.to_string();
            }
        }
        _ => {
            texto = tr(
                p,
                "Mover la selección cambia el tema en vivo. Tus temas: ~/.config/iatop/temas/*.toml",
                "Moving the selection previews the theme live. Your themes: ~/.config/iatop/temas/*.toml",
            )
            .to_string();
        }
    }
    // Línea tras línea, envolviendo; el valor actual («●») en el acento.
    let ancho = area.width as usize;
    for linea in texto.split('\t').flat_map(|l| l.split('\n')) {
        for trozo in envolver(linea, ancho) {
            if y >= area.bottom() {
                return;
            }
            let fg = if trozo.starts_with('●') { t.acento } else { t.atenuado };
            let _ = escribir(buf, area.left() + 1, y, area.width.saturating_sub(1), &trozo, fg, t.fondo, false);
            y = y.saturating_add(1);
        }
    }
}

// ===========================================================================
// Ayuda: teclas a la izquierda, leyenda y fuentes a la derecha
// ===========================================================================

/// Dibuja la ventana de ayuda centrada en `area`.
pub fn dibujar_ayuda(buf: &mut Buffer, area: Rect, p: &Preferencias, t: &Tema) {
    let w = (area.width * 8 / 10).clamp(60, area.width.saturating_sub(4));
    // Alto ajustado al contenido (teclas y leyenda), sin media ventana vacía.
    let h = 17u16.min(area.height.saturating_sub(2));
    let x = area.left() + area.width.saturating_sub(w) / 2;
    let y = area.top() + area.height.saturating_sub(h) / 2;
    let ventana = Rect::new(x, y, w, h);

    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(ratatui::text::Line::from(ratatui::text::Span::styled(
            format!(" {} ", tr(p, "Ayuda", "Help")),
            Style::default().fg(t.acento).bg(t.fondo).add_modifier(Modifier::BOLD),
        )))
        .title_alignment(ratatui::layout::Alignment::Center)
        .border_style(Style::default().fg(t.borde).bg(t.fondo))
        .style(Style::default().bg(t.fondo));
    let inner = block.inner(ventana);
    block.render(ventana, buf);
    if inner.is_empty() {
        return;
    }
    rellenar(buf, inner, t.fondo);

    let mitad = inner.width / 2;
    let [izq, der] = ratatui::layout::Layout::horizontal([
        ratatui::layout::Constraint::Length(mitad),
        ratatui::layout::Constraint::Min(8),
    ])
    .areas(inner);

    // Columna izquierda: teclas.
    let teclas: &[(&str, &str, &str)] = &[
        ("q", "salir", "quit"),
        ("Esc m", "menú / opciones", "menu / options"),
        ("⇥", "pestaña (servidor)", "tab (server)"),
        ("1-5", "ocultar / mostrar panel", "hide / show panel"),
        ("t", "ventana de la gráfica", "chart window"),
        ("p", "pausar / reanudar", "pause / resume"),
        ("↑↓", "elegir fila u opción", "select row or option"),
        ("←→", "cambiar el valor", "change the value"),
        ("Enter", "abrir el servidor (varios)", "open server (overview)"),
        ("v", "vista general", "overview"),
        ("?", "esta ayuda", "this help"),
    ];
    let mut y = izq.top();
    for (k, es, en) in teclas {
        if y >= izq.bottom() {
            break;
        }
        let _ = escribir(buf, izq.left() + 1, y, 6, k, t.acento, t.fondo, true);
        let texto = tr(p, es, en);
        let _ = escribir(buf, izq.left() + 7, y, izq.width.saturating_sub(8), &texto, t.atenuado, t.fondo, false);
        y = y.saturating_add(1);
    }

    // Columna derecha: leyenda de colores y fuentes.
    let mut y = der.top();
    let titulo = |buf: &mut Buffer, y: &mut u16, area: Rect, texto: &str, t: &Tema| {
        if *y < area.bottom() {
            let _ = escribir(buf, area.left() + 1, *y, area.width, texto, t.texto, t.fondo, true);
        }
        *y = y.saturating_add(1);
    };
    let linea = |buf: &mut Buffer, y: &mut u16, area: Rect, simbolo: &str, color: Color, texto: &str, t: &Tema| {
        if *y < area.bottom() {
            let _ = escribir(buf, area.left() + 1, *y, 2, simbolo, color, t.fondo, false);
            let x = area.left() + 3;
            let _ = escribir(buf, x, *y, area.width.saturating_sub(x - area.left()), texto, t.atenuado, t.fondo, false);
        }
        *y = y.saturating_add(1);
    };

    titulo(buf, &mut y, der, &tr(p, "Leyenda de colores", "Color legend"), t);
    linea(buf, &mut y, der, "●", t.estado_escribiendo, &tr(p, "escribiendo / encendido", "writing / on"), t);
    linea(buf, &mut y, der, "●", t.estado_leyendo, &tr(p, "leyendo (prompt)", "reading (prompt)"), t);
    linea(buf, &mut y, der, "○", t.estado_repozo, &tr(p, "en reposo", "idle"), t);
    linea(buf, &mut y, der, "●", t.rojo, &tr(p, "sin conexión", "offline"), t);
    y = y.saturating_add(1);
    titulo(buf, &mut y, der, &tr(p, "De dónde sale cada dato", "Where each datum comes from"), t);
    let fuentes = [
        "llama.cpp   /props  /slots  /metrics".to_string(),
        "vLLM        /v1/models  /version  /metrics".to_string(),
        "Ollama      /api/version  /api/ps".to_string(),
        format!("director    :7575/api/chat  /api/estado  ({})", tr(p, "modo, cola", "mode, queue")),
        format!("{}      :8732/puente/estado", tr(p, "puente", "bridge")),
    ];
    for f in &fuentes {
        linea(buf, &mut y, der, "→", t.atenuado, f, t);
    }
    y = y.saturating_add(1);
    let _ = escribir(
        buf,
        der.left() + 1,
        y,
        der.width,
        &tr(p, "Pulsa ? o Esc para cerrar", "Press ? or Esc to close"),
        t.acento,
        t.fondo,
        false,
    );
}

// ===========================================================================
// Helpers de escritura
// ===========================================================================

/// Escribe `texto` con estilo en la fila `y` desde `x`, truncando.
#[allow(clippy::too_many_arguments)]
pub fn escribir(
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    ancho: u16,
    texto: &str,
    fg: Color,
    fondo: Color,
    negrita: bool,
) -> u16 {
    let limite = x.saturating_add(ancho);
    let tope = buf.area.right();
    for c in texto.chars() {
        if x >= limite || x >= tope {
            break;
        }
        let mut byte = [0u8; 4];
        let mut estilo = Style::default().fg(fg).bg(fondo);
        if negrita {
            estilo = estilo.add_modifier(Modifier::BOLD);
        }
        buf[(x, y)].set_symbol(c.encode_utf8(&mut byte)).set_style(estilo);
        x = x.saturating_add(1);
    }
    x
}

/// Rellena un área con un fondo (borrando el símbolo previo).
pub fn rellenar(buf: &mut Buffer, area: Rect, fondo: Color) {
    let estilo = Style::default().bg(fondo);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_symbol(" ").set_style(estilo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn servidores(nombres: &[&str]) -> Vec<Servidor> {
        nombres.iter().map(|n| Servidor { nombre: (*n).to_string(), ..Servidor::default() }).collect()
    }

    #[test]
    fn borrar_pide_confirmacion_y_nunca_el_ultimo() {
        let mut s = servidores(&["a", "b"]);
        // Primera Supr: solo pide confirmación.
        assert_eq!(borrar_servidor(&mut s, 1, None), Supr::Confirmar("b".into()));
        assert_eq!(s.len(), 2);
        // Confirmación pendiente de otro servidor: vuelve a pedirla.
        assert_eq!(borrar_servidor(&mut s, 1, Some("a")), Supr::Confirmar("b".into()));
        // Segunda Supr sobre el mismo: borrado.
        assert_eq!(borrar_servidor(&mut s, 1, Some("b")), Supr::Borrado("b".into()));
        assert_eq!(s.len(), 1);
        // El último no se borra ni confirmando.
        assert_eq!(borrar_servidor(&mut s, 0, Some("a")), Supr::Ultimo);
        assert_eq!(s.len(), 1);
        // «+ añadir» no es un servidor.
        assert_eq!(borrar_servidor(&mut s, 1, None), Supr::Nada);
    }

    #[test]
    fn anadir_solo_con_flecha_derecha() {
        let mut s = servidores(&["a"]);
        aplicar_servidores(&mut s, 1, -1);
        assert_eq!(s.len(), 1);
        aplicar_servidores(&mut s, 1, 1);
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].nombre, "server1");
    }
}
