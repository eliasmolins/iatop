// SPDX-License-Identifier: GPL-3.0-or-later
// iatop — created by Elías Molins · https://github.com/eliasmolins/iatop

//! Saneado de lo que llega de los servidores. Un servidor hostil (o roto)
//! podría meter secuencias de escape en un nombre de modelo o de servicio para
//! manipular el terminal; aquí se quitan todos los caracteres de control de
//! cada cadena del JSON antes de que la interfaz lo vea. ratatui ya filtra al
//! pintar, esto es una segunda barrera para el dibujo celda a celda.

use serde_json::Value;

/// Quita los caracteres de control (C0, DEL y C1) de una cadena.
pub fn texto(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// Sanea en sitio todas las cadenas (y claves) de un valor JSON.
pub fn json(v: &mut Value) {
    match v {
        Value::String(s) => {
            if s.chars().any(char::is_control) {
                *s = texto(s);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(json),
        Value::Object(o) => {
            if o.keys().any(|k| k.chars().any(char::is_control)) {
                let viejo = std::mem::take(o);
                for (k, val) in viejo {
                    o.insert(texto(&k), val);
                }
            }
            o.values_mut().for_each(json);
        }
        _ => {}
    }
}

/// Parsea JSON y lo sanea; después lo convierte al tipo pedido.
pub fn parsear<T: serde::de::DeserializeOwned>(crudo: &str) -> Result<T, String> {
    let mut v: Value = serde_json::from_str(crudo).map_err(|e| e.to_string())?;
    json(&mut v);
    serde_json::from_value(v).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quita_escapes_de_terminal() {
        let v: Value = parsear(r#"{"modelo":"qwen\u001b[2J\u001b]0;pwned\u0007","x\u009bk":["a\u0000b"]}"#).unwrap();
        assert_eq!(v["modelo"], "qwen[2J]0;pwned");
        assert_eq!(v["xk"][0], "ab");
    }
}
