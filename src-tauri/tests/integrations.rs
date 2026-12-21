//! Fixed synthetic inputs. No desktop, network or environment variables required.
#[path = "support/figma.rs"]
mod figma;
use std::path::Path;

const SOURCE: &str = "tests/fixtures/figma/laranjapay.fig";

#[test]
fn fig_round_trip_preserves_laranjapay_layers_and_images() -> figma::Check {
    let doc = figma::round_trip(Path::new(SOURCE))?;
    assert_eq!(
        (doc.pages.len(), doc.node_count, doc.images.len()),
        (3, 117, 1)
    );
    Ok(())
}

#[test]
fn local_fig_image_recovery() -> figma::Check {
    let (images, frames) = figma::recover_images(
        Path::new("tests/fixtures/figma/selection.fig"),
        Path::new(SOURCE),
    )?;
    assert_eq!((images, frames), (1, 3));
    Ok(())
}

#[test]
fn clipboard_import_preserves_three_frames_and_embedded_avatar() -> figma::Check {
    let doc = figma::clipboard(Path::new("tests/fixtures/figma/selection.clipboard.html"))?;
    let ids = doc
        .pages
        .iter()
        .flat_map(|p| &p.children)
        .map(|n| n.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["20:100", "20:200", "20:300"]);
    assert_eq!(doc.images.len(), 1);
    assert!(figforge_lib::figma::image_recovery::missing(&doc).is_empty());
    Ok(())
}
