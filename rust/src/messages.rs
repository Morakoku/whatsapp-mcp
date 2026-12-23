//! messages - mensajes de un chat por campos (autor, hora, texto, estado) y lo que se
//! deduce de ellos: qué hay de nuevo desde la última lectura y si alguien pide la baja.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::util::fold;

/// Separa el texto legible de sus campos en la respuesta interna de una lectura.
pub const FIELDS_MARK: char = '\u{1e}';

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Msg {
    /// `yo`, `contacto` o nada si no se puede saber.
    pub autor: Option<String>,
    /// Quién escribe, en los grupos (solo WhatsApp Web).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nombre: Option<String>,
    /// Fecha AAAA-MM-DD (solo WhatsApp Web la muestra).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fecha: Option<String>,
    pub hora: Option<String>,
    pub texto: String,
    /// `enviado`, `entregado` o `leído` (solo mensajes propios).
    pub estado: Option<String>,
}

impl Msg {
    pub fn is_incoming(&self) -> bool {
        self.autor.as_deref() == Some("contacto")
    }
    fn fingerprint(&self) -> String {
        // FNV-1a: guarda por dónde iba la lectura sin guardar el mensaje.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in format!(
            "{}{}|{}",
            self.fecha.as_deref().unwrap_or(""),
            self.hora.as_deref().unwrap_or(""),
            fold(&self.texto)
        )
        .bytes()
        {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
        format!("{h:x}")
    }
}

/// Estado de entrega a partir de la etiqueta de WhatsApp.
pub fn receipt(label: &str) -> Option<&'static str> {
    match label
        .trim_matches(|c: char| !c.is_alphabetic())
        .to_lowercase()
        .as_str()
    {
        "sent" | "enviado" => Some("enviado"),
        "delivered" | "entregado" => Some("entregado"),
        "read" | "seen" | "leído" | "leido" | "visto" => Some("leído"),
        _ => None,
    }
}

/// Separa el nombre accesible de una burbuja: texto, hora y estado.
pub fn parse(label: &str) -> Msg {
    // wa.ps1 añade el estado como "[recibo: Delivered]".
    let label = label.replace("[recibo:", "");
    let mut words: Vec<&str> = label.split_whitespace().collect();
    let mut msg = Msg::default();
    if let Some(r) = words.last().and_then(|w| receipt(w)) {
        // "Leído" suelto al final solo es un estado si va detrás de la hora.
        if words.len() > 1 && has_clock(&words[..words.len() - 1]) {
            msg.estado = Some(r.to_string());
            words.pop();
        }
    }
    if let Some(i) = clock_at_end(&words) {
        msg.hora = Some(words[i..].join(" "));
        words.truncate(i);
    }
    msg.texto = words.join(" ");
    msg
}

fn is_clock(w: &str) -> bool {
    let Some((h, m)) = w.split_once(':') else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    h.len() <= 2 && digits(h) && m.len() == 2 && digits(m)
}

/// Posición de la hora final ("4:15", "4:15 PM", "4:15 p. m."), si la hay.
fn clock_at_end(words: &[&str]) -> Option<usize> {
    let i = words.iter().rposition(|w| is_clock(w))?;
    let tail: String = words[i + 1..].concat().to_lowercase().replace('.', "");
    matches!(tail.as_str(), "" | "am" | "pm").then_some(i)
}

fn has_clock(words: &[&str]) -> bool {
    clock_at_end(words).is_some()
}

/// Texto y campos de una lectura. La vía de PowerShell solo da texto: se deducen de él.
pub fn split_output(raw: &str) -> (String, Vec<Msg>) {
    if let Some((text, json)) = raw.split_once(FIELDS_MARK) {
        if let Ok(list) = serde_json::from_str(json) {
            return (text.to_string(), list);
        }
    }
    let msgs = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('('))
        .map(parse)
        .filter(|m| m.hora.is_some())
        .collect();
    (raw.to_string(), msgs)
}

/// ¿El mensaje pide no recibir más? Frases claras; ante la duda decide una persona.
pub fn asks_to_stop(text: &str) -> bool {
    let t = fold(text);
    const WHOLE: [&str; 4] = ["stop", "baja", "unsubscribe", "nomasmensajes"];
    const PARTS: [&str; 19] = [
        "nomeescribas",
        "nomeescriban",
        "nomeescriba",
        "nomevuelvasaescrib",
        "nomevuelvanaescrib",
        "nomemandes",
        "nomemanden",
        "nomeenvies",
        "nomeenvien",
        "dejendeescrib",
        "dejadeescrib",
        "dejedeescrib",
        "noquierorecibirm",
        "noquieromasmensajes",
        "dardebaja",
        "darmedebaja",
        "borraminumero",
        "eliminaminumero",
        "stopmessagingme",
    ];
    WHOLE.contains(&t.as_str()) || PARTS.iter().any(|p| t.contains(p))
}

