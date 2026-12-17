//! i18n - etiquetas ES/EN de la interfaz de WhatsApp (espejo exacto de `i18n.js`).

pub const LANGS: [&str; 2] = ["es", "en"];

/// Etiquetas de una clave. `lang = None` devuelve las de ES y EN (sin repetir).
pub fn labels(key: &str, lang: Option<&str>) -> Result<Vec<&'static str>, String> {
    let (es, en): (&[&str], &[&str]) = match key {
        "search" => (
            &["Buscar un chat o iniciar uno nuevo", "Buscar"],
            &["Search or start a new chat", "Search"],
        ),
        "attach" => (
            &["Adjuntar", "Adjuntar archivo"],
            &["Attach", "Attach file"],
        ),
        "document" => (&["Documento"], &["Document"]),
        "photo" => (&["Foto", "Fotos"], &["Photo", "Photos"]),
        "send" => (&["Enviar"], &["Send"]),
        "addCaption" => (
            &[
                "Añade un comentario",
                "Añadir comentario",
                "Agregar comentario",
            ],
            &["Add a caption", "Add caption"],
        ),
        "messageBox" => (
            &["Escribir un mensaje", "Escribe un mensaje"],
            &["Type a message"],
        ),
        "chats" => (&["Chats", "Chat"], &["Chats", "Chat"]),
        "back" => (&["Volver", "Atrás"], &["Back"]),
        "open" => (&["Abrir"], &["Open"]),
        "file_name" => (&["Nombre del archivo"], &["File name"]),
        "you" => (&["Tú:", "Tú"], &["You:", "You"]),
        _ => return Err(format!("i18n: clave desconocida \"{}\".", key)),
    };
    match lang {
        None => {
            let mut out: Vec<&'static str> = es.to_vec();
            for l in en {
                if !out.contains(l) {
                    out.push(l);
                }
            }
            Ok(out)
        }
        Some(l) => match normalize_lang(l) {
            Some("es") => Ok(es.to_vec()),
            Some("en") => Ok(en.to_vec()),
            _ => Err(format!(
                "i18n: idioma no soportado \"{}\". Usa \"es\" o \"en\".",
                l
            )),
        },
    }
}

/// "ES", "en-US", " es " => Some("es") | Some("en") | None
pub fn normalize_lang(lang: &str) -> Option<&'static str> {
    let code = lang.trim().to_lowercase();
    let code = code.split(['-', '_']).next().unwrap_or("");
    match code {
        "es" => Some("es"),
        "en" => Some("en"),
        _ => None,
    }
}

/// ¿El texto de la UI contiene alguna etiqueta de la clave (en cualquier idioma)?
pub fn match_label(text: &str, key: &str) -> bool {
    let haystack = text.trim().to_lowercase();
    if haystack.is_empty() {
        return false;
    }
    labels(key, None)
        .map(|ls| ls.iter().any(|l| haystack.contains(&l.to_lowercase())))
        .unwrap_or(false)
}

// Marcadores de idioma (mismos que i18n.js)
const ES_MARKERS: [&str; 21] = [
    "mensaje",
    "mensajes",
    "chats",
    "enviar",
    "buscar",
    "adjuntar",
    "archivo",
    "archivos",
    "documento",
    "documentos",
    "foto",
    "fotos",
    "escribir",
    "volver",
    "atrás",
    "abrir",
    "nuevo",
    "nueva",
    "iniciar",
    "comentario",
    "sin leer",
];
const EN_MARKERS: [&str; 19] = [
    "message",
    "messages",
    "send",
    "search",
    "attach",
    "file",
    "files",
    "document",
    "documents",
    "photo",
    "photos",
    "type",
    "back",
    "open",
    "new",
    "start",
    "caption",
    "unread",
    "you",
];

fn has_marker(text: &str, marker: &str) -> bool {
    let hay = text.to_lowercase();
    let needle = marker.to_lowercase();
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = hay[start..].find(&needle) {
        let abs = start + pos;
        let before_ok = hay[..abs]
            .chars()
            .last()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        let after = abs + needle.len();
        let after_ok = hay[after..]
            .chars()
            .next()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        start = abs + hay[abs..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    false
}

/// Idioma probable de un texto de la UI: Some("es") | Some("en") | None (sin señal o empate).
pub fn detect_lang(sample: &str) -> Option<&'static str> {
    if sample.trim().is_empty() {
        return None;
    }
    let es = ES_MARKERS.iter().filter(|m| has_marker(sample, m)).count();
    let en = EN_MARKERS.iter().filter(|m| has_marker(sample, m)).count();
    if es == 0 && en == 0 {
        return None;
    }
    if es == en {
        return None;
    }
    if es > en {
        Some("es")
    } else {
        Some("en")
    }
}

/// Prefijos del placeholder de la caja de mensaje. Sin idioma devuelve ambos.
pub fn prefixes_message_box(lang: Option<&str>) -> Result<Vec<&'static str>, String> {
    labels("messageBox", lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_por_idioma() {
        assert!(labels("search", Some("es")).unwrap()[0].contains("Buscar"));
        assert!(labels("search", Some("en")).unwrap()[0].contains("Search"));
        assert!(labels("search", Some("en-US")).is_ok());
        assert!(labels("search", Some("ES")).is_ok());
        assert!(labels("no_existe", Some("es")).is_err());
        assert!(labels("search", Some("fr")).is_err());
    }

    #[test]
    fn labels_sin_idioma_une_es_y_en() {
        let all = labels("document", None).unwrap();
        assert!(all.contains(&"Documento"));
        assert!(all.contains(&"Document"));
    }

    #[test]
    fn match_label_bilingue() {
        assert!(match_label("Hola, Buscar un chat", "search"));
        assert!(match_label("Search or start a new chat", "search"));
        assert!(!match_label("otra cosa", "search"));
    }

    #[test]
    fn detecta_idioma_como_el_js() {
        assert_eq!(detect_lang("Escribir un mensaje y enviar"), Some("es"));
        assert_eq!(detect_lang("Type a message to send"), Some("en"));
        assert_eq!(detect_lang("Chats sin leer"), Some("es"));
        assert_eq!(detect_lang("123456"), None);
        assert_eq!(detect_lang(""), None);
    }

    #[test]
    fn prefijos_caja() {
        assert_eq!(
            prefixes_message_box(Some("es")).unwrap(),
            vec!["Escribir un mensaje", "Escribe un mensaje"]
        );
        assert_eq!(
            prefixes_message_box(Some("en")).unwrap(),
            vec!["Type a message"]
        );
        assert_eq!(prefixes_message_box(None).unwrap().len(), 3);
    }
}
