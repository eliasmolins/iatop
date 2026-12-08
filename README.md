<div align="center">

# ◆ iatop

### `htop` for your AI servers 🧠⚡

**A beautiful, blazing-fast terminal monitor for local LLM inference** — llama.cpp, vLLM and Ollama.
Watch tokens fly, conversations fill their context, GPUs heat up and queues drain —
on one machine or a whole fleet, live, from any terminal.

[![License: GPL v3](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/built%20with-Rust%20🦀-orange.svg)](https://www.rust-lang.org)
[![ratatui](https://img.shields.io/badge/TUI-ratatui-8b5cf6.svg)](https://ratatui.rs)
![Status](https://img.shields.io/badge/version-0.3.1-f59e0b.svg)

[English](README.md) · [Español](README.es.md)

<img src="docs/screenshot.png" alt="iatop showing live tokens per second, four 1M-token conversations, hardware meters and a job queue" width="900">

</div>

---

## ✨ Why iatop?

Running your own models is wonderful — until you want to know *what is actually happening*.
Is it reading the prompt or writing? How fast? How much of that 1M-token context is used? Is the GPU melting? 🔥

`iatop` answers all of that **at a glance**, in a single native binary, with the polish of the tools you love
(`btop`, `bat`, `fzf`) and none of the setup of a Grafana stack.

| | |
|---|---|
| ⚡ **Live speed** | Smooth solid graphs of *writing* and *reading* tokens/s (block, braille or line), with big digits for the current value, peak and average. |
| 💬 **Every conversation** | One row per slot: state (writing · reading · idle · free), live tok/s, tokens written, and a segmented context bar *cache │ prompt │ written* over the full window. |
| 🌡️ **The machine** | CPU, GPU, RAM (model vs. rest of the system), temperatures and power — htop-style meters with true-colour gradients. For a server on the same machine iatop reads them straight from Linux (`/proc`, `/sys`; AMD GPUs through `amdgpu`, NVIDIA GPUs through `nvidia-smi`). |
| 🌐 **A whole fleet** | Monitor many servers from your laptop: tabs per server, a green/red connection dot, and an overview of all of them with `v`. |
| 🧾 **Last answer & totals** | Time to first token, prompt and generation speed, tokens read/written, cache hit rate. |
| 🏭 **Queues & services** | See what else is running next to the model and what is waiting for its turn. |
| 🎨 **Themes & options** | Seven themes (dark, light, btop, Nord, Dracula, high contrast, mono), English and Spanish, and an in-app options menu (`Esc`) that saves to your config. |
| 🪶 **Tiny & native** | One Rust binary. No Python, no Node, no daemon. Starts instantly, sips CPU. |
| 🛡️ **Read-only by design** | `iatop` only ever sends `GET` requests. It cannot stop, start or change anything on your servers. |

---

## 🚀 Quick start

```bash
# Prebuilt binary (Linux x86_64 / aarch64), installed to ~/.local/bin
curl -fsSL https://raw.githubusercontent.com/eliasmolins/iatop/main/install.sh | sh

# …or build from source (Rust 1.88+)
cargo install --git https://github.com/eliasmolins/iatop

# Run it
iatop --url http://localhost:8080   # llama.cpp, vLLM or Ollama: detected
iatop --url http://localhost:11434  # e.g. Ollama
iatop                               # every server in your config
iatop gpu-box                       # just one of them
```

iatop **detects the engine** from the endpoints the server answers; set `motor = "vllm"` (or `--motor vllm`) to skip
the guess. What each engine can show:

- 🦙 **llama.cpp / halogen** — everything: live speed, one row per slot with its context, last answer, totals.
  Start `llama-server` with `--metrics` (and keep `/slots` enabled, the default).
- 🚀 **vLLM** — live speed, one row per running request, last answer (averaged from vLLM's per-request histograms),
  totals and prefix-cache hit rate. vLLM does not expose each request's context, so rows have no context bar.
- 🐑 **Ollama** — loaded models with their memory, GPU/CPU split, context and unload time. Ollama publishes no token
  counters, so instead of tokens/s the top panel shows the machine's CPU and GPU usage (when Ollama runs locally).

> 💡 The first run creates `~/.config/iatop/config.toml` with a commented example. Edit it and you're done.

---

## 🔌 Supported engines

| Engine | What iatop reads | Status |
|---|---|---|
| 🦙 **llama.cpp** `llama-server` | `/props`, `/slots`, `/metrics` | ✅ |
| ⚡ **halogen** and other llama.cpp-compatible servers | `/props`, `/slots`, `/metrics` (+ optional live bridge) | ✅ |
| 🚀 **vLLM** `vllm serve` | `/v1/models`, `/version`, `/metrics` | ✅ |
| 🐑 **Ollama** | `/api/version`, `/api/ps` | ✅ |
| 🎛️ **Director API** (modes, job queue, services) | `/api/estado`, `/api/chat` | ✅ |

<div align="center"><img src="docs/engines.png" alt="iatop overview with a vLLM server (live tokens per second, running requests) and an Ollama server (CPU usage and loaded models)" width="900"></div>

Missing yours? Engines are small, self-contained adapters — see [Contributing](#-contributing). 💛

---

## ⚙️ Configuration

`~/.config/iatop/config.toml` (or `$XDG_CONFIG_HOME/iatop/config.toml`):

```toml
# One block per server. Order = tab order (keys 1–9).

[[servidor]]
nombre = "local"                        # the name shown on the tab
url    = "http://localhost:8080"        # a llama-server (or compatible)

[[servidor]]
nombre = "gpu-box"
url    = "http://192.0.2.10:8000"
motor  = "vllm"                         # optional: llama.cpp, vllm or ollama

[[servidor]]
nombre = "ollama"
url    = "http://localhost:11434"

# A server behind a director API (modes, job queue, services):
# [[servidor]]
# nombre   = "studio"
# director = "http://studio:7575"
# chat     = "http://studio:8732"      # optional: live per-conversation bridge
```

Keys are in Spanish (`servidor`, `nombre`) because that is where iatop was born; `[preferencias]` is written for you
by the options menu.

Every server is polled in its **own thread**: a server that is down shows a red dot and
*“offline · retrying”*, and never slows down the others. Retries back off gently (up to 10 s). 🔁

A syntax error tells you the exact line and what is missing — no stack traces. 🙂

---

## ⌨️ Keys

| Key | Action |
|---|---|
| `q` | quit |
| `Esc` / `m` | menu: options, help, quit |
| `Tab` / `Shift+Tab` | switch server |
| `v` | overview of all servers 🗺️ (`Enter` opens one) |
| `1`–`5` | hide / show a panel |
| `t` | graph window: 1 min ⇄ 5 min |
| `↑` `↓` | select a conversation |
| `p` | pause / resume |
| `?` | help: colour legend and where every number comes from |

<div align="center"><img src="docs/menu.png" alt="iatop menu" width="640"></div>

---

## 🎨 Reading the screen

```text
● 1  writing    98.4 tok/s   3,289  ████████████▓▓▓▓▓▓▓░░░░░░░░░░░░░░   41 k / 1 M   3.9 %
     │          │            │      │           │      │                │
     state      live speed   tokens cache       prompt written          used / window
```

| Colour | Meaning |
|---|---|
| 🟡 amber | writing — tokens being generated |
| 🔵 sky blue | reading — the prompt being processed |
| 🟢 green | healthy / running / connected |
| ⚪ grey | idle — the conversation keeps its context, ready to resume instantly |
| 🔴 red | offline or too hot |

> 🧠 **About the cache:** most engines never expire a conversation's cache by *time*. It is only lost when
> space runs out (the least recently used one goes first) or when the engine restarts. Keep an eye on the
> free space, not on the clock.

---

## 🧪 Screenshots without a screen

Two flags make `iatop` easy to test, document and hack on:

```bash
iatop --muestras                          # bundled sample data, no network needed
iatop --captura frame.ans --ancho 160 --alto 48   # render one frame to an ANSI file and exit
```

`scripts/capture.sh shot.png 160 48 --muestras` renders it in a real terminal inside a virtual X display — perfect for CI
and for checking that the design looks exactly as intended. 📸

---

## 🏗️ How it works

```mermaid
flowchart LR
    subgraph Servers
      A[gpu-box<br/>llama-server]
      B[studio<br/>halogen + director]
    end
    A -- GET every 0.5–2 s --> P1[poller thread]
    B -- GET every 0.5–2 s --> P2[poller thread]
    P1 --> S[(shared state)]
    P2 --> S
    S --> UI[ratatui renderer<br/>~10 fps]
    UI --> T[your terminal ✨]
```

- 🧵 Network never touches the render loop: the UI stays fluid even when a server hangs.
- 🧯 Panic-safe: your terminal is always restored, even if something goes wrong.
- 🧼 Every string coming from a server is stripped of control characters before it is drawn, so a hostile
  server cannot inject escape sequences into your terminal.

---

## 🤝 Contributing

Contributions are very welcome — new engines, themes, translations, bug reports. 💛

1. `cargo build` · `cargo test --workspace` · `cargo clippy --workspace --all-targets -- -D warnings` · `cargo fmt`
2. Keep it read-only and dependency-light.
3. Attach a `--captura` screenshot to UI changes.

New engine? Implement one small adapter that turns the server's endpoints into iatop's common model
(speed, slots, hardware, queue) — `src/llamacpp.rs` is a good template — and add a test with a real response.

---

## 📜 License & attribution

`iatop` is free software: **GPL-3.0-or-later**. You may use, study, share and improve it; if you distribute it
(modified or not), you must share the source under the same licence.

As allowed by section 7(b) of the GPL-3.0, **the author attribution must be preserved** in any copy or derivative
work — in the source headers, the `NOTICE` file and the `--version` output:

> **iatop** — created by **Elías Molins** · [github.com/eliasmolins](https://github.com/eliasmolins)

If iatop helps your research or your project, please cite it — GitHub's *“Cite this repository”* button uses
[`CITATION.cff`](CITATION.cff). 🙏

<div align="center">

---

Made with 🦀, ☕ and a lot of tokens per second by **Elías Molins**.

⭐ If iatop makes your terminal happier, a star makes the author happier.

</div>
