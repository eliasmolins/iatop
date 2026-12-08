// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Helpers de dibujo de bajo nivel:
//!
//! - Barras horizontales con pista de fondo siempre visible y resolución de
//!   subcarácter usando los bloques Unicode finos ▏▎▍▌▊█ y color verdadero.
//! - Gráficas de velocidad con área rellena estilo btop (modo por defecto) o
//!   línea continua en braille/bloques, con degradado vertical por fila.
//!
//! Los números grandes viven en [`crate::bloques`].

use crate::tema::{aclarar, color_por_valor, mezclar, paleta};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

/// Devuelve el bloque que representa `nivel` octavos (1..=7) de relleno.
fn octava_a_simbolo(nivel: usize) -> &'static str {
    match nivel {
        1 => "▏",
        2 => "▎",
        3 => "▍",
        4 => "▌",
        5 => "▋",
        6 => "▊",
        _ => "▉",
    }
}

/// Dibuja la barra de un medidor (CPU, GPU, °C, W) llena hasta `fraccion`
/// (0..1) con un degradado por posición a lo ancho de la barra. La pista
/// (`pista`) queda siempre visible en la parte no rellena.
pub fn dibujar_barra_degradada(buf: &mut Buffer, area: Rect, fraccion: f64, pista: Color, fondo: Color) {
    let celdas = area.width as usize;
    if celdas == 0 || area.height == 0 {
        return;
    }
    let y = area.top();
    let t = paleta();
    let total = (celdas * 8) as f64;
    let lleno = (fraccion.clamp(0.0, 1.0) * total).round() as usize;

    for (i, x) in (area.left()..area.right()).enumerate() {
        let ini = i * 8;
        let nivel = lleno.saturating_sub(ini).min(8); // octavos rellenos de esta celda (0..8)
        // Color según la posición absoluta de la celda (degradado a todo el ancho).
        let color = color_por_valor(i as f64 / celdas as f64, &t);
        let (simbolo, fg, bg) = if nivel == 0 {
            ("█", pista, fondo)
        } else if nivel == 8 {
            ("█", color, fondo)
        } else {
            (octava_a_simbolo(nivel), color, pista)
        };
        buf[(x, y)].set_symbol(simbolo).set_style(Style::default().fg(fg).bg(bg));
    }
}

/// Dibuja una barra horizontal en `area` (una sola fila de alto) a partir de
/// `segmentos`: una lista de `(fracción 0..1, color)` que se pintan de izquierda
/// a derecha y ocupan, entre todos, como máximo el 100 % del ancho. El resto
/// siempre muestra la pista (`pista`). Los bordes entre tramos y entre relleno
/// y pista usan octavos (▏▎▍▌▋▊▉), con el color del tramo de la izquierda
/// sobre el fondo del de la derecha. `cap`: 0 = sin bordes, 1 = borde de fin
/// «▕», 2 = bordes de inicio «▕» y de fin «▏».
pub fn dibujar_barra(buf: &mut Buffer, area: Rect, segmentos: &[(f64, Color)], pista: Color, fondo: Color, cap: u8) {
    let celdas = area.width as usize;
    if celdas == 0 || area.height == 0 {
        return;
    }
    let y = area.top();
    let total = celdas * 8; // octavos disponibles

    // Mapa plano octavo -> color (None = pista vacía).
    let mut plano: Vec<Option<Color>> = vec![None; total];
    let mut pos = 0usize;
    for &(fraccion, color) in segmentos {
        if pos >= total {
            break;
        }
        let n = ((fraccion.clamp(0.0, 1.0) * total as f64).round() as usize).min(total - pos);
        for k in 0..n {
            plano[pos + k] = Some(color);
        }
        pos += n;
    }

    // Pintamos celda a celda, con bordes de octavo entre tramos distintos.
    for (i, x) in (area.left()..area.right()).enumerate() {
        let ini = i * 8;
        let fin = (ini + 8).min(total);
        let octavos = &plano[ini..fin];
        let n_lleno = octavos.iter().take_while(|o| o.is_some()).count();
        let (simbolo, fg, bg) = if n_lleno == 0 {
            ("█", pista, fondo) // pista de fondo visible
        } else {
            let primero = octavos[0].unwrap();
            // Primer octavo de otro color: borde de tramo o fin del relleno.
            match octavos.iter().position(|o| *o != Some(primero)) {
                Some(b) if b < n_lleno => (octava_a_simbolo(b), primero, octavos[b].unwrap()),
                Some(_) => (octava_a_simbolo(n_lleno), primero, pista),
                None if n_lleno == 8 => ("█", primero, fondo), // relleno completo
                None => (octava_a_simbolo(n_lleno), primero, pista),
            }
        };
        buf[(x, y)].set_symbol(simbolo).set_style(Style::default().fg(fg).bg(bg));
    }

    // Bordes de fin de barra.
    let estilo_borde = Style::default().fg(pista).bg(fondo);
    if cap >= 1 {
        let celda = &mut buf[(area.right().saturating_sub(1), y)];
        celda.set_symbol("▕").set_style(estilo_borde);
    }
    if cap >= 2 {
        let celda = &mut buf[(area.left(), y)];
        celda.set_symbol("▕").set_style(estilo_borde);
        let celda = &mut buf[(area.right().saturating_sub(1), y)];
        celda.set_symbol("▏").set_style(estilo_borde);
    }
}

