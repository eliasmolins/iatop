// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Fuente de letras de bloque para el menú principal y los números grandes
//!.
//!
//! Cada glifo es una retícula de 6 filas de píxeles («█» encendido, «·»
//! apagado) de 3–5 columnas de ancho. Dos formas de renderizar:
//!
//! - [`dibujar_chunky`]: cada fila de píxeles es una fila de celdas (letras
//!   macizas estilo btop, con `escala` de ancho por píxel). Para el logo.

//!   medios bloques (▀ ▄ █), letras «finas» de 3 filas. Para las entradas.

use crate::tema::mezclar;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

/// Glifos: `(ancho, filas)`. Sólo mayúsculas y espacio; lo demás se
/// convierte arriba.
const GLIFOS: &[(char, usize, [&str; 6])] = &[
    (' ', 2, ["··", "··", "··", "··", "··", "··"]),
    ('I', 3, ["███", "·█·", "·█·", "·█·", "·█·", "███"]),
    ('A', 5, ["·███·", "█···█", "█···█", "█████", "█···█", "█···█"]),
    ('T', 5, ["█████", "··█··", "··█··", "··█··", "··█··", "··█··"]),
    ('O', 5, ["·███·", "█···█", "█···█", "█···█", "█···█", "·███·"]),
    ('P', 5, ["████·", "█···█", "█···█", "████·", "█····", "█····"]),
    ('C', 4, ["·███", "█···", "█···", "█···", "█···", "·███"]),
    ('E', 4, ["████", "█···", "█···", "███·", "█···", "████"]),
    ('N', 4, ["█··█", "██·█", "█·██", "█··█", "█··█", "█··█"]),
    ('S', 5, ["·███·", "█····", "·███·", "····█", "█····", "·███·"]),
    ('Y', 5, ["█···█", "█···█", "·█·█·", "··█··", "··█··", "··█··"]),
    ('L', 4, ["█···", "█···", "█···", "█···", "█···", "████"]),
    ('U', 4, ["█··█", "█··█", "█··█", "█··█", "█··█", "·██·"]),
    ('D', 4, ["███·", "█··█", "█··█", "█··█", "█··█", "███·"]),
    ('R', 5, ["████·", "█··█", "█··█", "████·", "█·█··", "█··█·"]),
];

/// Devuelve el glifo de `c` (mayúscula; si no existe, glifo de 3 espacios).
fn glifo(c: char) -> (usize, [&'static str; 6]) {
    let c = c.to_ascii_uppercase();
    GLIFOS
        .iter()
        .find(|(g, _, _)| *g == c)
        .map(|&(_, a, b)| (a, b))
        .unwrap_or((3, ["···", "···", "···", "···", "···", "···"]))
}

/// Ancho (en píxeles) de `texto`, incluyendo una columna de aire entre letras.
#[must_use]
pub fn ancho(texto: &str) -> usize {
    texto.chars().map(|c| glifo(c).0 + 1).sum::<usize>().saturating_sub(1)
}

/// Dibuja `texto` con letras macizas de 6 filas de alto y `escala` columnas de
/// ancho por píxel (logo grande). `color_por_fila` da el color de cada fila de
/// celda (degradado vertical). Devuelve el área ocupada.
pub fn dibujar_chunky(
    buf: &mut Buffer,
    area: Rect,
    x0: u16,
    y0: u16,
    texto: &str,
    escala: u16,
    color_por_fila: impl Fn(usize) -> Color,
) -> Rect {
    let w = ancho(texto) as u16 * escala;
    let h = 6u16;
    let mut x = x0;
    for c in texto.chars() {
        let (gw, filas) = glifo(c);
        for (fila, linea) in filas.iter().enumerate() {
            let y = y0 + fila as u16;
            if y >= area.bottom() {
                continue;
            }
            let color = color_por_fila(fila);
            for col in 0..gw {
                let on = linea.chars().nth(col) == Some('█');
                if !on {
                    continue;
                }
                for k in 0..escala {
                    let cx = x + col as u16 * escala + k;
                    if cx < area.right() {
                        let celda = &mut buf[(cx, y)];
                        let mut estilo = celda.style();
                        estilo.fg = Some(color);
                        celda.set_symbol("█").set_style(estilo);
                    }
                }
            }
        }
        x = x.saturating_add((gw as u16 + 1) * escala);
    }
    Rect::new(x0, y0, w.min(area.width.saturating_sub(x0.saturating_sub(area.left()))), h)
}

// ===========================================================================
// Fuente de números grandes
// ===========================================================================

/// Cada dígito: 6 semifilas de 3 columnas («█» encendido, «·» apagado). Se
/// renderizan como 3 filas de celda con medios bloques ▀ ▄ █, de modo que los
/// bordes queden finos (un píxel de espesor).
const DIGITO_0: [&str; 6] = ["███", "█·█", "█·█", "█·█", "█·█", "███"];
const DIGITO_1: [&str; 6] = ["·█·", "·█·", "·█·", "·█·", "·█·", "·█·"];
const DIGITO_2: [&str; 6] = ["███", "··█", "··█", "███", "█··", "███"];
const DIGITO_3: [&str; 6] = ["███", "··█", "··█", "███", "··█", "███"];
const DIGITO_4: [&str; 6] = ["█·█", "█·█", "█·█", "███", "··█", "··█"];
const DIGITO_5: [&str; 6] = ["███", "█··", "█··", "███", "··█", "███"];
const DIGITO_6: [&str; 6] = ["███", "█··", "█··", "███", "█·█", "███"];
const DIGITO_7: [&str; 6] = ["███", "··█", "··█", "··█", "··█", "··█"];
const DIGITO_8: [&str; 6] = ["███", "█·█", "█·█", "███", "█·█", "███"];
const DIGITO_9: [&str; 6] = ["███", "█·█", "█·█", "███", "··█", "███"];

/// Devuelve el bitmap del dígito `c`, o `None` si no es un glifo numérico.
fn bitmap_de(c: char) -> Option<&'static [&'static str; 6]> {
    Some(match c {
        '0' => &DIGITO_0,
        '1' => &DIGITO_1,
        '2' => &DIGITO_2,
        '3' => &DIGITO_3,
        '4' => &DIGITO_4,
        '5' => &DIGITO_5,
        '6' => &DIGITO_6,
        '7' => &DIGITO_7,
        '8' => &DIGITO_8,
        '9' => &DIGITO_9,
        _ => return None,
    })
}

