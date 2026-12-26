//! One page of the app for each screen of the design, with an address and a notice in place of the
//! code that is still missing.
use super::theme::slug;
use super::{add_layer, json, replace, Files};
use std::collections::HashSet;

/// Names that would shadow another one in the files below.
const TAKEN: &[&str] = &["route", "page", "pendingscreen"];
const MAX_SLUG: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    /// As in the design.
    pub name: String,
    /// The address, such as `/sign-in`.
    pub path: String,
    component: String,
}

impl Page {
    /// Relative to the project root.
    pub fn file(&self) -> String {
        format!("src/pages/{}.tsx", self.component)
    }
}

/// Addresses and files that do not repeat, also on disks that ignore upper case.
pub(crate) fn pages_for<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<Page> {
    let mut taken: HashSet<String> = TAKEN.iter().map(|name| name.to_string()).collect();
    let mut pages = Vec::new();
    for name in names {
        let mut base = slug(name).replace(['.', '_'], "-");
        base.truncate(MAX_SLUG);
        let words: Vec<_> = base.split('-').filter(|word| !word.is_empty()).collect();
        let base = match words.first() {
            None => "tela".to_owned(),
            Some(word) if word.starts_with(|c: char| c.is_ascii_digit()) => format!("tela-{}", words.join("-")),
            Some(_) => words.join("-"),
        };
        let mut slug = base.clone();
        let mut number = 1;
        // `Sign In` and `Signin` would be the same file.
        while !taken.insert(slug.replace('-', "")) {
            number += 1;
            slug = format!("{base}-{number}");
        }
        let component = slug.split('-').map(capitalized).collect();
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = if name.is_empty() { format!("Tela {}", pages.len() + 1) } else { name };
        pages.push(Page { name, path: format!("/{slug}"), component });
    }
    pages
}

fn capitalized(word: &str) -> String {
    let (first, rest) = word.split_at(1);
    first.to_ascii_uppercase() + rest
}

pub(super) fn add_pages(files: &mut Files, pages: &[Page]) {
    add_layer(files, "screens");
    let mut routes = String::new();
    for page in pages {
        routes += &format!("import {0} from \"@/pages/{0}\";\n", page.component);
        files.insert(page.file(), source(page).into_bytes());
    }
    // A screen called "Component Type" already imports a value named ComponentType.
    routes += "\ninterface Route {\n  path: string;\n  name: string;\n  Page: import(\"react\").ComponentType;\n}\n\n";
    routes += "/** The pages of the app. A link to one of them is `<a href=\"#/endereco\">`. */\n";
    routes += "export const routes: Route[] = [\n";
    for page in pages {
        routes += &format!(
            "  {{ path: {}, name: {}, Page: {} }},\n",
            json(&page.path),
            json(&page.name),
            page.component
        );
    }
    files.insert("src/routes.ts".into(), (routes + "];\n").into_bytes());
    files.get_mut("AGENTS.md").expect("template file").extend(GUIDE.as_bytes());
    replace(files, "README.md", HOME_ROW, PAGES_ROWS);
}

/// The name is a string for the parser of JSX, where `{`, `<` and `&` are only text.
fn source(page: &Page) -> String {
    format!(
        "import {{ PendingScreen }} from \"@/components/PendingScreen\";\n\nexport default function {}() {{\n  return <PendingScreen name={{{}}} file=\"{}\" />;\n}}\n",
        page.component,
        json(&page.name),
        page.file()
    )
}

const HOME_ROW: &str = "| `src/App.tsx` | Página inicial, feita para ser substituída |";
const PAGES_ROWS: &str = "| `src/routes.ts` | Endereço de cada página, como `#/entrar` |
| `src/pages/` | Uma página por tela do design. As que faltam implementar mostram um aviso |
| `src/App.tsx` | Abre a página do endereço e lista todas em `#/` |";

const GUIDE: &str = r##"
## Páginas

- `src/routes.ts` lista as páginas e seus endereços. `src/App.tsx` abre a do endereço depois de `#` e, sem endereço, mostra a lista.
- Cada tela do design tem um arquivo em `src/pages/`. Enquanto ele usa `PendingScreen`, a tela falta ser implementada. Ao implementar, substitua o conteúdo do arquivo e mantenha o `export default`.
- Ligue uma página a outra com `<a href="#/endereco">`. Ao criar ou remover uma página, atualize `src/routes.ts`.
- Leve para `src/components/` o que se repete entre as páginas, como menu e cabeçalho.
- Quando nenhuma página usar `PendingScreen`, remova `src/components/PendingScreen.tsx`.
"##;

#[cfg(test)]
mod tests {
    use super::*;

    fn named(names: &[&str]) -> Vec<(String, String)> {
        pages_for(names.iter().copied()).into_iter().map(|page| (page.path.clone(), page.file())).collect()
    }

    #[test]
    fn addresses_and_files_come_from_the_names_of_the_screens() {
        for (name, path, file) in [
            ("Sign In", "/sign-in", "src/pages/SignIn.tsx"),
            ("Configurações da conta", "/configuracoes-da-conta", "src/pages/ConfiguracoesDaConta.tsx"),
            ("📊 Dashboard / v1.2_final", "/dashboard-v1-2-final", "src/pages/DashboardV12Final.tsx"),
            ("404", "/tela-404", "src/pages/Tela404.tsx"),
            ("../../etc", "/etc", "src/pages/Etc.tsx"),
            ("登录", "/tela", "src/pages/Tela.tsx"),
            ("  ", "/tela", "src/pages/Tela.tsx"),
            ("Route", "/route-2", "src/pages/Route2.tsx"),
        ] {
            assert_eq!(named(&[name]), [(path.into(), file.into())], "{name}");
        }
        assert!(named(&[&"tela ".repeat(80)])[0].1.len() < 90);
    }

    #[test]
    fn repeated_names_get_their_own_page() {
        assert_eq!(
            named(&["Sign In", "Signin", "sign-in", "Sign In 2", "登录", "🙂"]).into_iter().map(|(path, _)| path).collect::<Vec<_>>(),
            ["/sign-in", "/signin-2", "/sign-in-3", "/sign-in-2-2", "/tela", "/tela-2"]
        );
    }

    #[test]
    fn the_name_of_a_screen_is_never_code() {
        let page = &pages_for(["</PendingScreen>{alert(1)} \"a\\"])[0];
        assert!(source(page).contains(r#"name={"</PendingScreen>{alert(1)} \"a\\"} file="#), "{}", source(page));
        assert_eq!(pages_for(["Home\n  page"])[0].name, "Home page");
        assert_eq!(pages_for(["Home", " "])[1].name, "Tela 2");
    }
}
