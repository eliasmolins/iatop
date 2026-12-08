// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! iatop — monitor de IA de varios servidores para terminal.
//!
//! Punto de entrada: parsea argumentos, instala el hook de pánico (que siempre
//! restaura el terminal) y arranca o bien en modo captura (dibuja un fotograma
//! a un fichero `.ans` y sale) o bien en modo interactivo (bucle de dibujo a
//! los fps de las preferencias, con sondeo de fondo, un hilo por servidor).
//!
//! Qué servidores vigilar sale de la configuración (`~/.config/iatop/config.toml`
//! o `--config RUTA`) y de los argumentos: `iatop` (todos), `iatop gpu-box`
//! (solo ese), `iatop --url URL` (un servidor suelto: llama.cpp, vLLM u Ollama) o
//! `iatop --director URL`. La carga y selección las
//! hace la librería [`iatop_servidores`].

mod bloques;
mod datos;
mod fuentes;
mod graficas;
mod limpio;
mod llamacpp;
mod menu;
mod motores;
mod nvidia;
mod ollama;
mod preferencias;
mod sistema;
mod tema;
mod ui;
mod vllm;

use crate::datos::Instantanea;
use crate::fuentes::GestorSondeos;
use crate::ui::{EstadoUI, Ventana, Vista};
use iatop_servidores::config::{self, Servidor};
use iatop_servidores::sondeo::Estado;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Argumentos de línea de comandos.
struct Args {
    muestras: bool,
    captura: Option<PathBuf>,
    ancho: u16,
    alto: u16,
    config: Option<PathBuf>,
    varios: bool,
    /// `--abrir menu|opciones[:pestaña]|ayuda` (para capturas y arranque).
    abrir: Option<String>,
    /// `--tema NOMBRE` fuerza un tema.
    tema: Option<String>,
    /// `--demo-valor N` fija el valor mostrado por los números grandes
    /// (solo capturas).
    demo_valor: Option<f64>,
    /// Argumentos de selección de servidor.
    servidores: Vec<String>,
}

/// Servidores vivos + hilos de sondeo; se reconstruyen sin reiniciar cuando
/// cambian la lista o el intervalo.
struct FuentesVivas {
    servidores: Vec<Servidor>,
    estados: Vec<Arc<Mutex<Estado<Instantanea>>>>,
    gestor: Option<GestorSondeos>,
    pausa: Arc<AtomicBool>,
}

impl FuentesVivas {
    fn nueva(servidores: Vec<Servidor>, pausa: Arc<AtomicBool>) -> Self {
        if servidores.is_empty() {
            return Self { servidores, estados: Vec::new(), gestor: None, pausa };
        }
        let intervalo = Duration::from_secs_f64(preferencias::prefs().sondeo.max(0.1));
        let gestor = GestorSondeos::nueva(servidores.clone(), Arc::clone(&pausa), intervalo);
        let estados = gestor.estados.clone();
        Self { servidores, estados, gestor: Some(gestor), pausa }
    }

    /// Rehace los hilos de sondeo (nueva lista o nuevo intervalo) sin reiniciar.
    fn reconstruir(&mut self) {
        let pausa = Arc::clone(&self.pausa);
        let servidores = self.servidores.clone();
        let intervalo = Duration::from_secs_f64(preferencias::prefs().sondeo.max(0.1));
        self.gestor = Some(GestorSondeos::nueva(servidores, pausa, intervalo));
        self.estados = self.gestor.as_ref().map(|g| g.estados.clone()).unwrap_or_default();
    }
}

fn main() {
    let mut args = parsear_args();
    instalar_panic_hook();

    // Separamos la ruta de captura antes de mover `args` hacia el modo.
    let captura = args.captura.take();
    let resultado = match captura {
        Some(ruta) => modo_captura(args, ruta),
        None => modo_interactivo(args),
    };

    if let Err(e) = resultado {
        eprintln!("iatop: {e}");
        std::process::exit(1);
    }
}

