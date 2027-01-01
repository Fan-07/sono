//! Lyrics in another language, by Google Translate: the free web endpoint that needs no key.
//! It isn't a documented service, so everything here copes with it saying no. Only the words of
//! a song are sent, and only once somebody turns translation on.

use std::time::Duration;

use serde_json::Value;

const URL: &str = "https://translate.googleapis.com/translate_a/single";
const UA: &str = concat!("Sono/", env!("CARGO_PKG_VERSION"), " (+https://github.com/Fan-07/sono)");
/// As much as is asked for in one go, in letters.
const AT_ONCE: usize = 4000;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Translated {
    /// The language they were in ("ne"), as far as it could tell.
    pub from: String,
    /// One for each line asked about, in order. Empty where there was nothing to translate.
    pub lines: Vec<String>,
}

/// A language code, and nothing else ("en", "zh-CN").
fn is_language(s: &str) -> bool {
    (2..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
}

/// Translate `lines` into the language `to`.
pub fn lines(lines: &[String], to: &str) -> Result<Translated, String> {
    lines_with(lines, to, |text| {
        let fields = [("client", "gtx"), ("sl", "auto"), ("tl", to), ("dt", "t"), ("q", text)];
        let body = crate::net::post_form(URL, &fields, UA, Duration::from_secs(15))?;
        serde_json::from_slice(&body).map_err(|_| "the translation didn't make sense".to_string())
    })
}

fn lines_with(lines: &[String], to: &str, ask: impl Fn(&str) -> Result<Value, String>) -> Result<Translated, String> {
    if !is_language(to) {
        return Err("that isn't a language Sono knows".into());
    }
    // a chorus is asked about once
    let mut each: Vec<&str> = Vec::new();
    for l in lines.iter().map(|l| l.trim()).filter(|l| l.chars().any(char::is_alphabetic)) {
        if !each.contains(&l) {
            each.push(l);
        }
    }
    let mut from = String::new();
    let mut known = std::collections::HashMap::new();
    let mut rest = each.as_slice();
    while !rest.is_empty() {
        let mut size = 0;
        let n = rest.iter().take_while(|l| { size += l.chars().count() + 1; size <= AT_ONCE }).count().max(1);
        let (now, later) = rest.split_at(n);
        rest = later;
        let v = ask(&now.join("\n"))?;
        let got = by_line(&v, now.len()).ok_or("the translation didn't make sense")?;
        if from.is_empty() {
            from = v[2].as_str().unwrap_or_default().to_string();
        }
        known.extend(now.iter().copied().zip(got));
    }
    Ok(Translated { from, lines: lines.iter().map(|l| known.get(l.trim()).cloned().unwrap_or_default()).collect() })
}

/// Google answers in pieces, each with the words it came from. Those say which line a piece
/// belongs to, even where the translation itself lost a line break.
fn by_line(v: &Value, n: usize) -> Option<Vec<String>> {
    let mut out = vec![String::new(); n];
    let mut at = 0;
    for piece in v[0].as_array()? {
        let (Some(text), Some(was)) = (piece[0].as_str(), piece[1].as_str()) else { continue };
        let breaks = was.matches('\n').count();
        let parts: Vec<&str> = text.split('\n').collect();
        if parts.len() == breaks + 1 {
            for (i, p) in parts.iter().enumerate() {
                out.get_mut(at + i).into_iter().for_each(|l| l.push_str(p));
            }
        } else {
            out.get_mut(at)?.push_str(&text.replace('\n', " "));
        }
        at += breaks;
    }
    // (every line has to have been gone through, or they'd sit under the wrong words)
    (at + 1 == n).then(|| out.into_iter().map(|l| l.trim().to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    fn own(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn every_line_gets_its_own_words() {
        let asked = RefCell::new(Vec::new());
        let t = lines_with(&own(&["नमस्ते", "", "♪", "राम्रो दिन। ठिक छ", "नमस्ते"]), "en", |q| {
            asked.borrow_mut().push(q.to_string());
            Ok(json!([[["Hello\n", "नमस्ते\n"], ["Good day. ", "राम्रो दिन। "], ["It's fine", "ठिक छ"]], null, "ne"]))
        })
        .unwrap();
        assert_eq!(t.from, "ne");
        assert_eq!(t.lines, own(&["Hello", "", "", "Good day. It's fine", "Hello"]));
        assert_eq!(*asked.borrow(), ["नमस्ते\nराम्रो दिन। ठिक छ"], "a repeated line is asked about once, and a note never");
    }

    #[test]
    fn lines_never_land_under_the_wrong_words() {
        // a line break lost in the translation, but not in what it came from
        let v = json!([[["One two", "a\nb\n"], ["three", "c"]], null, "fr"]);
        assert_eq!(by_line(&v, 3).unwrap(), ["One two", "", "three"]);
        assert!(by_line(&json!([[["one", "a"]], null, "fr"]), 2).is_none());
        assert!(by_line(&json!({"error": 429}), 1).is_none());
    }

    #[test]
    fn long_songs_are_asked_about_in_parts() {
        let song: Vec<String> = (0..300).map(|i| format!("this is line number {i} of a long song")).collect();
        let calls = RefCell::new(0);
        let t = lines_with(&song, "ne", |q| {
            *calls.borrow_mut() += 1;
            assert!(q.chars().count() <= AT_ONCE);
            Ok(json!([[[q.to_uppercase(), q]], null, "en"]))
        })
        .unwrap();
        assert!(*calls.borrow() > 1);
        assert_eq!(t.lines[299], song[299].to_uppercase());
        // nothing to say: nobody's asked; not a language: neither
        assert_eq!(lines_with(&own(&["", "♪"]), "en", |_| panic!()).unwrap().lines.len(), 2);
        assert!(lines_with(&song, "en&x=1", |_| panic!()).is_err());
    }

    /// The real thing: cargo test -p sono-core really_translates -- --ignored
    #[test]
    #[ignore = "needs the internet"]
    fn really_translates() {
        let t = lines(&own(&["आज मौसम राम्रो छ", "", "म खोलामा हिँड्छु", "आज मौसम राम्रो छ"]), "en").unwrap();
        assert_eq!((t.from.as_str(), t.lines.len()), ("ne", 4));
        assert!(t.lines[0].to_lowercase().contains("weather") && t.lines[1].is_empty() && t.lines[0] == t.lines[3], "{t:?}");
    }
}