// ===========================================================================
// Gráfica de velocidad
// ===========================================================================

/// Estilo de los glifos de la gráfica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Simbolo {
    /// Área rellena desde abajo hasta el valor, estilo btop (por defecto).
    Relleno,
    /// Puntos braille 2×4 con línea interpolada (Bresenham).
    Linea,
    /// Barras de medios bloques ▁▂▃▄▅▆▇█ por columna.
    Bloque,
}

impl Simbolo {
    /// Convierte el nombre guardado en preferencias («braille» y «tty» de
    /// configuraciones antiguas caen en los modos equivalentes).
    #[must_use]
    pub fn desde_nombre(nombre: &str) -> Self {
        match nombre {
            "linea" | "línea" | "braille" => Simbolo::Linea,
            "bloque" => Simbolo::Bloque,
            _ => Simbolo::Relleno,
        }
    }
}

/// Rampa de 7 medios bloques para el modo bloque.
const RAMA_BLOQUE: [&str; 8] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇"];

/// Degradado vertical del relleno de escritura: ámbar oscuro abajo → ámbar
/// brillante arriba.
pub const GRAD_ESCRITURA: (Color, Color) = (Color::Rgb(0x7C, 0x4A, 0x03), Color::Rgb(0xFB, 0xBF, 0x24));
/// Degradado vertical del relleno de lectura: azul profundo → azul cielo.
pub const GRAD_LECTURA: (Color, Color) = (Color::Rgb(0x07, 0x59, 0x85), Color::Rgb(0x7D, 0xD3, 0xFC));

