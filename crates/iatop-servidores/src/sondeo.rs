// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Sondeo de servidores: un hilo por servidor que llama periódicamente a una
//! función proporcionada por quien usa la librería y guarda el resultado en
//! un estado compartido. El módulo no hace HTTP él mismo: es genérico sobre
//! el tipo de resultado `T`. Un servidor caído no afecta a los demás.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::Servidor;

/// Espera máxima entre sondeos cuando hay fallos seguidos (backoff suave).
const BACKOFF_MAX: Duration = Duration::from_secs(10);

/// Estado compartido de un servidor, leído y actualizado bajo `Mutex`.
#[derive(Debug, Clone)]
pub struct Estado<T> {
    /// Resultado del último sondeo correcto; se conserva también tras un
    /// fallo, para que la interfaz pueda mostrar el último dato conocido.
    /// `None` si nunca ha habido un sondeo correcto.
    pub ultimo: Option<T>,
    /// Si el último sondeo fue correcto.
    pub ok: bool,
    /// Mensaje del último fallo; `None` si el último sondeo fue correcto.
    pub error: Option<String>,
    /// Instante del último sondeo correcto; se inicializa al crear el estado.
    pub desde_ultimo_ok: Instant,
    /// Número de fallos seguidos (se reinicia a 0 al acertar).
    pub fallos_seguidos: u32,
}

/// Gestor del sondeo: arranca un hilo por servidor y los detiene limpiamente.
pub struct Sondeo<T> {
    hilos: Vec<JoinHandle<()>>,
    parar: Arc<AtomicBool>,
    estados: Vec<Arc<Mutex<Estado<T>>>>,
}

impl<T> Sondeo<T>
where
    T: Send + 'static,
{
    /// Arranca el sondeo de cada servidor en su propio hilo: llama a
    /// `sondear` cada `intervalo` y guarda el resultado en el estado
    /// compartido de ese servidor. Si un sondeo falla, el siguiente se
    /// retrasa con un backoff suave (hasta 10 s).
    pub fn nuevo<F>(servidores: &[Servidor], intervalo: Duration, sondear: F) -> Self
    where
        F: Fn(&Servidor) -> Result<T, String> + Send + Sync + 'static,
    {
        let parar = Arc::new(AtomicBool::new(false));
        let sondear = Arc::new(sondear);
        let mut hilos = Vec::with_capacity(servidores.len());
        let mut estados = Vec::with_capacity(servidores.len());

        for servidor in servidores {
            let estado = Arc::new(Mutex::new(Estado {
                ultimo: None,
                ok: false,
                error: None,
                desde_ultimo_ok: Instant::now(),
                fallos_seguidos: 0,
            }));
            let hilo = thread::spawn({
                let sondear = Arc::clone(&sondear);
                let parar = Arc::clone(&parar);
                let estado = Arc::clone(&estado);
                let servidor = servidor.clone();
                move || bucle(sondear, servidor, estado, parar, intervalo)
            });
            hilos.push(hilo);
            estados.push(estado);
        }

        Self { hilos, parar, estados }
    }

    /// Estado compartido del servidor en `indice` (clon del `Arc`, para que
    /// la interfaz pueda leerlo en cualquier momento).
    pub fn estado(&self, indice: usize) -> Option<Arc<Mutex<Estado<T>>>> {
        self.estados.get(indice).cloned()
    }

    /// Número de servidores sondeados.
    pub fn num_servidores(&self) -> usize {
        self.estados.len()
    }

    /// Pide la parada limpia: avisa a los hilos y espera a que terminen.
    pub fn parar(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
        unir_hilos(&mut self.hilos);
    }
}

impl<T> Drop for Sondeo<T> {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::SeqCst);
        unir_hilos(&mut self.hilos);
    }
}

/// Une y descarta los hilos (esperando su fin).
fn unir_hilos(hilos: &mut Vec<JoinHandle<()>>) {
    for hilo in hilos.drain(..) {
        let _ = hilo.join();
    }
}

/// Bucle de un servidor: sondea, actualiza el estado y espera, con backoff
/// suave si falla. Termina cuando `parar` se activa.
fn bucle<T, F>(
    sondear: Arc<F>,
    servidor: Servidor,
    estado: Arc<Mutex<Estado<T>>>,
    parar: Arc<AtomicBool>,
    intervalo: Duration,
) where
    T: Send + 'static,
    F: Fn(&Servidor) -> Result<T, String> + Send + Sync + 'static,
{
    let mut fallos = 0u32;
    while !parar.load(Ordering::SeqCst) {
        match sondear(&servidor) {
            Ok(valor) => {
                let mut est = estado.lock().unwrap_or_else(|e| e.into_inner());
                est.ultimo = Some(valor);
                est.ok = true;
                est.error = None;
                est.desde_ultimo_ok = Instant::now();
                est.fallos_seguidos = 0;
                fallos = 0;
            }
            Err(e) => {
                fallos = fallos.saturating_add(1);
                let mut est = estado.lock().unwrap_or_else(|e| e.into_inner());
                est.ok = false;
                est.error = Some(e);
                est.fallos_seguidos = fallos;
            }
        }
        if parar.load(Ordering::SeqCst) {
            break;
        }
        esperar(&parar, espera_con_backoff(intervalo, fallos));
    }
}

