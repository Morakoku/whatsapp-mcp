//! humanizer - genera copy de WhatsApp con tono humano (anti-detector de bot).
//! Reglas: frases cortas, una idea, sin muletillas de IA ni palabras que disparan spam.

/// Muletillas típicas de IA que se evitan.
pub const AI_TELLS: [&str; 13] = [
    "espero que te encuentres bien",
    "espero que estés bien",
    "no dudes en",
    "en el mundo de",
    "potenciar",
    "aprovecha esta oportunidad",
    "estimado/a",
    "sin más por el momento",
    "en este sentido",
    "cabe destacar",
    "por medio de la presente",
    "quedo atento a cualquier",
    "como asistente",
];

/// Palabras que suelen disparar filtros de spam.
pub const SPAM_WORDS: [&str; 9] = [
    "gratis",
    "urgente!!!",
    "haz clic aquí",
    "click aquí",
    "oferta imperdible",
    "100% gratis",
    "gana dinero",
    "premio",
    "última oportunidad",
];

/// Resultado de revisar un texto ya escrito.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyCheck {
    pub ok: bool,
    pub tells: Vec<String>,
    pub spam: Vec<String>,
}

/// Revisa un texto: muletillas de IA, guiones largos y palabras de spam.
///
/// — Ensures: `ok == (tells.is_empty() && spam.is_empty())`.
pub fn check_copy(text: &str) -> CopyCheck {
    let low = text.to_lowercase();
    let mut tells: Vec<String> = AI_TELLS
        .iter()
        .filter(|t| low.contains(*t))
        .map(|t| t.to_string())
        .collect();
    let spam: Vec<String> = SPAM_WORDS
        .iter()
        .filter(|t| low.contains(*t))
        .map(|t| t.to_string())
        .collect();
    if text.contains('—') || text.contains('–') {
        tells.push("guion largo (—/–)".to_string());
    }
    let out = CopyCheck {
        ok: tells.is_empty() && spam.is_empty(),
        tells,
        spam,
    };
    debug_assert_eq!(out.ok, out.tells.is_empty() && out.spam.is_empty());
    out
}

/// Generador pseudoaleatorio pequeño y reproducible (LCG).
pub struct Lcg(u64);

impl Lcg {
    pub fn new(seed: u64) -> Self {
        Lcg(seed.wrapping_mul(2_654_435_761).wrapping_add(1))
    }
    /// — Ensures: valor en `[0, 1)` (numerador de 31 bits sobre 2^31).
    pub fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let out = ((self.0 >> 33) as f64) / ((1u64 << 31) as f64);
        debug_assert!((0.0..1.0).contains(&out));
        out
    }
}

/// Opciones de generación de copy.
#[derive(Debug, Clone)]
pub struct HumanizeOptions {
    pub objetivo: String,
    pub nombre: String,
    pub tema: String,
    pub tono: String,
    pub idioma: String,
    pub max_chars: usize,
    pub n: usize,
    pub seed: Option<u64>,
}

impl Default for HumanizeOptions {
    fn default() -> Self {
        HumanizeOptions {
            objetivo: "general".into(),
            nombre: String::new(),
            tema: String::new(),
            tono: "cercano".into(),
            idioma: "es".into(),
            max_chars: 320,
            n: 3,
            seed: None,
        }
    }
}

/// Variante de copy generada.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub text: String,
    pub chars: usize,
}

fn greetings(idioma: &str) -> &'static [&'static str] {
    match idioma {
        "en" => &["Hi {nombre}", "Hey {nombre}"],
        _ => &[
            "Hola {nombre}",
            "Buenas {nombre}",
            "Hola {nombre}, ¿cómo estás?",
        ],
    }
}

fn openers(objetivo: &str, idioma: &str) -> &'static [&'static str] {
    match (objetivo, idioma) {
        ("reactivar", "en") => &[
            "we left {tema} pending",
            "I am getting back to you about {tema}",
        ],
        ("reactivar", _) => &[
            "quedó pendiente lo de {tema}",
            "te escribo retomando lo de {tema}",
            "volviendo a lo de {tema}",
        ],
        ("cobrar", "en") => &[
            "about the invoice for {tema}",
            "a quick note about the payment for {tema}",
        ],
        ("cobrar", _) => &[
            "te escribo por la cuenta de cobro de {tema}",
            "una cosa rápida sobre el pago de {tema}",
        ],
        ("avisar", "en") => &["quick update on {tema}", "news about {tema}"],
        ("avisar", _) => &[
            "una cosa rápida: {tema}",
            "te cuento algo de {tema}",
            "novedad con {tema}",
        ],
        ("agradecer", "en") => &["thanks for {tema}", "really appreciate {tema}"],
        ("agradecer", _) => &["gracias por {tema}", "mil gracias por lo de {tema}"],
        ("general", "en") => &["I am writing about {tema}", "a question about {tema}"],
        _ => &[
            "te escribo por {tema}",
            "una pregunta sobre {tema}",
            "hablamos de {tema}",
        ],
    }
}

fn closers(idioma: &str) -> &'static [&'static str] {
    match idioma {
        "en" => &[
            "Shall we pick it up?",
            "Want to continue?",
            "Let me know?",
            "How does that sound?",
        ],
        _ => &[
            "¿Lo retomamos?",
            "¿Te parece si seguimos?",
            "¿Me cuentas?",
            "¿Qué dices?",
            "¿Seguimos con eso?",
        ],
    }
}

fn details(tono: &str) -> &'static [&'static str] {
    match tono {
        "cercano" => &["sin afán", "cuando puedas", "es rapidito"],
        "formal" => &["cuando tenga un momento", "quedo pendiente de su respuesta"],
        _ => &[],
    }
}