/// Dibuja una gráfica de velocidad en `area` a partir de `puntos`
/// `(x ∈ [0, ventana_seg], y ∈ [0, tope])` en el estilo `simbolo`. Acepta
/// cualquier iterador de muestras (las minigráficas usan anillos `VecDeque`,
/// que no se pueden prestar como slice). En el modo [`Simbolo::Relleno`] cada
/// columna se rellena desde abajo hasta el valor con braille completo y la
/// celda superior con los puntos parciales que toquen, con color por fila en
/// degradado vertical `degradado` (abajo, arriba); `linea_mitad` pinta una
/// línea de puntos muy tenue a la mitad del área.
#[allow(clippy::too_many_arguments)]
pub fn dibujar_grafica(
    buf: &mut Buffer,
    area: Rect,
    puntos: impl IntoIterator<Item = (f64, f64)>,
    tope: f64,
    ventana_seg: f64,
    color: Color,
    relleno: Option<Color>,
    degradado: (Color, Color),
    simbolo: Simbolo,
    fondo: Color,
    linea_mitad: Option<Color>,
) {
    let w = area.width as usize;
    let h = area.height as usize;
    if w == 0 || h == 0 {
        return;
    }

    // 1. Fondo normal en todo el área (se pisa luego bajo la curva).
    let estilo_fondo = Style::default().bg(fondo);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_symbol(" ").set_style(estilo_fondo);
        }
    }

    let dot_cols = (w * 2) as f64;
    let dot_rows = (h * 4) as f64;
    let tope = tope.max(1e-9);
    let ventana_seg = ventana_seg.max(1e-9);

    // 2. Mapea los datos a coordenadas de punto y ordénalos por x.
    let mut pts: Vec<(f64, f64)> = puntos
        .into_iter()
        .map(|(x, y)| {
            let dx = (x / ventana_seg * (dot_cols - 1.0)).clamp(0.0, dot_cols - 1.0);
            let frac = (y / tope).clamp(0.0, 1.0);
            let dy = ((1.0 - frac) * (dot_rows - 1.0)).clamp(0.0, dot_rows - 1.0);
            (dx, dy)
        })
        .collect();
    if pts.is_empty() {
        return;
    }
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    // 3. Interpola la altura de la curva en cada columna de puntos.
    let mut curva = vec![pts[0].1; w * 2];
    if pts.len() > 1 {
        let mut idx = 0usize;
        for (c, val) in curva.iter_mut().enumerate() {
            let cx = c as f64;
            while idx + 1 < pts.len() && pts[idx + 1].0 <= cx {
                idx += 1;
            }
            let (x0, y0) = pts[idx];
            if idx + 1 >= pts.len() {
                *val = y0;
            } else {
                let (x1, y1) = pts[idx + 1];
                let t = if x1 > x0 { ((cx - x0) / (x1 - x0)).clamp(0.0, 1.0) } else { 0.0 };
                *val = y0 + (y1 - y0) * t;
            }
        }
    }
    // Antes de la primera muestra no hay datos: la curva queda en 0 (una sola
    // muestra no debe estirarse hacia atrás por toda la ventana).
    let primera = pts[0].0;
    for (c, val) in curva.iter_mut().enumerate() {
        if (c as f64) < primera - 1.0 {
            *val = dot_rows - 1.0;
        }
    }

    // 4. Línea de puntos de la mitad del área (muy tenue, tras el fondo).
    if let Some(mc) = linea_mitad.filter(|_| h >= 3) {
        let y = area.top() + h as u16 / 2;
        let estilo = Style::default().fg(mc).bg(fondo);
        for x in area.left()..area.right() {
            buf[(x, y)].set_symbol("·").set_style(estilo);
        }
    }

    // 5. El dibujo, según el estilo.
    match simbolo {
        Simbolo::Relleno => dibujar_relleno(buf, area, &curva, h, degradado),
        Simbolo::Linea => {
            // las muestras a 0 no dibujan nada. La línea
            // se traza por tramos de puntos consecutivos no cero (con huecos
            // donde el valor es 0) y el relleno salta esas columnas.
            let bottom = dot_rows - 1.0;
            // Relleno sutil bajo la curva, si se pide.
            if let Some(rc) = relleno {
                let relleno_style = Style::default().bg(rc);
                for (c, &dy) in curva.iter().enumerate() {
                    if dy >= bottom - 1e-9 {
                        continue; // columna a 0: sin relleno.
                    }
                    let cx = c / 2;
                    let fila = (dy / 4.0) as usize; // fila de celda por la que pasa la curva
                    for fila_celda in fila..h {
                        let celda = &mut buf[(area.left() + cx as u16, area.top() + fila_celda as u16)];
                        celda.set_style(relleno_style);
                    }
                }
            }
            // Rejilla de puntos braille (2 × 4 por celda): se encienden los
            // puntos de cada tramo con Bresenham y al final cada celda se
            // convierte a su carácter (U+2800 + bits), de modo que la curva es
            // continua aunque suba o baje mucho entre muestras. Los tramos se separan en los puntos a 0.
            let mut bits = vec![0u8; w * h];
            let mut i = 0;
            while i < pts.len() {
                if pts[i].1 >= bottom - 1e-9 {
                    i += 1; // punto a 0: no se traza.
                    continue;
                }
                let mut j = i + 1;
                while j < pts.len() && pts[j].1 < bottom - 1e-9 {
                    j += 1;
                }
                let tramo = &pts[i..j];
                if tramo.len() == 1 {
                    marcar_punto(&mut bits, w, tramo[0]);
                } else {
                    for par in tramo.windows(2) {
                        trazar_segmento(&mut bits, w, par[0], par[1]);
                    }
                }
                i = j;
            }
            for (i, &bit) in bits.iter().enumerate() {
                if bit == 0 {
                    continue;
                }
                let x = area.left() + (i % w) as u16;
                let y = area.top() + (i / w) as u16;
                let celda = &mut buf[(x, y)];
                let mut estilo = celda.style();
                estilo.fg = Some(color);
                let simbolo = char::from_u32(0x2800 + u32::from(bit)).map(|c| c.to_string()).unwrap_or_default();
                celda.set_symbol(&simbolo).set_style(estilo);
            }
        }
        Simbolo::Bloque => {
            // una muestra por columna; cada columna se
            // rellena desde abajo con «█» y la celda de la cresta con el
            // octavo que toque (▁▂▃▄▅▆▇█), con degradado vertical por fila
            // y la cresta un 15 % más clara para que brille. El valor 0 no
            // dibuja nada. Con una sola fila (minigráficas) se usa
            // el color sólido.
            for (c, &dy) in curva.iter().enumerate().step_by(2) {
                let x = area.left() + (c / 2) as u16;
                let frac = (1.0 - dy / (dot_rows - 1.0)).clamp(0.0, 1.0);
                let altura = frac * h as f64; // celdas (con fracción)
                let mut enteras = altura.floor() as usize;
                let mut resto = ((altura - enteras as f64) * 8.0).round() as usize;
                if resto >= 8 {
                    enteras += 1;
                    resto = 0;
                }
                if enteras == 0 && resto == 0 {
                    continue; // valor 0: nada que dibujar.
                }
                let primera = h.saturating_sub(enteras); // primera fila rellena (desde arriba)
                // La cresta es la celda más alta rellena: el octavo parcial si
                // lo hay, si no el bloque completo superior.
                let cresta = if resto > 0 { primera.saturating_sub(1) } else { primera };
                for fila in 0..h {
                    let es_lleno = fila >= primera;
                    let es_octavo = fila == cresta && resto > 0;
                    if !es_lleno && !es_octavo {
                        continue;
                    }
                    let y = area.top() + fila as u16;
                    let celda = &mut buf[(x, y)];
                    // Color por fila: degradado vertical (abajo oscuro, arriba
                    // brillante); en una sola fila, color sólido.
                    let mut color_fila = if h == 1 {
                        color
                    } else {
                        let factor = (h - 1 - fila) as f64 / (h - 1).max(1) as f64;
                        mezclar(degradado.0, degradado.1, factor)
                    };
                    if fila == cresta && h > 1 {
                        color_fila = aclarar(color_fila, 0.15);
                    }
                    let simbolo = if es_octavo { RAMA_BLOQUE[resto.min(7)] } else { "█" };
                    celda.set_symbol(simbolo).set_style(Style::default().fg(color_fila).bg(fondo));
                }
            }
        }
    }
}