/// Renderiza `texto` (dígitos y punto decimal) con la fuente grande en
/// `(x, y)`: cada dígito ocupa 3 columnas × 3 filas con una columna de aire
/// entre dígitos, y el punto decimal es un «▖» pequeño en la fila de abajo.
/// `color` recibe un degradado vertical suave hacia `fondo`. Dibuja como
/// máximo los glifos que caben en `ancho_max` columnas. Devuelve la columna
/// tras el último glifo dibujado (para alinear junto a ella la unidad «tok/s»).
#[must_use]
pub fn numero_grande(
    buf: &mut Buffer,
    x0: u16,
    y: u16,
    texto: &str,
    color: Color,
    fondo: Color,
    ancho_max: u16,
) -> u16 {
    let limite = x0.saturating_add(ancho_max);
    // Degradado vertical suave en el color del panel: del 100 % de arriba al
    // 75 % abajo, sin oscurecer de más la fila base.
    let filas = [color, mezclar(color, fondo, 0.125), mezclar(color, fondo, 0.25)];
    let mut x = x0;
    for c in texto.chars() {
        if c == '.' || c == ',' {
            if x.saturating_add(1) > limite {
                break;
            }
            // El punto decimal se alinea con la base del número: en la fila inferior de los glifos, con su color.
            let celda = &mut buf[(x, y.saturating_add(2))];
            let mut estilo = celda.style();
            estilo.fg = Some(filas[2]);
            estilo.bg = Some(fondo);
            celda.set_symbol("▖").set_style(estilo);
            x = x.saturating_add(2); // el punto + una columna de aire
            continue;
        }
        let Some(bitmap) = bitmap_de(c) else { continue };
        if x.saturating_add(3) > limite {
            break; // ya no cabe más dígito
        }
        for fila in 0..3usize {
            for col in 0..3usize {
                let arriba = bitmap[fila * 2].chars().nth(col) == Some('█');
                let abajo = bitmap[fila * 2 + 1].chars().nth(col) == Some('█');
                let simbolo = match (arriba, abajo) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    (false, false) => " ",
                };
                let celda = &mut buf[(x + col as u16, y + fila as u16)];
                let estilo = Style::default().fg(filas[fila]).bg(fondo);
                celda.set_symbol(simbolo).set_style(estilo);
            }
        }
        x = x.saturating_add(4); // el dígito + una columna de aire
    }
    x
}

/// Dibuja `texto` con píxeles cuadrados de 1 columna × media fila (medios
/// bloques ▀ ▄ █): el logo en tamaño pequeño conserva la misma forma que el
/// grande (2 columnas × 1 fila), sin estirarse en vertical. `color_por_fila`
/// da el color de cada fila de píxeles (0–5); un píxel apagado deja ver el
/// fondo de la celda. Ocupa 3 filas de celda.
pub fn dibujar_medio_degradado(
    buf: &mut Buffer,
    area: Rect,
    x0: u16,
    y0: u16,
    texto: &str,
    color_por_fila: impl Fn(usize) -> Color,
) {
    let mut x = x0;
    for c in texto.chars() {
        let (gw, filas) = glifo(c);
        for celda_fila in 0..3usize {
            let y = y0 + celda_fila as u16;
            if y >= area.bottom() {
                continue;
            }
            for col in 0..gw {
                let cx = x + col as u16;
                if cx >= area.right() {
                    continue;
                }
                let arriba = filas[celda_fila * 2].chars().nth(col) == Some('█');
                let abajo = filas[celda_fila * 2 + 1].chars().nth(col) == Some('█');
                let c_arriba = color_por_fila(celda_fila * 2);
                let c_abajo = color_por_fila(celda_fila * 2 + 1);
                let celda = &mut buf[(cx, y)];
                let fondo = celda.style().bg;
                let (simbolo, fg, bg) = match (arriba, abajo) {
                    (true, true) => ("▀", Some(c_arriba), Some(c_abajo)),
                    (true, false) => ("▀", Some(c_arriba), fondo),
                    (false, true) => ("▄", Some(c_abajo), fondo),
                    (false, false) => continue,
                };
                let estilo = Style { fg, bg, ..Style::default() };
                celda.set_symbol(simbolo).set_style(estilo);
            }
        }
        x = x.saturating_add(gw as u16 + 1);
    }
}
