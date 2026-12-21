use super::*;

// A turn can be cancelled at any await (including the initial JS evaluation).
// Queue restoration on the same ordered CDP connection before the next action.
// The isolated world also has a watchdog if Chrome stops accepting requests.
struct Restore {
    requests: mpsc::Sender<Request>,
    session: String,
    params: Option<Value>,
}

impl Drop for Restore {
    fn drop(&mut self) {
        if let Some(params) = self.params.take() {
            let req = json!({"method":"Runtime.evaluate","sessionId":self.session,"params":params});
            let _ = self.requests.try_send((req, oneshot::channel().0));
        }
    }
}

impl Browser {
    pub(super) async fn stable_capture(&mut self, context: i64) -> AppResult<BrowserFrame> {
        let params = json!({
            "contextId":context,
            "expression":"globalThis.restoreComparison?.()",
            "returnByValue":true
        });
        let mut restore = Restore {
            requests: self.requests.clone(),
            session: self.session.clone(),
            params: Some(params.clone()),
        };
        let result = async {
            let ready = self
                .call(
                    "Runtime.evaluate",
                    json!({
                        "contextId":context,
                        "expression":include_str!("comparison.js"),
                        "awaitPromise":true, "returnByValue":true
                    }),
                )
                .await?;
            if ready["result"]["value"] != true {
                return Err(AppError::UnstableComparison);
            }
            let frame = self.capture(true).await?;
            // A canvas, video or JS timer may still be painting. Withhold the
            // report rather than sending transient differences to the agent.
            sleep(Duration::from_millis(100)).await;
            let check = self.screenshot(true).await?;
            if frame.image != check {
                return Err(AppError::UnstableComparison);
            }
            Ok(frame)
        }
        .await;
        let restored = self.call("Runtime.evaluate", params).await?;
        restore.params = None;
        if restored["result"]["value"] != true {
            return Err(AppError::UnstableComparison);
        }
        result
    }
}
