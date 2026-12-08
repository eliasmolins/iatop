// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Dibujo de toda la interfaz de iatop: la pantalla por servidor, la vista
//! general y los modales (menú, opciones, ayuda).
//!
//! `dibujar` reparte el terminal en secciones y llama a una función por cada
//! una. Los paneles llevan su tecla en el borde (`¹velocidad`, `²conversaciones`,
//! `³máquina`, `⁴servicios`, `⁵cola`) y se ocultan con el número. Los modales
//! (menú, opciones, ayuda) se dibujan encima de la pantalla atenuada. El
//! estilo sale del tema activo ([`tema::paleta`]) y los ajustes de las
//! preferencias ([`preferencias::prefs`]).

use crate::bloques;
use crate::datos::{Instantanea, PuntoHistoria, Slot};
use crate::graficas::{GRAD_ESCRITURA, GRAD_LECTURA, Simbolo, dibujar_barra, dibujar_barra_degradada, dibujar_grafica};
use crate::menu::{self, DatosOpciones};
use crate::preferencias::{Preferencias, prefs};
use crate::tema::{Tema, atenuar_color, mezclar, paleta, truncar};
use iatop_servidores::config::Servidor;
use iatop_servidores::sondeo::Estado;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Widget};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// ===========================================================================
// Estado de la interfaz (no compartido con los hilos de sondeo)
// ===========================================================================

/// Ventana temporal de la gráfica de velocidad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ventana {
    Min60,
    Min5,
    Min15,
}

impl Ventana {
    fn segundos(self) -> f64 {
        match self {
            Ventana::Min60 => 60.0,
            Ventana::Min5 => 300.0,
            Ventana::Min15 => 900.0,
        }
    }
    fn etiqueta(self, p: &Preferencias) -> &'static str {
        match self {
            Ventana::Min60 => menu::tr_ref(p, "últimos 60 s", "last 60 s"),
            Ventana::Min5 => menu::tr_ref(p, "últimos 5 min", "last 5 min"),
            Ventana::Min15 => menu::tr_ref(p, "últimos 15 min", "last 15 min"),
        }
    }
    #[must_use]
    pub fn desde_minutos(min: u16) -> Self {
        match min {
            5 => Ventana::Min5,
            15 => Ventana::Min15,
            _ => Ventana::Min60,
        }
    }
}

/// Pantalla visible: la principal o un modal encima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vista {
    Principal,
    Menu,
    Opciones { pestana: usize, sel: usize },
    Ayuda,
}

/// Estado mutable de la UI.
pub struct EstadoUI {
    /// Índice de la pestaña (servidor) activa.
    pub activo: usize,
    /// Fila seleccionada en el panel de conversaciones.
    pub seleccion: usize,
    /// `true` cuando el usuario pulsó `p` (congela los sondeos).
    pub pausa: bool,
    /// Ventana temporal de la gráfica.
    pub ventana: Ventana,
    /// `true` muestra la vista general (una tarjeta por servidor).
    pub varios: bool,
    /// Momento de arranque, para las animaciones suaves.
    pub inicio: Instant,
    /// Pantalla visible (modal encima de la principal).
    pub vista: Vista,
    /// Entrada seleccionada del menú principal.
    pub menu_sel: usize,
    /// Paneles ocultos con `1`–`5`: velocidad, conversaciones, máquina,
    /// servicios, cola.
    pub ocultos: [bool; 5],
    /// Momento en que se abrió el menú (aparición suave en 3–4 fotogramas).
    pub menu_inicio: Instant,
    /// Valor de demostración del número grande (`--demo-valor`, solo capturas).
    pub demo_valor: Option<f64>,
    /// Historia de tok/s por slot original (minigráfica de 60 s). Es un
    /// anillo: se añade por detrás y se descarta por delante, sin reindexar
    /// la memoria en cada muestreo.
    pub hist_tok: VecDeque<VecDeque<(f64, f64)>>,
    /// Último muestreo por slot: `(generados, t)`.
    pub prev_tok: Vec<Option<(f64, f64)>>,
    /// `true` si el anillo de las minigráficas ya se sembró en modo muestras.
    pub sembrado: bool,
    /// Servidor a punto de borrarse en Opciones › servidores: se borra al
    /// pulsar Supr otra vez; cualquier otra tecla lo cancela.
    pub confirmar_borrado: Option<String>,
    /// Aviso breve en Opciones › servidores (p. ej. «no se puede borrar el
    /// último servidor»).
    pub aviso_servidores: Option<String>,
}

impl EstadoUI {
    #[must_use]
    pub fn nueva(varios: bool, ventana: Ventana) -> Self {
        Self {
            activo: 0,
            seleccion: 0,
            pausa: false,
            ventana,
            varios,
            inicio: Instant::now(),
            vista: Vista::Principal,
            menu_sel: 0,
            ocultos: [false; 5],
            menu_inicio: Instant::now(),
            demo_valor: None,
            hist_tok: VecDeque::new(),
            prev_tok: Vec::new(),
            sembrado: false,
            confirmar_borrado: None,
            aviso_servidores: None,
        }
    }
}

/// Bloquea el estado de un servidor de forma tolerante con venenos. Devuelve
/// `(conectado, datos, instante del último sondeo correcto)`.
fn estado_de(estados: &[Arc<Mutex<Estado<Instantanea>>>], i: usize) -> (bool, Option<Instantanea>, Instant) {
    let Some(arc) = estados.get(i) else {
        return (false, None, Instant::now());
    };
    let guard = arc.lock().unwrap_or_else(|e| e.into_inner());
    let ultimo = guard.ultimo.clone();
    (guard.ok, ultimo, guard.desde_ultimo_ok)
}

// ===========================================================================
// Reparto del espacio (paneles ocultables con 1-5)
// ===========================================================================

/// Rectángulos de cada sección central (sin cabecera ni pie).
struct Secciones {
    medidores: Option<Rect>,
    grafica: Option<Rect>,
    conversaciones: Option<Rect>,
    inferiores: Option<Rect>,
}

/// Nº de filas de medidores visibles (etiquetas de temperatura cuentan doble).
fn filas_medidores(p: &Preferencias) -> (u16, u16) {
    let col1 = u16::from(p.med_cpu) + u16::from(p.med_ram) + u16::from(p.med_temps);
    let col2 = u16::from(p.med_gpu) + u16::from(p.med_temps) + u16::from(p.med_potencia);
    (col1, col2)
}

/// Reparte el área central según lo visible. A 80×24 se ocultan los inferiores;
/// a 160×48 todo luce con holgura.
fn dividir(area: Rect, n_slots: usize, p: &Preferencias, ocultos: &[bool; 5], con_inferiores: bool) -> Secciones {
    let w = area.width;
    let h = area.height;
    let vis_med = !ocultos[2] && filas_medidores(p).0 + filas_medidores(p).1 > 0;
    let vis_graf = !ocultos[0];
    let vis_conv = !ocultos[1];
    let vis_serv = !ocultos[3];
    let vis_cola = !ocultos[4];

    let (col1, col2) = filas_medidores(p);
    let filas = col1.max(col2);
    let medidores_alto = if vis_med { filas + 2 } else { 0 };

    let conversaciones_alto = if vis_conv { (n_slots as u16).saturating_add(3).min(h.saturating_div(2)) } else { 0 };

    // Paneles inferiores sólo en pantallas grandes.
    // «última respuesta» y «totales» siempre que quepan; con servicios o cola,
    // la fila es más alta.
    let vis_inf = w >= 120 && con_inferiores;
    let inferiores_alto = if !vis_inf {
        0
    } else if vis_serv || vis_cola {
        14
    } else {
        9
    };

    let usado = medidores_alto + conversaciones_alto + inferiores_alto;
    let grafica_alto = if vis_graf { h.saturating_sub(usado) } else { 0 };
    if vis_graf && grafica_alto < 5 {
        // Sin sitio para la gráfica: se queda sin mostrar.
        Secciones { medidores: None, grafica: None, conversaciones: None, inferiores: None }
    } else if vis_graf {
        let mut y = area.top();
        let medidores = vis_med.then(|| {
            let r = Rect::new(area.x, y, w, medidores_alto);
            y = y.saturating_add(medidores_alto);
            r
        });
        let grafica = Rect::new(area.x, y, w, grafica_alto);
        y = y.saturating_add(grafica_alto);
        let conversaciones = vis_conv.then(|| {
            let r = Rect::new(area.x, y, w, conversaciones_alto);
            y = y.saturating_add(conversaciones_alto);
            r
        });
        let inferiores = vis_inf.then(|| Rect::new(area.x, y, w, inferiores_alto));
        Secciones { medidores, grafica: Some(grafica), conversaciones, inferiores }
    } else {
        // La gráfica oculta: el espacio sobrante se lo lleva conversaciones.
        let sobrante = h.saturating_sub(usado);
        let conv_alto = conversaciones_alto.saturating_add(sobrante.min(h));
        let mut y = area.top();
        let medidores = vis_med.then(|| {
            let r = Rect::new(area.x, y, w, medidores_alto);
            y = y.saturating_add(medidores_alto);
            r
        });
        let conversaciones = vis_conv.then(|| {
            let r = Rect::new(area.x, y, w, conv_alto);
            y = y.saturating_add(conv_alto);
            r
        });
        let inferiores = vis_inf.then(|| Rect::new(area.x, y, w, inferiores_alto));
        Secciones { medidores, grafica: None, conversaciones, inferiores }
    }
}

// ===========================================================================
// Dibujo principal
// ===========================================================================

/// Dibuja un fotograma completo de iatop.
pub fn dibujar(
    frame: &mut Frame,
    servidores: &[Servidor],
    estados: &[Arc<Mutex<Estado<Instantanea>>>],
    ui: &mut EstadoUI,
) {
    let area = frame.area();
    let t = paleta();
    let p = prefs();
    {
        let buf = frame.buffer_mut();
        buf.set_style(area, Style::default().bg(t.fondo));

        // La pestaña activa nunca se sale del rango.
        if ui.activo >= servidores.len() {
            ui.activo = servidores.len().saturating_sub(1);
        }

        let cabecera = Rect::new(area.x, area.y, area.width, 1);
        let pie = Rect::new(area.x, area.bottom().saturating_sub(1), area.width, 1);
        let medio = Rect::new(area.x, cabecera.bottom(), area.width, pie.top().saturating_sub(cabecera.bottom()));

        dibujar_cabecera(buf, cabecera, servidores, estados, ui, &t, &p);
        dibujar_pie(buf, pie, ui, &t, &p);

        if ui.varios && servidores.len() > 1 {
            dibujar_vista_general(buf, medio, servidores, estados, ui, &t, &p);
        } else {
            dibujar_servidor(buf, medio, estados, ui, &t, &p);
        }
    }

    // Modales encima de la pantalla atenuada.
    match ui.vista {
        Vista::Principal => {}
        Vista::Menu => {
            let fade = (ui.menu_inicio.elapsed().as_secs_f64() / 0.3).clamp(0.05, 1.0);
            atenuar(frame.buffer_mut(), area, 1.0 - 0.65 * fade, t.fondo);
            menu::dibujar_menu(frame.buffer_mut(), area, ui.menu_sel, fade, &p, &t);
        }
        Vista::Opciones { pestana, sel } => {
            atenuar(frame.buffer_mut(), area, 0.4, t.fondo);
            let temas = crate::tema::listar_temas();
            let datos = DatosOpciones {
                pestana,
                sel,
                servidores,
                temas: &temas,
                confirmar_borrado: ui.confirmar_borrado.as_deref(),
                aviso: ui.aviso_servidores.as_deref(),
            };
            menu::dibujar_opciones(frame.buffer_mut(), area, &datos, &p, &t);
        }
        Vista::Ayuda => {
            atenuar(frame.buffer_mut(), area, 0.55, t.fondo);
            menu::dibujar_ayuda(frame.buffer_mut(), area, &p, &t);
        }
    }
}

/// Funde todos los colores del área hacia el fondo del tema (el atenuado de
/// los modales): en el tema oscuro oscurece, en el claro aclara.
fn atenuar(buf: &mut Buffer, area: Rect, factor: f64, fondo: Color) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let celda = &mut buf[(x, y)];
            let estilo = celda.style();
            let mut nuevo = Style::default().add_modifier(estilo.add_modifier);
            nuevo.fg = estilo.fg.map(|c| mezclar(fondo, c, factor));
            nuevo.bg = estilo.bg.map(|c| mezclar(fondo, c, factor));
            celda.set_style(nuevo);
        }
    }
}

/// Vista completa del servidor activo.
fn dibujar_servidor(
    buf: &mut Buffer,
    area: Rect,
    estados: &[Arc<Mutex<Estado<Instantanea>>>],
    ui: &mut EstadoUI,
    t: &Tema,
    p: &Preferencias,
) {
    let activo = ui.activo;
    let (ok, datos, _desde) = estado_de(estados, activo);
    let datos = datos.unwrap_or_default();

    actualizar_hist_tok(ui, &datos);

    let slots = slots_visibles(&datos, p);
    // Sin API de director no hay servicios ni cola; sin datos de la máquina
    // (servidor llama.cpp remoto), tampoco medidores: esos paneles se ocultan.
    let mut ocultos = ui.ocultos;
    if datos.estado.is_none() && datos.chat.is_some() {
        ocultos[2] = true;
    }
    if datos.estado.as_ref().is_some_and(|e| e.servicios.is_empty() && e.trabajos.is_empty() && e.modos.is_empty())
        || datos.estado.is_none()
    {
        ocultos[3] = true;
        ocultos[4] = true;
    }
    // Cola vacía y sin modos (no es una API de director): fuera.
    if datos.estado.as_ref().is_some_and(|e| e.trabajos.is_empty() && e.modos.is_empty()) {
        ocultos[4] = true;
    }
    // Motores que no publican velocidad (Ollama): el panel ¹ pinta el uso de
    // la máquina si es local, y si no se oculta.
    let chat = datos.chat.as_ref();
    let sin_velocidad = chat.is_some_and(|c| {
        !c.historia.is_empty() && c.historia.iter().all(|h| h.escritura.is_none() && h.lectura.is_none())
    });
    let uso = sin_velocidad && chat.is_some_and(|c| c.historia.iter().any(|h| h.cpu.is_some() || h.gpu.is_some()));
    if sin_velocidad && !uso {
        ocultos[0] = true;
    }
    let modelos: &[crate::datos::ModeloCargado] = chat.map_or(&[], |c| &c.modelos);
    // Sin última respuesta, totales, servicios ni cola, la fila de abajo sobra.
    let con_inferiores = !(chat.is_some_and(|c| c.ultima.is_none() && c.totales.is_none()) && ocultos[3] && ocultos[4]);
    // Ollama: el panel ² lista los modelos cargados (aunque no haya ninguno).
    let es_ollama = chat.and_then(|c| c.info.as_ref()).and_then(|i| i.motor.as_deref()) == Some("Ollama");
    let con_modelos = es_ollama || !modelos.is_empty();
    let filas = if con_modelos { modelos.len().max(1) } else { slots.len() };
    let sec = dividir(area, filas, p, &ocultos, con_inferiores);

    if let Some(rect) = sec.medidores {
        dibujar_medidores(buf, rect, &datos, ok, t, p);
    }
    if let Some(rect) = sec.grafica {
        dibujar_panel_grafica(buf, rect, &datos, ui, t, p, uso);
    }
    if let Some(rect) = sec.conversaciones {
        if !con_modelos {
            dibujar_conversaciones(buf, rect, &datos, ui, slots, t, p);
        } else {
            dibujar_modelos(buf, rect, modelos, t, p);
        }
    }
    if let Some(rect) = sec.inferiores {
        dibujar_inferiores(buf, rect, &datos, ok, &ocultos, t, p);
    }
}

