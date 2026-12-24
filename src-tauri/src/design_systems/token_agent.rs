//! Prompt builders and deterministic simulator fallback for configuring Figma Tokens
//! with the active Design System via Devin ACP.

use crate::design_systems::tokens_scanner::{scan_repository_tokens, RepoTokensScan};
use crate::design_systems::DesignSystemProfile;
use crate::figma::tokens::{
    extract_design_tokens_with_config, normalize_css_var, DesignToken, ObservedLayerToken,
};
use crate::workspace::WorkspaceState;
use serde_json::json;
use std::path::Path;

pub const TOKEN_PROPOSAL_FENCE: &str = "figmify-token-proposal";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenTaskKind {
    Suggest,
    Configure,
}

pub fn build_token_task_instructions(
    ws: &WorkspaceState,
    repo_dir: &Path,
    kind: TokenTaskKind,
) -> String {
    let ds = ws.active_ds();
    let bundle = extract_design_tokens_with_config(
        &ws.documents,
        &ds.reference_tokens,
        Some(&ds.token_config),
    );
    let scan = scan_repository_tokens(repo_dir, ds, &bundle.tokens, &bundle.observed_tokens).ok();

    let figma_tokens: Vec<&DesignToken> = bundle
        .tokens
        .iter()
        .filter(|t| matches!(t.source_kind.as_str(), "figma_variable" | "figma_style"))
        .take(64)
        .collect();
    let observed_preview: Vec<&ObservedLayerToken> =
        bundle.observed_tokens.iter().take(24).collect();

    let mut out = String::new();
    match kind {
        TokenTaskKind::Suggest => {
            out.push_str(
                "\n### Tarefa de Tokens do Design System (MODO SOMENTE LEITURA / SUGESTÃO)\n\
- **NÃO edite, crie nem remova arquivos do repositório** neste turno.\n\
- Inspecione o repositório (ex.: `components.json`, arquivos CSS/`:root`/`@theme`/`.dark`, `tailwind.config.*`, temas MUI `createTheme`, arquivos de tokens JSON e, se aplicável, definições do pacote do Design System) e consulte `get_design_tokens` e `get_active_design_system` via MCP.\n\
- Mapeie cada token do Figma para o token equivalente real no Design System ativo (`map_existing`), ou proponha a criação (`create_in_code`) / ajuste de valor (`update_value`) quando necessário.\n",
            );
        }
        TokenTaskKind::Configure => {
            out.push_str(
                "\n### Tarefa de Tokens do Design System (MODO CONFIGURAÇÃO NO PROJETO)\n\
- Inspecione os arquivos reais de estilo/tema do repositório e consulte `get_design_tokens` e `get_active_design_system` via MCP.\n\
- Configure os tokens do Figma diretamente nos arquivos reais consumidos pelo projeto (respeitando a stack do Design System ativo: Tailwind v4 `@theme`, shadcn `:root`/`.dark`, MUI `createTheme`, CSS vars ou DTCG JSON). Não crie arquivos órfãos sem importá-los e não instale pacotes sem autorização explícita.\n\
- Ao final, emita o bloco estruturado atualizado refletindo exatamente o que ficou configurado.\n",
            );
        }
    }

    if figma_tokens.is_empty() && !observed_preview.is_empty() {
        out.push_str(
            "- **Fallback sem Variables/Styles no Figma:** os documentos abertos (ou a colagem do clipboard) não possuem Figma Variables nem Styles. Use os valores reais observados nas camadas abaixo para inferir nomes semânticos e parear com o Design System ativo, marcando `\"inferredFromLayers\": true` em cada item inferido.\n",
        );
    }

    if let Some(ref s) = scan {
        let summary = json!({
            "detectedFormat": s.detected_format,
            "detectedModeStrategy": s.detected_mode_strategy,
            "targetFiles": s.target_files,
            "cssPrefix": s.css_prefix,
            "repoTokensSample": s.repo_tokens.iter().take(48).collect::<Vec<_>>(),
            "deterministicSuggestions": s.suggested_mappings.iter().take(32).collect::<Vec<_>>(),
        });
        out.push_str("\n#### Diagnóstico estático inicial do repositório\n```json\n");
        out.push_str(&serde_json::to_string_pretty(&summary).unwrap_or_default());
        out.push_str("\n```\n");
    }

    let figma_summary = json!({
        "figmaTokens": figma_tokens,
        "observedLayerTokens": if figma_tokens.is_empty() { &observed_preview[..] } else { &observed_preview[..observed_preview.len().min(8)] },
        "currentTokenConfig": ds.token_config,
    });
    out.push_str("\n#### Tokens do Figma e configuração atual do DS\n```json\n");
    out.push_str(&serde_json::to_string_pretty(&figma_summary).unwrap_or_default());
    out.push_str("\n```\n");

    out.push_str(&format!(
        "\n#### Formato obrigatório da proposta estruturada\n\
Ao concluir sua resposta, inclua **exatamente um** bloco cercado com a linguagem `{fence}` contendo JSON válido no formato abaixo (caminhos sempre relativos ao repositório, sem `..` nem caminhos absolutos):\n\
```{fence}\n\
{{\n\
  \"summary\": \"Resumo curto em português do Brasil do que foi mapeado ou configurado\",\n\
  \"format\": \"tailwind-v4 | shadcn-css-vars | css-vars | mui-theme | dtcg-json | custom\",\n\
  \"targetFiles\": [\"src/index.css\"],\n\
  \"cssPrefix\": \"--color-\",\n\
  \"modeStrategy\": \"class-dark | data-theme | media | mui-color-schemes | none\",\n\
  \"notes\": \"Convenções importantes de uso dos tokens neste Design System\",\n\
  \"mappings\": [\n\
    {{\n\
      \"figmaTokenName\": \"color/brand/primary\",\n\
      \"figmaCollection\": \"Semantic Tokens\",\n\
      \"tokenType\": \"color\",\n\
      \"codeToken\": \"--primary\",\n\
      \"usageHint\": \"bg-primary\",\n\
      \"modeValues\": {{ \"Light\": \"#4F46E5\", \"Dark\": \"#818CF8\" }},\n\
      \"action\": \"map_existing | create_in_code | update_value\",\n\
      \"reason\": \"Explicação curta do vínculo\",\n\
      \"inferredFromLayers\": false\n\
    }}\n\
  ],\n\
  \"plannedCodeChanges\": [\"Descrição objetiva de cada arquivo a criar ou atualizar\"],\n\
  \"warnings\": [\"Eventuais lacunas ou cores sem correspondência\"]\n\
}}\n\
```\n",
        fence = TOKEN_PROPOSAL_FENCE
    ));

    out
}

