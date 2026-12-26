//! Only known categories and numeric positions leave the CDP worker. Even an
//! exception's first line or the path of a local request can contain secrets.
use super::*;
use std::collections::VecDeque;

#[derive(Clone, Serialize, Debug)]
pub struct Diagnostic {
    pub id: u64,
    pub kind: &'static str,
    pub line: Option<u64>,
    pub column: Option<u64>,
}

#[derive(Default)]
pub struct Diagnostics {
    next: u64,
    entries: VecDeque<Diagnostic>,
    overlay: bool,
    pub include: bool,
}

impl Diagnostics {
    pub fn observe(&mut self, msg: &Value, port: u16) {
        let p = &msg["params"];
        let (kind, data) = match msg["method"].as_str() {
            Some("Page.frameNavigated") if p["frame"]["parentId"].is_null() => {
                self.clear();
                self.overlay = false;
                return;
            }
            Some("Runtime.exceptionThrown") => {
                let e = &p["exceptionDetails"];
                let name = match e["exception"]["className"].as_str() {
                    Some("TypeError") => "TypeError",
                    Some("ReferenceError") => "ReferenceError",
                    Some("SyntaxError") => "SyntaxError",
                    Some("RangeError") => "RangeError",
                    _ => "Exceção não tratada",
                };
                (name, e)
            }
            Some("Console.messageAdded") if p["message"]["level"] == "error" => {
                ("Erro no console", &p["message"])
            }
            Some("Log.entryAdded") if p["entry"]["level"] == "error" => (
                match p["entry"]["source"].as_str() {
                    Some("network") => "Falha de rede",
                    Some("javascript") => "Erro JavaScript",
                    _ => "Erro do navegador",
                },
                &p["entry"],
            ),
            _ => return,
        };
        if data["url"]
            .as_str()
            .is_some_and(|s| !s.is_empty() && local_url(s, port).is_err())
        {
            return;
        }
        let one_based = |v: &Value| v.as_u64().and_then(|n| n.checked_add(1));
        self.push(
            kind,
            one_based(&data["lineNumber"]).or(data["line"].as_u64()),
            one_based(&data["columnNumber"]).or(data["column"].as_u64()),
        );
    }

    fn push(&mut self, kind: &'static str, line: Option<u64>, column: Option<u64>) {
        if self.entries.len() == 40 {
            self.entries.pop_front();
        }
        self.next += 1;
        self.entries.push_back(Diagnostic {
            id: self.next,
            kind,
            line,
            column,
        });
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn since(&self, since: u64) -> Vec<Diagnostic> {
        self.entries
            .iter()
            .filter(|d| d.id > since)
            .cloned()
            .collect()
    }
}

impl Browser {
    pub(super) async fn check_overlay(&mut self) {
        if let Ok(result) = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression":"!!document.querySelector('vite-error-overlay')",
                    "silent":true, "returnByValue":true
                }),
            )
            .await
        {
            let present = result["result"]["value"] == true;
            let mut log = self.diagnostics.lock();
            if present && !log.overlay {
                log.push("Erro de compilação do Vite", None, None);
            }
            log.overlay = present;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_only_bounded_categories_and_numeric_positions() {
        let mut buf = Diagnostics::default();
        for _ in 0..55 {
            buf.observe(
                &json!({"method":"Runtime.exceptionThrown","params":{"exceptionDetails":{
                    "exception":{"className":"untrusted","description":"untrusted"},"lineNumber":1
                }}}),
                9000,
            );
        }
        buf.observe(
            &json!({"method":"Log.entryAdded","params":{"entry":{
                "level":"error","url":"https://example.invalid","text":"untrusted"
            }}}),
            9000,
        );
        assert_eq!(buf.entries.len(), 40);
        assert_eq!(buf.since(54).len(), 1);
        assert_eq!(buf.since(54)[0].line, Some(2));
        assert!(!serde_json::to_string(&buf.entries)
            .unwrap()
            .contains("untrusted"));
        buf.observe(
            &json!({"method":"Page.frameNavigated","params":{"frame":{}}}),
            9000,
        );
        assert!(buf.entries.is_empty());
    }
}
