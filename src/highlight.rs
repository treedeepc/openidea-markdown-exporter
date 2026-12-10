//! Lightweight offline lexer ported from md2other's CodeHighlighter.
//! Produces styled text only; never evaluates source or loads grammars.
use crate::document::{Inline, TextStyle};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Plain,
    Kotlin,
    Java,
    Json,
    Shell,
}
fn family(language: &str) -> Family {
    match language.to_ascii_lowercase().as_str() {
        "kotlin" | "kt" | "kts" => Family::Kotlin,
        "java" => Family::Java,
        "json" | "json5" => Family::Json,
        "bash" | "sh" | "shell" | "zsh" => Family::Shell,
        _ => Family::Plain,
    }
}
fn next(source: &str, index: usize) -> Option<char> {
    source.get(index..)?.chars().next()
}
fn advance_while(source: &str, start: usize, pred: impl Fn(char) -> bool) -> usize {
    let mut index = start;
    for c in source[start..].chars() {
        if !pred(c) {
            break;
        }
        index += c.len_utf8();
    }
    index
}
fn identifier_end(source: &str, start: usize) -> usize {
    advance_while(source, start, |c| c == '_' || c.is_alphanumeric())
}
fn nonspace(source: &str, start: usize) -> usize {
    advance_while(source, start, char::is_whitespace)
}
fn is_keyword(family: Family, word: &str) -> bool {
    let words = match family {
        Family::Kotlin => {
            "as break by catch class companion continue data do else enum finally for fun if import in inline interface internal is object override package private protected public return sealed suspend throw try val var when while"
        }
        Family::Java => {
            "break case catch class continue default do else enum extends final finally for if implements import interface new package private protected public return static switch throw throws try void while"
        }
        Family::Json => "true false null",
        Family::Shell => {
            "case cd do done echo elif else esac exit export fi for function gradle gradlew if in local pwd return set then unset while"
        }
        Family::Plain => "",
    };
    words.split_whitespace().any(|w| w == word)
}
fn emit(out: &mut Vec<Inline>, text: &str, token: Option<&str>) {
    if text.is_empty() {
        return;
    }
    let mut style = TextStyle {
        code: true,
        ..Default::default()
    };
    style.color = match token {
        Some("comment") => {
            style.italic = true;
            Some([0x6e, 0x77, 0x81])
        }
        Some("keyword") => {
            style.bold = true;
            Some([0xcf, 0x22, 0x2e])
        }
        Some("string") => Some([0x0a, 0x30, 0x69]),
        Some("number" | "literal" | "key") => Some([0x05, 0x50, 0xae]),
        Some("function") => Some([0x82, 0x50, 0xdf]),
        Some("type" | "variable") => Some([0x95, 0x38, 0x00]),
        Some("annotation") => Some([0x11, 0x63, 0x29]),
        _ => None,
    };
    if let Some(Inline::Text {
        text: old,
        style: previous,
    }) = out.last_mut()
    {
        if previous == &style {
            old.push_str(text);
            return;
        }
    }
    out.push(Inline::Text {
        text: text.to_owned(),
        style,
    });
}
pub fn highlight(source: &str, language: &str) -> Vec<Inline> {
    let family = family(language);
    let mut out = Vec::new();
    if family == Family::Plain {
        emit(&mut out, source, None);
        return out;
    }
    let mut index = 0;
    while index < source.len() {
        let c = next(source, index).unwrap();
        let tail = &source[index..];
        let (end, token) =
            if matches!(family, Family::Kotlin | Family::Java) && tail.starts_with("/*") {
                (
                    source[index + 2..]
                        .find("*/")
                        .map(|n| index + 2 + n + 2)
                        .unwrap_or(source.len()),
                    Some("comment"),
                )
            } else if matches!(family, Family::Kotlin | Family::Java) && tail.starts_with("//") {
                (
                    tail.find('\n').map(|n| index + n).unwrap_or(source.len()),
                    Some("comment"),
                )
            } else if family == Family::Shell
                && c == '#'
                && (index == 0
                    || source[..index]
                        .chars()
                        .next_back()
                        .is_some_and(|p| p.is_whitespace() || ";|&(".contains(p)))
            {
                (
                    tail.find('\n').map(|n| index + n).unwrap_or(source.len()),
                    Some("comment"),
                )
            } else if c == '"' || c == '\'' || c == '\u{60}' {
                let delim = if family == Family::Kotlin && tail.starts_with("\"\"\"") {
                    "\"\"\"".to_owned()
                } else {
                    c.to_string()
                };
                let mut end = index + delim.len();
                while end < source.len() {
                    if source[end..].starts_with(&delim) {
                        end += delim.len();
                        break;
                    }
                    if next(source, end) == Some('\\') && delim.len() == 1 {
                        end += 1;
                        if let Some(ch) = next(source, end) {
                            end += ch.len_utf8();
                        }
                    } else {
                        end += next(source, end).unwrap().len_utf8();
                    }
                }
                let token =
                    if family == Family::Json && next(source, nonspace(source, end)) == Some(':') {
                        "key"
                    } else {
                        "string"
                    };
                (end, Some(token))
            } else if family == Family::Kotlin && c == '@' {
                let end = identifier_end(source, index + 1);
                if end > index + 1 {
                    (end, Some("annotation"))
                } else {
                    (index + 1, None)
                }
            } else if family == Family::Shell && c == '$' {
                let start = index + 1;
                let end = if next(source, start) == Some('{') {
                    source[start..]
                        .find('}')
                        .map(|n| start + n + 1)
                        .unwrap_or(source.len())
                } else {
                    identifier_end(source, start)
                };
                (end, Some("variable"))
            } else if c.is_numeric() {
                (
                    advance_while(source, index, |ch| {
                        ch.is_alphanumeric() || "._".contains(ch)
                    }),
                    Some("number"),
                )
            } else if c == '_' || c.is_alphabetic() {
                let end = identifier_end(source, index);
                let word = &source[index..end];
                let token = if is_keyword(family, word) {
                    Some("keyword")
                } else if matches!(word, "true" | "false" | "null") {
                    Some("literal")
                } else if next(source, nonspace(source, end)) == Some('(') {
                    Some("function")
                } else if word.chars().next().is_some_and(char::is_uppercase)
                    && word.chars().skip(1).any(char::is_lowercase)
                {
                    Some("type")
                } else {
                    None
                };
                (end, token)
            } else {
                (index + c.len_utf8(), None)
            };
        emit(&mut out, &source[index..end], token);
        index = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::plain_text;
    #[test]
    fn kotlin_preserves_source_and_colors_semantics() {
        let code = "@Serializable\ndata class User(val name: String) {\n  fun greet() = \"你好\"\n  // comment\n}\n";
        let runs = highlight(code, "kt");
        assert_eq!(plain_text(&runs), code);
        assert!(runs.iter().any(|r|matches!(r,Inline::Text{text,style} if text=="fun"&&style.bold&&style.color==Some([207,34,46]))));
        assert!(
            runs.iter()
                .any(|r| matches!(r,Inline::Text{text,style} if text.contains("//")&&style.italic))
        );
        assert!(runs.iter().any(|r|matches!(r,Inline::Text{text,style} if text=="greet"&&style.color==Some([130,80,223]))));
    }
    #[test]
    fn json_keys_shell_variables_and_unknown_languages() {
        assert!(highlight("{\"key\": \"值\"}","json").iter().any(|r|matches!(r,Inline::Text{text,style} if text=="\"key\""&&style.color==Some([5,80,174]))));
        let code = "echo $HOME # 中文\n";
        assert_eq!(plain_text(&highlight(code, "sh")), code);
        assert!(highlight(code, "sh").iter().any(
            |r| matches!(r,Inline::Text{text,style} if text=="$HOME"&&style.color==Some([149,56,0]))
        ));
        assert!(
            highlight("<script>unsafe()</script>", "unknown")
                .iter()
                .all(|r| matches!(r,Inline::Text{style,..} if style.color.is_none()))
        );
    }
    #[test]
    fn uppercase_constants_are_not_types_and_strings_are_safe() {
        let code = "val URL = User(\"<b>\\\\\\\"</b>\")\nval text = \"\"\"多行\n字符串\"\"\"";
        let runs = highlight(code, "kotlin");
        assert_eq!(plain_text(&runs), code);
        assert!(runs.iter().any(|r|matches!(r,Inline::Text{text,style} if text=="User"&&style.color==Some([130,80,223]))));
        assert!(runs.iter().any(
            |r| matches!(r,Inline::Text{text,style} if text.contains("URL")&&style.color.is_none())
        ));
    }
}