// ===========================================================================
// Helpers de texto de bajo nivel
// ===========================================================================

/// Escribe `texto` con `fg` sobre `fondo` en la fila `y`, desde la columna `x`,
/// truncando en `ancho` columnas. Devuelve la columna tras escribir.
#[allow(clippy::too_many_arguments)]
fn escribir(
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

/// Escribe `texto` alineado a la derecha dentro de un campo de `ancho` columnas
/// que empieza en `x`. Devuelve la columna tras el campo (`x + ancho`).
#[allow(clippy::too_many_arguments)]
fn escribir_derecha(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    ancho: u16,
    texto: &str,
    fg: Color,
    fondo: Color,
    negrita: bool,
) -> u16 {
    let visible = texto.chars().count() as u16;
    let x0 = if visible >= ancho { x } else { x.saturating_add(ancho - visible) };
    escribir(buf, x0, y, ancho, texto, fg, fondo, negrita);
    x.saturating_add(ancho)
}

/// Rellena un área con el fondo dado (borrando el símbolo previo: los
/// modales se dibujan encima de la pantalla ya dibujada).
fn rellenar(buf: &mut Buffer, area: Rect, fondo: Color) {
    let estilo = Style::default().bg(fondo);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_symbol(" ").set_style(estilo);
        }
    }
}

/// Dibuja una «pastilla»: texto con fondo de color y aire a los lados.
/// Devuelve la columna tras la pastilla.
fn pastilla(buf: &mut Buffer, mut x: u16, y: u16, texto: &str, fg: Color, fondo: Color) -> u16 {
    x = escribir(buf, x, y, 1, " ", fondo, fondo, false);
    x = escribir(buf, x, y, texto.chars().count() as u16, texto, fg, fondo, true);
    escribir(buf, x, y, 1, " ", fondo, fondo, false)
}

/// Crea un `Block` con borde redondeado y título a la izquierda.
fn panel(titulo: &str, color_titulo: Color, t: &Tema) -> Block<'static> {
    panel_con_tecla("", titulo, color_titulo, t)
}

/// Panel con su tecla de ocultación en el borde (`¹velocidad`), pintada en el
/// acento para que se distinga del título.
fn panel_con_tecla(tecla: &str, titulo: &str, color_titulo: Color, t: &Tema) -> Block<'static> {
    let mut spans = Vec::new();
    if !tecla.is_empty() {
        spans.push(Span::styled(
            format!(" {tecla} "),
            Style::default().fg(t.acento).bg(t.fondo).add_modifier(Modifier::BOLD),
        ));
    }
    spans.push(Span::styled(
        format!(" {titulo} "),
        Style::default().fg(color_titulo).bg(t.fondo).add_modifier(Modifier::BOLD),
    ));
    Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Line::from(spans))
        .title_alignment(Alignment::Left)
        .border_style(Style::default().fg(t.borde).bg(t.fondo))
        .style(Style::default().bg(t.fondo))
}

// ===========================================================================
// 1. Cabecera con pestañas de servidores (cada pestaña con su texto)
// ===========================================================================

#[allow(clippy::too_many_arguments)]
fn dibujar_cabecera(
    buf: &mut Buffer,
    area: Rect,
    servidores: &[Servidor],
    estados: &[Arc<Mutex<Estado<Instantanea>>>],
    ui: &mut EstadoUI,
    t: &Tema,
    p: &Preferencias,
) {
    let y = area.top();
    let ancho = area.width;
    rellenar(buf, area, t.fondo_cabecera);

    // Hora a la derecha (ancho fijo).
    const ANCHO_HORA: u16 = 8;
    let x_hora = ancho.saturating_sub(ANCHO_HORA + 2);
    if p.reloj {
        escribir_derecha(buf, x_hora, y, ANCHO_HORA, &hora_actual(p), t.texto, t.fondo_cabecera, false);
    }
    let limite = x_hora.saturating_sub(1);

    let mut x = 1u16;
    x = escribir(buf, x, y, limite.saturating_sub(x), "◆ iatop", t.acento, t.fondo_cabecera, true);
    x = escribir(buf, x, y, 2, "  ", t.fondo_cabecera, t.fondo_cabecera, false);

    // Pestañas: una por servidor, con punto de conexión y modo en su color.
    for (i, servidor) in servidores.iter().enumerate() {
        if x >= limite {
            break;
        }
        let (ok, datos, _desde) = estado_de(estados, i);
        let activa = i == ui.activo;
        x = dibujar_pestaña(buf, x, y, limite, servidor, ok, datos.as_ref(), activa, t, p);
        if x < limite {
            x = escribir(buf, x, y, 1, " ", t.fondo_cabecera, t.fondo_cabecera, false);
        }
    }

    // Separador y datos del servidor activo (sólo los suyos: la cabecera no
    // mezcla datos de servidores distintos).
    let activo = ui.activo.min(servidores.len().saturating_sub(1));
    let (ok_activo, datos_activo, desde) = estado_de(estados, activo);
    if x < limite {
        x = escribir(buf, x, y, 2, " │ ", t.terciario, t.fondo_cabecera, false);
    }

    let mut hay_datos = false;
    if let Some(info) = datos_activo.as_ref().and_then(|d| d.chat.as_ref()).and_then(|c| c.info.as_ref()) {
        hay_datos = true;
        if let Some(motor) = info.motor.as_deref() {
            let build = info.build.as_deref().unwrap_or("");
            let texto = if build.is_empty() { motor.to_string() } else { format!("{motor} {build}") };
            x = escribir(buf, x, y, limite.saturating_sub(x), &texto, t.atenuado, t.fondo_cabecera, false);
            x = escribir(buf, x, y, 2, "  ", t.fondo_cabecera, t.fondo_cabecera, false);
        }
        if let Some(modelo) = info.nombres.first() {
            let espacio = limite.saturating_sub(x).saturating_sub(6);
            let modelo_corto = truncar(modelo, espacio as usize);
            x = escribir(buf, x, y, limite.saturating_sub(x), &modelo_corto, t.atenuado, t.fondo_cabecera, false);
            x = escribir(buf, x, y, 2, "  ", t.fondo_cabecera, t.fondo_cabecera, false);
        }
        if let Some(ctx) = info.contexto {
            let texto_ctx = crate::tema::abreviar_tokens(ctx).replace(' ', "");
            let _ = escribir(buf, x, y, limite.saturating_sub(x), &texto_ctx, t.terciario, t.fondo_cabecera, false);
        }
    }

    // Sin conexión: aviso con su propio texto (no se mezcla con el activo).
    if !ok_activo && datos_activo.as_ref().and_then(|d| d.chat.as_ref()).is_none() {
        let _ = escribir(
            buf,
            x,
            y,
            limite.saturating_sub(x),
            &format!(
                "{} {}",
                menu::tr_ref(p, "sin conexión · reintentando desde", "offline · retrying since"),
                hora_hhmm(desde)
            ),
            t.rojo,
            t.fondo_cabecera,
            false,
        );
    }

    // Cambio de modo en curso (parpadeo suave).
    let cambio = datos_activo.as_ref().and_then(|d| d.estado.as_ref()).and_then(|e| e.cambio.as_ref());
    if cambio.is_some_and(|c| c.en_curso)
        && let Some(paso) = cambio.and_then(|c| c.pasos.last())
    {
        let texto = paso.texto().unwrap_or(menu::tr_ref(p, "cambiando…", "changing…"));
        let fase = ui.inicio.elapsed().as_secs_f64() * 2.5;
        let brillo = 0.55 + 0.45 * (fase.sin() * 0.5 + 0.5);
        let color = atenuar_color(t.modo_fabrica, brillo);
        let _ = escribir(buf, x, y, limite.saturating_sub(x), &format!("⚙ {texto}"), color, t.fondo_cabecera, false);
    }
    let _ = hay_datos;
}

/// Dibuja una pestaña de servidor: `● nombre modo`. Devuelve la columna tras la
/// pestaña. La activa se resalta con fondo.
#[allow(clippy::too_many_arguments)]
fn dibujar_pestaña(
    buf: &mut Buffer,
    mut x: u16,
    y: u16,
    limite: u16,
    servidor: &Servidor,
    ok: bool,
    datos: Option<&Instantanea>,
    activa: bool,
    t: &Tema,
    p: &Preferencias,
) -> u16 {
    let fondo = if activa { t.pista } else { t.fondo_cabecera };
    let nombre_fg = if activa { t.texto } else { t.atenuado };

    // Punto de conexión.
    let (punto, punto_fg) = if ok { ("●", t.estado_escribiendo) } else { ("●", t.rojo) };
    x = escribir(buf, x, y, 1, punto, punto_fg, fondo, false);
    x = escribir(buf, x, y, 1, " ", fondo, fondo, false);

    // Nombre del servidor.
    let espacio = limite.saturating_sub(x);
    let nombre = truncar(&servidor.nombre, espacio as usize);
    x = escribir(buf, x, y, espacio, &nombre, nombre_fg, fondo, activa);

    // Modo en su color (sólo si hay datos de estado).
    if let Some((nombre_modo, color_modo)) = info_modo(datos) {
        if x < limite {
            x = escribir(buf, x, y, 1, " ", fondo, fondo, false);
            let espacio = limite.saturating_sub(x);
            let modo = truncar(&nombre_modo, espacio as usize);
            x = escribir(buf, x, y, espacio, &modo, color_modo, fondo, false);
        }
    } else if !ok {
        // Servidor sin conexión: aviso discreto (su propio texto).
        if x < limite {
            x = escribir(buf, x, y, 1, " ", fondo, fondo, false);
            let espacio = limite.saturating_sub(x);
            let aviso = truncar(menu::tr_ref(p, "sin conexión", "offline"), espacio as usize);
            x = escribir(buf, x, y, espacio, &aviso, t.rojo, fondo, false);
        }
    }
    x
}

/// Devuelve `(nombre, color)` del modo actual de un servidor, si se conoce.
fn info_modo(datos: Option<&Instantanea>) -> Option<(String, Color)> {
    let estado = datos?.estado.as_ref()?;
    let modo = estado.modo.as_ref()?.modo.as_deref()?;
    let t = paleta();
    let color = match modo {
        "programacion" => t.modo_programacion,
        "fabrica" => t.modo_fabrica,
        "omni" => t.modo_omni,
        _ => t.modo_desconocido,
    };
    let nombre = estado.modos.get(modo).and_then(|m| m.nombre.as_deref()).unwrap_or(modo).to_string();
    Some((nombre, color))
}

/// Desfase UTC local en segundos, calculado una vez al arrancar con `date +%z`.
fn desfase_local_seg() -> i64 {
    static DESFASE: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *DESFASE.get_or_init(|| {
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .as_deref()
            .and_then(parsear_desfase)
            .unwrap_or(0)
    })
}

/// Interpreta la salida de `date +%z` («+0100», «-0500», «+01») en segundos.
fn parsear_desfase(texto: &str) -> Option<i64> {
    let t = texto.trim();
    let bytes = t.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let signo = if bytes[0] == b'-' { -1 } else { 1 };
    let digitos = &t[1..];
    if digitos.len() < 2 {
        return None;
    }
    let horas: i64 = digitos[..2].parse().ok()?;
    let minutos: i64 = if digitos.len() >= 4 { digitos[2..4].parse().ok()? } else { 0 };
    Some(signo * (horas * 3600 + minutos * 60))
}

/// Segundos epoch actuales.
fn ahora_epoch() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Hora local `HH:MM` o `HH:MM:SS` según las preferencias.
fn hora_actual(p: &Preferencias) -> String {
    let local = ahora_epoch() + desfase_local_seg();
    let seg = local.rem_euclid(60);
    let min = (local / 60).rem_euclid(60);
    let hora = (local / 3600).rem_euclid(24);
    if p.reloj_segundos { format!("{hora:02}:{min:02}:{seg:02}") } else { format!("{hora:02}:{min:02}") }
}

/// Hora `HH:MM` en la que ocurrió un instante (para «reintentando desde»).
fn hora_hhmm(instant: Instant) -> String {
    let local = ahora_epoch() + desfase_local_seg() - instant.elapsed().as_secs() as i64;
    let min = (local / 60).rem_euclid(60);
    let hora = (local / 3600).rem_euclid(24);
    format!("{hora:02}:{min:02}")
}

// ===========================================================================
// 2. Medidores estilo htop (³máquina, ocultable)
// ===========================================================================

/// Ancho de la zona de etiqueta de cada medidor (columnas).
const ANCHO_ETIQUETA: u16 = 6;
/// Ancho de la zona de valor estándar (alineado a la derecha).
const ANCHO_VALOR: u16 = 12;
/// Ancho de la zona de valor de RAM («106.5 / 124.4 GiB»).
const ANCHO_VALOR_RAM: u16 = 17;
/// Espacios entre las dos columnas de medidores.
const SEPARACION_COLUMNAS: u16 = 3;

