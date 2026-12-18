//! Texts shown outside the web view (the tray). They come from the same
//! dictionaries as the interface.

use std::sync::LazyLock;

use serde_json::Value;

static RU: LazyLock<Value> = LazyLock::new(|| parse(include_str!("../../../src/i18n/ru.json")));
static EN: LazyLock<Value> = LazyLock::new(|| parse(include_str!("../../../src/i18n/en.json")));

fn parse(text: &str) -> Value {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or(Value::Null)
}

fn lookup<'a>(dictionary: &'a Value, key: &str) -> Option<&'a str> {
    key.split('.')
        .try_fold(dictionary, |node, part| node.get(part))?
        .as_str()
}

/// Text for a key such as `native.tray.open`; English when missing, the key when missing everywhere.
pub fn text(lang: &str, key: &str, params: &[(&str, &str)]) -> String {
    let dictionary: &Value = if lang == "ru" { &RU } else { &EN };
    let template = lookup(dictionary, key)
        .or_else(|| lookup(&EN, key))
        .unwrap_or(key);
    params
        .iter()
        .fold(template.to_owned(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves(value: &Value, prefix: &str, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    let path = if prefix.is_empty() {
                        k.clone()
                    } else {
                        format!("{prefix}.{k}")
                    };
                    leaves(v, &path, out);
                }
            }
            _ => out.push(prefix.to_owned()),
        }
    }

    #[test]
    fn both_dictionaries_have_the_same_keys() {
        let (mut ru, mut en) = (Vec::new(), Vec::new());
        leaves(&RU, "", &mut ru);
        leaves(&EN, "", &mut en);
        ru.sort();
        en.sort();
        assert!(!ru.is_empty());
        assert_eq!(ru, en);
    }

    #[test]
    fn texts_are_found_and_filled() {
        assert_eq!(text("ru", "native.tray.quit", &[]), "Выход");
        assert_eq!(text("en", "native.tray.quit", &[]), "Quit");
        assert_eq!(text("en", "no.such.key", &[]), "no.such.key");
        assert!(text("en", "native.tray.connect", &[("name", "garden-pi")]).contains("garden-pi"));
    }
}