/// Deterministic offline proposal generator used by the local ACP simulator (`--acp-mock-agent`).
pub fn simulate_token_proposal(
    ds: &DesignSystemProfile,
    tokens: &[DesignToken],
    observed: &[ObservedLayerToken],
    scan: Option<&RepoTokensScan>,
    configure_mode: bool,
) -> String {
    let format = scan
        .map(|s| s.detected_format.clone())
        .unwrap_or_else(|| ds.token_config.format.clone());
    let mode_strategy = scan
        .map(|s| s.detected_mode_strategy.clone())
        .unwrap_or_else(|| ds.token_config.mode_strategy.clone());
    let target_files = scan
        .filter(|s| !s.target_files.is_empty())
        .map(|s| s.target_files.clone())
        .or_else(|| {
            (!ds.token_config.target_files.is_empty()).then(|| ds.token_config.target_files.clone())
        })
        .unwrap_or_else(|| vec![default_target_for_format(&format).to_string()]);

    let mut mappings = Vec::new();
    let formal: Vec<&DesignToken> = tokens
        .iter()
        .filter(|t| matches!(t.source_kind.as_str(), "figma_variable" | "figma_style"))
        .collect();

    if !formal.is_empty() {
        for tok in formal.iter().take(24) {
            let repo_match = scan.and_then(|s| {
                s.suggested_mappings
                    .iter()
                    .find(|m| m.figma_token_name.eq_ignore_ascii_case(&tok.name))
            });
            let code_token = repo_match
                .map(|m| m.code_token.clone())
                .unwrap_or_else(|| {
                    tok.mapped_code_token
                        .clone()
                        .unwrap_or_else(|| tok.css_var.clone())
                });
            let usage_hint = repo_match
                .and_then(|m| m.usage_hint.clone())
                .or_else(|| tok.usage_hint.clone())
                .or_else(|| Some(format!("var({code_token})")));
            let action = if repo_match.is_some() {
                "map_existing"
            } else {
                "create_in_code"
            };
            let mode_values = if tok.mode_values.is_empty() {
                json!({ "Light": tok.value })
            } else {
                json!(tok.mode_values)
            };
            mappings.push(json!({
                "figmaTokenName": tok.name,
                "figmaCollection": tok.collection,
                "tokenType": tok.token_type,
                "codeToken": code_token,
                "usageHint": usage_hint,
                "modeValues": mode_values,
                "action": action,
                "reason": if repo_match.is_some() {
                    "Correspondência encontrada no repositório."
                } else {
                    "Sugestão local gerada a partir do token do Figma."
                },
                "inferredFromLayers": false
            }));
        }
    } else {
        for obs in observed.iter().take(12) {
            let role = obs.roles.first().map(String::as_str).unwrap_or("token");
            let figma_name = format!("{}/{}", obs.kind, obs.suggested_css_var.trim_start_matches("--"));
            let code_token = normalize_css_var(&figma_name);
            mappings.push(json!({
                "figmaTokenName": figma_name,
                "figmaCollection": "Inferido das camadas",
                "tokenType": if obs.kind == "radius" || obs.kind == "spacing" { "dimension" } else { obs.kind.as_str() },
                "codeToken": code_token,
                "usageHint": format!("var({code_token})"),
                "modeValues": { "Light": obs.value },
                "action": "create_in_code",
                "reason": format!("Valor {} observado {}x (papel: {}).", obs.value, obs.count, role),
                "inferredFromLayers": true
            }));
        }
    }

    let summary = if configure_mode {
        format!(
            "Simulação local: proposta de configuração de {} token(s) para {} em {}. Conecte um agente ACP para editar os arquivos do repositório automaticamente.",
            mappings.len(),
            ds.name,
            target_files.join(", ")
        )
    } else {
        format!(
            "Simulação local: {} mapeamento(s) sugerido(s) para {} ({}). Revise e clique em Aplicar ao Design System.",
            mappings.len(),
            ds.name,
            format
        )
    };

    let payload = json!({
        "summary": summary,
        "format": format,
        "targetFiles": target_files,
        "cssPrefix": scan.and_then(|s| s.css_prefix.clone()).or_else(|| ds.token_config.css_prefix.clone()),
        "modeStrategy": mode_strategy,
        "notes": format!("Configuração de tokens para {} ({}).", ds.name, ds.styling),
        "mappings": mappings,
        "plannedCodeChanges": target_files.iter().map(|f| format!("Atualizar tokens do Design System em {f}")).collect::<Vec<_>>(),
        "warnings": if formal.is_empty() {
            vec!["Nenhuma Figma Variable ou Style encontrado nos arquivos abertos; sugestões inferidas a partir das camadas visíveis.".to_string()]
        } else {
            vec![]
        }
    });

    format!(
        "{summary}\n\n```{fence}\n{}\n```",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into()),
        fence = TOKEN_PROPOSAL_FENCE
    )
}

fn default_target_for_format(format: &str) -> &'static str {
    match format {
        "mui-theme" => "src/theme.ts",
        "dtcg-json" => "tokens/design-tokens.dtcg.json",
        "tailwind-v4" | "shadcn-css-vars" => "src/index.css",
        _ => "src/styles/tokens.css",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_systems::DesignSystemStore;

    #[test]
    fn simulator_emits_structured_proposal_for_both_formal_and_observed_fallback() {
        let store = DesignSystemStore::default();
        let ds = store.active();
        let observed = vec![ObservedLayerToken {
            kind: "color".into(),
            value: "#4F46E5".into(),
            count: 5,
            roles: vec!["accent".into()],
            sample_layers: vec!["Primary Button".into()],
            suggested_css_var: "--observed-accent-1".into(),
        }];
        let output = simulate_token_proposal(ds, &[], &observed, None, false);
        assert!(output.contains("```figmify-token-proposal"));
        assert!(output.contains("\"inferredFromLayers\": true"));
        assert!(output.contains("#4F46E5"));

        let configure_output = simulate_token_proposal(ds, &[], &observed, None, true);
        assert!(configure_output.contains("Conecte um agente ACP"));
        assert!(!configure_output.contains("Devin"));
    }
}
