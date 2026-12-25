//! Keep the installed guide and the CLI/MCP answers identical.
use super::{fail, json, Result};
use serde_json::Value;
const CARDS: &str = include_str!("../../../skills/noema-pedagogy/references/api.md");

pub fn lookup(query: &str) -> Result<Value> {
    let mut cards = json!({});
    let topics = CARDS
        .split("\n## ")
        .skip(1)
        .filter_map(|v| v.split_once('\n'))
        .collect::<std::collections::BTreeMap<_, _>>();
    if query.is_empty() {
        return Ok(
            json!({"version":env!("CARGO_PKG_VERSION"),"topics":topics.keys().collect::<Vec<_>>()}),
        );
    }
    if query.split(',').count() > 4 {
        return Err(fail("request up to four API topics"));
    }
    for name in query.split(',').map(str::trim) {
        // Resolve common spellings directly against the shared examples. Prefer
        // a complete method invocation to a prose mention or type name.
        let term = name.trim_end_matches("()");
        let method = term.rsplit(['.', ':']).next().unwrap();
        let receiver = term
            .strip_suffix(method)
            .unwrap()
            .trim_end_matches(['.', ':']);
        let word = |c: char| !c.is_ascii_alphanumeric() && c != '_';
        let selected = topics.get_key_value(name).or_else(|| {
            if method.is_empty() || method.chars().any(word) {
                return None;
            }
            let exact = format!("{term}(");
            let call = format!("{method}(");
            topics
                .iter()
                .filter(|(_, body)| body.split(word).any(|w| w == method))
                .max_by_key(|(_, body)| {
                    (
                        body.contains(&exact),
                        body.contains(&call),
                        !receiver.is_empty() && body.contains(receiver),
                    )
                })
        });
        let Some((topic, body)) = selected else {
            return Err(fail(format!(
                "unknown API {name:.64}, use topics {:?}",
                topics.keys()
            )));
        };
        cards[*topic] = json!(body.trim());
    }
    Ok(cards)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn method_queries_share_the_topic_source_and_deduplicate() {
        let cards =
            lookup("Canvas::fixed_surface,f.progress(),Labels::with_number,number").unwrap();
        assert_eq!(cards, lookup("layers,events,text").unwrap());
        assert_eq!(lookup("Surface::new").unwrap(), lookup("layers").unwrap());
        assert!(lookup("one,two,three,four,five").is_err());
    }
}
