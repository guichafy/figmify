//! Independent local renderers keep the shared target, page state and 1×
//! comparison metrics unchanged, including when the grid is abandoned.
use super::*;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
pub(super) struct Grid {
    pages: Vec<Browser>,
    sizes: Vec<Size>,
    url: String,
}

impl Grid {
    pub(super) async fn refresh(
        &mut self,
        primary: &mut Browser,
        sizes: Vec<Size>,
    ) -> AppResult<Vec<BrowserFrame>> {
        if sizes.is_empty() {
            *self = Self::default();
            return Ok(vec![]);
        }
        if !(2..=3).contains(&sizes.len())
            || sizes
                .iter()
                .any(|s| !(240..=1920).contains(&s.width) || !(320..=1200).contains(&s.height))
        {
            return Err(invalid(
                "Escolha duas ou três telas entre 240 × 320 e 1920 × 1200 px.",
            ));
        }
        let history = timeout(Duration::from_secs(4), primary.navigation_history())
            .await
            .map_err(|_| disconnected())??;
        let index = history["currentIndex"].as_u64().ok_or_else(disconnected)? as usize;
        let url = local_url(
            history["entries"][index]["url"]
                .as_str()
                .ok_or_else(disconnected)?,
            primary.port,
        )?
        .to_string();
        if self.url != url || self.sizes != sizes {
            *self = Self::default();
            let pages = futures_util::future::try_join_all(
                sizes
                    .iter()
                    .map(|size| Browser::open(&url, size.width, size.height)),
            )
            .await?;
            self.url = url;
            self.sizes = sizes;
            self.pages = pages;
        }
        futures_util::future::try_join_all(
            self.pages
                .iter_mut()
                .map(|page| page.action(BrowserAction::Frame)),
        )
        .await
    }
}