/// Temperatura en la unidad preferida y su símbolo.
fn temp_unidad(grados: f64, p: &Preferencias) -> (f64, &'static str) {
    if p.unidad_temperatura == "f" { (grados * 9.0 / 5.0 + 32.0, "°F") } else { (grados, "°C") }
}

fn dibujar_medidores(buf: &mut Buffer, area: Rect, datos: &Instantanea, ok: bool, t: &Tema, p: &Preferencias) {
    let block = panel_con_tecla("³", menu::tr_ref(p, "máquina", "machine"), t.acento, t);
    let inner = block.inner(area);
    block.render(area, buf);
    if inner.is_empty() {
        return;
    }
    rellenar(buf, inner, t.fondo);

    let ultimo = datos.chat.as_ref().and_then(|c| c.historia.last());
    let cpu_opt = ultimo.and_then(|punto| punto.cpu);
    let gpu_opt = ultimo.and_then(|punto| punto.gpu);
    let cpu = cpu_opt.map_or(0.0, |v| v as f64);
    let gpu = gpu_opt.map_or(0.0, |v| v as f64);

    let mem = datos.estado.as_ref().and_then(|e| e.memoria.as_ref());
    let mem_total = mem.and_then(|m| m.total_gib);
    let mem_libre = mem.and_then(|m| m.disponible_gib);
    let ram_chat = mem.map_or(0.0, |m| {
        m.gpu
            .iter()
            .filter(|pro| {
                pro.unidad.as_deref().is_some_and(|u| u.contains("chat") || u.contains("halogen"))
                    || pro.nombre.as_deref().is_some_and(|n| n.contains("Chat"))
            })
            .filter_map(|pro| pro.gib)
            .sum()
    });

    let temp = datos.estado.as_ref().and_then(|e| e.temperatura.as_ref());
    let temp_cpu_opt = temp.and_then(|x| x.cpu);
    let temp_gpu_opt = temp.and_then(|x| x.gpu);
    let temp_cpu = temp_cpu_opt.unwrap_or(0.0);
    let temp_gpu = temp_gpu_opt.unwrap_or(0.0);
    let vatios = temp.and_then(|x| x.vatios);

    // Columna 1: CPU, RAM, Temp CPU.  Columna 2: GPU, Temp GPU, Potencia.
    let (col1, col2) = filas_medidores(p);
    let filas = col1.max(col2);
    let col_ancho = inner.width.saturating_sub(SEPARACION_COLUMNAS) / 2;
    let col2_ancho = inner.width.saturating_sub(SEPARACION_COLUMNAS).saturating_sub(col_ancho);
    let x_col2 = inner.left() + col_ancho + SEPARACION_COLUMNAS;
    let area_izq = Rect::new(inner.left(), inner.top(), col_ancho, filas);
    let area_der = Rect::new(x_col2, inner.top(), col2_ancho, filas);

    let mut y1 = area_izq.top();
    let mut y2 = area_der.top();
    let fila = |y: u16, area: Rect| Rect::new(area.x, y, area.width, 1);
    if p.med_cpu {
        medidor_porcentaje(buf, fila(y1, area_izq), "CPU", cpu, "%", ok && cpu_opt.is_some(), t);
        y1 = y1.saturating_add(1);
    }
    if p.med_ram {
        medidor_ram(buf, fila(y1, area_izq), mem_total, mem_libre, ram_chat, ok, t, p);
        y1 = y1.saturating_add(1);
    }
    if p.med_temps {
        let (v, u) = temp_unidad(temp_cpu, p);
        medidor_temperatura(buf, fila(y1, area_izq), "Temp", v, u, ok && temp_cpu_opt.is_some(), t);
        y1 = y1.saturating_add(1);
    }
    if p.med_gpu {
        medidor_porcentaje(buf, fila(y2, area_der), "GPU", gpu, "%", ok && gpu_opt.is_some(), t);
        y2 = y2.saturating_add(1);
    }
    if p.med_temps {
        let (v, u) = temp_unidad(temp_gpu, p);
        medidor_temperatura(buf, fila(y2, area_der), "Temp", v, u, ok && temp_gpu_opt.is_some(), t);
        y2 = y2.saturating_add(1);
    }
    if p.med_potencia {
        match vatios {
            Some(v) => medidor_potencia(buf, fila(y2, area_der), v, ok, t),
            None => medidor_texto(buf, fila(y2, area_der), "W", "—", t),
        }
    }
    let _ = (y1, y2);
}

/// Dibuja una fila de medidor: `[etiqueta 6][barra][valor 12 dcha.]`.
fn medidor_porcentaje(buf: &mut Buffer, area: Rect, etiqueta: &str, valor: f64, unidad: &str, ok: bool, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let y = area.top();
    let x = area.left() + ANCHO_ETIQUETA;
    escribir(buf, area.left(), y, ANCHO_ETIQUETA, etiqueta, t.atenuado, t.fondo, false);
    let fraccion = if ok { (valor / 100.0).clamp(0.0, 1.0) } else { 0.0 };
    let valor_txt = if ok { format!("{:.0}", valor.round()) } else { "—".into() };
    barra_con_valor(buf, x, area, fraccion, None, &valor_txt, unidad, ANCHO_VALOR, t);
}

/// Medidor de temperatura: degradado por valor + «N °C» a la derecha.
fn medidor_temperatura(buf: &mut Buffer, area: Rect, etiqueta: &str, grados: f64, unidad: &str, ok: bool, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let y = area.top();
    let x = area.left() + ANCHO_ETIQUETA;
    escribir(buf, area.left(), y, ANCHO_ETIQUETA, etiqueta, t.atenuado, t.fondo, false);
    let fraccion = if ok { (grados / 100.0).clamp(0.0, 1.0) } else { 0.0 };
    let valor_txt = if ok { format!("{:.0}", grados.round()) } else { "—".into() };
    barra_con_valor(buf, x, area, fraccion, None, &valor_txt, unidad, ANCHO_VALOR, t);
}

/// Medidor de potencia: degradado por valor (0–120 W) + «N W» a la derecha.
fn medidor_potencia(buf: &mut Buffer, area: Rect, vatios: f64, ok: bool, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let y = area.top();
    let x = area.left() + ANCHO_ETIQUETA;
    escribir(buf, area.left(), y, ANCHO_ETIQUETA, "W", t.atenuado, t.fondo, false);
    let fraccion = if ok { (vatios / 120.0).clamp(0.0, 1.0) } else { 0.0 };
    let valor_txt = if ok { format!("{:.0}", vatios.round()) } else { "—".into() };
    barra_con_valor(buf, x, area, fraccion, None, &valor_txt, "W", ANCHO_VALOR, t);
}

/// Medidor de RAM con dos tramos (chat / sistema) + «usada / total GiB».
#[allow(clippy::too_many_arguments)]
fn medidor_ram(
    buf: &mut Buffer,
    area: Rect,
    total: Option<f64>,
    libre: Option<f64>,
    ram_chat: f64,
    ok: bool,
    t: &Tema,
    p: &Preferencias,
) {
    if area.is_empty() {
        return;
    }
    let y = area.top();
    let x = area.left() + ANCHO_ETIQUETA;
    escribir(buf, area.left(), y, ANCHO_ETIQUETA, "RAM", t.atenuado, t.fondo, false);
    match (total, libre) {
        (Some(total), Some(libre)) if ok => {
            let usada = (total - libre).max(0.0);
            let fraccion = if total > 0.0 { usada / total } else { 0.0 };
            let fraccion_chat = if total > 0.0 { (ram_chat.min(usada) / total).clamp(0.0, fraccion) } else { 0.0 };
            let otros = (fraccion - fraccion_chat).max(0.0);
            let valor_txt = format!("{} / {}", crate::tema::gib(usada), crate::tema::gib(total));
            barra_con_valor(
                buf,
                x,
                area,
                fraccion,
                Some(&[(fraccion_chat, t.ram_chat), (otros, t.ram_sistema)]),
                &valor_txt,
                "GiB",
                ANCHO_VALOR_RAM,
                t,
            );
        }
        _ => medidor_texto(buf, area, "RAM", menu::tr_ref(p, "sin datos", "no data"), t),
    }
}

/// Medidor «sin datos»: etiqueta + guion (valor a la derecha, atenuado).
fn medidor_texto(buf: &mut Buffer, area: Rect, etiqueta: &str, valor: &str, t: &Tema) {
    if area.is_empty() {
        return;
    }
    let y = area.top();
    escribir(buf, area.left(), y, ANCHO_ETIQUETA, etiqueta, t.atenuado, t.fondo, false);
    let x = area.left() + ANCHO_ETIQUETA;
    escribir_derecha(buf, x, y, area.right().saturating_sub(x), valor, t.terciario, t.fondo, false);
}

/// Dibuja la barra entre la etiqueta y la zona de valor, y escribe
/// «valor unidad» alineado a la derecha.
#[allow(clippy::too_many_arguments)]
fn barra_con_valor(
    buf: &mut Buffer,
    x0: u16,
    area: Rect,
    fraccion: f64,
    segmentos: Option<&[(f64, Color)]>,
    valor: &str,
    unidad: &str,
    ancho_valor: u16,
    t: &Tema,
) {
    let y = area.top();
    let x_zona = area.right().saturating_sub(ancho_valor);
    let ancho_barra = x_zona.saturating_sub(x0).saturating_sub(1);
    let barra = Rect::new(x0, y, ancho_barra, 1);
    match segmentos {
        Some(segs) => dibujar_barra(buf, barra, segs, t.pista, t.fondo, 0),
        None => dibujar_barra_degradada(buf, barra, fraccion, t.pista, t.fondo),
    }
    let n = valor.chars().count() as u16;
    let u = unidad.chars().count() as u16;
    let total = n.saturating_add(if u > 0 { 1 } else { 0 }).saturating_add(u);
    let x_num = if total >= ancho_valor { x_zona } else { x_zona + (ancho_valor - total) };
    let mut cursor = escribir(buf, x_num, y, n, valor, t.texto, t.fondo, false);
    if u > 0 {
        cursor = escribir(buf, cursor, y, 1, " ", t.atenuado, t.fondo, false);
        escribir(buf, cursor, y, u, unidad, t.atenuado, t.fondo, false);
    }
}

// ===========================================================================
// 3. Gráfica de velocidad en vivo (¹velocidad)
// ===========================================================================

/// Puntos y estadísticas preparados para la gráfica.
struct DatosGrafica {
    escritura: Vec<(f64, f64)>,
    lectura: Vec<(f64, f64)>,
    max_escritura: f64,
    max_lectura: f64,
    actual_escritura: f64,
    pico_escritura: f64,
    media_escritura: f64,
    actual_lectura: f64,
    pico_lectura: f64,
    media_lectura: f64,
}

/// Panel ¹. Con `uso` (motores que no publican velocidad, como Ollama) pinta
/// el uso de CPU y GPU de la máquina en lugar de los tokens/s.
fn dibujar_panel_grafica(
    buf: &mut Buffer,
    area: Rect,
    datos: &Instantanea,
    ui: &EstadoUI,
    t: &Tema,
    p: &Preferencias,
    uso: bool,
) {
    let titulo = if uso {
        menu::tr_ref(p, "uso de la máquina", "machine usage")
    } else {
        menu::tr_ref(p, "velocidad", "speed")
    };
    let block = panel_con_tecla("¹", &format!("{titulo} · {}", ui.ventana.etiqueta(p)), t.escritura, t);
    let inner = block.inner(area);
    block.render(area, buf);
    if inner.is_empty() {
        return;
    }
    rellenar(buf, inner, t.fondo);

    let datos_g = if uso { preparar_datos_uso(datos, ui.ventana) } else { preparar_datos_grafica(datos, ui.ventana) };
    // En modo uso, la segunda gráfica (GPU) solo si hay lecturas de GPU.
    let hay_gpu = datos.chat.as_ref().is_some_and(|c| c.historia.iter().any(|h| h.gpu.is_some()));
    let mostrar_lectura = if uso { hay_gpu } else { p.mostrar_lectura };
    let simbolo = Simbolo::desde_nombre(&p.simbolo_grafica);
    let relleno = |c: Color| if p.relleno_grafica { Some(c) } else { None };

    // Columna de estadísticas a la derecha: ancho suficiente para un número
    // grande de 5 glifos (p. ej. «147.9») más su unidad.
    let ancho_stats = 30u16.min(inner.width.saturating_div(3));
    let [area_graficas, area_stats] =
        Layout::horizontal([Constraint::Min(10), Constraint::Length(ancho_stats)]).areas(inner);

    // Dos gráficas iguales con una fila de aire entre ellas.
    let alto_g = area_graficas.height.saturating_sub(1) / 2;
    let fila_escritura = Rect::new(area_graficas.x, area_graficas.y, area_graficas.width, alto_g);
    let fila_lectura =
        Rect::new(area_graficas.x, area_graficas.bottom().saturating_sub(alto_g), area_graficas.width, alto_g);

    // Tope: fija o automática (máximo + 10 %). En reposo hay un suelo de
    // escala (0–50 tok/s escritura, 0–1,000 lectura) para que el eje no se
    // comprima a rangos absurdos cuando no hay actividad.
    let (tope_esc, tope_lec) = if uso {
        (100.0, 100.0)
    } else if p.escala == "fija" {
        let v = (p.escala_valor as f64).max(10.0);
        (v, v)
    } else {
        ((datos_g.max_escritura * 1.1).max(50.0), (datos_g.max_lectura * 1.1).max(1000.0))
    };
    let ancho_escala = ancho_de_escala(tope_esc.max(tope_lec));

    let area_esc = if mostrar_lectura { fila_escritura } else { fila_escritura.merge(fila_lectura) };
    dibujar_grafica_uno(
        buf,
        area_esc,
        &datos_g.escritura,
        tope_esc,
        ui.ventana,
        t.escritura,
        relleno(t.relleno_escritura),
        GRAD_ESCRITURA,
        ancho_escala,
        simbolo,
        t,
        Some(t.pista),
    );
    if mostrar_lectura {
        dibujar_grafica_uno(
            buf,
            fila_lectura,
            &datos_g.lectura,
            tope_lec,
            ui.ventana,
            t.lectura,
            relleno(t.relleno_lectura),
            GRAD_LECTURA,
            ancho_escala,
            simbolo,
            t,
            Some(t.pista),
        );
    }

    let etiquetas = if uso {
        ("CPU", "GPU", "%")
    } else {
        (menu::tr_ref(p, "ESCRITURA", "WRITE"), menu::tr_ref(p, "LECTURA", "READ"), "tok/s")
    };
    dibujar_stats(buf, area_stats, &datos_g, mostrar_lectura, t, p, ui.demo_valor, etiquetas);
}