/// Aviso para el agente si algún mensaje del contacto pide la baja.
pub fn stop_notice(msgs: &[Msg], to: &str) -> Option<String> {
    msgs.iter()
        .find(|m| m.autor.as_deref() != Some("yo") && asks_to_stop(&m.texto))
        .map(|m| {
            format!(
                "Parece que {to} pide no recibir más mensajes («{}»). Si es así, propón al usuario apuntarlo con wa_optout_add.",
                crate::util::truncate(&m.texto, 80)
            )
        })
}

/// Guarda por dónde quedó la lectura de un chat y devuelve los mensajes posteriores a la
/// anterior. `false` si la marca no está a la vista (se devuelven todos).
pub fn since_last(path: &Path, key: &str, msgs: &[Msg]) -> Result<(Vec<Msg>, bool), String> {
    let mut marks: BTreeMap<String, String> = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let seen = marks
        .get(key)
        .and_then(|mark| msgs.iter().rposition(|m| m.fingerprint() == *mark));
    let fresh = msgs[seen.map(|i| i + 1).unwrap_or(0)..].to_vec();
    if let Some(m) = msgs.last() {
        marks.insert(key.to_string(), m.fingerprint());
        crate::assistant::save_json(path, &serde_json::json!(marks))?;
    }
    Ok((fresh, seen.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separa_texto_hora_y_estado() {
        let m = parse("Te espero a las 5:30 mañana 4:15 PM Leído");
        assert_eq!(m.texto, "Te espero a las 5:30 mañana");
        assert_eq!(m.hora.as_deref(), Some("4:15 PM"));
        assert_eq!(m.estado.as_deref(), Some("leído"));
        assert_eq!(
            parse("hola 10:05 a. m.").hora.as_deref(),
            Some("10:05 a. m.")
        );
        let ps = parse("hola 10:05 [recibo: Delivered]");
        assert_eq!(
            (ps.texto.as_str(), ps.estado.as_deref()),
            ("hola", Some("entregado"))
        );
        assert_eq!(parse("ya lo he leído").texto, "ya lo he leído");
        assert_eq!(parse("quedamos a las 5:30 allí").hora, None);
        let (text, list) = split_output("hola 4:15 PM\n(aviso)\nadiós 4:16 PM");
        assert!(text.contains("adiós") && list.len() == 2 && list[0].autor.is_none());
    }

    #[test]
    fn detecta_a_quien_pide_la_baja() {
        for t in [
            "No me escriban más por favor",
            "STOP",
            "baja",
            "quiero darme de baja",
        ] {
            assert!(asks_to_stop(t), "{t}");
        }
        for t in [
            "¿Puedes bajar el precio?",
            "la parada del bus stop",
            "no me llegó el pedido",
            "no me enviaste la factura",
            "¿por qué no me escribiste?",
        ] {
            assert!(!asks_to_stop(t), "{t}");
        }
        // Lo que escribo yo no cuenta.
        let mine = Msg {
            autor: Some("yo".into()),
            texto: "stop".into(),
            ..Msg::default()
        };
        assert!(stop_notice(&[mine], "Ana").is_none());
    }

    #[test]
    fn solo_lo_nuevo_desde_la_ultima_lectura() {
        let path = std::env::temp_dir().join(format!("wa-marks-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let list = |t: &[&str]| {
            t.iter()
                .map(|x| parse(&format!("{x} 4:15 PM")))
                .collect::<Vec<_>>()
        };
        let (all, known) = since_last(&path, "ana", &list(&["a", "b"])).unwrap();
        assert!(all.len() == 2 && !known);
        let (new, known) = since_last(&path, "ana", &list(&["a", "b", "c"])).unwrap();
        assert!(known && new.len() == 1 && new[0].texto == "c");
        assert!(since_last(&path, "ana", &list(&["b", "c"]))
            .unwrap()
            .0
            .is_empty());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("4:15"));
        std::fs::remove_file(&path).unwrap();
    }
}
