// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Soporte de varios servidores para iatop: configuración, selección y
//! sondeo. Librería autocontenida, sin depender del resto de iatop y sin
//! hacer HTTP ella misma.
//!
//! - [`config`]: carga `~/.config/iatop/config.toml` (lo crea con el
//!   servidor de ejemplo si no existe) y elige qué servidores
//!   vigilar según los argumentos de línea de comandos.
//! - [`sondeo`]: sondea cada servidor en su propio hilo y guarda el último
//!   estado conocido de cada uno; un servidor caído no afecta a los demás.

pub mod config;
pub mod sondeo;