/// Une dos áreas (para la gráfica única cuando se oculta la lectura).
trait MergeArea {
    fn merge(self, otra: Rect) -> Rect;
}
impl MergeArea for Rect {
    fn merge(self, otra: Rect) -> Rect {
        let x0 = self.x.min(otra.x);
        let y0 = self.y.min(otra.y);
        let x1 = (self.right()).max(otra.right());
        let y1 = (self.bottom()).max(otra.bottom());
        Rect::new(x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
    }
}

/// Ancho de la escala (en columnas) para un tope dado, según su marca corta.
fn ancho_de_escala(tope: f64) -> u16 {
    // Canal fijo para las marcas del eje: 6 columnas alineadas a la derecha;
    // el relleno nunca lo invade, así las marcas no se solapan con la curva.
    let marca = crate::tema::escala_corta(tope);
    (marca.chars().count() as u16).max(6)
}

/// Dibuja una gráfica: escala a la izquierda (atenuada) + curva.
#[allow(clippy::too_many_arguments)]
fn dibujar_grafica_uno(
    buf: &mut Buffer,
    area: Rect,
    puntos: &[(f64, f64)],
    tope: f64,
    ventana: Ventana,
    color: Color,
    relleno: Option<Color>,
    degradado: (Color, Color),
    ancho_escala: u16,
    simbolo: Simbolo,
    t: &Tema,
    linea_mitad: Option<Color>,
) {
    if area.is_empty() {
        return;
    }
    // 1 columna de aire entre el canal del eje y los datos.
    let area_curva =
        Rect::new(area.left() + ancho_escala + 1, area.top(), area.width.saturating_sub(ancho_escala + 1), area.height);
    if area.height >= 3 {
        let y_top = area.top();
        let y_mid = area.top() + area.height / 2;
        let y_bot = area.bottom().saturating_sub(1);
        // Tres marcas (máximo, mitad, 0) en formato corto, para que el eje
        // quepa en pocas columnas.
        escribir_derecha(
            buf,
            area.left(),
            y_top,
            ancho_escala,
            &crate::tema::escala_corta(tope),
            t.terciario,
            t.fondo,
            false,
        );
        escribir_derecha(
            buf,
            area.left(),
            y_mid,
            ancho_escala,
            &crate::tema::escala_corta(tope / 2.0),
            t.terciario,
            t.fondo,
            false,
        );
        escribir_derecha(buf, area.left(), y_bot, ancho_escala, "0", t.terciario, t.fondo, false);
    }
    dibujar_grafica(
        buf,
        area_curva,
        puntos.iter().copied(),
        tope,
        ventana.segundos(),
        color,
        relleno,
        degradado,
        simbolo,
        t.fondo,
        linea_mitad,
    );
}

#[allow(clippy::too_many_arguments)]
fn dibujar_stats(
    buf: &mut Buffer,
    area: Rect,
    d: &DatosGrafica,
    dos: bool,
    t: &Tema,
    p: &Preferencias,
    demo: Option<f64>,
    etiquetas: (&str, &str, &str),
) {
    if area.is_empty() {
        return;
    }
    let [fila_esc, fila_lec] = Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(area);
    let ancho = fila_esc.width.saturating_sub(2);
    let hay_media = fila_esc.height >= 6;

    bloque_digital(
        buf,
        fila_esc.left() + 1,
        fila_esc.top(),
        ancho,
        etiquetas.0,
        t.escritura,
        demo.unwrap_or(d.actual_escritura),
        d.pico_escritura,
        d.media_escritura,
        hay_media,
        etiquetas.2,
        p,
        t,
    );
    if dos {
        bloque_digital(
            buf,
            fila_lec.left() + 1,
            fila_lec.top(),
            ancho,
            etiquetas.1,
            t.lectura,
            demo.unwrap_or(d.actual_lectura),
            d.pico_lectura,
            d.media_lectura,
            hay_media,
            etiquetas.2,
            p,
            t,
        );
    }
}

/// Bloque de estadísticas: nombre (cabecera), número grande o pequeño, y pico /
/// media atenuados si cabe.
#[allow(clippy::too_many_arguments)]
fn bloque_digital(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    ancho: u16,
    etiqueta: &str,
    color: Color,
    actual: f64,
    pico: f64,
    media: f64,
    hay_media: bool,
    unidad: &str,
    p: &Preferencias,
    t: &Tema,
) {
    escribir(buf, x, y, ancho, etiqueta, color, t.fondo, true);

    // En reposo (valor 0) el número se dibuja atenuado; el color pleno se
    // reserva para la actividad real, de modo que destaque cuando importa.
    let color = if actual > 0.0 { color } else { mezclar(t.terciario, t.atenuado, 0.4) };

    if p.numeros_grandes {
        let texto = crate::tema::tok_s(actual);
        let fin = bloques::numero_grande(buf, x, y.saturating_add(1), &texto, color, t.fondo, ancho.saturating_sub(7));
        // La unidad va pequeña y atenuada, alineada con la fila de abajo.
        let x_unidad = fin.saturating_add(1);
        escribir(
            buf,
            x_unidad,
            y.saturating_add(3),
            ancho.saturating_sub(x_unidad - x),
            unidad,
            t.atenuado,
            t.fondo,
            false,
        );
    } else {
        let texto = format!("{} {unidad}", crate::tema::tok_s(actual));
        escribir(buf, x, y.saturating_add(1), ancho, &texto, color, t.fondo, false);
    }

    if hay_media {
        let y0 = if p.numeros_grandes { y.saturating_add(4) } else { y.saturating_add(2) };
        let mut y2 = y0;
        y2 = linea_atenuada(
            buf,
            x,
            y2,
            ancho,
            menu::tr_ref(p, "pico", "peak"),
            &format!("{} {unidad}", crate::tema::tok_s(pico)),
            t,
        );
        linea_atenuada(
            buf,
            x,
            y2,
            ancho,
            menu::tr_ref(p, "media", "avg"),
            &format!("{} {unidad}", crate::tema::tok_s(media)),
            t,
        );
    }
}

/// Línea `etiqueta  valor` en color atenuado. Devuelve la siguiente fila.
fn linea_atenuada(buf: &mut Buffer, x: u16, y: u16, ancho: u16, etiqueta: &str, valor: &str, t: &Tema) -> u16 {
    let mut cursor = escribir(buf, x, y, 6, etiqueta, t.atenuado, t.fondo, false);
    cursor = escribir(buf, cursor, y, 1, " ", t.atenuado, t.fondo, false);
    escribir(buf, cursor, y, ancho.saturating_sub(cursor - x), valor, t.atenuado, t.fondo, false);
    y.saturating_add(1)
}

/// Datos del panel ¹ en modo uso: CPU como «escritura» y GPU como «lectura».
fn preparar_datos_uso(datos: &Instantanea, ventana: Ventana) -> DatosGrafica {
    let mut copia = datos.clone();
    if let Some(c) = copia.chat.as_mut() {
        for h in &mut c.historia {
            h.escritura = h.cpu.map(f64::from);
            h.lectura = h.gpu.map(f64::from);
        }
    }
    preparar_datos_grafica(&copia, ventana)
}

fn preparar_datos_grafica(datos: &Instantanea, ventana: Ventana) -> DatosGrafica {
    let historia: &[PuntoHistoria] = match datos.chat.as_ref() {
        Some(c) => &c.historia,
        None => &[],
    };

    let mut g = DatosGrafica {
        escritura: Vec::new(),
        lectura: Vec::new(),
        max_escritura: 0.0,
        max_lectura: 0.0,
        actual_escritura: 0.0,
        pico_escritura: 0.0,
        media_escritura: 0.0,
        actual_lectura: 0.0,
        pico_lectura: 0.0,
        media_lectura: 0.0,
    };

    if historia.is_empty() {
        return g;
    }

    let seg = ventana.segundos();
    let fin = historia.last().and_then(|punto| punto.t).unwrap_or(0.0);
    let inicio = fin - seg;

    let mut suma_esc = 0.0;
    let mut suma_lec = 0.0;
    let mut n = 0;
    for punto in historia.iter().filter(|punto| punto.t.unwrap_or(0.0) >= inicio) {
        let x = (punto.t.unwrap_or(0.0) - inicio).max(0.0).min(seg);
        let tok_esc = punto.escritura.unwrap_or(0.0).max(0.0);
        let tok_lec = punto.lectura.unwrap_or(0.0).max(0.0);
        g.escritura.push((x, tok_esc));
        g.lectura.push((x, tok_lec));
        g.max_escritura = g.max_escritura.max(tok_esc);
        g.max_lectura = g.max_lectura.max(tok_lec);
        suma_esc += tok_esc;
        suma_lec += tok_lec;
        n += 1;
    }

    if let Some(ultima) = g.escritura.last() {
        g.actual_escritura = ultima.1;
    }
    if let Some(ultima) = g.lectura.last() {
        g.actual_lectura = ultima.1;
    }
    g.pico_escritura = g.max_escritura;
    g.pico_lectura = g.max_lectura;
    if n > 0 {
        g.media_escritura = suma_esc / n as f64;
        g.media_lectura = suma_lec / n as f64;
    }
    g
}

// ===========================================================================
// 4. Conversaciones (²conversaciones) con minigráfica por fila
// ===========================================================================

/// Slots que se muestran: filtrados (libres) y ordenados según preferencias.
/// Devuelve `(slot, índice original)` para las minigráficas.
fn slots_visibles(datos: &Instantanea, p: &Preferencias) -> Vec<(Slot, usize)> {
    let slots: Vec<(Slot, usize)> = datos
        .chat
        .as_ref()
        .map_or_else(Vec::new, |c| c.slots.iter().enumerate().map(|(i, s)| (s.clone(), i)).collect());
    let mut visibles: Vec<(Slot, usize)> = if p.mostrar_libres {
        slots
    } else {
        slots.into_iter().filter(|(s, _)| s.activa || s.prompt.unwrap_or(0) + s.generados.unwrap_or(0) > 0).collect()
    };
    match p.orden.as_str() {
        "actividad" => visibles.sort_by(|a, b| b.0.activa.cmp(&a.0.activa).then(a.1.cmp(&b.1))),
        "contexto" => visibles.sort_by(|a, b| {
            let usado_a = a.0.cache.unwrap_or(0) + a.0.procesados.unwrap_or(0) + a.0.generados.unwrap_or(0);
            let usado_b = b.0.cache.unwrap_or(0) + b.0.procesados.unwrap_or(0) + b.0.generados.unwrap_or(0);
            usado_b.cmp(&usado_a).then(a.1.cmp(&b.1))
        }),
        _ => visibles.sort_by_key(|(_, i)| *i),
    }
    visibles
}

/// Muestrea el tok/s de cada slot (delta de generados entre sondeos, uno cada
/// 0,5 s) y lo guarda en el anillo de 60 s de la minigráfica.
fn actualizar_hist_tok(ui: &mut EstadoUI, datos: &Instantanea) {
    if ui.pausa {
        return;
    }
    let slots: &[Slot] = datos.chat.as_ref().map_or(&[], |c| &c.slots);
    ui.hist_tok.resize(slots.len(), VecDeque::new());
    ui.prev_tok.resize(slots.len(), None);
    if datos.es_muestras {
        // Con las muestras el anillo se siembra una sola vez con datos
        // plausibles; no hay sondeo vivo que muestrear.
        if !ui.sembrado {
            ui.sembrado = true;
            semillar_hist_muestras(ui, datos);
        }
        return;
    }
    let ahora = ui.inicio.elapsed().as_secs_f64();
    for (i, slot) in slots.iter().enumerate() {
        // El adaptador ya da la velocidad (vLLM): se muestrea tal cual.
        if let Some(v) = slot.tok_s {
            let ultimo = ui.hist_tok[i].back().map_or(f64::NEG_INFINITY, |(t, _)| *t);
            if ahora - ultimo >= 0.5 {
                let h = &mut ui.hist_tok[i];
                h.push_back((ahora, v.clamp(0.0, 500.0)));
                while h.front().is_some_and(|(t, _)| ahora - t > 60.0) {
                    h.pop_front();
                }
            }
            continue;
        }
        let g_now = slot.generados.unwrap_or(0) as f64;
        match ui.prev_tok[i] {
            Some((g_prev, t_prev)) if ahora - t_prev >= 0.5 => {
                let dt = ahora - t_prev;
                let v = ((g_now - g_prev) / dt).clamp(0.0, 500.0);
                let h = &mut ui.hist_tok[i];
                h.push_back((ahora, v));
                while h.front().is_some_and(|(t, _)| ahora - t > 60.0) {
                    h.pop_front();
                }
                ui.prev_tok[i] = Some((g_now, ahora));
            }
            None => ui.prev_tok[i] = Some((g_now, ahora)),
            _ => {}
        }
    }
}

/// Siembra el anillo de 60 s de cada conversación con datos plausibles de las
/// muestras: la conversación del puente que coincida con
/// el slot (mismos tokens generados) aporta su tasa de decodificación durante
/// su intervalo activo; si no hay solapamiento, se escala la historia global de
/// escritura por la cuota de tokens del slot.
fn semillar_hist_muestras(ui: &mut EstadoUI, datos: &Instantanea) {
    let Some(chat) = datos.chat.as_ref() else { return };
    let Some(fin) = chat.historia.last().and_then(|p| p.t) else { return };
    let inicio = fin - 60.0;
    // Serie de escritura de la ventana, con x ∈ [0, 60].
    let serie: Vec<(f64, f64)> = chat
        .historia
        .iter()
        .filter(|p| p.t.unwrap_or(0.0) >= inicio)
        .map(|p| (p.t.unwrap_or(0.0) - inicio, p.escritura.unwrap_or(0.0).max(0.0)))
        .collect();
    let total_gen: u64 = chat.slots.iter().map(|s| s.generados.unwrap_or(0)).sum();
    for (i, slot) in chat.slots.iter().enumerate() {
        let mut ring: VecDeque<(f64, f64)> = VecDeque::new();
        if let Some(puente) = datos.puente.as_ref()
            && let Some(conv) =
                puente.conversaciones.iter().find(|c| c.generados.is_some() && c.generados == slot.generados)
        {
            let dur = conv.fin.unwrap_or(0.0) - conv.inicio.unwrap_or(0.0);
            let tasa = if dur > 0.5 { (conv.generados.unwrap_or(0) as f64 / dur).min(300.0) } else { 0.0 };
            if tasa >= 0.5 {
                let desfase = datos.desfase_muestras;
                let ci = conv.inicio.unwrap_or(0.0) + desfase;
                let cf = conv.fin.unwrap_or(0.0) + desfase;
                for &(t, _) in &serie {
                    let ts = t + inicio; // instante desplazado de la muestra
                    if ts >= ci && ts <= cf {
                        let v = tasa * (0.75 + 0.25 * (ts * 3.7 + i as f64 * 1.3).sin());
                        ring.push_back((t, v));
                    }
                }
            }
        }
        if ring.is_empty() && total_gen > 0 {
            let cuota = slot.generados.unwrap_or(0) as f64 / total_gen as f64;
            if cuota >= 0.005 {
                ring = serie.iter().map(|&(t, v)| (t, v * cuota)).collect();
            }
        }
        ui.hist_tok[i] = ring;
    }
}

#[allow(clippy::too_many_arguments)]
fn dibujar_conversaciones(
    buf: &mut Buffer,
    area: Rect,
    _datos: &Instantanea,
    ui: &mut EstadoUI,
    slots: Vec<(Slot, usize)>,
    t: &Tema,
    p: &Preferencias,
) {
    let block = panel_con_tecla("²", menu::tr_ref(p, "conversaciones", "chats"), t.lectura, t);
    let inner = block.inner(area);
    block.render(area, buf);
    if inner.is_empty() {
        return;
    }
    rellenar(buf, inner, t.fondo);

    if slots.is_empty() {
        escribir(
            buf,
            inner.left() + 1,
            inner.top(),
            inner.width,
            menu::tr_ref(p, "sin datos de conversaciones", "no chat data"),
            t.atenuado,
            t.fondo,
            false,
        );
        return;
    }

    // Cabecera y filas: columnas fijas, alineadas en todas las filas.
    let ancho_fila = inner.width.saturating_sub(1);
    let cols = columnas_conv(inner.left() + 1, ancho_fila, p);
    cabecera_conversaciones(buf, &cols, inner.top(), t, p);

    let visibles = inner.height.saturating_sub(1) as usize;
    if ui.seleccion >= visibles {
        ui.seleccion = visibles.saturating_sub(1);
    }
    let pulso = pulso_actor(ui);

    for (i, (slot, orig)) in slots.iter().enumerate().take(visibles) {
        let y = inner.top() + 1 + i as u16;
        let seleccionada = i == ui.seleccion;
        let fondo = if seleccionada { t.seleccion_fondo } else { t.fondo };
        if seleccionada {
            rellenar(buf, Rect::new(inner.left(), y, inner.width, 1), fondo);
        }
        let hist = ui.hist_tok.get(*orig).unwrap_or(&HIST_VACIA);
        dibujar_fila_slot(buf, &cols, y, slot, fondo, seleccionada, pulso, hist, t, p);
    }
}

/// Anillo vacío de las minigráficas (no asigna memoria).
static HIST_VACIA: VecDeque<(f64, f64)> = VecDeque::new();

/// Pulso de los puntos de las conversaciones activas: alterna brillante (●) /
/// apagado (○) cada 500 ms.
fn pulso_actor(ui: &EstadoUI) -> bool {
    (ui.inicio.elapsed().as_millis() / 500).is_multiple_of(2)
}

/// Columnas fijas de la fila de conversaciones: el punto
/// de estado con su aire, el nº, el estado, el tok/s, los escritos, la
/// minigráfica, la barra de contexto (todo el ancho sobrante) y los valores de
/// la derecha.
const COL_PUNTO: u16 = 2;
const COL_NUMERO: u16 = 3;
const COL_ESTADO: u16 = 13;
const COL_TOKS: u16 = 9;
const COL_ESCRITOS: u16 = 9;
const COL_SEP: u16 = 2;
const COL_MINI: u16 = 14;
const COL_CTX: u16 = 13;
const COL_PCT: u16 = 7;
/// Ancho mínimo de la barra de contexto.
const BARRA_MIN: u16 = 20;

/// Posición de cada columna de una fila de conversación, calculada una sola vez
/// para que la cabecera y todas las filas queden alineadas.
struct ColumnasConv {
    punto: u16,
    numero: u16,
    estado: u16,
    toks: u16,
    escritos: u16,
    /// `Some` sólo si la minigráfica cabe sin dejar la barra por debajo de su
    /// mínimo.
    mini: Option<u16>,
    barra: u16,
    barra_ancho: u16,
    ctx: u16,
    pct: u16,
}

fn columnas_conv(x0: u16, ancho: u16, p: &Preferencias) -> ColumnasConv {
    let pct = x0.saturating_add(ancho).saturating_sub(COL_PCT);
    let ctx = pct.saturating_sub(COL_CTX);
    let mut c = x0
        .saturating_add(COL_PUNTO)
        .saturating_add(COL_NUMERO)
        .saturating_add(COL_ESTADO)
        .saturating_add(COL_TOKS)
        .saturating_add(COL_ESCRITOS)
        .saturating_add(COL_SEP);
    let fijos_con_mini = c
        .saturating_add(COL_MINI)
        .saturating_add(COL_SEP)
        .saturating_add(COL_SEP)
        .saturating_add(COL_CTX)
        .saturating_add(COL_PCT)
        .saturating_add(BARRA_MIN);
    let mini = if p.mini_tok && ancho >= fijos_con_mini.saturating_sub(x0) {
        let m = c;
        c = c.saturating_add(COL_MINI).saturating_add(COL_SEP);
        Some(m)
    } else {
        None
    };
    let barra = c;
    let barra_ancho = ctx.saturating_sub(COL_SEP).saturating_sub(barra);
    ColumnasConv {
        punto: x0,
        numero: x0.saturating_add(COL_PUNTO),
        estado: x0.saturating_add(COL_PUNTO).saturating_add(COL_NUMERO),
        toks: x0.saturating_add(COL_PUNTO).saturating_add(COL_NUMERO).saturating_add(COL_ESTADO),
        escritos: x0
            .saturating_add(COL_PUNTO)
            .saturating_add(COL_NUMERO)
            .saturating_add(COL_ESTADO)
            .saturating_add(COL_TOKS),
        mini,
        barra,
        barra_ancho,
        ctx,
        pct,
    }
}

fn cabecera_conversaciones(buf: &mut Buffer, cols: &ColumnasConv, y: u16, t: &Tema, p: &Preferencias) {
    // Cada cabecera exactamente sobre su columna.
    escribir(buf, cols.numero, y, COL_NUMERO, menu::tr_ref(p, "nº ", "#  "), t.terciario, t.fondo, false);
    escribir(buf, cols.estado, y, COL_ESTADO, menu::tr_ref(p, "estado", "state"), t.terciario, t.fondo, false);
    escribir_derecha(buf, cols.toks, y, COL_TOKS, "tok/s", t.terciario, t.fondo, false);
    escribir_derecha(
        buf,
        cols.escritos,
        y,
        COL_ESCRITOS,
        menu::tr_ref(p, "escritos", "written"),
        t.terciario,
        t.fondo,
        false,
    );
    if let Some(m) = cols.mini {
        escribir_derecha(buf, m, y, COL_MINI, "60 s", t.terciario, t.fondo, false);
    }
    escribir(buf, cols.barra, y, cols.barra_ancho, menu::tr_ref(p, "contexto", "context"), t.terciario, t.fondo, false);
    escribir_derecha(
        buf,
        cols.ctx,
        y,
        COL_CTX,
        menu::tr_ref(p, "usado / ctx", "used / ctx"),
        t.terciario,
        t.fondo,
        false,
    );
    escribir_derecha(buf, cols.pct, y, COL_PCT, "%", t.terciario, t.fondo, false);
}

#[allow(clippy::too_many_arguments)]
fn dibujar_fila_slot(
    buf: &mut Buffer,
    cols: &ColumnasConv,
    y: u16,
    slot: &Slot,
    fondo: Color,
    seleccionada: bool,
    pulso: bool,
    hist: &VecDeque<(f64, f64)>,
    t: &Tema,
    p: &Preferencias,
) {
    // Punto de estado (late si la conversación está activa) + aire.
    let (simbolo, color_estado, texto_estado) = estado_slot(slot, pulso, t, p);
    escribir(buf, cols.punto, y, 1, simbolo, color_estado, fondo, false);
    escribir(buf, cols.punto.saturating_add(1), y, 1, " ", fondo, fondo, false);
    let numero = slot.id.map_or(1, |id| id + 1);
    escribir(buf, cols.numero, y, COL_NUMERO, &format!("{numero:<3}"), t.texto, fondo, seleccionada);
    escribir(buf, cols.estado, y, COL_ESTADO, &format!("{texto_estado:<13}"), color_estado, fondo, false);
    // tok/s en vivo: el número solo cuando la conversación escribe o lee; en
    // reposo o libre, guion atenuado.
    if slot.activa {
        match hist.back() {
            Some((_, v)) => {
                escribir_derecha(buf, cols.toks, y, COL_TOKS, &crate::tema::tok_s(*v), t.texto, fondo, false);
            }
            None => {
                escribir_derecha(buf, cols.toks, y, COL_TOKS, "—", t.terciario, fondo, false);
            }
        }
    } else {
        escribir_derecha(buf, cols.toks, y, COL_TOKS, "—", t.terciario, fondo, false);
    }
    // Sin detalle por conversación (vLLM): ni escritos ni contexto, guiones.
    let sin_detalle =
        slot.prompt.is_none() && slot.cache.is_none() && slot.procesados.is_none() && slot.generados.is_none();
    match slot.generados {
        Some(e) => {
            escribir_derecha(buf, cols.escritos, y, COL_ESCRITOS, &crate::tema::miles(e), t.texto, fondo, false);
        }
        None => {
            escribir_derecha(buf, cols.escritos, y, COL_ESCRITOS, "—", t.terciario, fondo, false);
        }
    }

    // Minigráfica de tok/s (últimos 60 s) en el mismo modo relleno del punto 1
    // (1 fila); celda en blanco si todas las muestras son < 0.5 tok/s o no hay
    // datos.
    if let Some(m) = cols.mini {
        if hist.iter().all(|(_, v)| *v < 0.5) {
            escribir(buf, m, y, COL_MINI, &" ".repeat(COL_MINI as usize), fondo, fondo, false);
        } else {
            // La minigráfica se escala a su propio pico (mínimo 1 tok/s).
            let tope = hist.iter().fold(0.0f64, |m, (_, y)| m.max(*y)).max(1.0);
            let simbolo = Simbolo::desde_nombre(&p.simbolo_grafica);
            dibujar_grafica(
                buf,
                Rect::new(m, y, COL_MINI, 1),
                hist.iter().copied(),
                tope,
                60.0,
                t.escritura,
                None,
                GRAD_ESCRITURA,
                simbolo,
                fondo,
                None,
            );
        }
    }

    // Barra de contexto: proporcional al usado sobre n_ctx, con tramos
    // caché/prompt/escrito de colores fijos, pista tenue y borde de fin «▕».
    // El mínimo visible es de 1 celda solo si hay al menos 0,1 % usado; por
    // debajo, 1 octavo.
    let n_ctx = slot.n_ctx.unwrap_or(0).max(1) as f64;
    let cache = slot.cache.unwrap_or(0) as f64;
    let procesados = slot.procesados.unwrap_or(0) as f64;
    let generados = slot.generados.unwrap_or(0) as f64;
    let usado = cache + procesados + generados;
    let pct = (usado / n_ctx) * 100.0;
    let mut segmentos = if p.barra_contexto == "simple" {
        vec![(usado / n_ctx, t.seg_prompt)]
    } else {
        vec![(cache / n_ctx, t.seg_cache), (procesados / n_ctx, t.seg_prompt), (generados / n_ctx, t.seg_escrito)]
    };
    let octavos = (cols.barra_ancho as f64) * 8.0;
    if usado > 0.0
        && segmentos.iter().all(|(f, _)| f * octavos < 1.0)
        && let Some((primero, _)) = segmentos.iter_mut().find(|(f, _)| *f > 0.0)
    {
        *primero = if pct >= 0.1 {
            1.0 / cols.barra_ancho.max(1) as f64 // mínimo visible de 1 celda
        } else {
            1.0 / octavos // mínimo visible de 1 octavo
        };
    }
    if cols.barra_ancho > 0 {
        let pista = mezclar(t.fondo, t.texto, 0.08);
        dibujar_barra(buf, Rect::new(cols.barra, y, cols.barra_ancho, 1), &segmentos, pista, fondo, 1);
    }

    let usado_txt = if sin_detalle { "—".to_string() } else { crate::tema::abreviar_tokens(usado as u64) };
    let usado_txt = format!("{usado_txt} / {}", crate::tema::abreviar_tokens(n_ctx as u64));
    escribir_derecha(buf, cols.ctx, y, COL_CTX, &usado_txt, t.atenuado, fondo, false);
    let pct_txt = if sin_detalle { "— %".to_string() } else { format!("{} %", crate::tema::tok_s(pct)) };
    escribir_derecha(buf, cols.pct, y, COL_PCT, &pct_txt, t.atenuado, fondo, false);
}

/// Devuelve `(símbolo, color, texto)` del estado de un slot.
fn estado_slot(slot: &Slot, pulso: bool, t: &Tema, p: &Preferencias) -> (&'static str, Color, &'static str) {
    if slot.activa {
        let simbolo = if pulso { "●" } else { "○" };
        (simbolo, t.estado_escribiendo, menu::tr_ref(p, "escribiendo", "writing"))
    } else if slot.prompt.unwrap_or(0) + slot.generados.unwrap_or(0) > 0 {
        ("○", t.estado_repozo, menu::tr_ref(p, "en reposo", "idle"))
    } else {
        ("○", t.estado_libre, menu::tr_ref(p, "libre", "free"))
    }
}

// ===========================================================================
// 5. Paneles inferiores (⁴servicios, ⁵cola)
// ===========================================================================

fn dibujar_inferiores(
    buf: &mut Buffer,
    area: Rect,
    datos: &Instantanea,
    ok: bool,
    ocultos: &[bool; 5],
    t: &Tema,
    p: &Preferencias,
) {
    let vis_serv = !ocultos[3];
    let vis_cola = !ocultos[4];
    match (vis_serv, vis_cola) {
        (true, true) => {
            let [col_1, col_2, col_3] = Layout::horizontal([
                Constraint::Percentage(34),
                Constraint::Percentage(33),
                Constraint::Percentage(33),
            ])
            .areas(area);
            dibujar_ultima_totales(buf, col_1, datos, t, p);
            dibujar_servicios(buf, col_2, datos, ok, t, p);
            dibujar_cola(buf, col_3, datos, t, p);
        }
        (true, false) => {
            let [col_1, col_2] =
                Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(area);
            dibujar_ultima_totales(buf, col_1, datos, t, p);
            dibujar_servicios(buf, col_2, datos, ok, t, p);
        }
        (false, true) => {
            let [col_1, col_2] =
                Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(area);
            dibujar_ultima_totales(buf, col_1, datos, t, p);
            dibujar_cola(buf, col_2, datos, t, p);
        }
        (false, false) => dibujar_ultima_totales(buf, area, datos, t, p),
    }
}

fn dibujar_ultima_totales(buf: &mut Buffer, area: Rect, datos: &Instantanea, t: &Tema, p: &Preferencias) {
    // Ancha y baja (sin servicios ni cola): una al lado de la otra.
    let [arriba, abajo] = if area.width >= 100 && area.height < 12 {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(area)
    } else {
        Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(area)
    };

    let block = panel(menu::tr_ref(p, "última respuesta", "last response"), t.escritura, t);
    let inner = block.inner(arriba);
    block.render(arriba, buf);
    rellenar(buf, inner, t.fondo);
    let mut y = inner.top();
    if let Some(u) = datos.chat.as_ref().and_then(|c| c.ultima.as_ref()) {
        campo(
            buf,
            inner.left(),
            &mut y,
            inner.width,
            menu::tr_ref(p, "escritura", "write"),
            &format!("{} tok/s", crate::tema::tok_s(u.decode_tok_s.unwrap_or(0.0))),
            t.escritura,
            t,
        );
        campo(
            buf,
            inner.left(),
            &mut y,
            inner.width,
            menu::tr_ref(p, "1er token", "first token"),
            &format!("{} ms", u.ttft_ms.unwrap_or(0)),
            t.texto,
            t,
        );
        campo(
            buf,
            inner.left(),
            &mut y,
            inner.width,
            menu::tr_ref(p, "lectura", "read"),
            &format!("{} tok/s", crate::tema::tok_s(u.prefill_tok_s.unwrap_or(0.0))),
            t.lectura,
            t,
        );
        campo(
            buf,
            inner.left(),
            &mut y,
            inner.width,
            menu::tr_ref(p, "leídos", "tokens read"),
            &crate::tema::miles(u.prompt_tokens.unwrap_or(0)),
            t.texto,
            t,
        );
        campo(
            buf,
            inner.left(),
            &mut y,
            inner.width,
            menu::tr_ref(p, "escritos", "tokens written"),
            &crate::tema::miles(u.completion_tokens.unwrap_or(0)),
            t.texto,
            t,
        );
        campo(
            buf,
            inner.left(),
            &mut y,
            inner.width,
            menu::tr_ref(p, "total", "total"),
            &format!("{} s", crate::tema::gib(u.total_s.unwrap_or(0.0))),
            t.texto,
            t,
        );
    } else {
        escribir(
            buf,
            inner.left() + 1,
            y,
            inner.width,
            menu::tr_ref(p, "sin datos", "no data"),
            t.atenuado,
            t.fondo,
            false,
        );
    }

    let block2 = panel(menu::tr_ref(p, "totales", "totals"), t.acento, t);
    let inner2 = block2.inner(abajo);
    block2.render(abajo, buf);
    rellenar(buf, inner2, t.fondo);
    let mut y2 = inner2.top();
    if let Some(tot) = datos.chat.as_ref().and_then(|c| c.totales.as_ref()) {
        campo_derecha(
            buf,
            inner2.left(),
            &mut y2,
            inner2.width,
            menu::tr_ref(p, "peticiones", "requests"),
            &crate::tema::miles(tot.peticiones.unwrap_or(0)),
            t.texto,
            t,
        );
        campo_derecha(
            buf,
            inner2.left(),
            &mut y2,
            inner2.width,
            menu::tr_ref(p, "tokens leídos", "tokens read"),
            &crate::tema::miles(tot.prompt_tokens.unwrap_or(0)),
            t.texto,
            t,
        );
        campo_derecha(
            buf,
            inner2.left(),
            &mut y2,
            inner2.width,
            menu::tr_ref(p, "tokens escritos", "tokens written"),
            &crate::tema::miles(tot.completion_tokens.unwrap_or(0)),
            t.texto,
            t,
        );
        campo_derecha(
            buf,
            inner2.left(),
            &mut y2,
            inner2.width,
            menu::tr_ref(p, "aciertos caché", "cache hits"),
            &format!("{} %", tot.cache_aciertos.unwrap_or(0)),
            t.texto,
            t,
        );
    } else {
        escribir(
            buf,
            inner2.left() + 1,
            y2,
            inner2.width,
            menu::tr_ref(p, "sin datos", "no data"),
            t.atenuado,
            t.fondo,
            false,
        );
    }
}

/// Campo `etiqueta: valor`. Avanza `y`.
#[allow(clippy::too_many_arguments)]
fn campo(buf: &mut Buffer, x: u16, y: &mut u16, ancho: u16, etiqueta: &str, valor: &str, fg_valor: Color, t: &Tema) {
    let mut cursor = escribir(buf, x + 1, *y, 15, etiqueta, t.atenuado, t.fondo, false);
    cursor = escribir(buf, cursor, *y, 2, ": ", t.atenuado, t.fondo, false);
    escribir(buf, cursor, *y, ancho.saturating_sub(cursor - x), valor, fg_valor, t.fondo, false);
    *y = y.saturating_add(1);
}

/// Campo en dos columnas alineadas. Avanza `y`.
#[allow(clippy::too_many_arguments)]
fn campo_derecha(
    buf: &mut Buffer,
    x: u16,
    y: &mut u16,
    ancho: u16,
    etiqueta: &str,
    valor: &str,
    fg_valor: Color,
    t: &Tema,
) {
    escribir(buf, x + 1, *y, 18, etiqueta, t.atenuado, t.fondo, false);
    escribir_derecha(buf, x + 19, *y, ancho.saturating_sub(20), valor, fg_valor, t.fondo, false);
    *y = y.saturating_add(1);
}

/// Modelos cargados (Ollama), en el sitio de las conversaciones: memoria,
/// dónde está (GPU, CPU o repartido), contexto y hora a la que se descarga.
fn dibujar_modelos(buf: &mut Buffer, area: Rect, modelos: &[crate::datos::ModeloCargado], t: &Tema, p: &Preferencias) {
    let block = panel_con_tecla("²", menu::tr_ref(p, "modelos cargados", "loaded models"), t.lectura, t);
    let inner = block.inner(area);
    block.render(area, buf);
    if inner.is_empty() {
        return;
    }
    rellenar(buf, inner, t.fondo);
    let x0 = inner.left() + 1;
    let ancho_nombre = inner.width.saturating_sub(46).clamp(12, 48);
    let columnas = |nombre: &str, mem: &str, donde: &str, ctx: &str, expira: &str| {
        format!("{nombre:<an$}  {mem:>9}  {donde:<9}  {ctx:>8}  {expira:>11}", an = ancho_nombre as usize)
    };
    let cab = columnas(
        menu::tr_ref(p, "modelo", "model"),
        menu::tr_ref(p, "memoria", "memory"),
        menu::tr_ref(p, "en", "on"),
        menu::tr_ref(p, "contexto", "context"),
        menu::tr_ref(p, "se descarga", "unloads at"),
    );
    if modelos.is_empty() {
        let aviso = menu::tr_ref(p, "ningún modelo cargado", "no model loaded");
        escribir(buf, x0, inner.top(), inner.width.saturating_sub(2), aviso, t.atenuado, t.fondo, false);
        return;
    }
    escribir(buf, x0 + 2, inner.top(), inner.width.saturating_sub(3), &cab, t.terciario, t.fondo, false);
    for (i, m) in modelos.iter().enumerate() {
        let y = inner.top() + 1 + i as u16;
        if y >= inner.bottom() {
            break;
        }
        let parte_gpu = if m.gib > 0.0 { m.gib_gpu / m.gib } else { 0.0 };
        let donde = if parte_gpu >= 0.995 {
            "GPU".to_string()
        } else if parte_gpu <= 0.005 {
            "CPU".to_string()
        } else {
            format!("{:.0} % GPU", parte_gpu * 100.0)
        };
        let ctx = m.contexto.map_or("—".to_string(), |c| crate::tema::abreviar_tokens(c).replace(' ', ""));
        let fila = columnas(
            &truncar(&m.nombre, ancho_nombre as usize),
            &format!("{:.1} GiB", m.gib),
            &donde,
            &ctx,
            m.expira.as_deref().unwrap_or("—"),
        );
        let cursor = escribir(buf, x0, y, 2, "● ", t.estado_escribiendo, t.fondo, false);
        escribir(buf, cursor, y, inner.width.saturating_sub(3), &fila, t.texto, t.fondo, false);
    }
}

/// Nombres cortos de servicios, por identificador.
fn nombre_corto_servicio(id: Option<&str>, nombre: Option<&str>, p: &Preferencias) -> String {
    let corto = match id {
        Some("chat") => "Chat",
        Some("npu") => "Embeddings",
        Some("imagenes") => menu::tr_ref(p, "Imágenes", "Images"),
        Some("voz") => menu::tr_ref(p, "Voz", "Voice"),
        Some("transcripcion") => menu::tr_ref(p, "Transcripción", "Transcription"),
        Some("whisper_api") => "Whisper",
        Some("omni") => "Omni",
        Some("trab_voz") => menu::tr_ref(p, "Trab. voz", "Voice worker"),
        Some("trab_comfy") => menu::tr_ref(p, "Trab. imagen", "Image worker"),
        Some("trab_render") => menu::tr_ref(p, "Trab. render", "Render worker"),
        Some("trab_replicas") => menu::tr_ref(p, "Trab. réplicas", "Replicas worker"),
        Some("trab_voz_zonos3") => menu::tr_ref(p, "Trab. ZONOS3", "ZONOS3 worker"),
        _ => "",
    };
    if !corto.is_empty() {
        return corto.to_string();
    }
    let nombre = nombre.unwrap_or("?");
    truncar(nombre.split('(').next().unwrap_or(nombre).trim(), 14)
}

fn dibujar_servicios(buf: &mut Buffer, area: Rect, datos: &Instantanea, ok: bool, t: &Tema, p: &Preferencias) {
    let block = panel_con_tecla("⁴", menu::tr_ref(p, "servicios", "services"), t.estado_escribiendo, t);
    let inner = block.inner(area);
    block.render(area, buf);
    rellenar(buf, inner, t.fondo);

    if !ok {
        escribir(
            buf,
            inner.left() + 1,
            inner.top(),
            inner.width,
            menu::tr_ref(p, "sin conexión", "offline"),
            t.atenuado,
            t.fondo,
            false,
        );
        return;
    }

    let servicios: &[crate::datos::Servicio] = match datos.estado.as_ref() {
        Some(e) => &e.servicios,
        None => &[],
    };
    if servicios.is_empty() {
        escribir(
            buf,
            inner.left() + 1,
            inner.top(),
            inner.width,
            menu::tr_ref(p, "sin datos", "no data"),
            t.atenuado,
            t.fondo,
            false,
        );
        return;
    }

    let mitad = servicios.len().div_ceil(2);
    let col_ancho = inner.width.saturating_div(2);
    let [col_izq, col_der] =
        Layout::horizontal([Constraint::Length(col_ancho), Constraint::Length(inner.width.saturating_sub(col_ancho))])
            .areas(inner);

    for (i, serv) in servicios.iter().enumerate() {
        let activo = serv.estado.as_deref() == Some("active");
        let (x, y) = if i < mitad {
            (col_izq.left() + 1, col_izq.top() + i as u16)
        } else {
            (col_der.left() + 1, col_der.top() + (i - mitad) as u16)
        };
        let nombre = nombre_corto_servicio(serv.id.as_deref(), serv.nombre.as_deref(), p);
        let (simbolo, color) = if activo { ("●", t.estado_escribiendo) } else { ("○", t.estado_libre) };
        let mut cursor = escribir(buf, x, y, 1, simbolo, color, t.fondo, false);
        cursor = escribir(buf, cursor, y, 1, " ", t.fondo, t.fondo, false);
        let nombre_fg = if activo { t.estado_escribiendo } else { t.atenuado };
        escribir(buf, cursor, y, col_ancho.saturating_sub(cursor - x), &nombre, nombre_fg, t.fondo, false);
    }
}

fn dibujar_cola(buf: &mut Buffer, area: Rect, datos: &Instantanea, t: &Tema, p: &Preferencias) {
    let block = panel_con_tecla("⁵", menu::tr_ref(p, "cola", "queue"), t.modo_fabrica, t);
    let inner = block.inner(area);
    block.render(area, buf);
    rellenar(buf, inner, t.fondo);
    let mut y = inner.top();

    let trabajos: &[crate::datos::Trabajo] = match datos.estado.as_ref() {
        Some(e) => &e.trabajos,
        None => &[],
    };

    if y < inner.bottom() {
        let mut cursor = escribir(
            buf,
            inner.left() + 1,
            y,
            11,
            &format!("{:<11}", menu::tr_ref(p, "tipo", "type")),
            t.terciario,
            t.fondo,
            false,
        );
        cursor = escribir(
            buf,
            cursor,
            y,
            11,
            &format!("{:<11}", menu::tr_ref(p, "estado", "state")),
            t.terciario,
            t.fondo,
            false,
        );
        cursor = escribir_derecha(buf, cursor, y, 6, "GiB", t.terciario, t.fondo, false);
        cursor = cursor.saturating_add(1);
        escribir(
            buf,
            cursor,
            y,
            inner.right().saturating_sub(cursor),
            menu::tr_ref(p, "mensaje", "message"),
            t.terciario,
            t.fondo,
            false,
        );
        y = y.saturating_add(1);
    }

    // Primero los trabajos en curso y luego los pendientes, en el orden en
    // que llegan (sin copiar ni ordenar la lista en cada fotograma).
    let limite = inner.height.saturating_sub(1) as usize;
    let mut mostrados = 0usize;
    'filas: for rank in [0u8, 1] {
        for trabajo in trabajos.iter().filter(|trabajo| rank_trabajo(trabajo) == rank) {
            if mostrados >= limite || y >= inner.bottom() {
                break 'filas;
            }
            let tipo = trabajo.tipo.as_deref().unwrap_or("?");
            let estado = estado_trabajo(trabajo, p);
            let gib_str = crate::tema::gib(trabajo.gib.unwrap_or(0.0));
            let mensaje = trabajo.mensaje.as_deref().unwrap_or("");
            let en_curso = rank == 0;
            let color_tipo = if en_curso { t.modo_fabrica } else { t.texto };

            let mut cursor =
                escribir(buf, inner.left() + 1, y, 11, &format!("{tipo:<10} "), color_tipo, t.fondo, false);
            cursor = escribir(
                buf,
                cursor,
                y,
                11,
                &format!("{estado:<10} "),
                if en_curso { t.modo_fabrica } else { t.atenuado },
                t.fondo,
                false,
            );
            cursor = escribir_derecha(buf, cursor, y, 6, &gib_str, t.atenuado, t.fondo, false);
            cursor = cursor.saturating_add(1);
            let ancho_mensaje = inner.right().saturating_sub(cursor) as usize;
            let mensaje_corto = truncar(mensaje, ancho_mensaje);
            escribir(buf, cursor, y, ancho_mensaje as u16, &mensaje_corto, t.atenuado, t.fondo, false);
            y = y.saturating_add(1);
            mostrados += 1;
        }
    }