/// Parseo manual de argumentos (sin crates extra).
fn parsear_args() -> Args {
    let mut args = Args {
        muestras: false,
        captura: None,
        ancho: 160,
        alto: 50,
        config: None,
        varios: false,
        abrir: None,
        tema: None,
        demo_valor: None,
        servidores: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--muestras" => args.muestras = true,
            "--captura" => args.captura = it.next().map(PathBuf::from),
            "--ancho" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.ancho = v;
                }
            }
            "--alto" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.alto = v;
                }
            }
            "--config" => args.config = it.next().map(PathBuf::from),
            "--abrir" => args.abrir = it.next(),
            "--tema" => args.tema = it.next(),
            "--demo-valor" => args.demo_valor = it.next().and_then(|v| v.parse().ok()),
            "--varios" | "-V" => args.varios = true,
            "--version" => {
                println!("iatop {}", env!("CARGO_PKG_VERSION"));
                println!("iatop — created by Elías Molins (https://github.com/eliasmolins)");
                println!("License GPL-3.0-or-later: <https://www.gnu.org/licenses/gpl-3.0.html>");
                println!("This is free software: you are free to change and redistribute it.");
                println!("There is NO WARRANTY, to the extent permitted by law.");
                std::process::exit(0);
            }
            "-h" | "--help" => {
                imprimir_ayuda();
                std::process::exit(0);
            }
            "--director" | "--chat" => {
                args.servidores.push(arg);
                if let Some(v) = it.next() {
                    args.servidores.push(v);
                }
            }
            otro => args.servidores.push(otro.to_string()),
        }
    }
    args
}

fn imprimir_ayuda() {
    println!("iatop — monitor de IA de varios servidores para terminal\n");
    println!("uso: iatop [opciones] [servidor...]");
    println!("     iatop --url http://localhost:8080      (llama.cpp, vLLM u Ollama: se detecta)");
    println!("     iatop --url URL --motor vllm           (fija el motor: llama.cpp, vllm, ollama)");
    println!("     iatop --director URL [--chat URL]");
    println!("\nopciones:");
    println!("  --muestras          usa los JSON de muestras/ en lugar de la red");
    println!("  --captura ARCHIVO   dibuja un fotograma en ARCHIVO.ans y sale");
    println!("  --ancho N           ancho de la captura (por defecto 160)");
    println!("  --alto N            alto de la captura (por defecto 50)");
    println!("  --config RUTA       usa RUTA como archivo de configuración");
    println!("  --varios, -V        arranca en la vista general (varios servidores)");
    println!("  --abrir PANTALLA    menu | opciones[:pestaña] | ayuda (para capturas)");
    println!("  --tema NOMBRE       usa ese tema (iatop, claro, btop, nord, …)");
    println!("  --demo-valor N      valor de los números grandes (solo capturas)");
    println!("  -h, --help          esta ayuda");
    println!("      --version       versión y autoría");
    println!("\nservidor: nombre de la configuración (p. ej. gpu-box), --url URL [--motor M] o --director URL.");
    println!("Sin argumentos se vigilan todos los servidores de la configuración.");
}

/// Hook de pánico: deshace el modo raw y la pantalla alternativa.
fn instalar_panic_hook() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restaurar_terminal();
        hook(info);
    }));
}

/// Devuelve el terminal a su estado normal (seguro llamarlo varias veces).
fn restaurar_terminal() {
    let mut stdout = std::io::stdout();
    let _ = crossterm::terminal::disable_raw_mode();
    let _ = crossterm::execute!(
        stdout,
        crossterm::terminal::LeaveAlternateScreen,
        crossterm::event::DisableMouseCapture,
        crossterm::cursor::Show
    );
    let _ = stdout.flush();
}

/// Carga las preferencias y aplica el tema (el de `--tema` gana al de config).
fn preparar_temas(args: &Args) {
    let ruta = preferencias::ruta_config(args.config.as_deref());
    let p = preferencias::cargar(&ruta);
    let nombre = args.tema.as_deref().unwrap_or(&p.tema).to_string();
    tema::aplicar_tema(&nombre);
}