/// Rellena cada columna de la gráfica desde abajo hasta el valor con puntos
/// braille (2 de ancho × 4 de alto por celda): las celdas por debajo de la
/// curva salen completas (⣿) y la de arriba con los puntos parciales que
/// toquen. El color de cada celda sale del degradado vertical `degradado`
/// (abajo → arriba).
fn dibujar_relleno(buf: &mut Buffer, area: Rect, curva: &[f64], h: usize, degradado: (Color, Color)) {
    // Bits de las 4 filas de puntos de cada media columna, de abajo arriba.
    const IZQ: [u8; 4] = [0x08, 0x04, 0x02, 0x01];
    const DER: [u8; 4] = [0x80, 0x40, 0x20, 0x10];
    let dot_rows = h * 4;
    for c in 0..area.width as usize {
        // Puntos encendidos desde abajo para cada media columna de la celda.
        let mut ns = [0usize; 2];
        for (j, hc) in [(0, c * 2), (1, c * 2 + 1)] {
            let dy = curva[hc.min(curva.len() - 1)];
            let frac = (1.0 - dy / (dot_rows as f64 - 1.0)).clamp(0.0, 1.0);
            ns[j] = (frac * dot_rows as f64).round() as usize;
        }
        for fila in 0..h {
            let base = (h - 1 - fila) * 4; // puntos de la gráfica por debajo de esta celda
            let mut bits = 0u8;
            for (j, tabla) in [(0, IZQ), (1, DER)] {
                for (k, bit) in tabla.iter().enumerate() {
                    if base + k < ns[j] {
                        bits |= *bit;
                    }
                }
            }
            if bits == 0 {
                continue;
            }
            // Color por fila: degradado vertical (0 = abajo, 1 = arriba).
            let factor = (h - 1 - fila) as f64 / (h - 1).max(1) as f64;
            let color = mezclar(degradado.0, degradado.1, factor);
            let celda = &mut buf[(area.left() + c as u16, area.top() + fila as u16)];
            let mut estilo = celda.style();
            estilo.fg = Some(color);
            let simbolo = char::from_u32(0x2800 + u32::from(bits)).map(|ch| ch.to_string()).unwrap_or_default();
            celda.set_symbol(&simbolo).set_style(estilo);
        }
    }
}