    if mostrados == 0 {
        escribir(
            buf,
            inner.left() + 1,
            y,
            inner.width,
            menu::tr_ref(p, "sin trabajos", "no jobs"),
            t.terciario,
            t.fondo,
            false,
        );
    }
}

/// Estado legible de un trabajo de la cola.
fn estado_trabajo(trabajo: &crate::datos::Trabajo, p: &Preferencias) -> &'static str {
    match trabajo.estado.as_deref() {
        Some("en_curso") | Some("curso") => menu::tr_ref(p, "en curso", "running"),
        Some("pendiente") => menu::tr_ref(p, "pendiente", "pending"),
        Some("hecho") => menu::tr_ref(p, "hecho", "done"),
        Some("fallido") | Some("error") => menu::tr_ref(p, "fallido", "failed"),
        _ => "—",
    }
}

fn rank_trabajo(trabajo: &crate::datos::Trabajo) -> u8 {
    match trabajo.estado.as_deref() {
        Some("en_curso") | Some("curso") => 0,
        Some("pendiente") => 1,
        _ => 2,
    }
}

// ===========================================================================
// 6. Vista general: tarjetas en rejilla que reparten toda la altura
// ===========================================================================

/// Alto mínimo y máximo de cada tarjeta (con borde).
const ALTO_TARJETA_MIN: u16 = 13;
const ALTO_TARJETA_MAX: u16 = 26;

