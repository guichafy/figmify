//! Where an imported design came from, as the person wrote it. Nothing here is fetched: the credit goes
//! to the README of the project, which is what is published with the code.
use super::project::invalid;
use super::web_app::escape_markdown;
use crate::error::AppResult;
use regex::Regex;
use serde::Deserialize;

const CC_BY: &str = "https://creativecommons.org/licenses/by/4.0/deed.pt-br";

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Origin {
    title: String,
    url: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    license: String,
}

impl Origin {
    /// The same addresses that `communityLink` accepts in `src/lib/community.ts`.
    fn check(&self) -> AppResult<()> {
        let address = Regex::new(r"^https://www\.figma\.com/community/file/\d{1,30}(/[A-Za-z0-9%._~-]{1,200})?$").expect("valid pattern");
        if !address.is_match(&self.url) {
            return Err(invalid("Use o endereço de um arquivo da Community, como https://www.figma.com/community/file/123."));
        }
        let texts = [&self.title, &self.author, &self.license];
        if texts.iter().any(|text| text.chars().count() > 200 || text.chars().any(char::is_control)) {
            return Err(invalid("Use até 200 caracteres, em uma linha, no nome, no autor e na licença."));
        }
        Ok(())
    }

    /// The section of the README, with a credit ready to be copied to the published app.
    pub(crate) fn credit(&self) -> AppResult<String> {
        self.check()?;
        let shown = |text: &str| escape_markdown(text.trim());
        let title = match self.title.trim() {
            "" => "Template da Figma Community".to_owned(),
            title => shown(title),
        };
        let author = match self.author.trim() {
            "" => String::new(),
            author => format!(", de {}", shown(author)),
        };
        let license = self.license.trim();
        let is_cc_by = Regex::new(r"(?i)^cc[ -]by([ -]4(\.0)?)?$").expect("valid pattern").is_match(license);
        let licensed = match license {
            "" => String::new(),
            _ if is_cc_by => format!(", sob a licença [CC BY 4.0]({CC_BY})"),
            other => format!(", sob a licença {}", shown(other)),
        };
        let next = match license {
            "" => "A licença não foi informada na importação. Confira na página do template antes de publicar o app.",
            _ if is_cc_by => "A CC BY 4.0 permite usar e modificar, inclusive em produtos comerciais, desde que o crédito apareça. Mantenha o parágrafo acima, ou um equivalente, no que você publicar.",
            _ => "Confira na licença se o app publicado precisa mostrar este crédito.",
        };
        Ok(format!(
            "\n## Origem do design\n\nEste projeto parte de [{title}]({}){author}{licensed}. O design foi modificado.\n\n{next}\n",
            self.url
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://www.figma.com/community/file/1449766519562113977/material-dashboard";

    fn credit(url: &str, title: &str, author: &str, license: &str) -> AppResult<String> {
        Origin { title: title.into(), url: url.into(), author: author.into(), license: license.into() }.credit()
    }

    #[test]
    fn the_credit_names_the_source_the_author_and_the_license() {
        let text = credit(URL, "Material Dashboard", "Creative Tim", "cc by 4.0").unwrap();
        assert!(text.contains(&format!(
            "Este projeto parte de [Material Dashboard]({URL}), de Creative Tim, sob a licença [CC BY 4.0]({CC_BY}). O design foi modificado."
        )), "{text}");
        assert!(credit(URL, "Kit", "", "MIT").unwrap().contains(&format!("[Kit]({URL}), sob a licença MIT.")));
        let unknown = credit(URL, "", "", " ").unwrap();
        assert!(unknown.contains("[Template da Figma Community]") && unknown.contains("não foi informada"), "{unknown}");
    }

    #[test]
    fn what_was_written_cannot_change_the_readme() {
        let text = credit(URL, "A](https://x) <b>", "[x](y)", "`z`").unwrap();
        assert!(text.contains(&format!(r"[A\](https://x) \<b\>]({URL}), de \[x\](y), sob a licença \`z\`.")), "{text}");
        for url in ["http://www.figma.com/community/file/1", "https://www.figma.com.evil.dev/community/file/1", "https://www.figma.com/design/1",
            "https://www.figma.com/community/file/1/a)b", "https://www.figma.com/community/file/1\n"] {
            assert!(credit(url, "Kit", "", "").is_err(), "{url}");
        }
        assert!(credit(URL, "Kit", "a\n# b", "").is_err());
    }
}
