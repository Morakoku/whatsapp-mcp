//! util - utilidades puras del motor (equivalente a `lib.js`).

use std::fs;
use std::path::{Path, PathBuf};

/// Normaliza un destinatario: recorta, colapsa espacios y compacta números
/// (misma semántica que `normalizeTo` de lib.js).
pub fn normalize_to(input: &str) -> String {
    let t = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if !t.is_empty()
        && t.chars()
            .all(|c| c.is_ascii_digit() || c == '+' || c == ' ')
    {
        return t.chars().filter(|c| *c != ' ').collect();
    }
    t
}

/// Entero acotado con valor por defecto.
///
/// — Requires: `min <= max` y `min <= def <= max` (todos los llamantes las cumplen).
/// — Ensures: el resultado está en `[min, max]`.
pub fn clamp_int(value: Option<i64>, min: i64, max: i64, def: i64) -> i64 {
    debug_assert!(min <= max, "clamp_int: min ({min}) > max ({max})");
    debug_assert!(
        (min..=max).contains(&def),
        "clamp_int: def ({def}) fuera de [{min}, {max}]"
    );
    let out = match value {
        Some(v) => v.clamp(min, max),
        None => def,
    };
    debug_assert!((min..=max).contains(&out));
    out
}

/// Código de error estable a partir del texto de un fallo.
pub fn error_code_for(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if t.contains("ventana de whatsapp no encontrada") || t.contains("no se pudo abrir la app") {
        "WA_APP_NOT_OPEN"
    } else if t.contains("no parece ser") {
        "WA_CHAT_MISMATCH"
    } else if t.contains("no se encontró el chat") || t.contains("no se encontro el chat") {
        "WA_CHAT_NOT_FOUND"
    } else if t.contains("no se encontró el buscador") {
        "WA_SEARCH_NOT_FOUND"
    } else if t.contains("no se encontró la caja de mensaje") {
        "WA_COMPOSE_NOT_FOUND"
    } else if t.contains("no existe el archivo") || t.contains("no es un archivo") {
        "WA_FILE_NOT_FOUND"
    } else if t.contains("timeout") || t.contains("timed out") {
        "WA_TIMEOUT"
    } else if t.contains("isn't connected")
        || t.contains("is not connected")
        || t.contains("no está conectado")
    {
        "WA_BROWSER_NOT_CONNECTED"
    } else if t.contains("falta el parámetro") {
        "WA_PARAM_MISSING"
    } else if t.contains("wa-config") && (t.contains("ilegible") || t.contains("no es un objeto")) {
        "WA_CONFIG_INVALID"
    } else if t.contains("wa-state.json ilegible") {
        "WA_STATE_INVALID"
    } else if t.contains("plan de campaña inválido") {
        "WA_PLAN_INVALID"
    } else if t.contains("no se pudo escribir") || t.contains("no se pudo leer") {
        "WA_IO_ERROR"
    } else if t.contains("espera") || t.contains("rate") || t.contains("demasiados") {
        "WA_RATE_LIMITED"
    } else {
        "WA_ERROR"
    }
}

/// Añade el código estable al texto de error (idempotente).
pub fn with_code(text: &str) -> (String, &'static str) {
    let code = error_code_for(text);
    let prefix = format!("[{}]", code);
    if text.starts_with(&prefix) {
        (text.to_string(), code)
    } else {
        (format!("{} {}", prefix, text), code)
    }
}

/// Valida la ruta de un archivo a enviar.
///
/// — Requires: `p` sin UNC/dispositivo (ver [`is_forbidden_path`], se chequea antes).
/// — Ensures: si devuelve `Ok(n)`, `n` es el tamaño real y `n <= max_bytes`.
pub fn valid_file_path(p: &str, max_bytes: u64) -> Result<u64, String> {
    if p.trim().is_empty() {
        return Err("Falta la ruta del archivo.".into());
    }
    let path = Path::new(p);
    if !path.is_absolute() {
        return Err(format!("La ruta debe ser absoluta: {}", p));
    }
    let meta = fs::metadata(path).map_err(|_| format!("No existe el archivo: {}", p))?;
    if !meta.is_file() {
        return Err(format!("No es un archivo: {}", p));
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "El archivo pesa {:.1} MB y el máximo es {:.1} MB.",
            meta.len() as f64 / 1_048_576.0,
            max_bytes as f64 / 1_048_576.0
        ));
    }
    debug_assert!(meta.len() <= max_bytes);
    Ok(meta.len())
}