/// Construye el estado inicial de la UI según `--abrir` y `--varios`.
fn construir_ui(args: &Args) -> EstadoUI {
    let p = preferencias::prefs();
    let mut ui = EstadoUI::nueva(args.varios, Ventana::desde_minutos(p.ventana_grafica));
    ui.demo_valor = args.demo_valor;
    if let Some(abrir) = &args.abrir {
        match abrir.as_str() {
            "menu" => {
                ui.vista = Vista::Menu;
                ui.menu_inicio = Instant::now() - Duration::from_secs(1);
            }
            "ayuda" => ui.vista = Vista::Ayuda,
            otro => {
                if let Some(pestana) = pestana_opciones(otro) {
                    ui.vista = Vista::Opciones { pestana, sel: 0 };
                }
            }
        }
    }
    ui
}

/// Pestaña de la ventana de opciones que indica `abrir` («opciones»,
/// «opciones:NOMBRE» o «opciones:N», con N el número visible 1–6); `None`
/// si `abrir` no es una orden de abrir opciones.
fn pestana_opciones(abrir: &str) -> Option<usize> {
    let resto = abrir.strip_prefix("opciones")?;
    // Pestaña por nombre o por su número visible (1–6).
    const NOMBRES: [&str; menu::PESTANAS] = ["general", "velocidad", "conversaciones", "maquina", "servidores", "tema"];
    let n = resto.strip_prefix(':').map(|n| n.trim().to_lowercase().replace('á', "a")).unwrap_or_default();
    Some(
        n.parse::<usize>()
            .ok()
            .map(|k| k.saturating_sub(1))
            .or_else(|| NOMBRES.iter().position(|x| *x == n))
            .unwrap_or(0)
            .min(menu::PESTANAS - 1),
    )
}

// ===========================================================================
// Modo captura: un fotograma a un fichero .ans
// ===========================================================================

fn modo_captura(args: Args, ruta: PathBuf) -> Result<(), String> {
    preparar_temas(&args);
    let (servidores, estados) = if args.muestras {
        let (servidores, estados, _vivo) = fuentes_muestras();
        (servidores, estados)
    } else {
        let servidores = seleccionar_servidores(&args)?;
        let estados = fuentes::estados_captura(&servidores);
        (servidores, estados)
    };

    let backend = TestBackend::new(args.ancho, args.alto);
    // TestBackend no puede fallar (su error es `Infallible`).
    let Ok(mut terminal) = Terminal::new(backend);
    let mut ui = construir_ui(&args);
    let Ok(frame) = terminal.draw(|f| ui::dibujar(f, &servidores, &estados, &mut ui));

    let ansi = buffer_a_ansi(frame.buffer);
    std::fs::write(ruta, ansi).map_err(|e| e.to_string())?;
    Ok(())
}

/// Serializa un [`Buffer`] a texto con secuencias ANSI de color verdadero.
fn buffer_a_ansi(buffer: &Buffer) -> String {
    let mut out = String::with_capacity(buffer.content.len() * 12);
    let area = buffer.area;
    for y in area.top()..area.bottom() {
        let mut prev: Option<Style> = None;
        for x in area.left()..area.right() {
            let cell = &buffer[(x, y)];
            let style = cell.style();
            if prev != Some(style) {
                out.push_str("\x1b[0m");
                emitir_estilo(&mut out, &style);
                prev = Some(style);
            }
            out.push_str(cell.symbol());
        }
        out.push('\n');
    }
    out
}

fn emitir_estilo(out: &mut String, style: &Style) {
    if let Some(fg) = style.fg {
        emitir_color(out, fg, true);
    }
    if let Some(bg) = style.bg {
        emitir_color(out, bg, false);
    }
    if style.add_modifier.contains(Modifier::BOLD) {
        out.push_str("\x1b[1m");
    }
    if style.add_modifier.contains(Modifier::DIM) {
        out.push_str("\x1b[2m");
    }
    if style.add_modifier.contains(Modifier::ITALIC) {
        out.push_str("\x1b[3m");
    }
    if style.add_modifier.contains(Modifier::UNDERLINED) {
        out.push_str("\x1b[4m");
    }
}

