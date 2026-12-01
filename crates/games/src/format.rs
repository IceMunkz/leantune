//! Reading and changing one value in a game's settings file, keeping every
//! other byte (comments, order, spacing, line endings) as it was.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// `[Section]` then `key=value` lines (Unreal Engine, many others).
    Ini,
    /// Valve KeyValues: `"key"  "value"` lines (Source / Source 2 games).
    ValveKv,
    /// `key "value"` console variable lines (Unity games like Rust).
    Convars,
    /// A JSON object; keys are top-level, values JSON literals.
    Json,
}

pub fn key_is_valid(format: Format, key: &str) -> bool {
    match format {
        Format::Ini => ini_key(key).is_some(),
        _ => !key.is_empty() && !key.contains(['"', '\n', ' ']),
    }
}

fn ini_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix('[')?;
    let (section, name) = rest.split_once(']')?;
    (!section.is_empty() && !name.is_empty()).then_some((section, name))
}

/// A line without its line ending, and the ending.
fn split_end(line: &str) -> (&str, &str) {
    let body = line.trim_end_matches(['\r', '\n']);
    (body, &line[body.len()..])
}

/// Find the line holding `key`. Returns (line index, value start, value end)
/// in that line's body.
fn locate(format: Format, lines: &[&str], key: &str) -> Option<(usize, usize, usize)> {
    match format {
        Format::Ini => {
            let (section, name) = ini_key(key)?;
            let mut current = String::new();
            for (i, line) in lines.iter().enumerate() {
                let (body, _) = split_end(line);
                let t = body.trim_start_matches('\u{feff}').trim();
                if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    current = s.to_string();
                    continue;
                }
                if section != "*" && current != section {
                    continue;
                }
                let Some(eq) = body.find('=') else { continue };
                if body[..eq].trim_start_matches('\u{feff}').trim() == name {
                    let after = &body[eq + 1..];
                    let start = eq + 1 + (after.len() - after.trim_start().len());
                    return Some((i, start, body.len()));
                }
            }
            None
        }
        Format::ValveKv => {
            let quoted = format!("\"{key}\"");
            for (i, line) in lines.iter().enumerate() {
                let (body, _) = split_end(line);
                let lead = body.len() - body.trim_start().len();
                let Some(after) = body[lead..].strip_prefix(&quoted) else { continue };
                let off = lead + quoted.len();
                let gap = after.len() - after.trim_start().len();
                let vstart = off + gap;
                let rest = &body[vstart..];
                let v = rest.strip_prefix('"')?;
                let close = v.find('"')?;
                return Some((i, vstart + 1, vstart + 1 + close));
            }
            None
        }
        Format::Convars => {
            for (i, line) in lines.iter().enumerate() {
                let (body, _) = split_end(line);
                let t = body.trim_start_matches('\u{feff}');
                let lead = body.len() - t.len();
                let Some(after) = t.strip_prefix(key) else { continue };
                if !after.starts_with([' ', '\t']) {
                    continue;
                }
                let vstart = lead + key.len() + (after.len() - after.trim_start().len());
                let rest = &body[vstart..];
                return match rest.strip_prefix('"') {
                    Some(v) => v.find('"').map(|c| (i, vstart + 1, vstart + 1 + c)),
                    None => Some((i, vstart, vstart + rest.trim_end().len())),
                };
            }
            None
        }
        Format::Json => {
            let quoted = format!("\"{key}\"");
            let mut depth = 0i32;
            for (i, line) in lines.iter().enumerate() {
                let (body, _) = split_end(line);
                let t = body.trim_start_matches('\u{feff}').trim_start();
                if depth == 1 {
                    if let Some(after) = t.strip_prefix(&quoted) {
                        let after_trim = after.trim_start();
                        if let Some(v) = after_trim.strip_prefix(':') {
                            let lead = body.len() - t.len();
                            let vstart = lead + quoted.len() + (after.len() - after_trim.len()) + 1;
                            let vstart = vstart + (v.len() - v.trim_start().len());
                            // Exactly one scalar token; everything after it
                            // (a comma, more properties, a brace) is kept.
                            let len = json_scalar_len(&body[vstart..])?;
                            return Some((i, vstart, vstart + len));
                        }
                    }
                }
                depth += json_depth_change(body);
            }
            None
        }
    }
}

/// Length of the JSON scalar (string, number, true, false, null) at the
/// start of `s`, if it is one and is followed by a delimiter.
fn json_scalar_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let len = match *b.first()? {
        b'"' => {
            let mut esc = false;
            let mut end = None;
            for (i, &c) in b.iter().enumerate().skip(1) {
                match c {
                    _ if esc => esc = false,
                    b'\\' => esc = true,
                    b'"' => {
                        end = Some(i + 1);
                        break;
                    }
                    _ => {}
                }
            }
            end?
        }
        b'-' | b'0'..=b'9' => b.iter().take_while(|c| c.is_ascii_digit() || b"+-.eE".contains(c)).count(),
        _ => ["true", "false", "null"].iter().find(|w| s.starts_with(*w))?.len(),
    };
    let rest = s[len..].trim_start();
    (rest.is_empty() || rest.starts_with([',', '}', ']'])).then_some(len)
}