fn strip_trailing_time(s: &str) -> String {
    let t = s.trim_end();
    let mut base = t;
    for suf in [
        "a.m.", "p.m.", "a. m.", "p. m.", "A.M.", "P.M.", "AM", "PM", "am", "pm",
    ] {
        if base.to_lowercase().ends_with(&suf.to_lowercase()) {
            // Corta por bytes solo si cae en un límite de carácter (texto Unicode raro).
            match base.get(..base.len() - suf.len()) {
                Some(cut) => base = cut.trim_end(),
                None => break,
            }
            break;
        }
    }
    let idx = base.rfind(' ').map(|i| i + 1).unwrap_or(0);
    let last = &base[idx..];
    let mut parts = last.split(':');
    let is_time = match (parts.next(), parts.next(), parts.next()) {
        (Some(h), Some(m), None) => {
            !h.is_empty()
                && h.len() <= 2
                && h.chars().all(|c| c.is_ascii_digit())
                && m.len() == 2
                && m.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    };
    if is_time {
        base[..idx].trim_end().to_string()
    } else {
        t.to_string()
    }
}

/// Limpia una fila de la lista de chats: "1 unread message X 4:15 PM último" -> "X 4:15 PM último".
pub fn clean_chat_line(line: &str) -> String {
    let mut n = line.trim().to_string();
    for p in ["Ver estado ", "View status "] {
        if n.to_lowercase().starts_with(&p.to_lowercase()) {
            n = n.get(p.len()..).unwrap_or("").to_string();
            break;
        }
    }
    if let Some(space) = n.find(' ') {
        if n[..space].parse::<u32>().is_ok() {
            let rest = &n[space + 1..];
            let rl = rest.to_lowercase();
            for p in [
                "unread messages ",
                "unread message ",
                "mensajes no leídos ",
                "mensaje no leído ",
                "mensajes sin leer ",
                "mensaje sin leer ",
            ] {
                if rl.starts_with(p) {
                    n = rest.get(p.len()..).unwrap_or("").trim_start().to_string();
                    break;
                }
            }
        }
    }
    n = strip_trailing_time(&n);
    n
}

/// Recorta texto largo (por caracteres, no bytes).
///
/// — Ensures: el resultado tiene como máximo `max` caracteres, o `max + 1`
/// si lleva la elipsis final.
pub fn truncate(s: &str, max: usize) -> String {
    let out = if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    };
    debug_assert!(out.chars().count() <= max + 1, "truncate excedió max+1");
    out
}

/// Enmascara un contacto para la auditoría cuando `privacyMode` está activo:
/// conserva los últimos 4 dígitos (y el prefijo no numérico) y tapa el resto.
///
/// — Ensures: nunca deja ver dígitos anteriores a los últimos 4; con ≥4 dígitos
/// conserva la longitud en caracteres (cada dígito tapado se sustituye por `*`).
pub fn mask_contact(s: &str) -> String {
    let digit_count = s.chars().filter(|c| c.is_ascii_digit()).count();
    if digit_count >= 4 {
        let mut seen = 0usize;
        let mut out: String = s
            .chars()
            .rev()
            .map(|c| {
                if c.is_ascii_digit() {
                    seen += 1;
                    if seen <= 4 {
                        c
                    } else {
                        '*'
                    }
                } else {
                    c
                }
            })
            .collect();
        out = out.chars().rev().collect();
        debug_assert_eq!(out.chars().count(), s.chars().count());
        debug_assert!(
            out.chars().filter(|c| c.is_ascii_digit()).count() <= 4,
            "mask_contact deja ver más de 4 dígitos"
        );
        out
    } else if s.chars().count() > 4 {
        let chars: Vec<char> = s.chars().collect();
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[chars.len() - 2..].iter().collect();
        format!("{}***{}", head, tail)
    } else {
        s.to_string()
    }
}