fn emitir_color(out: &mut String, color: Color, es_fg: bool) {
    let (base, brillante) = if es_fg { (30, 90) } else { (40, 100) };
    match color {
        Color::Reset => {}
        Color::Black => emite_codigo(out, base),
        Color::Red => emite_codigo(out, base + 1),
        Color::Green => emite_codigo(out, base + 2),
        Color::Yellow => emite_codigo(out, base + 3),
        Color::Blue => emite_codigo(out, base + 4),
        Color::Magenta => emite_codigo(out, base + 5),
        Color::Cyan => emite_codigo(out, base + 6),
        Color::Gray => emite_codigo(out, base + 7),
        Color::DarkGray => emite_codigo(out, brillante),
        Color::LightRed => emite_codigo(out, brillante + 1),
        Color::LightGreen => emite_codigo(out, brillante + 2),
        Color::LightYellow => emite_codigo(out, brillante + 3),
        Color::LightBlue => emite_codigo(out, brillante + 4),
        Color::LightMagenta => emite_codigo(out, brillante + 5),
        Color::LightCyan => emite_codigo(out, brillante + 6),
        Color::White => emite_codigo(out, brillante + 7),
        Color::Rgb(r, g, b) => {
            let prefijo = if es_fg { 38 } else { 48 };
            out.push_str(&format!("\x1b[{prefijo};2;{r};{g};{b}m"));
        }
        Color::Indexed(n) => {
            let prefijo = if es_fg { 38 } else { 48 };
            out.push_str(&format!("\x1b[{prefijo};5;{n}m"));
        }
    }
}

fn emite_codigo(out: &mut String, codigo: u8) {
    out.push_str(&format!("\x1b[{codigo}m"));
}

// ===========================================================================
// Modo interactivo
// ===========================================================================

fn modo_interactivo(args: Args) -> Result<(), String> {
    let resultado = modo_interactivo_inner(args);
    restaurar_terminal();
    resultado
}

fn modo_interactivo_inner(args: Args) -> Result<(), String> {
    use crossterm::event::{self, Event};
    use crossterm::terminal::{EnterAlternateScreen, enable_raw_mode};
    use ratatui::backend::CrosstermBackend;

    enable_raw_mode().map_err(|e| e.to_string())?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(stdout, EnterAlternateScreen, crossterm::cursor::Hide).map_err(|e| e.to_string())?;

    preparar_temas(&args);
    let pausa = Arc::new(AtomicBool::new(false));
    let (_servidores_sel, mut fuentes_vivas) = if args.muestras {
        let (servidores, estados, _vivo) = fuentes_muestras();
        (servidores.clone(), FuentesVivas { servidores, estados, gestor: None, pausa: Arc::clone(&pausa) })
    } else {
        let servidores = seleccionar_servidores(&args)?;
        (servidores.clone(), FuentesVivas::nueva(servidores, Arc::clone(&pausa)))
    };
    let _ = _servidores_sel;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| e.to_string())?;
    let mut ui = construir_ui(&args);

    // Foto de servidores/sondeo al abrir opciones: si algo cambia al cerrar,
    // se reconstruyen los hilos sin reiniciar.
    let mut snapshot: (Vec<Servidor>, f64) = (fuentes_vivas.servidores.clone(), preferencias::prefs().sondeo);

    let mut salir = false;
    let mut ultimo_dibujo = Instant::now();
    while !salir {
        // Espera teclas hasta un fotograma; si no llega ninguna, dibuja igual
        // (para las animaciones suaves) cuando toque.
        if event::poll(Duration::from_millis(50)).map_err(|e| e.to_string())?
            && let Ok(Event::Key(key)) = event::read()
        {
            salir = manejar_tecla(key, &mut ui, &mut fuentes_vivas, &pausa, &args, &mut snapshot);
        }

        let periodo = Duration::from_nanos(1_000_000_000 / preferencias::prefs().refresco.max(1) as u64);
        if ultimo_dibujo.elapsed() >= periodo {
            terminal
                .draw(|f| ui::dibujar(f, &fuentes_vivas.servidores, &fuentes_vivas.estados, &mut ui))
                .map_err(|e| e.to_string())?;
            ultimo_dibujo = Instant::now();
        }
    }
    Ok(())
}