/// Net `{`/`[` minus `}`/`]` on a line, ignoring those inside strings.
fn json_depth_change(line: &str) -> i32 {
    let mut d = 0;
    let mut in_str = false;
    let mut esc = false;
    for c in line.chars() {
        if in_str {
            match c {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' | '[' => d += 1,
            '}' | ']' => d -= 1,
            _ => {}
        }
    }
    d
}

/// The value of `key` as written in the file (without the quotes the format
/// puts around it), or `None` if the file doesn't have it.
pub fn get(format: Format, text: &str, key: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (i, a, b) = locate(format, &lines, key)?;
    let (body, _) = split_end(lines[i]);
    Some(body[a..b].trim().to_string())
}

/// The file with `key` set to `value`, or `None` if it doesn't have `key`.
pub fn set(format: Format, text: &str, key: &str, value: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (i, a, b) = locate(format, &lines, key)?;
    let (body, end) = split_end(lines[i]);
    let new_line = format!("{}{}{}{}", &body[..a], value, &body[b..], end);
    let mut out = String::with_capacity(text.len() + value.len());
    for (j, l) in lines.iter().enumerate() {
        out.push_str(if j == i { &new_line } else { l });
    }
    Some(out)
}

/// Do two values mean the same? Case, quotes and number formatting
/// (`0.000000` = `0`) don't matter.
pub fn same_value(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_matches('"').to_ascii_lowercase();
    let (a, b) = (norm(a), norm(b));
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_sections_and_wildcard() {
        let t = "\u{feff}[A]\r\nx=1\r\n[B]\r\nx = 2\r\ny=hello world\r\n";
        assert_eq!(get(Format::Ini, t, "[A]x").as_deref(), Some("1"));
        assert_eq!(get(Format::Ini, t, "[B]x").as_deref(), Some("2"));
        assert_eq!(get(Format::Ini, t, "[*]y").as_deref(), Some("hello world"));
        assert_eq!(get(Format::Ini, t, "[A]y"), None);
        let s = set(Format::Ini, t, "[B]x", "9").unwrap();
        assert_eq!(s, "\u{feff}[A]\r\nx=1\r\n[B]\r\nx = 9\r\ny=hello world\r\n");
        assert_eq!(set(Format::Ini, t, "[C]x", "1"), None);
    }

    #[test]
    fn valve_keyvalues() {
        let t = "\"video.cfg\"\n{\n\t\"setting.mat_vsync\"\t\t\"1\"\n\t\"setting.mat_vsync_extra\"\t\"7\"\n}\n";
        assert_eq!(get(Format::ValveKv, t, "setting.mat_vsync").as_deref(), Some("1"));
        let s = set(Format::ValveKv, t, "setting.mat_vsync", "0").unwrap();
        assert!(s.contains("\t\"setting.mat_vsync\"\t\t\"0\"\n"));
        assert!(s.contains("\"setting.mat_vsync_extra\"\t\"7\""));
        assert_eq!(get(Format::ValveKv, t, "setting.missing"), None);
    }

    #[test]
    fn convars_quoted_and_bare() {
        let t = "graphics.vsync \"1\"\ngraphics.vsync2 \"5\"\nfps.limit 144\n";
        assert_eq!(get(Format::Convars, t, "graphics.vsync").as_deref(), Some("1"));
        assert_eq!(get(Format::Convars, t, "fps.limit").as_deref(), Some("144"));
        let s = set(Format::Convars, t, "graphics.vsync", "0").unwrap();
        assert_eq!(s, "graphics.vsync \"0\"\ngraphics.vsync2 \"5\"\nfps.limit 144\n");
        assert_eq!(set(Format::Convars, t, "fps.limit", "0").unwrap(), "graphics.vsync \"1\"\ngraphics.vsync2 \"5\"\nfps.limit 0\n");
    }

    #[test]
    fn json_top_level_only() {
        let t = "{\n  \"SSR\": \"Ultra\",\n  \"Display\": {\n    \"VSync\": true\n  },\n  \"VSync\": false,\n  \"Last\": 3\n}\n";
        assert_eq!(get(Format::Json, t, "SSR").as_deref(), Some("\"Ultra\""));
        assert_eq!(get(Format::Json, t, "VSync").as_deref(), Some("false"));
        assert_eq!(get(Format::Json, t, "Display"), None);
        let s = set(Format::Json, t, "SSR", "\"Off\"").unwrap();
        assert!(s.contains("  \"SSR\": \"Off\",\n"));
        let s = set(Format::Json, &s, "Last", "0").unwrap();
        assert!(s.contains("  \"Last\": 0\n}"));
        assert!(s.contains("    \"VSync\": true"));
    }

    #[test]
    fn json_keeps_the_rest_of_the_line() {
        let t = "{\n  \"SSR\": \"High\", \"TextureQuality\": 3,\n  \"Last\": 1 }\n";
        let s = set(Format::Json, t, "SSR", "\"Off\"").unwrap();
        assert_eq!(s, "{\n  \"SSR\": \"Off\", \"TextureQuality\": 3,\n  \"Last\": 1 }\n");
        let s = set(Format::Json, t, "Last", "0").unwrap();
        assert!(s.ends_with("\"Last\": 0 }\n"));
        assert_eq!(get(Format::Json, "{\n  \"A\": \"x\\\"y\",\n}", "A").as_deref(), Some("\"x\\\"y\""));
        // Not a scalar: left alone.
        assert_eq!(get(Format::Json, "{\n  \"A\": [1, 2],\n}", "A"), None);
    }

    #[test]
    fn values_compare_loosely() {
        assert!(same_value("0.000000", "0"));
        assert!(same_value("False", "false"));
        assert!(same_value("\"Off\"", "off"));
        assert!(!same_value("1", "0"));
    }
}