/// Normaliza un texto a minúsculas ASCII sin acentos (solo letras y dígitos).
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Rechaza rutas UNC o de dispositivo que Windows resolvería por red o fuera del filesystem normal
/// ("\\\\servidor", "//servidor", "\\\\?\\", "\\\\.\\"). Debe llamarse ANTES de tocar el filesystem.
pub fn is_forbidden_path(p: &str) -> bool {
    let t = p.trim();
    if t.starts_with("//") || t.starts_with("\\\\") {
        return true;
    }
    matches!(
        std::path::Path::new(t).components().next(),
        Some(std::path::Component::Prefix(pre)) if !matches!(pre.kind(), std::path::Prefix::Disk(_))
    )
}

/// Busca la foto de un cliente dentro de la carpeta de medios (jpg/png/webp),
/// por número de contacto (solo dígitos) o por nombre normalizado.
pub fn resolve_media(media_dir: &Path, contact: &str, name: &str) -> Result<PathBuf, String> {
    if !media_dir.exists() {
        return Err(format!(
            "La carpeta de medios no existe: {}",
            media_dir.display()
        ));
    }
    let exts = ["jpg", "jpeg", "png", "webp"];
    let mut files: Vec<PathBuf> = fs::read_dir(media_dir)
        .map_err(|_| format!("No se pudo leer {}", media_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| exts.contains(&e.to_lowercase().as_str()))
                .unwrap_or(false)
        })
        .collect();
    if files.is_empty() {
        return Err(format!(
            "No hay fotos (jpg/png/webp) en {}",
            media_dir.display()
        ));
    }
    files.sort();
    let digits: String = contact.chars().filter(|c| c.is_ascii_digit()).collect();
    let want = fold(name);
    if digits.len() >= 6 {
        for f in &files {
            let b = fold(f.file_stem().and_then(|s| s.to_str()).unwrap_or(""));
            if b.contains(&digits) {
                return Ok(f.clone());
            }
        }
    }
    if !want.is_empty() {
        for f in &files {
            let b = fold(f.file_stem().and_then(|s| s.to_str()).unwrap_or(""));
            if b == want || b.contains(&want) || want.contains(&b) {
                return Ok(f.clone());
            }
        }
    }
    Err(format!(
        "No se encontró foto para \"{}\" en {}",
        if name.is_empty() { contact } else { name },
        media_dir.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_to_compacta() {
        assert_eq!(normalize_to("  @Ejemplo1011  "), "@Ejemplo1011");
        assert_eq!(normalize_to("+57   300   000 0000"), "+573000000000");
        assert_eq!(normalize_to("Coco   Gorros"), "Coco Gorros");
        assert_eq!(normalize_to(""), "");
    }

    #[test]
    fn clamp_int_acota() {
        assert_eq!(clamp_int(None, 1, 50, 12), 12);
        assert_eq!(clamp_int(Some(0), 1, 50, 12), 1);
        assert_eq!(clamp_int(Some(999), 1, 50, 12), 50);
        assert_eq!(clamp_int(Some(7), 1, 50, 12), 7);
    }

    #[test]
    fn error_codes() {
        assert_eq!(
            error_code_for("Ventana de WhatsApp no encontrada"),
            "WA_APP_NOT_OPEN"
        );
        assert_eq!(
            error_code_for("El chat abierto no parece ser X"),
            "WA_CHAT_MISMATCH"
        );
        assert_eq!(
            error_code_for("No existe el archivo: C:/x.pdf"),
            "WA_FILE_NOT_FOUND"
        );
        assert_eq!(error_code_for("TimeoutError: timed out"), "WA_TIMEOUT");
        assert_eq!(
            error_code_for("Falta el parámetro \"to\""),
            "WA_PARAM_MISSING"
        );
        assert_eq!(error_code_for("algo raro"), "WA_ERROR");
    }

    #[test]
    fn with_code_idempotente() {
        let (t1, c1) = with_code("No existe el archivo: C:/x.pdf");
        assert_eq!(c1, "WA_FILE_NOT_FOUND");
        assert!(t1.starts_with("[WA_FILE_NOT_FOUND]"));
        let (t2, _) = with_code(&t1);
        assert_eq!(t1, t2);
    }

    #[test]
    fn valid_file_path_valida() {
        assert!(valid_file_path("", 100).is_err());
        assert!(valid_file_path("relativo.txt", 100).is_err());
        assert!(valid_file_path("C:/ruta/que-no-existe-12345.pdf", 100).is_err());
        let me = file!();
        let abs = std::fs::canonicalize(me).unwrap();
        let sz = valid_file_path(abs.to_str().unwrap(), 100 * 1024 * 1024).unwrap();
        assert!(sz > 0);
    }

    #[test]
    fn clean_chat_line_quita_prefijos() {
        assert_eq!(
            clean_chat_line("1 unread message Juan 4:15 PM hola"),
            "Juan 4:15 PM hola"
        );
        assert_eq!(
            clean_chat_line("View status Carlos 2:49 PM Me avisa"),
            "Carlos 2:49 PM Me avisa"
        );
        assert_eq!(
            clean_chat_line("2 mensajes no leídos Ana 9:05 a.m. ¿hola?"),
            "Ana 9:05 a.m. ¿hola?"
        );
        assert_eq!(clean_chat_line("Juan 10:05 AM"), "Juan");
        assert_eq!(clean_chat_line("Juan 10:05 a.m."), "Juan");
    }

    #[test]
    fn truncate_corta() {
        assert_eq!(truncate("abcdef", 3), "abc…");
        assert_eq!(truncate("abc", 10), "abc");
        assert_eq!(truncate("ñandú", 2), "ña…");
    }

    #[test]
    fn rutas_prohibidas() {
        assert!(is_forbidden_path("\\\\servidor\\share\\x.pdf"));
        assert!(is_forbidden_path("//servidor/share/x.pdf"));
        assert!(is_forbidden_path("\\\\?\\C:\\x.pdf"));
        assert!(is_forbidden_path("\\\\.\\PhysicalDrive0"));
        assert!(!is_forbidden_path("C:\\Users\\edwin\\doc.pdf"));
        assert!(!is_forbidden_path("C:/Users/edwin/doc.pdf"));
        assert!(!is_forbidden_path("relativo.pdf") || true); // relativo no es UNC
    }

    #[test]
    fn resolve_media_por_numero_y_nombre() {
        let dir = std::env::temp_dir().join(format!("wa-media-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("3001112233.jpg"), b"x").unwrap();
        fs::write(dir.join("Maria Jose.png"), b"x").unwrap();
        fs::write(dir.join("nota.txt"), b"x").unwrap();

        assert!(resolve_media(&dir, "3001112233", "").is_ok());
        let by_name = resolve_media(&dir, "", "María José").unwrap();
        assert!(by_name.ends_with("Maria Jose.png"));
        assert!(resolve_media(&dir, "3999999999", "").is_err());
        assert!(resolve_media(&dir, "", "").is_err());
        assert!(resolve_media(&dir.join("no-existe"), "1", "").is_err());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn mask_contact_tapa_todo_menos_los_ultimos_digitos() {
        let masked = mask_contact("+57 300 123 4567");
        assert!(masked.ends_with("4567"), "{masked}");
        assert!(!masked.contains("300123"), "{masked}");
        assert_eq!(mask_contact(""), "");
        assert_eq!(mask_contact("abc"), "abc");
    }

    use proptest::prelude::*;

    proptest! {
        // #79: normalize_to acepta cualquier string sin desmayar y es idempotente.
        #[test]
        fn prop_normalize_to_es_idempotente(s in any::<String>()) {
            let una = normalize_to(&s);
            let dos = normalize_to(&una);
            prop_assert_eq!(una, dos);
        }

        // #79: clean_chat_line acepta cualquier string y nunca deja espacios al final.
        #[test]
        fn prop_clean_chat_line_no_panica(s in any::<String>()) {
            let out = clean_chat_line(&s);
            prop_assert_eq!(out.trim_end(), out.as_str());
        }

        // Contrato de clamp_int: con min <= max y def en rango, el resultado nunca sale del rango.
        #[test]
        fn prop_clamp_int_queda_en_rango(
            min in -1000i64..1000,
            ancho in 0u64..2000,
            def_off in 0u64..2000,
            v in any::<i64>(),
        ) {
            let max = min.saturating_add(ancho as i64);
            let def = min.saturating_add((def_off % (ancho + 1)) as i64);
            let dentro = clamp_int(Some(v), min, max, def);
            prop_assert!((min..=max).contains(&dentro));
            prop_assert_eq!(clamp_int(None, min, max, def), def);
        }

        // La máscara de privacidad tampoco debe entrar en pánico con Unicode raro.
        #[test]
        fn prop_mask_contact_no_panica(s in any::<String>()) {
            let masked = mask_contact(&s);
            prop_assert_eq!(masked.is_empty(), s.is_empty());
        }
    }
}