/// Fuentes en modo `--muestras`: un único servidor de ejemplo con los JSON de
/// `muestras/`, sin hilos de sondeo.
type MuestrasUI = (Vec<Servidor>, Vec<Arc<Mutex<Estado<Instantanea>>>>, Option<GestorSondeos>);

fn fuentes_muestras() -> MuestrasUI {
    let servidor = Servidor { nombre: "gpu-box".to_string(), ..Servidor::default() };
    let inst = Instantanea::desde_muestras(std::path::Path::new("muestras"));
    let estado =
        Estado { ultimo: Some(inst), ok: true, error: None, desde_ultimo_ok: Instant::now(), fallos_seguidos: 0 };
    (vec![servidor], vec![Arc::new(Mutex::new(estado))], None)
}

/// Elige qué servidores vigilar según la configuración y los argumentos.
fn seleccionar_servidores(args: &Args) -> Result<Vec<Servidor>, String> {
    let cfg = match &args.config {
        Some(ruta) => config::cargar_desde(ruta)?,
        None => config::cargar()?,
    };
    config::seleccionar(&args.servidores, &cfg)
}

/// Procesa una tecla. Devuelve `true` si hay que salir.
fn manejar_tecla(
    key: crossterm::event::KeyEvent,
    ui: &mut EstadoUI,
    fuentes: &mut FuentesVivas,
    pausa: &Arc<AtomicBool>,
    args: &Args,
    snapshot: &mut (Vec<Servidor>, f64),
) -> bool {
    use crossterm::event::{KeyCode, KeyModifiers};

    // Ignora combos con Ctrl/Alt (para no capturar atajos de terminal).
    if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
        return false;
    }

    match ui.vista {
        Vista::Ayuda => {
            if matches!(key.code, KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Esc) {
                ui.vista = Vista::Principal;
            }
            return false;
        }
        Vista::Menu => {
            match key.code {
                KeyCode::Up => ui.menu_sel = ui.menu_sel.saturating_sub(1),
                KeyCode::Down => ui.menu_sel = (ui.menu_sel + 1).min(2),
                KeyCode::Char('m') | KeyCode::Esc => ui.vista = Vista::Principal,
                KeyCode::Char('q') => return true,
                KeyCode::Enter | KeyCode::Char(' ') => match ui.menu_sel {
                    0 => ui.vista = Vista::Opciones { pestana: 0, sel: 0 },
                    1 => ui.vista = Vista::Ayuda,
                    _ => return true,
                },
                _ => {}
            }
            return false;
        }
        Vista::Opciones { pestana, sel } => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter) || key.code == KeyCode::Char('q') {
                // Guardar y aplicar cambios sin reiniciar.
                let ruta = preferencias::ruta_config(args.config.as_deref());
                if !args.muestras {
                    // Solo se reescribe la lista de servidores si la sesión
                    // usa la configuración entera (sin servidores sueltos).
                    let lista = args.servidores.is_empty().then_some(fuentes.servidores.as_slice());
                    preferencias::guardar(&ruta, lista, &preferencias::prefs());
                }
                let nuevo_sondeo = preferencias::prefs().sondeo;
                let iguales = fuentes.servidores.len() == snapshot.0.len()
                    && fuentes.servidores.iter().zip(&snapshot.0).all(|(a, b)| {
                        a.nombre == b.nombre
                            && a.url == b.url
                            && a.motor == b.motor
                            && a.director == b.director
                            && a.chat == b.chat
                    });
                if !iguales || (nuevo_sondeo - snapshot.1).abs() > f64::EPSILON {
                    *snapshot = (fuentes.servidores.clone(), nuevo_sondeo);
                    if !args.muestras {
                        fuentes.reconstruir();
                    }
                }
                ui.vista = Vista::Principal;
                return false;
            }
            // Supr sobre un servidor: confirmar y luego borrar. Cualquier otra
            // tecla cancela un borrado pendiente.
            if pestana == 4 && matches!(key.code, KeyCode::Delete | KeyCode::Backspace) {
                ui.aviso_servidores = None;
                match menu::borrar_servidor(&mut fuentes.servidores, sel, ui.confirmar_borrado.as_deref()) {
                    menu::Supr::Confirmar(nombre) => ui.confirmar_borrado = Some(nombre),
                    menu::Supr::Borrado(nombre) => {
                        ui.confirmar_borrado = None;
                        ui.aviso_servidores =
                            Some(format!("{} «{nombre}»", menu::tr(&preferencias::prefs(), "borrado", "removed")));
                        let n2 = fuentes.servidores.len() + 1;
                        ui.vista = Vista::Opciones { pestana, sel: sel.min(n2.saturating_sub(1)) };
                    }
                    menu::Supr::Ultimo => {
                        ui.aviso_servidores = Some(
                            menu::tr(
                                &preferencias::prefs(),
                                "el último servidor no se borra",
                                "the last server cannot be removed",
                            )
                            .to_string(),
                        );
                    }
                    menu::Supr::Nada => ui.confirmar_borrado = None,
                }
                return false;
            }
            ui.confirmar_borrado = None;
            ui.aviso_servidores = None;
            let temas = tema::listar_temas();
            let n = n_entradas(pestana, fuentes.servidores.len(), temas.len());
            let dir = match key.code {
                KeyCode::Up => -1,
                KeyCode::Down => 1,
                KeyCode::Left => -1,
                KeyCode::Right => 1,
                _ => 0,
            };
            match key.code {
                KeyCode::Up | KeyCode::Down => {
                    let sel = (sel as i64 + i64::from(dir)).clamp(0, n.saturating_sub(1) as i64) as usize;
                    ui.vista = Vista::Opciones { pestana, sel };
                    if pestana == 5 {
                        preview_tema(&temas, sel);
                    }
                }
                KeyCode::Left | KeyCode::Right => {
                    if pestana <= 3 {
                        if let Some(id) = menu::ids_de(pestana).get(sel) {
                            let mut p = preferencias::prefs();
                            menu::aplicar(&mut p, id, dir);
                            preferencias::set_prefs(p);
                        }
                    } else if pestana == 4 {
                        menu::aplicar_servidores(&mut fuentes.servidores, sel, dir);
                        let n2 = n_entradas(4, fuentes.servidores.len(), temas.len());
                        let sel2 = sel.min(n2.saturating_sub(1));
                        ui.vista = Vista::Opciones { pestana: 4, sel: sel2 };
                    } else {
                        let sel2 = (sel as i64 + i64::from(dir > 0)).clamp(0, n.saturating_sub(1) as i64) as usize;
                        ui.vista = Vista::Opciones { pestana, sel: sel2 };
                        preview_tema(&temas, sel2);
                    }
                }
                KeyCode::Tab => {
                    let p = (pestana + 1) % menu::PESTANAS;
                    ui.vista = Vista::Opciones { pestana: p, sel: 0 };
                }
                KeyCode::BackTab => {
                    let p = (pestana + menu::PESTANAS - 1) % menu::PESTANAS;
                    ui.vista = Vista::Opciones { pestana: p, sel: 0 };
                }
                KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                    let idx = (c as u8 - b'1') as usize;
                    if idx < menu::PESTANAS {
                        ui.vista = Vista::Opciones { pestana: idx, sel: 0 };
                    }
                }
                _ => {}
            }
            return false;
        }
        Vista::Principal => {}
    }

    match key.code {
        KeyCode::Char('q') => return true,
        KeyCode::Char('?') => ui.vista = Vista::Ayuda,
        KeyCode::Char('m') | KeyCode::Esc => {
            ui.vista = Vista::Menu;
            ui.menu_sel = 0;
            ui.menu_inicio = Instant::now();
        }
        KeyCode::Char('t') => {
            ui.ventana = match ui.ventana {
                Ventana::Min60 => Ventana::Min5,
                Ventana::Min5 => Ventana::Min15,
                Ventana::Min15 => Ventana::Min60,
            };
        }
        KeyCode::Char('p') => {
            ui.pausa = !ui.pausa;
            pausa.store(ui.pausa, Ordering::Relaxed);
        }
        KeyCode::Char('v') => {
            if fuentes.servidores.len() > 1 {
                ui.varios = !ui.varios;
            }
        }
        KeyCode::Char(c) if ('1'..='5').contains(&c) => {
            let idx = c as usize - '1' as usize;
            ui.ocultos[idx] = !ui.ocultos[idx];
        }
        KeyCode::Tab => {
            if !fuentes.servidores.is_empty() {
                ui.activo = (ui.activo + 1) % fuentes.servidores.len();
            }
        }
        KeyCode::BackTab => {
            if !fuentes.servidores.is_empty() {
                ui.activo = (ui.activo + fuentes.servidores.len() - 1) % fuentes.servidores.len();
            }
        }
        KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right => {
            if ui.varios {
                // En la vista general las flechas mueven la tarjeta activa.
                let paso: i64 = match key.code {
                    KeyCode::Left | KeyCode::Up => -1,
                    _ => 1,
                };
                let n = fuentes.servidores.len();
                let idx = (ui.activo as i64 + paso).rem_euclid(n as i64) as usize;
                ui.activo = idx;
            } else {
                ui.seleccion = ui
                    .seleccion
                    .saturating_sub(match key.code {
                        KeyCode::Up => 1,
                        _ => 0,
                    })
                    .saturating_add(match key.code {
                        KeyCode::Down => 1,
                        _ => 0,
                    });
            }
        }
        KeyCode::Enter | KeyCode::Char(' ') if ui.varios => {
            ui.varios = false; // abrir el servidor seleccionado
        }
        _ => {}
    }
    false
}

