// Paridad Rust: valida los fixtures dorados compartidos con la versión JS (tests/parity.test.js)
use serde_json::Value;
use whatsapp_mcp::{i18n, util};

fn fixtures() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("parity.json");
    let txt = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("no se pudo leer {:?}: {e}", path));
    serde_json::from_str(&txt).expect("fixtures JSON")
}

#[test]
fn paridad_normalize_to() {
    for pair in fixtures()["normalizeTo"].as_array().unwrap() {
        let input = pair[0].as_str().unwrap();
        let expected = pair[1].as_str().unwrap();
        assert_eq!(util::normalize_to(input), expected, "input: {input}");
    }
}

#[test]
fn paridad_clean_chat_line() {
    for pair in fixtures()["cleanChatLine"].as_array().unwrap() {
        let input = pair[0].as_str().unwrap();
        let expected = pair[1].as_str().unwrap();
        assert_eq!(util::clean_chat_line(input), expected, "input: {input}");
    }
}

#[test]
fn paridad_error_code_for() {
    for pair in fixtures()["errorCodeFor"].as_array().unwrap() {
        let input = pair[0].as_str().unwrap();
        let expected = pair[1].as_str().unwrap();
        assert_eq!(util::error_code_for(input), expected, "input: {input}");
    }
}

#[test]
fn paridad_i18n_labels() {
    let fx = fixtures();
    for (key, langs) in fx["labels"].as_object().unwrap() {
        for (lang, expected) in langs.as_object().unwrap() {
            let got = i18n::labels(key, Some(lang)).expect("clave conocida");
            let exp: Vec<&str> = expected
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            assert_eq!(got, exp, "{key} {lang}");
        }
    }
}

#[test]
fn paridad_detect_lang() {
    for pair in fixtures()["detectLang"].as_array().unwrap() {
        let input = pair[0].as_str().unwrap();
        let expected = pair[1].as_str();
        assert_eq!(i18n::detect_lang(input), expected, "input: {input}");
    }
}