/// Espera antes del siguiente sondeo: el intervalo normal si todo va bien; si
/// hay fallos, backoff exponencial suave (duplica el intervalo por fallo,
/// con tope de 10 s y sin bajar nunca del intervalo configurado).
fn espera_con_backoff(intervalo: Duration, fallos: u32) -> Duration {
    if fallos == 0 {
        return intervalo;
    }
    let tope = BACKOFF_MAX.max(intervalo);
    let escala = 2u32.saturating_pow(fallos.min(10));
    intervalo.saturating_mul(escala).min(tope)
}

/// Duerme `dur` pero se despierta antes si `parar` se activa (revisa el
/// flag cada 50 ms), para que la parada sea limpia y sin esperas largas.
fn esperar(parar: &AtomicBool, dur: Duration) {
    const PASO: Duration = Duration::from_millis(50);
    let mut restante = dur;
    while restante > Duration::ZERO && !parar.load(Ordering::SeqCst) {
        thread::sleep(restante.min(PASO));
        restante = restante.saturating_sub(PASO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn servidor(nombre: &str) -> Servidor {
        Servidor {
            nombre: nombre.to_string(),
            director: format!("http://{nombre}:7575"),
            chat: None,
            url: None,
            motor: None,
        }
    }

    /// Espera a que `cond` sea cierto o al máximo `max` (falla el test).
    fn esperar_hasta<F: Fn() -> bool>(cond: F, max: Duration) {
        let inicio = Instant::now();
        while !cond() {
            assert!(inicio.elapsed() < max, "tiempo agotado esperando la condición");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn falla_y_luego_acierta() {
        let intentos = Arc::new(AtomicUsize::new(0));
        let contador = Arc::clone(&intentos);
        let mut sondeo = Sondeo::nuevo(&[servidor("t")], Duration::from_millis(10), move |_| {
            let n = contador.fetch_add(1, Ordering::SeqCst);
            if n < 3 { Err("fallo simulado".to_string()) } else { Ok(42) }
        });
        let estado = sondeo.estado(0).expect("debería haber un estado");

        // Los primeros intentos fallan: el estado lo refleja…
        esperar_hasta(|| intentos.load(Ordering::SeqCst) >= 3, Duration::from_secs(5));
        {
            let est = estado.lock().unwrap();
            assert!(!est.ok);
            assert_eq!(est.error.as_deref(), Some("fallo simulado"));
            assert!(est.fallos_seguidos >= 3);
            assert!(est.ultimo.is_none());
        }

        // …y el sondeo se recupera cuando la función vuelve a acertar.
        esperar_hasta(|| estado.lock().unwrap().ok, Duration::from_secs(5));
        {
            let est = estado.lock().unwrap();
            assert_eq!(est.ultimo, Some(42));
            assert!(est.error.is_none());
            assert_eq!(est.fallos_seguidos, 0);
        }

        sondeo.parar();
    }

    #[test]
    fn un_servidor_caido_no_afecta_a_otros() {
        let servidores = [servidor("malo"), servidor("bueno")];
        let mut sondeo = Sondeo::nuevo(&servidores, Duration::from_millis(10), |s| {
            if s.nombre == "malo" { Err("caído".to_string()) } else { Ok("vivo".to_string()) }
        });

        esperar_hasta(|| sondeo.estado(1).unwrap().lock().unwrap().ok, Duration::from_secs(5));
        let estado_malo = sondeo.estado(0).unwrap();
        let malo = estado_malo.lock().unwrap();
        assert!(!malo.ok);
        assert!(malo.error.is_some());
        drop(malo);
        drop(estado_malo);

        sondeo.parar();
    }

    #[test]
    fn parada_limpia_termina_rapido() {
        // Con un intervalo enorme, el hilo queda dormido; parar() debe
        // despertarlo y unirlo sin esperas largas.
        let mut sondeo = Sondeo::nuevo(&[servidor("t")], Duration::from_secs(3600), |_| Ok(1u8));
        thread::sleep(Duration::from_millis(50));

        let inicio = Instant::now();
        sondeo.parar();
        assert!(inicio.elapsed() < Duration::from_secs(2), "parar() tardó demasiado");
    }

    #[test]
    fn backoff_suave_con_tope() {
        let i = Duration::from_secs(1);
        assert_eq!(espera_con_backoff(i, 0), i);
        assert_eq!(espera_con_backoff(i, 1), Duration::from_secs(2));
        assert_eq!(espera_con_backoff(i, 3), Duration::from_secs(8));
        assert_eq!(espera_con_backoff(i, 4), Duration::from_secs(10));
        assert_eq!(espera_con_backoff(i, 100), Duration::from_secs(10));
        // Nunca baja del intervalo configurado, aunque el tope sea menor.
        let grande = Duration::from_secs(30);
        assert_eq!(espera_con_backoff(grande, 5), grande);
    }
}
