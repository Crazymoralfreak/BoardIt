//! The parts list of a system: what to buy and how many.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::model::System;
use crate::parts::{Category, PartDef};

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub part: String,
    pub name: String,
    pub name_ru: String,
    pub category: Option<Category>,
    pub qty: usize,
    pub labels: Vec<String>,
    pub note: String,
    pub note_ru: String,
}

pub fn build(sys: &System, lib: &[PartDef]) -> Vec<Line> {
    let mut by: BTreeMap<String, Line> = BTreeMap::new();
    for n in &sys.nodes {
        let def = crate::parts::find(lib, &n.part);
        let l = by.entry(n.part.clone()).or_insert_with(|| Line {
            part: n.part.clone(),
            name: def
                .map(|d| d.name.clone())
                .unwrap_or_else(|| n.part.clone()),
            name_ru: def
                .map(|d| d.name_ru.clone())
                .unwrap_or_else(|| n.part.clone()),
            category: def.map(|d| d.category),
            qty: 0,
            labels: Vec::new(),
            note: def.map(|d| d.bom_note.clone()).unwrap_or_default(),
            note_ru: def
                .map(|d| {
                    if d.bom_note_ru.is_empty() {
                        d.bom_note.clone()
                    } else {
                        d.bom_note_ru.clone()
                    }
                })
                .unwrap_or_default(),
        });
        l.qty += 1;
        l.labels.push(n.label.clone());
    }
    let mut v: Vec<Line> = by.into_values().collect();
    v.sort_by_key(|l| (l.category.map(|c| c as u8).unwrap_or(99), l.name.clone()));
    // Wires: one jumper per wire.
    if !sys.wires.is_empty() {
        v.push(Line {
            part: "jumper".into(),
            name: "Jumper wires".into(),
            name_ru: "Провода-перемычки".into(),
            category: None,
            qty: sys.wires.len(),
            labels: Vec::new(),
            note: String::new(),
            note_ru: String::new(),
        });
    }
    v
}

/// The list as CSV (UTF-8, comma separated).
pub fn csv(lines: &[Line], russian: bool) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut out = if russian {
        "Деталь,Количество,Где,Примечание\n".to_owned()
    } else {
        "Part,Qty,Where,Note\n".to_owned()
    };
    for l in lines {
        let name = if russian { &l.name_ru } else { &l.name };
        out.push_str(&format!(
            "{},{},{},{}\n",
            q(name),
            l.qty,
            q(&l.labels.join("; ")),
            q(&l.note)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_parts_and_wires() {
        let s = crate::templates::get("weather-station").unwrap();
        let lines = build(&s, &crate::parts::builtin());
        let jumpers = lines.iter().find(|l| l.part == "jumper").unwrap();
        assert_eq!(jumpers.qty, 8);
        assert_eq!(lines.iter().find(|l| l.part == "rpi5").unwrap().qty, 1);
        let c = csv(&lines, true);
        assert!(c.starts_with("Деталь,"));
        assert!(c.contains("\"Raspberry Pi 5\",1"));
    }
}