/// Nº de entradas de la lista de una pestaña de opciones.
fn n_entradas(pestaña: usize, n_servidores: usize, n_temas: usize) -> usize {
    match pestaña {
        0..=3 => menu::ids_de(pestaña).len(),
        4 => n_servidores + 1,
        _ => n_temas,
    }
}

/// Vista previa en vivo del tema al mover la selección.
fn preview_tema(temas: &[String], sel: usize) {
    if let Some(nombre) = temas.get(sel) {
        tema::aplicar_tema(nombre);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abrir_opciones_por_nombre() {
        assert_eq!(pestana_opciones("opciones:general"), Some(0));
        assert_eq!(pestana_opciones("opciones:velocidad"), Some(1));
        assert_eq!(pestana_opciones("opciones:máquina"), Some(3));
        assert_eq!(pestana_opciones("opciones:tema"), Some(5));
    }

    #[test]
    fn abrir_opciones_por_numero_visible() {
        assert_eq!(pestana_opciones("opciones:1"), Some(0));
        assert_eq!(pestana_opciones("opciones:2"), Some(1));
        assert_eq!(pestana_opciones("opciones:6"), Some(5));
    }

    #[test]
    fn abrir_lo_que_no_es_opciones() {
        assert_eq!(pestana_opciones("menu"), None);
        assert_eq!(pestana_opciones("ayuda"), None);
        // «opciones» sin pestaña: cae en la primera.
        assert_eq!(pestana_opciones("opciones"), Some(0));
    }
}
