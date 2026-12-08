<div align="center">

# ◆ iatop

### El `htop` de tus servidores de IA 🧠⚡

**Un monitor de terminal precioso y rapidísimo para modelos de lenguaje locales**: llama.cpp, vLLM y Ollama.
Mira volar los tokens, cómo se llena el contexto de cada conversación, cómo se calienta la GPU y cómo avanza la cola —
en una máquina o en toda una flota, en vivo, desde cualquier terminal.

[![Licencia: GPL v3](https://img.shields.io/badge/licencia-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/hecho%20con-Rust%20🦀-orange.svg)](https://www.rust-lang.org)
[![ratatui](https://img.shields.io/badge/TUI-ratatui-8b5cf6.svg)](https://ratatui.rs)
![Versión](https://img.shields.io/badge/versión-0.3.2-f59e0b.svg)

[English](README.md) · [Español](README.es.md)

<img src="docs/screenshot.es.png" alt="iatop mostrando tokens por segundo en vivo, cuatro conversaciones de 1M de contexto, medidores de hardware y una cola de trabajos" width="900">

</div>

---

## ✨ ¿Por qué iatop?

Tener tus propios modelos es maravilloso… hasta que quieres saber *qué está pasando de verdad*.
¿Está leyendo el prompt o escribiendo? ¿A qué velocidad? ¿Cuánto de ese millón de tokens de contexto lleva usado?
¿Se está derritiendo la GPU? 🔥

`iatop` responde a todo eso **de un vistazo**, en un único binario nativo, con el acabado de las herramientas que te
encantan (`btop`, `bat`, `fzf`) y sin montar un Grafana.

| | |
|---|---|
| ⚡ **Velocidad en vivo** | Gráficas sólidas y suaves de tokens/s *escribiendo* y *leyendo* (bloques, braille o línea), con dígitos grandes para el valor actual, el pico y la media. |
| 💬 **Cada conversación** | Una fila por conversación: estado (escribiendo · leyendo · en reposo · libre), tok/s en vivo, tokens escritos y una barra de contexto por tramos *caché │ prompt │ escrito* sobre la ventana completa. |
| 🌡️ **La máquina** | CPU, GPU, RAM (el modelo frente al resto del sistema), temperaturas y potencia, con medidores estilo htop en degradado de color verdadero. Si el servidor está en la misma máquina, iatop los lee directamente de Linux (`/proc`, `/sys`; GPUs AMD con `amdgpu` y NVIDIA con `nvidia-smi`). |
| 🌐 **Toda la flota** | Vigila muchos servidores desde tu portátil: una pestaña por servidor, un punto verde o rojo de conexión y una vista general de todos con `v`. |
| 🧾 **Última respuesta y totales** | Tiempo hasta el primer token, velocidad de lectura y escritura, tokens leídos y escritos, aciertos de caché. |
| 🏭 **Colas y servicios** | Qué más corre junto al modelo y qué espera su turno. |
| 🎨 **Temas y opciones** | Siete temas (oscuro, claro, btop, Nord, Dracula, alto contraste, monocromo), español e inglés, y un menú de opciones (`Esc`) que se guarda en tu configuración. |
| 🪶 **Ligero y nativo** | Un solo binario de Rust. Sin Python, sin Node, sin demonios. Arranca al instante y apenas gasta CPU. |
| 🛡️ **Solo lectura, por diseño** | `iatop` solo hace peticiones `GET`. No puede parar, arrancar ni cambiar nada en tus servidores. |

---

## 🚀 Empezar en un minuto

```bash
# Binario listo (Linux x86_64 / aarch64), se instala en ~/.local/bin
curl -fsSL https://raw.githubusercontent.com/eliasmolins/iatop/main/install.sh | sh

# …o compilarlo desde el código (Rust 1.88+)
cargo install --git https://github.com/eliasmolins/iatop

# Y a mirar
iatop --url http://localhost:8080   # llama.cpp, vLLM u Ollama: se detecta
iatop --url http://localhost:11434  # p. ej. Ollama
iatop                               # todos los servidores de tu configuración
iatop gpu-box                       # solo uno
```

iatop **detecta el motor** por las rutas que responde el servidor; con `motor = "vllm"` (o `--motor vllm`) te ahorras
la detección. Qué puede mostrar cada uno:

- 🦙 **llama.cpp / halogen**: todo, velocidad en vivo, una fila por conversación con su contexto, última respuesta y
  totales. Arranca `llama-server` con `--metrics` (y deja `/slots` activo, como viene).
- 🚀 **vLLM**: velocidad en vivo, una fila por petición en curso, última respuesta (media de los histogramas por
  petición de vLLM), totales y aciertos de la caché de prefijos. vLLM no publica el contexto de cada petición, así que
  las filas no llevan barra de contexto.
- 🐑 **Ollama**: modelos cargados con su memoria, reparto GPU/CPU, contexto y hora de descarga. Ollama no publica
  contadores de tokens, así que en lugar de tokens/s el panel de arriba muestra el uso de CPU y GPU de la máquina
  (cuando Ollama corre en local).

> 💡 La primera vez crea `~/.config/iatop/config.toml` con un ejemplo comentado. Lo editas y listo.

---

## 🔌 Motores compatibles

| Motor | Qué lee iatop | Estado |
|---|---|---|
| 🦙 **llama.cpp** `llama-server` | `/props`, `/slots`, `/metrics` | ✅ |
| ⚡ **halogen** y otros servidores compatibles con llama.cpp | `/props`, `/slots`, `/metrics` (+ puente opcional en vivo) | ✅ |
| 🚀 **vLLM** `vllm serve` | `/v1/models`, `/version`, `/metrics` | ✅ |
| 🐑 **Ollama** | `/api/version`, `/api/ps` | ✅ |
| 🎛️ **API de director** (modos, cola de trabajos, servicios) | `/api/estado`, `/api/chat` | ✅ |

<div align="center"><img src="docs/engines.png" alt="vista general de iatop con un servidor vLLM (tokens por segundo en vivo, peticiones en curso) y uno de Ollama (uso de CPU y modelos cargados)" width="900"></div>

¿Falta el tuyo? Cada motor es un adaptador pequeño e independiente: mira [Contribuir](#-contribuir). 💛

---

## ⚙️ Configuración

`~/.config/iatop/config.toml` (o `$XDG_CONFIG_HOME/iatop/config.toml`):

```toml
# Un bloque por servidor. El orden es el de las pestañas (teclas 1–9).

[[servidor]]
nombre = "local"                        # el nombre de la pestaña
url    = "http://localhost:8080"        # un llama-server (o compatible)

[[servidor]]
nombre = "gpu-box"
url    = "http://192.0.2.10:8000"
motor  = "vllm"                         # opcional: llama.cpp, vllm u ollama

[[servidor]]
nombre = "ollama"
url    = "http://localhost:11434"

# Un servidor con API de director (modos, cola de trabajos, servicios):
# [[servidor]]
# nombre   = "estudio"
# director = "http://estudio:7575"
# chat     = "http://estudio:8732"     # opcional: puente en vivo por conversación
```

La sección `[preferencias]` la escribe el menú de opciones por ti.

Cada servidor se consulta en **su propio hilo**: uno caído muestra un punto rojo y *«sin conexión · reintentando»*, y
nunca frena a los demás. Los reintentos se espacian con suavidad (hasta 10 s). 🔁

Si hay un error de sintaxis te dice la línea exacta y qué falta, sin volcados ilegibles. 🙂

---

## ⌨️ Teclas

| Tecla | Qué hace |
|---|---|
| `q` | salir |
| `Esc` / `m` | menú: opciones, ayuda, salir |
| `Tab` / `Mayús+Tab` | cambiar de servidor |
| `v` | vista general de todos los servidores 🗺️ (`Intro` abre uno) |
| `1`–`5` | ocultar / mostrar un panel |
| `t` | ventana de la gráfica: 1 min ⇄ 5 min |
| `↑` `↓` | elegir una conversación |
| `p` | pausar / seguir |
| `?` | ayuda: leyenda de colores y de dónde sale cada número |

<div align="center"><img src="docs/menu.png" alt="menú de iatop" width="640"></div>

---

## 🎨 Cómo leer la pantalla

```text
● 1  escribiendo  98.4 tok/s   3,289  ████████████▓▓▓▓▓▓▓░░░░░░░░░░░░░░   41 k / 1 M   3.9 %
     │            │            │      │           │      │                │
     estado       velocidad    tokens caché       prompt escrito          usado / ventana
```

| Color | Significa |
|---|---|
| 🟡 ámbar | escribiendo: tokens que se generan |
| 🔵 azul cielo | leyendo: el prompt que se procesa |
| 🟢 verde | todo bien / en marcha / conectado |
| ⚪ gris | en reposo: la conversación conserva su contexto y sigue al instante |
| 🔴 rojo | sin conexión o demasiado caliente |

> 🧠 **Sobre la caché:** casi ningún motor caduca la caché de una conversación *por tiempo*. Solo se pierde cuando falta
> sitio (sale primero la usada hace más tiempo) o cuando el motor se reinicia. Mira el sitio libre, no el reloj.

---

## 🧪 Capturas sin pantalla

Dos opciones hacen que `iatop` sea fácil de probar, documentar y mejorar:

```bash
iatop --muestras                                   # datos de ejemplo incluidos, sin red
iatop --captura fotograma.ans --ancho 160 --alto 48   # dibuja un fotograma en un archivo ANSI y sale
```

`scripts/capture.sh captura.png 160 48 --muestras` lo pinta en un terminal de verdad dentro de una pantalla X virtual: ideal
para la integración continua y para comprobar que el diseño se ve exactamente como debe. 📸

---

## 🏗️ Cómo funciona

```mermaid
flowchart LR
    subgraph Servidores
      A[gpu-box<br/>llama-server]
      B[estudio<br/>halogen + director]
    end
    A -- GET cada 0.5–2 s --> P1[hilo de sondeo]
    B -- GET cada 0.5–2 s --> P2[hilo de sondeo]
    P1 --> S[(estado compartido)]
    P2 --> S
    S --> UI[dibujo con ratatui<br/>~10 fps]
    UI --> T[tu terminal ✨]
```

- 🧵 La red nunca toca el bucle de dibujo: la interfaz va fluida aunque un servidor se cuelgue.
- 🧯 A prueba de fallos: tu terminal siempre se restaura, pase lo que pase.
- 🧼 Todo texto que llega de un servidor se limpia de caracteres de control antes de pintarlo, así que un servidor
  malicioso no puede colar secuencias de escape en tu terminal.

---

## 🤝 Contribuir

Las contribuciones son muy bienvenidas: motores nuevos, temas, traducciones, avisos de fallos. 💛

1. `cargo build` · `cargo test --workspace` · `cargo clippy --workspace --all-targets -- -D warnings` · `cargo fmt`
2. Que siga siendo de solo lectura y con pocas dependencias.
3. Adjunta una captura `--captura` en los cambios de interfaz.

¿Un motor nuevo? Implementa un adaptador pequeño que convierta los datos del servidor al modelo común de iatop
(velocidad, conversaciones, hardware, cola) —`src/llamacpp.rs` sirve de plantilla— y añade un test con una respuesta real.

---

## 📜 Licencia y autoría

`iatop` es software libre: **GPL-3.0-or-later**. Puedes usarlo, estudiarlo, compartirlo y mejorarlo; si lo distribuyes
(modificado o no), debes compartir el código con la misma licencia.

Como permite la sección 7(b) de la GPL-3.0, **la autoría debe conservarse** en cualquier copia u obra derivada: en las
cabeceras del código, en el archivo `NOTICE` y en la salida de `--version`:

> **iatop** — creado por **Elías Molins** · [github.com/eliasmolins](https://github.com/eliasmolins)

Si iatop te ayuda en tu investigación o en tu proyecto, por favor cítalo: el botón *«Cite this repository»* de GitHub
usa [`CITATION.cff`](CITATION.cff). 🙏

<div align="center">

---

Hecho con 🦀, ☕ y muchos tokens por segundo por **Elías Molins**.

⭐ Si iatop alegra tu terminal, una estrella alegra a su autor.

</div>
