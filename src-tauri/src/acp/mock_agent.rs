//! Local ACP v1 agent. The transcript, MCP measurements and optional file write
//! all travel over the same interfaces used by a connected external agent.
use super::{mock_design, mock_preview};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

pub(super) fn bridge(server: &Value) -> Option<(&str, &str)> {
    let addr = server["args"]
        .as_array()?
        .windows(2)
        .find(|pair| pair[0] == "--bridge-addr")?[1]
        .as_str()?;
    let token = server["env"]
        .as_array()?
        .iter()
        .find(|var| var["name"] == super::BRIDGE_TOKEN_ENV)?["value"]
        .as_str()?;
    Some((addr, token))
}

pub fn run_mock_acp_agent_stdio() -> ! {
    let _ = run(io::stdin().lock(), io::stdout().lock());
    std::process::exit(0);
}

fn mock_config_options(current_model: &str) -> Value {
    json!([{
        "id":"model", "name":"Modelo", "category":"model", "type":"select",
        "currentValue": current_model,
        "options":[{"value":"figmify-local", "name":"Simulação local"}]
    }])
}

fn run(mut reader: impl BufRead, mut stdout: impl Write) -> io::Result<()> {
    let mut cwd = PathBuf::new();
    let mut server = None;
    let mut current_model = "figmify-local".to_owned();
    let mut next_request = 1000;
    while let Some(msg) = read_message(&mut reader)? {
        let Some(method) = msg["method"].as_str() else {
            continue;
        };
        let Some(id) = msg.get("id") else { continue };
        let params = &msg["params"];
        let result = match method {
            "initialize" => json!({
                "protocolVersion":1, "agentCapabilities":{},
                "agentInfo":{"name":"figmify-acp-simulator","title":"Simulador local","version":env!("CARGO_PKG_VERSION")}
            }),
            "session/new" => {
                cwd = PathBuf::from(params["cwd"].as_str().unwrap_or("."));
                server = params["mcpServers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|server| server["name"] == "figmify")
                    .cloned();
                json!({
                    "sessionId": format!("sim-{}",uuid::Uuid::new_v4()),
                    "configOptions": mock_config_options(&current_model)
                })
            }
            "session/set_config_option" => {
                let config_id = params["configId"].as_str();
                let value = params["value"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                match (config_id, value) {
                    (Some("model"), Some(next_model)) => {
                        current_model = next_model.to_owned();
                        json!({"configOptions": mock_config_options(&current_model)})
                    }
                    _ => {
                        writeln!(
                            stdout,
                            "{}",
                            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"Invalid config option"}})
                        )?;
                        stdout.flush()?;
                        continue;
                    }
                }
            }
            "session/prompt" => {
                let mut turn = MockTurn {
                    reader: &mut reader,
                    writer: &mut stdout,
                    sid: &params["sessionId"],
                    request: next_request,
                };
                next_request += 2;
                let prompt = params["prompt"][0]["text"].as_str().unwrap_or_default();
                let reason = turn.respond(prompt, &cwd, server.as_ref())?;
                json!({"stopReason":reason})
            }
            _ => {
                writeln!(
                    stdout,
                    "{}",
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method"}})
                )?;
                stdout.flush()?;
                continue;
            }
        };
        writeln!(
            stdout,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"result":result})
        )?;
        stdout.flush()?;
    }
    Ok(())
}

fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        if let Ok(msg) = serde_json::from_str(&line) {
            return Ok(Some(msg));
        }
    }
}

struct MockTurn<'a, R, W> {
    reader: &'a mut R,
    writer: &'a mut W,
    sid: &'a Value,
    request: u64,
}