fn dibujar_vista_general(
    buf: &mut Buffer,
    area: Rect,
    servidores: &[Servidor],
    estados: &[Arc<Mutex<Estado<Instantanea>>>],
    ui: &mut EstadoUI,
    t: &Tema,
    p: &Preferencias,
) {
    if area.is_empty() {
        return;
    }
    let n = servidores.len();
    // Rejilla que llena el ancho: 2 columnas a 160 car. (3 si ≥ 200).
    let columnas = if area.width >= 200 {
        3usize
    } else if area.width >= 78 {
        2
    } else {
        1
    };
    let filas = n.div_ceil(columnas) as u16;
    // Toda la altura se reparte entre las filas de tarjetas (mín 13, máx 26).
    // Con una sola fila de tarjetas, la tarjeta ocupa toda la altura.
    let alto = if filas <= 1 {
        area.height.max(ALTO_TARJETA_MIN.min(area.height))
    } else {
        (area.height.saturating_sub(filas - 1) / filas.max(1)).clamp(ALTO_TARJETA_MIN, ALTO_TARJETA_MAX)
    };
    let paso = area.width / columnas as u16;
    let ancho_tarjeta = paso.saturating_sub(1);

    for (i, servidor) in servidores.iter().enumerate() {
        let col = (i % columnas) as u16;
        let fila = (i / columnas) as u16;
        let x0 = area.left() + col.saturating_mul(paso);
        let y = area.top() + fila.saturating_mul(alto.saturating_add(1));
        let tarjeta = Rect::new(
            x0,
            y,
            ancho_tarjeta.min(area.right().saturating_sub(x0)),
            alto.min(area.bottom().saturating_sub(y)),
        );
        let (ok, datos, desde) = estado_de(estados, i);
        let datos = datos.unwrap_or_default();
        let activa = i == ui.activo;
        dibujar_tarjeta(buf, tarjeta, servidor, ok, &datos, activa, desde, t, p, ui.demo_valor);
    }
}

