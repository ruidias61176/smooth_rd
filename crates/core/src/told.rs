//! What Claude Code wants to say, from the hook it calls when it is done or needs somebody.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// It waits for an answer. Otherwise it is done.
    pub asks: bool,
    /// The folder it works in, without the way there.
    pub place: String,
    pub text: String,
    /// The programs it runs in, from the inside out: one of them has the window.
    pub inside: Vec<u32>,
}

/// From what the hook gets. `None` for what nobody has to know.
pub fn read(json: &str) -> Option<Told> {
    let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let asks = match text("hook_event_name") {
        "Stop" => false,
        "Notification" => match text("notification_type") {
            // Older versions do not say which kind it is.
            "" | "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => true,
            _ => return None,
        },
        _ => return None,
    };
    let said = if asks { text("message") } else { text("last_assistant_message") };
    // The first line that says something, without the signs of Markdown.
    let line = said.lines().map(|l| l.trim().trim_start_matches(['#', '>', '-', '*', ' '])).find(|l| l.chars().any(char::is_alphanumeric)).unwrap_or_default();
    let line: String = line.replace("**", "").replace('`', "").chars().take(160).collect();
    let place = text("cwd").trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or_default().to_string();
    Some(Told { asks, place, text: line, inside: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn done_or_asking() {
        let t = read(r#"{"hook_event_name":"Stop","cwd":"C:\\Users\\rui\\smooth_rd","last_assistant_message":"\n\n## **Feito**, com `cargo`\nmais"}"#).unwrap();
        assert_eq!((t.asks, t.place.as_str(), t.text.as_str()), (false, "smooth_rd", "Feito, com cargo"));
        let t = read(r#"{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash","cwd":"/home/x/"}"#).unwrap();
        assert_eq!((t.asks, t.place.as_str()), (true, "x"));
        assert!(read(r#"{"hook_event_name":"Notification","notification_type":"idle_prompt","message":"waiting"}"#).is_none(), "it was said when it was done");
        assert!(read(r#"{"hook_event_name":"PreToolUse"}"#).is_none() && read("").is_none() && read("[]").is_none());
        assert!(read(r#"{"hook_event_name":"Stop"}"#).unwrap().text.is_empty());
    }
}
