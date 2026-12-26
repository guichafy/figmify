//! Serves the images of the open `.fig` files to the window, one by one, instead of sending all of them
//! with the project. Nothing outside the open files is reachable.

use crate::workspace::WorkspaceState;
use base64::{engine::general_purpose::STANDARD, Engine};
use parking_lot::Mutex;
use tauri::http::{header, Request, Response, StatusCode};

pub const SCHEME: &str = "figmify-image";

/// The pages of the app itself. A project opened in a frame may show an address, but never read its bytes.
const ORIGINS: [&str; 3] = ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"];
#[cfg(debug_assertions)]
const DEV_ORIGIN: &str = "http://localhost:1420";

fn is_app(origin: &str) -> bool {
    #[cfg(debug_assertions)]
    if origin == DEV_ORIGIN {
        return true;
    }
    ORIGINS.contains(&origin)
}

fn find(ws: &WorkspaceState, path: &str) -> Option<(String, Vec<u8>)> {
    // `convertFileSrc` escapes the separator between the document and the image.
    let path = path.trim_start_matches('/').replace("%2F", "/").replace("%3A", ":");
    let (doc_id, hash) = path.rsplit_once('/')?;
    let doc = ws.documents.iter().find(|doc| doc.id == doc_id)?;
    let (mime, data) = doc.images.get(hash)?.strip_prefix("data:")?.split_once(";base64,")?;
    mime.starts_with("image/").then_some(())?;
    Some((mime.to_owned(), STANDARD.decode(data).ok()?))
}

/// Gives the project back before returning. WebKit takes the answer on the main thread and waits for
/// it, so a caller that still held the project would stop the app as soon as a command wanted it.
pub fn serve(workspace: &Mutex<WorkspaceState>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let found = find(&workspace.lock(), request.uri().path());
    respond(found, request)
}

fn respond(found: Option<(String, Vec<u8>)>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let mut response = Response::builder().header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if let Some(origin) = request.headers().get(header::ORIGIN).filter(|o| o.to_str().is_ok_and(is_app)) {
        response = response.header(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin).header(header::VARY, "Origin");
    }
    match found {
        // The address has the hash of the bytes.
        Some((mime, bytes)) => response
            .header(header::CONTENT_TYPE, mime)
            .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable")
            .body(bytes),
        None => response.status(StatusCode::NOT_FOUND).body(Vec::new()),
    }
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_images_of_open_files_are_served_and_only_the_app_reads_them() {
        let mut ws = WorkspaceState::initialize_with_sample();
        let id = ws.documents[0].id.clone();
        ws.documents[0].images.insert("abc".into(), "data:image/png;base64,AQID".into());
        let ws = Mutex::new(ws);
        let get = |path: &str, origin: &str| {
            let request = Request::builder().uri(format!("{SCHEME}://localhost/{path}"))
                .header(header::ORIGIN, origin).body(Vec::new()).unwrap();
            let response = serve(&ws, &request);
            // Whoever delivers the answer must not hold the project.
            assert!(ws.try_lock().is_some());
            response
        };
        let found = get(&format!("{}%2Fabc", id.replace(':', "%3A")), "tauri://localhost");
        assert_eq!((found.status(), found.body().as_slice()), (StatusCode::OK, &[1, 2, 3][..]));
        assert_eq!(found.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(found.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "tauri://localhost");
        let other = get(&format!("{id}%2Fabc"), "http://localhost:5173");
        assert!(other.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none());
        for path in [format!("{id}%2Fmissing"), "other%2Fabc".into(), "..%2F..%2Fetc%2Fpasswd".into(), String::new()] {
            assert_eq!(get(&path, "tauri://localhost").status(), StatusCode::NOT_FOUND, "{path}");
        }
    }
}