/// Tarjeta de un servidor: fila 1 nombre en pastilla + punto + modo; fila 2
/// motor · modelo atenuado; banda de minigráfica de 60 s (crece con la altura
/// sobrante) con el número grande de tok/s a la izquierda y sus marcas de eje
/// 0 / máx a la izquierda del gráfico; una mini-barra de contexto por
/// conversación a todo el ancho; línea «última respuesta»; RAM; temperaturas y
/// cola. Sin conexión: nombre arriba y el aviso centrado en t.terciario.
#[allow(clippy::too_many_arguments)]
fn dibujar_tarjeta(
    buf: &mut Buffer,
    area: Rect,
    servidor: &Servidor,
    ok: bool,
    datos: &Instantanea,
    activa: bool,
    desde: Instant,
    t: &Tema,
    p: &Preferencias,
    demo: Option<f64>,
) {
    // Borde atenuado si el servidor está caído.
    let borde = if activa {
        t.acento
    } else if ok {
        t.borde
    } else {
        atenuar_color(t.borde, 0.6)
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(borde).bg(t.fondo))
        .style(Style::default().bg(t.fondo));
    let inner = block.inner(area);
    block.render(area, buf);
    rellenar(buf, inner, t.fondo);
    if inner.is_empty() {
        return;
    }
    let factor = if ok { 1.0 } else { 0.55 };
    let col = |c: Color| atenuar_color(c, factor);
    let x0 = inner.left() + 1;
    let ancho = inner.width;

    // Fila 1: nombre en pastilla + punto de conexión + modo.
    let fg_pastilla = if ok { col(t.texto) } else { t.atenuado };
    let fondo_pastilla = col(t.pista);
    let mut x = pastilla(buf, x0, inner.top(), &servidor.nombre, fg_pastilla, fondo_pastilla);
    if ok {
        x = escribir(buf, x, inner.top(), 1, " ", t.fondo, t.fondo, false);
        x = escribir(buf, x, inner.top(), 1, "●", col(t.estado_escribiendo), t.fondo, false);
        x = escribir(buf, x, inner.top(), 1, " ", t.fondo, t.fondo, false);
        if let Some((nombre_modo, color_modo)) = info_modo(Some(datos)) {
            let _ = escribir(
                buf,
                x,
                inner.top(),
                ancho.saturating_sub(x - x0),
                &nombre_modo,
                col(color_modo),
                t.fondo,
                true,
            );
        }
    }

    // Tarjeta sin conexión: aviso centrado en vertical y horizontal, en
    // t.terciario, con el nombre arriba.
    if !ok {
        let texto = format!(
            "{} {}",
            menu::tr_ref(p, "sin conexión · reintentando desde", "offline · retrying since"),
            hora_hhmm(desde)
        );
        let y_c = inner.top() + inner.height / 2;
        let x_c = x0.saturating_add(ancho.saturating_sub(texto.chars().count() as u16) / 2);
        let _ = escribir(buf, x_c, y_c, ancho.saturating_sub(x_c - x0), &texto, t.terciario, t.fondo, false);
        return;
    }

    // Fila 2: motor · modelo atenuado.
    let y = inner.top() + 1;
    let info = datos.chat.as_ref().and_then(|c| c.info.as_ref());
    let motor = info.and_then(|i| i.motor.as_deref()).unwrap_or("—");
    let modelo = info.and_then(|i| i.nombres.first()).map(String::as_str).unwrap_or("—");
    let texto = truncar(&format!("{motor} · {modelo}"), ancho.saturating_sub(2) as usize);
    let _ = escribir(buf, x0, y, ancho.saturating_sub(2), &texto, col(t.atenuado), t.fondo, false);

    // Filas 3–5: número grande + «tok/s» a la izquierda y, a su derecha,
    // pico / media / lectura en tres líneas. Después la gráfica a todo el
    // ancho con toda la altura sobrante; la base (conversaciones, última
    // respuesta, RAM, temperaturas y cola) va pegada abajo.
    let y_num = inner.top() + 2;
    let chat = datos.chat.as_ref();
    // Sin velocidad publicada (Ollama): uso de CPU (y GPU) de la máquina.
    let uso = chat.is_some_and(|c| {
        !c.historia.is_empty()
            && c.historia.iter().all(|h| h.escritura.is_none() && h.lectura.is_none())
            && c.historia.iter().any(|h| h.cpu.is_some() || h.gpu.is_some())
    });
    let unidad = if uso { "%" } else { "tok/s" };
    let d = if uso { preparar_datos_uso(datos, Ventana::Min60) } else { preparar_datos_grafica(datos, Ventana::Min60) };
    let valor = demo.unwrap_or(d.actual_escritura);
    let modelos: &[crate::datos::ModeloCargado] = chat.map_or(&[], |c| &c.modelos);
    let n_slots = if modelos.is_empty() { chat.map_or(0, |c| c.slots.len()) } else { modelos.len() };
    // Líneas fijas de abajo: última respuesta (si el motor la da), RAM (si
    // hay), temperaturas y cola (solo con API de director).
    let con_respuesta = chat.is_some_and(|c| c.ultima.is_some() || c.totales.is_some());
    let con_ram = datos.estado.as_ref().and_then(|e| e.memoria.as_ref()).is_some_and(|m| m.total_gib.is_some());
    let con_cola = datos.estado.as_ref().is_some_and(|e| !e.modos.is_empty() || !e.trabajos.is_empty());
    let base_fija = usize::from(con_respuesta) + usize::from(con_ram) + 1 + usize::from(con_cola);
    let disponible = (inner.height as usize).saturating_sub(2 + 3);
    let n_conv = n_slots.min(disponible.saturating_sub(base_fija + 1));
    let alto_base = (n_conv + base_fija) as u16;

    let color_numero = if valor > 0.0 { t.escritura } else { mezclar(t.terciario, t.atenuado, 0.4) };
    let texto = crate::tema::tok_s(valor);
    let fin_numero = bloques::numero_grande(buf, x0, y_num, &texto, col(color_numero), t.fondo, 20);
    let x_unidad = fin_numero.saturating_add(1);
    let mut x_stats = escribir(buf, x_unidad, y_num.saturating_add(2), 6, unidad, col(t.atenuado), t.fondo, false);
    x_stats = x_stats.saturating_add(3);
    let ancho_stats = inner.right().saturating_sub(x_stats).saturating_sub(1);
    if ancho_stats >= 12 {
        let hay_gpu = chat.is_some_and(|c| c.historia.iter().any(|h| h.gpu.is_some()));
        let tercera = if uso {
            ("GPU", if hay_gpu { format!("{} %", crate::tema::tok_s(d.actual_lectura)) } else { "—".into() })
        } else {
            (menu::tr_ref(p, "lectura", "read"), format!("{} tok/s", crate::tema::tok_s(d.actual_lectura)))
        };
        let lineas = [
            (menu::tr_ref(p, "pico", "peak"), format!("{} {unidad}", crate::tema::tok_s(d.pico_escritura)), t.atenuado),
            (
                menu::tr_ref(p, "media", "avg"),
                format!("{} {unidad}", crate::tema::tok_s(d.media_escritura)),
                t.atenuado,
            ),
            (tercera.0, tercera.1, t.lectura),
        ];
        for (k, (etq, val, c)) in lineas.iter().enumerate() {
            let yy = y_num.saturating_add(k as u16);
            let xx = escribir(buf, x_stats, yy, 8, etq, col(t.terciario), t.fondo, false);
            let xx = xx.max(x_stats.saturating_add(8));
            let _ = escribir(buf, xx, yy, ancho_stats.saturating_sub(8), val, col(*c), t.fondo, false);
        }
    }

    // Gráfica a todo el ancho (canal de eje de 5 columnas + 1 de aire).
    let y_chart = y_num.saturating_add(4);
    let fin_chart = inner.bottom().saturating_sub(alto_base + 1);
    let chart_h = fin_chart.saturating_sub(y_chart);
    if chart_h >= 2 {
        let ancho_eje = 5u16;
        let tope = if uso { 100.0 } else { (d.max_escritura * 1.1).max(50.0) };
        let _ = escribir_derecha(
            buf,
            x0,
            y_chart,
            ancho_eje,
            &crate::tema::escala_corta(tope),
            col(t.terciario),
            t.fondo,
            false,
        );
        let _ = escribir_derecha(
            buf,
            x0,
            y_chart.saturating_add(chart_h - 1),
            ancho_eje,
            "0",
            col(t.terciario),
            t.fondo,
            false,
        );
        let x_chart = x0.saturating_add(ancho_eje + 1);
        let w_chart = inner.right().saturating_sub(x_chart).saturating_sub(1);
        if w_chart > 4 {
            let rect = Rect::new(x_chart, y_chart, w_chart, chart_h);
            let simbolo = Simbolo::desde_nombre(&p.simbolo_grafica);
            let mitad = if chart_h >= 3 { Some(col(t.pista)) } else { None };
            dibujar_grafica(
                buf,
                rect,
                d.escritura.iter().copied(),
                tope,
                60.0,
                col(t.escritura),
                None,
                GRAD_ESCRITURA,
                simbolo,
                t.fondo,
                mitad,
            );
        }
    }

    // Mini-barras de contexto: una por línea a todo el ancho de la tarjeta.
    let mut y = inner.bottom().saturating_sub(alto_base);
    // Ollama: una línea por modelo cargado en lugar de conversaciones.
    for m in modelos.iter().take(n_conv) {
        let parte_gpu = if m.gib > 0.0 { m.gib_gpu / m.gib } else { 0.0 };
        let donde = if parte_gpu >= 0.995 {
            "GPU".to_string()
        } else if parte_gpu <= 0.005 {
            "CPU".to_string()
        } else {
            format!("{:.0} % GPU", parte_gpu * 100.0)
        };
        let ctx = m.contexto.map_or("—".to_string(), |c| crate::tema::abreviar_tokens(c).replace(' ', ""));
        let datos_m = format!("{:.1} GiB · {donde} · {ctx}", m.gib);
        let x = escribir(buf, x0, y, 2, "● ", col(t.estado_escribiendo), t.fondo, false);
        let x_datos = inner.right().saturating_sub(datos_m.chars().count() as u16 + 1);
        let ancho_nombre = x_datos.saturating_sub(x).saturating_sub(1);
        escribir(buf, x, y, ancho_nombre, &truncar(&m.nombre, ancho_nombre as usize), col(t.texto), t.fondo, false);
        escribir(buf, x_datos, y, datos_m.chars().count() as u16, &datos_m, col(t.atenuado), t.fondo, false);
        y = y.saturating_add(1);
    }
    if let Some(chat) = datos.chat.as_ref().filter(|_| modelos.is_empty()) {
        let pista = mezclar(t.fondo, t.texto, 0.08);
        for slot in chat.slots.iter().take(n_conv) {
            if y >= inner.bottom() {
                break;
            }
            let (simbolo, color_estado, _) = estado_slot(slot, true, t, p);
            let mut x = escribir(buf, x0, y, 1, simbolo, col(color_estado), t.fondo, false);
            x = escribir(buf, x, y, 1, " ", t.fondo, t.fondo, false);
            let numero = slot.id.map_or(1, |id| id + 1);
            x = escribir(buf, x, y, 2, &format!("{numero:<2}"), col(t.texto), t.fondo, false);
            x = escribir(buf, x, y, 2, "  ", t.fondo, t.fondo, false);
            let n_ctx = slot.n_ctx.unwrap_or(0).max(1) as f64;
            let cache = slot.cache.unwrap_or(0) as f64;
            let procesados = slot.procesados.unwrap_or(0) as f64;
            let generados = slot.generados.unwrap_or(0) as f64;
            let usado = cache + procesados + generados;
            let pct = (usado / n_ctx) * 100.0;
            let sin_detalle =
                slot.prompt.is_none() && slot.cache.is_none() && slot.procesados.is_none() && slot.generados.is_none();
            let mut segmentos = vec![
                (cache / n_ctx, col(t.seg_cache)),
                (procesados / n_ctx, col(t.seg_prompt)),
                (generados / n_ctx, col(t.seg_escrito)),
            ];
            // Valores de la derecha: «193 k / 1 M» (13) y «18.4 %» (7).
            let ancho_ctx = 13u16;
            let ancho_pct = 7u16;
            let x_vals = inner.right().saturating_sub(ancho_ctx + ancho_pct + 3);
            let ancho_barra = x_vals.saturating_sub(x).saturating_sub(1);
            if ancho_barra > 0 {
                let octavos = (ancho_barra as f64) * 8.0;
                if usado > 0.0
                    && segmentos.iter().all(|(f, _)| f * octavos < 1.0)
                    && let Some((primero, _)) = segmentos.iter_mut().find(|(f, _)| *f > 0.0)
                {
                    *primero = if pct >= 0.1 { 1.0 / ancho_barra as f64 } else { 1.0 / octavos };
                }
                dibujar_barra(buf, Rect::new(x, y, ancho_barra, 1), &segmentos, pista, t.fondo, 2);
            }
            let usado_txt = format!(
                "{} / {}",
                if sin_detalle { "—".to_string() } else { crate::tema::abreviar_tokens(usado as u64) },
                crate::tema::abreviar_tokens(n_ctx as u64)
            );
            let x = escribir_derecha(buf, x_vals, y, ancho_ctx, &usado_txt, col(t.atenuado), t.fondo, false);
            let _ = escribir_derecha(
                buf,
                x,
                y,
                ancho_pct,
                &if sin_detalle { "— %".to_string() } else { format!("{} %", crate::tema::tok_s(pct)) },
                col(t.atenuado),
                t.fondo,
                false,
            );
            y = y.saturating_add(1);
        }
    }

    // Línea «última respuesta: N tok/s · 1er token N ms».
    if con_respuesta && y < inner.bottom() {
        let etiqueta = menu::tr_ref(p, "última respuesta:", "last response:");
        let valor = match datos.chat.as_ref().and_then(|c| c.ultima.as_ref()) {
            Some(u) => format!(
                " {} tok/s · {} {} ms",
                crate::tema::tok_s(u.decode_tok_s.unwrap_or(0.0)),
                menu::tr_ref(p, "1er token", "first token"),
                u.ttft_ms.unwrap_or(0)
            ),
            None => " —".to_string(),
        };
        let x = escribir(buf, x0, y, 17, etiqueta, col(t.atenuado), t.fondo, false);
        let ancho_valor = ancho.saturating_sub(x - x0);
        let _ = escribir(buf, x, y, ancho_valor, &truncar(&valor, ancho_valor as usize), col(t.texto), t.fondo, false);
        y = y.saturating_add(1);
    }

    // RAM con barra y valor.
    if y < inner.bottom()
        && let Some(mem) = datos.estado.as_ref().and_then(|e| e.memoria.as_ref())
        && let (Some(total), Some(libre)) = (mem.total_gib, mem.disponible_gib)
    {
        let usada = (total - libre).max(0.0);
        let valor_ram = format!("{} / {} GiB", crate::tema::gib(usada), crate::tema::gib(total));
        let ancho_valor = valor_ram.chars().count() as u16;
        let mut x = escribir(buf, x0, y, 4, "RAM", col(t.atenuado), t.fondo, false);
        x = escribir(buf, x, y, 1, " ", t.fondo, t.fondo, false);
        let x_valor = inner.right().saturating_sub(ancho_valor + 1);
        let ancho_barra = x_valor.saturating_sub(x).saturating_sub(1);
        if ancho_barra > 2 {
            dibujar_barra_degradada(
                buf,
                Rect::new(x, y, ancho_barra, 1),
                if total > 0.0 { usada / total } else { 0.0 },
                col(t.pista),
                t.fondo,
            );
        }
        let _ = escribir_derecha(buf, x_valor, y, ancho_valor, &valor_ram, col(t.texto), t.fondo, false);
        y = y.saturating_add(1);
    }

    // Temperaturas CPU/GPU y potencia.
    if y < inner.bottom() {
        let temps = datos.estado.as_ref().and_then(|e| e.temperatura.as_ref());
        let texto_temp = temps.map_or_else(
            || "—".to_string(),
            |x| {
                // Cada temperatura con su unidad, o «—» si no se lee.
                let una = |v: Option<f64>| {
                    v.map_or("—".to_string(), |v| {
                        let (v, u) = temp_unidad(v, p);
                        format!("{v:.0} {u}")
                    })
                };
                let mut s = format!("CPU {} · GPU {}", una(x.cpu), una(x.gpu));
                if let Some(w) = x.vatios {
                    s.push_str(&format!(" · {w:.0} W"));
                }
                s
            },
        );
        let _ = escribir(
            buf,
            x0,
            y,
            ancho.saturating_sub(2),
            &truncar(&texto_temp, ancho.saturating_sub(2) as usize),
            col(t.texto),
            t.fondo,
            false,
        );
        y = y.saturating_add(1);
    }

    // Cola (en curso · pendientes), solo con API de director.
    if con_cola && y < inner.bottom() {
        let cola = datos.estado.as_ref().map_or((0, 0), |e| {
            let en_curso = e.trabajos.iter().filter(|trabajo| rank_trabajo(trabajo) == 0).count();
            let pendientes = e.trabajos.iter().filter(|trabajo| rank_trabajo(trabajo) == 1).count();
            (en_curso, pendientes)
        });
        let texto_cola = format!("{} {} · {}", menu::tr_ref(p, "cola", "queue"), cola.0, cola.1);
        let _ = escribir(
            buf,
            x0,
            y,
            ancho.saturating_sub(2),
            &texto_cola,
            if cola.0 + cola.1 > 0 { col(t.modo_fabrica) } else { col(t.atenuado) },
            t.fondo,
            false,
        );
    }
}

