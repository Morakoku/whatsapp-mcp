//! clients - fichas de clientes (audit/wa-clients.json): nombre, número, etiquetas y nota.
//!
//! Además de servir de agenda, unen el nombre de un chat con su número: sin eso,
//! excluir "3001112233" no impediría escribir a "Ana".

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::assistant::{same_contact, save_json};
use crate::util::normalize_to;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub name: String,
    pub number: String,
    pub tags: Vec<String>,
    pub note: String,
}

impl Card {
    /// ¿La ficha es de este contacto (por nombre o por número)?
    pub fn is(&self, contact: &str) -> bool {
        same_contact(&self.name, contact) || same_contact(&self.number, contact)
    }
}

/// Fichas guardadas. Sin archivo no hay ninguna; si está dañado es un error, porque se
/// perdería la relación entre nombres y números excluidos.
pub fn load(path: &Path) -> Result<Vec<Card>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("wa-clients.json ilegible: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("wa-clients.json ilegible: {e}")),
    }
}

fn store(path: &Path, cards: &[Card]) -> Result<(), String> {
    let value = serde_json::to_value(cards).map_err(|e| e.to_string())?;
    save_json(path, &value)
}

/// Todas las formas conocidas de nombrar a `to` (él mismo, su nombre y su número).
pub fn aliases(cards: &[Card], to: &str) -> Vec<String> {
    let mut out = vec![to.to_string()];
    for card in cards.iter().filter(|c| c.is(to)) {
        for v in [&card.name, &card.number] {
            if !v.is_empty() && !out.contains(v) {
                out.push(v.clone());
            }
        }
    }
    out
}

/// Crea o actualiza una ficha; los campos `None` conservan lo que había.
pub fn save(
    path: &Path,
    name: &str,
    number: &str,
    tags: Option<Vec<String>>,
    note: Option<String>,
) -> Result<Card, String> {
    let (name, number) = (normalize_to(name), normalize_to(number));
    if name.is_empty() && number.is_empty() {
        return Err("Falta el parámetro \"name\" o \"number\" (string no vacío).".to_string());
    }
    if !number.is_empty() && number.chars().filter(char::is_ascii_digit).count() < 8 {
        return Err("\"number\" debe ser un teléfono de al menos 8 dígitos.".to_string());
    }
    let mut cards = load(path)?;
    // El número identifica mejor que el nombre: dos personas pueden llamarse igual.
    let found = cards
        .iter()
        .position(|c| !number.is_empty() && same_contact(&c.number, &number))
        .or_else(|| {
            cards.iter().position(|c| {
                !name.is_empty()
                    && same_contact(&c.name, &name)
                    && (number.is_empty() || c.number.is_empty())
            })
        });
    let i = found.unwrap_or_else(|| {
        cards.push(Card::default());
        cards.len() - 1
    });
    let card = &mut cards[i];
    if !name.is_empty() {
        card.name = name;
    }
    if !number.is_empty() {
        card.number = number;
    }
    if let Some(t) = tags {
        card.tags = t;
    }
    if let Some(n) = note {
        card.note = n;
    }
    let out = card.clone();
    store(path, &cards)?;
    Ok(out)
}

/// Une nombres y números vistos en WhatsApp o en una campaña, sin tocar notas ni
/// etiquetas. Devuelve cuántas fichas nuevas o completadas hay.
pub fn link(path: &Path, pairs: &[(String, String)]) -> Result<usize, String> {
    let mut cards = load(path)?;
    let mut changed = 0;
    for (name, number) in pairs {
        let (name, number) = (normalize_to(name), normalize_to(number));
        let digits = number.chars().filter(char::is_ascii_digit).count();
        if name.is_empty() || digits < 8 || same_contact(&name, &number) {
            continue;
        }
        if cards
            .iter()
            .any(|c| same_contact(&c.number, &number) && same_contact(&c.name, &name))
        {
            continue;
        }
        match cards
            .iter_mut()
            .find(|c| c.number.is_empty() && same_contact(&c.name, &name))
        {
            Some(card) => card.number = number,
            None => cards.push(Card {
                name,
                number,
                ..Card::default()
            }),
        }
        changed += 1;
    }
    if changed > 0 {
        store(path, &cards)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fichas_unen_nombre_y_numero() {
        let dir = std::env::temp_dir().join(format!("wa-clients-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wa-clients.json");
        assert!(load(&path).unwrap().is_empty());
        save(&path, "Ana", "", Some(vec!["vip".into()]), None).unwrap();
        // Completa la misma ficha y conserva las etiquetas.
        let card = save(&path, "Ana", "+57 300 111 2233", None, Some("nota".into())).unwrap();
        assert_eq!((card.tags.len(), card.note.as_str()), (1, "nota"));
        assert_eq!(load(&path).unwrap().len(), 1);
        let cards = load(&path).unwrap();
        assert!(aliases(&cards, "ana").contains(&"+573001112233".to_string()));
        assert!(aliases(&cards, "3001112233").contains(&"Ana".to_string()));
        assert_eq!(aliases(&cards, "Beto"), vec!["Beto"]);
        // Otra Ana con otro número es otra ficha; las dos cuentan como alias.
        assert_eq!(
            link(&path, &[("Ana".into(), "3009998877".into())]).unwrap(),
            1
        );
        assert_eq!(aliases(&load(&path).unwrap(), "Ana").len(), 3);
        assert_eq!(
            link(&path, &[("Ana".into(), "3009998877".into())]).unwrap(),
            0
        );
        assert!(save(&path, "", "", None, None).is_err());
        std::fs::write(&path, "{").unwrap();
        assert!(load(&path).is_err());
        assert!(save(&path, "Ana", "", None, None).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
