//! i18n - etiquetas ES/EN de la interfaz de WhatsApp (equivalente a `i18n.js`).

use std::cmp::Ordering;

/// Idiomas soportados.
pub const LANGS: [&str; 2] = ["es", "en"];

fn lang_key(lang: &str) -> Result<&'static str, String> {
    let l = lang.to_lowercase();
    if l.starts_with("es") {
        Ok("es")
    } else if l.starts_with("en") {
        Ok("en")
    } else {
        Err(format!("Idioma no soportado: {}", lang))
    }
}

/// Etiquetas conocidas de una clave para un idioma.
pub fn labels(key: &str, lang: &str) -> Result<Vec<&'static str>, String> {
    let l = lang_key(lang)?;
    let v: &[&str] = match (key, l) {
        ("search", "es") => &["Buscar un chat o iniciar uno nuevo", "Buscar"],
        ("search", "en") => &["Search or start a new chat", "Search"],
        ("attach", "es") => &["Adjuntar"],
        ("attach", "en") => &["Attach"],
        ("document", "es") => &["Documento"],
        ("document", "en") => &["Document"],
        ("photo", "es") => &["Fotos y videos", "Foto"],
        ("photo", "en") => &["Photos & videos", "Photo"],
        ("send", "es") => &["Enviar"],
        ("send", "en") => &["Send"],
        ("addCaption", "es") => &["Añadir comentario", "Agregar comentario"],
        ("addCaption", "en") => &["Add a caption"],
        ("messageBox", "es") => &["Escribir un mensaje"],
        ("messageBox", "en") => &["Type a message"],
        ("chats", "es") => &["Chats"],
        ("chats", "en") => &["Chats"],
        ("back", "es") => &["Atrás"],
        ("back", "en") => &["Back"],
        ("open", "es") => &["Abrir"],
        ("open", "en") => &["Open"],
        ("file_name", "es") => &["Nombre de archivo"],
        ("file_name", "en") => &["File name"],
        ("you", "es") => &["Tú"],
        ("you", "en") => &["You"],
        _ => return Err(format!("Clave desconocida: {}", key)),
    };
    Ok(v.to_vec())
}

/// ¿El texto coincide (contiene, sin distinguir mayúsculas) con alguna etiqueta de la clave en cualquier idioma?
pub fn match_label(text: &str, key: &str) -> bool {
    let low = text.to_lowercase();
    LANGS.iter().any(|l| {
        labels(key, l)
            .map(|ls| ls.iter().any(|x| low.contains(&x.to_lowercase())))
            .unwrap_or(false)
    })
}

/// Detecta el idioma de un texto de la interfaz: "es", "en" o None si no hay señal.
pub fn detect_lang(sample: &str) -> Option<&'static str> {
    let low = sample.to_lowercase();
    let count = |set: &[&str]| {
        low.split(|c: char| !c.is_alphanumeric())
            .filter(|t| set.contains(t))
            .count()
    };
    let es = count(&["mensaje", "mensajes", "enviar", "buscar", "adjuntar", "documento", "abrir"]);
    let en = count(&["message", "messages", "send", "search", "attach", "document", "open"]);
    match es.cmp(&en) {
        Ordering::Greater => Some("es"),
        Ordering::Less => Some("en"),
        Ordering::Equal => None,
    }
}

/// Prefijos de la caja de mensaje para un idioma (ambos si no se indica).
pub fn prefixes_message_box(lang: &str) -> Vec<&'static str> {
    match lang_key(lang) {
        Ok("es") => vec!["Escribir un mensaje"],
        Ok("en") => vec!["Type a message"],
        _ => vec!["Escribir un mensaje", "Type a message"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_por_idioma() {
        assert!(labels("search", "es").unwrap()[0].contains("Buscar"));
        assert!(labels("search", "en").unwrap()[0].contains("Search"));
        assert!(labels("search", "en-US").is_ok());
        assert!(labels("no_existe", "es").is_err());
        assert!(labels("search", "fr").is_err());
    }

    #[test]
    fn match_label_bilingue() {
        assert!(match_label("Hola, Buscar un chat", "search"));
        assert!(match_label("Search or start a new chat", "search"));
        assert!(!match_label("otra cosa", "search"));
    }

    #[test]
    fn detecta_idioma() {
        assert_eq!(detect_lang("Escribir un mensaje y enviar"), Some("es"));
        assert_eq!(detect_lang("Type a message to send"), Some("en"));
        assert_eq!(detect_lang("123456"), None);
    }

    #[test]
    fn prefijos_caja() {
        assert_eq!(prefixes_message_box("es"), vec!["Escribir un mensaje"]);
        assert_eq!(prefixes_message_box("en"), vec!["Type a message"]);
        assert_eq!(prefixes_message_box("").len(), 2);
    }
}