// ===========================================================================
// 7. Pie estilo btop
// ===========================================================================

/// Una tecla del pie con su etiqueta completa, su etiqueta corta (si tiene) y
/// su prioridad: 0 = siempre visible (`q`, `m`, `?`), mayor = se quita antes.
struct EntradaPie {
    tecla: &'static str,
    etiqueta: &'static str,
    corta: &'static str,
    prioridad: u8,
}

/// Columnas que ocupa la pastilla de una entrada (tecla + etiqueta + aires).
fn ancho_entrada(e: &EntradaPie, cortas: bool) -> u16 {
    let k = e.tecla.chars().count() as u16;
    let v = if cortas { e.corta } else { e.etiqueta }.chars().count() as u16;
    k.saturating_add(v).saturating_add(6)
}

/// `true` si la lista entera cabe en `ancho` columnas (margen izquierdo 1).
fn pie_cabe(entradas: &[EntradaPie], cortas: bool, ancho: u16) -> bool {
    let mut total = 1u16;
    for e in entradas {
        total = total.saturating_add(ancho_entrada(e, cortas));
    }
    total <= ancho
}

fn dibujar_pie(buf: &mut Buffer, area: Rect, ui: &EstadoUI, t: &Tema, p: &Preferencias) {
    let y = area.top();
    rellenar(buf, area, t.fondo);

    let mut entradas = vec![
        EntradaPie {
            tecla: "q",
            etiqueta: menu::tr_ref(p, "salir", "quit"),
            corta: menu::tr_ref(p, "salir", "quit"),
            prioridad: 0,
        },
        EntradaPie {
            tecla: "m",
            etiqueta: menu::tr_ref(p, "menú", "menu"),
            corta: menu::tr_ref(p, "menú", "menu"),
            prioridad: 0,
        },
    ];
    if ui.varios {
        entradas.push(EntradaPie {
            tecla: "v",
            etiqueta: menu::tr_ref(p, "servidor", "server"),
            corta: menu::tr_ref(p, "servidor", "server"),
            prioridad: 3,
        });
        entradas.push(EntradaPie {
            tecla: "↵",
            etiqueta: menu::tr_ref(p, "abrir", "open"),
            corta: menu::tr_ref(p, "abrir", "open"),
            prioridad: 3,
        });
    } else {
        entradas.push(EntradaPie {
            tecla: "v",
            etiqueta: menu::tr_ref(p, "varios", "overview"),
            corta: menu::tr_ref(p, "varios", "overview"),
            prioridad: 3,
        });
    }
    entradas.push(EntradaPie {
        tecla: "⇥",
        etiqueta: menu::tr_ref(p, "pestaña", "tab"),
        corta: menu::tr_ref(p, "pestaña", "tab"),
        prioridad: 2,
    });
    entradas.push(EntradaPie {
        tecla: "1-5",
        etiqueta: menu::tr_ref(p, "paneles", "panels"),
        corta: "pan.",
        prioridad: 2,
    });
    entradas.push(EntradaPie {
        tecla: "t",
        etiqueta: if ui.ventana == Ventana::Min60 { "5 min" } else { "1 min" },
        corta: if ui.ventana == Ventana::Min60 { "5 min" } else { "1 min" },
        prioridad: 1,
    });
    entradas.push(EntradaPie {
        tecla: "p",
        etiqueta: if ui.pausa { menu::tr_ref(p, "reanudar", "resume") } else { menu::tr_ref(p, "pausa", "pause") },
        corta: if ui.pausa { menu::tr_ref(p, "reanudar", "resume") } else { menu::tr_ref(p, "pausa", "pause") },
        prioridad: 1,
    });
    entradas.push(EntradaPie {
        tecla: "↑↓",
        etiqueta: menu::tr_ref(p, "elegir", "select"),
        corta: menu::tr_ref(p, "elegir", "select"),
        prioridad: 1,
    });
    entradas.push(EntradaPie {
        tecla: "?",
        etiqueta: menu::tr_ref(p, "ayuda", "help"),
        corta: menu::tr_ref(p, "ayuda", "help"),
        prioridad: 0,
    });

    // Si no cabe con etiquetas largas, se acortan las que tengan forma corta;
    // si aún no cabe, se quitan las teclas menos importantes (nunca q, m, ?).
    let cortas = !pie_cabe(&entradas, false, area.width);
    while !pie_cabe(&entradas, cortas, area.width) {
        match entradas.iter().enumerate().filter(|(_, e)| e.prioridad > 0).max_by_key(|(_, e)| e.prioridad) {
            Some((i, _)) => {
                entradas.remove(i);
            }
            None => break,
        }
    }

    let mut x = 1u16;
    for e in &entradas {
        // Pastilla entera o nada: nunca una pastilla vacía truncada.
        if x.saturating_add(ancho_entrada(e, cortas)) > area.right() {
            break;
        }
        x = pastilla(buf, x, y, e.tecla, t.acento, t.pista);
        x = escribir(buf, x, y, 1, " ", t.fondo, t.fondo, false);
        let etiqueta = if cortas { e.corta } else { e.etiqueta };
        x = escribir(buf, x, y, etiqueta.chars().count() as u16 + 1, etiqueta, t.atenuado, t.fondo, false);
        x = escribir(buf, x, y, 2, "  ", t.fondo, t.fondo, false);
    }
}