/// Enciende el punto braille `(dx, dy)` de la rejilla en el acumulador de
/// bits (8 bits por celda: 2 columnas × 4 filas).
fn marcar_punto(bits: &mut [u8], w: usize, (dx, dy): (f64, f64)) {
    let cx = (dx / 2.0) as usize;
    let cy = (dy / 4.0) as usize;
    if cx >= w || cy * w + cx >= bits.len() {
        return;
    }
    const PUNTO_IZQ: [u8; 4] = [0x01, 0x02, 0x04, 0x40];
    const PUNTO_DER: [u8; 4] = [0x08, 0x10, 0x20, 0x80];
    let col = (dx as usize) % 2;
    let fila = (dy as usize) % 4;
    bits[cy * w + cx] |= if col == 0 { PUNTO_IZQ[fila] } else { PUNTO_DER[fila] };
}

/// Trazo de Bresenham en espacio de puntos braille entre dos coordenadas: une
/// cada punto con el anterior encendiendo TODOS los puntos intermedios, para
/// que la línea sea continua aunque suba o baje mucho entre muestras
///.
fn trazar_segmento(bits: &mut [u8], w: usize, inicio: (f64, f64), fin: (f64, f64)) {
    let mut x = inicio.0 as i64;
    let mut y = inicio.1 as i64;
    let x1 = fin.0 as i64;
    let y1 = fin.1 as i64;
    let dx = (x1 - x).abs();
    let dy = (y1 - y).abs();
    let sx = if x < x1 { 1 } else { -1 };
    let sy = if y < y1 { 1 } else { -1 };
    let mut err = dx - dy;
    loop {
        marcar_punto(bits, w, (x as f64, y as f64));
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x += sx;
        }
        if e2 < dx {
            err += dx;
            y += sy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;

    /// Dibuja una gráfica de bloques de `w`×`h` con una única muestra
    /// constante y devuelve el búfer resultante.
    fn dibujar_bloques(valor: f64, tope: f64, w: u16, h: u16) -> Buffer {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        dibujar_grafica(
            &mut buf,
            area,
            [(0.0, valor)],
            tope,
            60.0,
            Color::Red,
            None,
            GRAD_ESCRITURA,
            Simbolo::Bloque,
            Color::Black,
            None,
        );
        buf
    }

    #[test]
    fn valor_cero_no_dibuja_nada() {
        let buf = dibujar_bloques(0.0, 100.0, 8, 4);
        for y in 0..4 {
            for x in 0..8 {
                assert_eq!(buf[(x, y)].symbol(), " ", "celda ({x},{y})");
            }
        }
    }

    #[test]
    fn valor_maximo_llena_la_columna() {
        let buf = dibujar_bloques(100.0, 100.0, 8, 4);
        for y in 0..4 {
            for x in 0..8 {
                assert_eq!(buf[(x, y)].symbol(), "█", "celda ({x},{y})");
            }
        }
    }

    #[test]
    fn octavos_parciales_en_la_cresta() {
        // 12,5 de 100 con 4 filas de alto: la columna mide media celda, así
        // que solo se pinta el octavo 4 (▄) en la fila de abajo.
        let buf = dibujar_bloques(12.5, 100.0, 8, 4);
        for x in 0..8 {
            assert_eq!(buf[(x, 3)].symbol(), "▄", "columna {x}");
            for y in 0..3 {
                assert_eq!(buf[(x, y)].symbol(), " ", "celda ({x},{y})");
            }
        }
    }

    #[test]
    fn celda_completa_mas_octavo() {
        // 37,5 de 100 con 4 filas: 1,5 celdas => fila de abajo completa (█)
        // y la segunda con el octavo 4 (▄).
        let buf = dibujar_bloques(37.5, 100.0, 8, 4);
        for x in 0..8 {
            assert_eq!(buf[(x, 3)].symbol(), "█", "columna {x} fila base");
            assert_eq!(buf[(x, 2)].symbol(), "▄", "columna {x} cresta");
            for y in 0..2 {
                assert_eq!(buf[(x, y)].symbol(), " ", "celda ({x},{y})");
            }
        }
    }
}