/// — Ensures: devuelve un elemento de `arr` (o `""` si está vacío).
fn pick<'a>(arr: &'a [&'a str], rng: &mut Lcg) -> &'a str {
    if arr.is_empty() {
        return "";
    }
    let i = ((rng.next_f64() * arr.len() as f64) as usize).min(arr.len() - 1);
    let out = arr[i];
    debug_assert!(arr.contains(&out));
    out
}

fn fill(tpl: &str, nombre: &str, tema: &str) -> String {
    tpl.replace("{nombre}", nombre).replace("{tema}", tema)
}

/// Genera variantes de copy para WhatsApp.
///
/// — Ensures: como mucho `n` variantes (tras clamp a `[1, 10]`), todas distintas,
/// con `chars <= max_chars` (tras clamp a `[60, 1000]`) y que pasan [`check_copy`].
pub fn humanize(o: &HumanizeOptions) -> Vec<Variant> {
    let objetivo = match o.objetivo.as_str() {
        "reactivar" | "cobrar" | "avisar" | "agradecer" => o.objetivo.as_str(),
        _ => "general",
    };
    let idioma = if o.idioma == "en" { "en" } else { "es" };
    let tono = match o.tono.as_str() {
        "formal" | "directo" => o.tono.as_str(),
        _ => "cercano",
    };
    let max_chars = o.max_chars.clamp(60, 1000);
    let n = o.n.clamp(1, 10);
    let seed = o.seed.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(7)
    });
    let mut rng = Lcg::new(seed);
    let nombre = if o.nombre.trim().is_empty() {
        if idioma == "en" {
            "there"
        } else {
            "vecino/a"
        }
    } else {
        o.nombre.trim()
    };
    let tema = if o.tema.trim().is_empty() {
        if idioma == "en" {
            "your last order"
        } else {
            "tu último pedido"
        }
    } else {
        o.tema.trim()
    };

    let mut variants = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut guard = 0;
    while variants.len() < n && guard < n * 20 {
        guard += 1;
        let greet = fill(pick(greetings(idioma), &mut rng), nombre, tema);
        let opener = fill(pick(openers(objetivo, idioma), &mut rng), nombre, tema);
        let closer = pick(closers(idioma), &mut rng);
        let detalle = pick(details(tono), &mut rng);

        let mut text = format!("{}, {}.", greet, opener);
        if !detalle.is_empty() {
            let mut chars = detalle.chars();
            if let Some(first) = chars.next() {
                text.push_str(&format!(" {}{}.", first.to_uppercase(), chars.as_str()));
            }
        }
        if max_chars.saturating_sub(text.chars().count()) >= closer.chars().count() + 2 {
            text.push_str(&format!(" {}", closer));
        }
        text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > max_chars {
            let mut cut: String = text.chars().take(max_chars - 1).collect();
            cut = cut.trim_end().to_string();
            cut.push('…');
            text = cut;
        }

        let check = check_copy(&text);
        if !check.ok || !seen.insert(text.clone()) {
            continue;
        }
        let chars = text.chars().count();
        debug_assert!(chars <= max_chars, "variante excede max_chars");
        variants.push(Variant { text, chars });
    }
    debug_assert!(variants.len() <= n);
    debug_assert!(variants.iter().all(|v| check_copy(&v.text).ok));
    debug_assert!(variants.iter().all(|v| v.chars == v.text.chars().count()));
    variants
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(objetivo: &str, nombre: &str, tema: &str, n: usize, seed: u64) -> HumanizeOptions {
        HumanizeOptions {
            objetivo: objetivo.into(),
            nombre: nombre.into(),
            tema: tema.into(),
            n,
            seed: Some(seed),
            ..Default::default()
        }
    }

    #[test]
    fn genera_variantes_distintas_personalizadas_y_limpias() {
        let vs = humanize(&opts("reactivar", "Ana", "pedido de gorras", 3, 42));
        assert_eq!(vs.len(), 3);
        let uniq: std::collections::HashSet<_> = vs.iter().map(|v| v.text.clone()).collect();
        assert_eq!(uniq.len(), 3);
        for v in &vs {
            assert!(v.text.contains("Ana"), "{}", v.text);
            assert!(v.text.contains("pedido de gorras"), "{}", v.text);
            assert!(check_copy(&v.text).ok, "{:?}", check_copy(&v.text));
        }
    }

    #[test]
    fn respeta_max_chars() {
        let mut o = opts("cobrar", "Beto", "la factura", 2, 9);
        o.max_chars = 80;
        for v in &humanize(&o) {
            assert!(v.chars <= 80, "{} > 80: {}", v.chars, v.text);
        }
    }

    #[test]
    fn defaults_sin_nombre_ni_tema() {
        let vs = humanize(&HumanizeOptions {
            n: 1,
            seed: Some(1),
            ..Default::default()
        });
        assert_eq!(vs.len(), 1);
        assert!(!vs[0].text.is_empty());
    }

    #[test]
    fn determinista_con_misma_semilla() {
        let a = humanize(&opts("avisar", "Carla", "envío", 2, 123));
        let b = humanize(&opts("avisar", "Carla", "envío", 2, 123));
        assert_eq!(a, b);
    }

    #[test]
    fn check_copy_detecta() {
        assert!(!check_copy("Hola, espero que te encuentres bien").ok);
        assert!(check_copy("Te cuento — es rápido")
            .tells
            .iter()
            .any(|t| t.contains("guion largo")));
        assert!(!check_copy("Oferta imperdible, haz clic aquí")
            .spam
            .is_empty());
        assert!(check_copy("Hola Ana, ¿seguimos con lo del pedido?").ok);
    }
}