impl<R: BufRead, W: Write> MockTurn<'_, R, W> {
    fn update(&mut self, update: Value) -> io::Result<()> {
        writeln!(
            self.writer,
            "{}",
            json!({
                "jsonrpc":"2.0", "method":"session/update","params":{"sessionId":self.sid,"update":update}
            })
        )?;
        self.writer.flush()
    }

    fn stream(&mut self, mut message: &str) -> io::Result<()> {
        while !message.is_empty() {
            let mut end = message.len().min(2048);
            while !message.is_char_boundary(end) {
                end -= 1;
            }
            self.update(json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text": &message[..end]}}))?;
            message = &message[end..];
            if !cfg!(test) {
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        }
        Ok(())
    }

    fn ask(&mut self, method: &str, mut params: Value) -> io::Result<Option<Value>> {
        params["sessionId"] = self.sid.clone();
        let id = self.request;
        self.request += 1;
        writeln!(
            self.writer,
            "{}",
            json!({"jsonrpc":"2.0","method":method,"id":id,"params":params})
        )?;
        self.writer.flush()?;
        while let Some(msg) = read_message(self.reader)? {
            if msg["method"] == "session/cancel" && msg["params"]["sessionId"] == *self.sid {
                return Ok(None);
            }
            if msg["id"] == id {
                return Ok(Some(msg));
            }
        }
        Ok(None)
    }

    fn design(&mut self, prompt: &str, server: Option<&Value>) -> io::Result<&'static str> {
        let Some(endpoint) = server.and_then(bridge) else {
            self.stream(
                "O modo Design precisa da ponte MCP ao vivo. Reconecte o agente com o MCP ativo.",
            )?;
            return Ok("end_turn");
        };
        let id = format!("design-{}", self.request);
        self.update(json!({"sessionUpdate":"tool_call","kind":"read","title":"Ler páginas e Design System","toolCallId":id,"status":"in_progress"}))?;
        let draft = mock_design::prepare(prompt, endpoint);
        self.update(json!({"sessionUpdate":"tool_call_update","toolCallId":id,"status":if draft.is_ok() {"completed"} else {"failed"}}))?;
        let Ok(mut draft) = draft else {
            self.stream("Não consegui consultar o Canvas ou o Design System. Reconecte o agente e tente novamente.")?;
            return Ok("end_turn");
        };
        self.stream("O simulador usa um modelo editável com textos de exemplo. Posso adicionar o rascunho ao Canvas sem alterar as telas existentes ou gerar código.\n\n")?;
        let tool = json!({
            "toolCallId":format!("compose-{}",self.request), "kind":"edit",
            "title":format!("Criar {}",draft.name),
            "rawInput":draft.summary()
        });
        self.update(json!({"sessionUpdate":"tool_call","kind":"edit","title":tool["title"],"toolCallId":tool["toolCallId"],"status":"pending"}))?;
        let Some(answer) = self.ask(
            "session/request_permission",
            json!({
                "toolCall":tool,
                "options":[
                    {"optionId":"allow-once","kind":"allow_once","name":"Criar no Canvas"},
                    {"optionId":"reject-once","kind":"reject_once","name":"Descartar"}
                ]
            }),
        )?
        else {
            return Ok("cancelled");
        };
        let approved = answer["result"]["outcome"]["optionId"] == "allow-once";
        let mut created = None;
        let (title, text, status) = if !approved {
            (
                "Rascunho descartado",
                "Nenhum frame alterado.".into(),
                "completed",
            )
        } else {
            match draft.apply(endpoint) {
                Ok(id) => {
                    created = Some(id.clone());
                    let message = format!("Criei “{}” ({id}) no Canvas. Selecione as camadas para editar o conteúdo e os componentes. A simulação usa o catálogo local e não interpreta todos os detalhes do pedido.", draft.name);
                    ("MCP · compose_frame", message, "completed")
                }
                Err(_) => ("MCP · compose_frame","Não consegui confirmar a criação. Confira o Canvas antes de tentar novamente.".into(),"failed")
            }
        };
        self.update(json!({"sessionUpdate":"tool_call_update","toolCallId":tool["toolCallId"],"status":status,"title":title}))?;
        self.stream(&text)?;
        if let Some(frame) = created.filter(|_| prompt.contains("\n### Figmify · três etapas\n")) {
            self.stream(if draft.verified(endpoint, &frame) {
                " Conferi a estrutura do frame pelo MCP. Revise o resultado visual no Canvas."
            } else {
                " Não consegui conferir a estrutura pelo MCP."
            })?;
        }
        Ok("end_turn")
    }

    fn simulate_tokens(
        &mut self,
        prompt: &str,
        cwd: &std::path::Path,
        server: Option<&Value>,
    ) -> io::Result<&'static str> {
        let configure = prompt.contains("MODO CONFIGURAÇÃO NO PROJETO");
        let tool_id = format!("tokens-{}", self.request);
        self.update(json!({
            "sessionUpdate":"tool_call", "toolCallId":tool_id, "kind":"read",
            "title":"MCP · get_design_tokens e get_active_design_system", "status":"in_progress"
        }))?;

        let fetch_tool = |name: &str| -> Option<String> {
            let srv = server?;
            if let Some((addr, token)) = bridge(srv) {
                crate::mcp_server::call_live_bridge(addr, token, name, &json!({})).ok()
            } else {
                let snap = srv["args"]
                    .as_array()?
                    .windows(2)
                    .find(|pair| pair[0] == "--snapshot")?[1]
                    .as_str()?;
                let mut ws = crate::mcp_server::load_workspace_from_snapshot(std::path::Path::new(snap)).ok()?;
                Some(crate::mcp_server::execute_mcp_tool_on_workspace(&mut ws, name, &json!({})).0)
            }
        };

        let ds: crate::design_systems::DesignSystemProfile = fetch_tool("get_active_design_system")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_else(|| crate::design_systems::DesignSystemStore::default().active().clone());
        let bundle: crate::figma::tokens::TokenExportBundle = fetch_tool("get_design_tokens")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_else(|| crate::figma::tokens::TokenExportBundle {
                tokens: vec![],
                observed_tokens: vec![],
                dtcg_json: "{}".into(),
                css_variables: String::new(),
                tailwind_theme: String::new(),
                shadcn_css: String::new(),
            });

        self.update(json!({
            "sessionUpdate":"tool_call_update", "toolCallId":tool_id, "status":"completed"
        }))?;

        let scan = crate::design_systems::tokens_scanner::scan_repository_tokens(
            cwd,
            &ds,
            &bundle.tokens,
            &bundle.observed_tokens,
        )
        .ok();
        let text = crate::design_systems::token_agent::simulate_token_proposal(
            &ds,
            &bundle.tokens,
            &bundle.observed_tokens,
            scan.as_ref(),
            configure,
        );
        self.stream(&text)?;
        Ok("end_turn")
    }

    fn respond(
        &mut self,
        prompt: &str,
        cwd: &std::path::Path,
        server: Option<&Value>,
    ) -> io::Result<&'static str> {
        let guided = prompt.contains("\n### Figmify · três etapas\n");
        if guided {
            let stages = if prompt.starts_with(super::DESIGN_PREFIX) {
                ["Estrutura e Auto Layout", "Conteúdo e componentes", "Verificar o Canvas"]
            } else {
                ["Componentes e tokens", "Implementar blocos", "Montagem e revisão 1×"]
            };
            let entries = stages.map(|content|json!({"content":content,"priority":"medium","status":"pending"}));
            self.update(json!({"sessionUpdate":"plan","entries":entries}))?;
        }
        if let Some(design) = prompt.strip_prefix(super::DESIGN_PREFIX) {
            return self.design(design, server);
        }
        if prompt.contains("### Tarefa de Tokens do Design System") {
            return self.simulate_tokens(prompt, cwd, server);
        }
        let request = prompt
            .strip_prefix("Pedido do usuário\n")
            .unwrap_or(prompt)
            .split("\n\n")
            .next()
            .unwrap_or_default()
            .to_lowercase();
        if request.contains("criar um novo frame no canvas") {
            self.stream("Abra o chat de Canvas & IR para montar um rascunho editável no Canvas.")?;
            return Ok("end_turn");
        }
        let selection = prompt.lines().find_map(|line| {
            serde_json::from_str::<Value>(line.strip_prefix("Figmify target: ")?).ok()
        });
        if selection.is_none() && prompt.starts_with("Pedido do usuário\n") {
            self.stream("Para testar o simulador, selecione um frame e marque Anexar. O agente também pode trabalhar sem uma seleção.")?;
            return Ok("end_turn");
        }
        let tool_id = format!("context-{}", self.request);
        let context = if let (Some(selection), Some(server)) = (selection, server) {
            self.update(json!({
                "sessionUpdate":"tool_call", "toolCallId":tool_id, "kind":"read",
                "title":"MCP · get_implementation_context", "status":"in_progress"
            }))?;
            let context = mock_preview::fetch(&selection, server).ok();
            self.update(json!({
                "sessionUpdate":"tool_call_update", "toolCallId":tool_id,
                "status":if context.is_some() {"completed"} else {"failed"}
            }))?;
            context
        } else {
            None
        };

        if request.contains("sem editar arquivos") || request.starts_with("audite ") {
            let review = context
                .as_ref()
                .map(mock_preview::review)
                .unwrap_or_else(|| {
                    "Anexe uma camada e ative o MCP para revisar os mapeamentos.".into()
                });
            self.stream(&review)?;
            return Ok("end_turn");
        }
        if guided {
            if let Some(context) = &context {
                self.stream(&mock_preview::review(context))?;
            }
            self.stream("\n\nO simulador monta os blocos medidos em uma prévia estática. A verificação visual 1× fica pendente.\n\n")?;
        }
        let preview = mock_preview::render(context.as_ref(), prompt);
        self.stream(&format!(
            "{}\n\n```html\n{}\n```\n\n```tsx\n{}```\n\n",
            preview.summary, preview.html, preview.tsx
        ))?;

        let path = cwd.join("generated").join(format!("{}.tsx", preview.name));
        let tool = json!({
            "toolCallId":format!("write-{}",self.request),
            "title":format!("Salvar generated/{}.tsx",preview.name),
            "kind":"edit",
            "rawInput":{"path":path, "lines":preview.tsx.lines().count(),"overwrite":path.exists()}
        });
        self.update(json!({
            "sessionUpdate":"tool_call", "toolCallId":tool["toolCallId"], "title":tool["title"],
            "kind":"edit", "status":"pending"
        }))?;
        let Some(answer) = self.ask(
            "session/request_permission",
            json!({
                "toolCall":tool,
                "options":[
                    {"optionId":"allow-once","kind":"allow_once","name":"Salvar arquivo"},
                    {"optionId":"reject-once","kind":"reject_once","name":"Só prévia"}
                ]
            }),
        )?
        else {
            return Ok("cancelled");
        };

        let allow = answer["result"]["outcome"]["optionId"] == "allow-once";
        let (ok, message) = if allow {
            let Some(response) = self.ask(
                "fs/write_text_file",
                json!({"path":path,"content":preview.tsx}),
            )?
            else {
                return Ok("cancelled");
            };
            if response.get("result").is_some() {
                (
                    true,
                    format!("Arquivo salvo em `generated/{}.tsx`.", preview.name),
                )
            } else {
                (
                    false,
                    "Falha na gravação. O código permanece disponível na conversa.".into(),
                )
            }
        } else {
            (
                true,
                "Prévia mantida na conversa. Nenhum arquivo alterado.".into(),
            )
        };
        self.update(json!({
            "sessionUpdate":"tool_call_update", "toolCallId":tool["toolCallId"],
            "title":if allow {tool["title"].as_str().unwrap_or_default()} else {"Manter apenas a prévia"},
            "status":if ok {"completed"} else {"failed"}
        }))?;
        self.stream(&message)?;
        Ok("end_turn")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guided_turn_reports_three_stages_before_the_normal_permission_gate() {
        let plan = crate::acp::skills::multi_pass(crate::acp::turn::Mode::Code, false, false);
        let input = [
            json!({"id":3,"method":"session/prompt","params":{"sessionId":"one","prompt":[{"type":"text","text":format!("# Design IR: Tela{plan}")}]}}),
            json!({"method":"session/cancel","params":{"sessionId":"one"}}),
        ].map(|line|line.to_string()).join("\n");
        let mut output = Vec::new();
        run(input.as_bytes(), &mut output).unwrap();
        let transcript = String::from_utf8(output).unwrap();
        let first: Value = serde_json::from_str(transcript.lines().next().unwrap()).unwrap();
        assert_eq!(first["params"]["update"]["entries"].as_array().unwrap().len(), 3);
        assert!(transcript.contains("verificação visual 1× fica pendente"));
        assert!(transcript.contains("session/request_permission"));
        assert!(!transcript.contains("fs/write_text_file"));
    }

    #[test]
    fn cancellation_unblocks_permission_without_writing() {
        let input = [
            json!({"id":3, "method":"session/prompt", "params":{"sessionId":"one","prompt":[{"type":"text","text":"# Design IR: `Tela`"}]}}),
            json!({"method":"session/cancel","params":{"sessionId":"one"}}),
        ].map(|line|line.to_string()).join("\n");
        let mut output = Vec::new();
        run(input.as_bytes(), &mut output).unwrap();
        let transcript = String::from_utf8(output).unwrap();
        assert!(transcript.contains("```html"));
        assert!(transcript.contains("PreviewTela"));
        assert!(transcript.contains("session/request_permission"));
        assert!(!transcript.contains("fs/write_text_file"));
        assert!(transcript.contains("cancelled"));
    }

    #[test]
    fn initializes_as_figmify_simulator_and_handles_set_config_option() {
        let input = [
            json!({"id":1, "method":"initialize", "params":{}}),
            json!({"id":2, "method":"session/new", "params":{"cwd":"."}}),
            json!({"id":3, "method":"session/set_config_option", "params":{"sessionId":"sim","configId":"model","value":"figmify-alt"}}),
            json!({"id":4, "method":"session/set_config_option", "params":{"sessionId":"sim","configId":"unknown","value":"x"}}),
            json!({"id":5, "method":"session/set_config_option", "params":{"sessionId":"sim","configId":"model","value":""}}),
        ]
        .map(|line| line.to_string())
        .join("\n");
        let mut output = Vec::new();
        run(input.as_bytes(), &mut output).unwrap();
        let replies: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(replies.len(), 5);
        assert_eq!(replies[0]["result"]["agentInfo"]["name"], "figmify-acp-simulator");
        assert_eq!(
            replies[1]["result"]["configOptions"][0]["currentValue"],
            "figmify-local"
        );
        assert_eq!(
            replies[2]["result"]["configOptions"][0]["currentValue"],
            "figmify-alt"
        );
        assert_eq!(replies[3]["error"]["code"], -32602);
        assert_eq!(replies[4]["error"]["code"], -32602);
    }
}
