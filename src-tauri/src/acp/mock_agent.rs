//! Built-in ACP v1 stdio JSON-RPC 2.0 Simulator (`--acp-mock-agent`).
//!
//! Speaks the EXACT same Agent Client Protocol wire format as `devin acp`:
//! - `initialize`
//! - `session/new` (acknowledges `cwd` and `mcpServers`)
//! - `session/prompt` -> streams `agent_thought_chunk`, `plan`, `tool_call`, requests user
//!   authorization via `session/request_permission`, optionally calls `fs/write_text_file`,
//!   and streams grounded React + TypeScript + Design System code via `agent_message_chunk`.

use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::time::Duration;

pub fn run_mock_acp_agent_stdio() -> ! {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut cwd = String::from(".");
    let mut next_agent_req_id = 1000u64;

    let mut line = String::new();
    loop {
        line.clear();
        let bytes = match reader.read_line(&mut line) {
            Ok(n) => n,
            Err(_) => break,
        };
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let Some(method) = msg.get("method").and_then(|v| v.as_str()) else {
            continue;
        };
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    write_json(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "protocolVersion": 1,
                                "agentCapabilities": {
                                    "loadSession": false,
                                    "promptCapabilities": { "image": false, "audio": false, "embeddedContext": true },
                                    "mcpCapabilities": { "http": false, "sse": false }
                                },
                                "agentInfo": {
                                    "name": "devin-acp-simulator",
                                    "title": "Devin CLI ACP Simulator (Local Harness)",
                                    "version": env!("CARGO_PKG_VERSION")
                                }
                            }
                        }),
                    );
                }
            }
            "session/new" => {
                if let Some(c) = params.get("cwd").and_then(|v| v.as_str()) {
                    cwd = c.to_string();
                }
                let mcp_count = params
                    .get("mcpServers")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if let Some(req_id) = id {
                    write_json(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "sessionId": format!("sess-mock-{}", mcp_count)
                            }
                        }),
                    );
                }
            }
            "session/prompt" => {
                let session_id = params
                    .get("sessionId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("sess-mock")
                    .to_string();
                let prompt_text = params
                    .get("prompt")
                    .and_then(|p| p.as_array())
                    .and_then(|a| a.first())
                    .and_then(|b| b.get("text"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("");

                // 1. Stream agent reasoning thought chunk
                send_update(
                    &mut stdout,
                    &session_id,
                    json!({
                        "sessionUpdate": "agent_thought_chunk",
                        "content": {
                            "type": "text",
                            "text": "Inspecting Semantic Design IR, Code Connect imports, and W3C Design Tokens from FigForge context...\n"
                        }
                    }),
                );
                std::thread::sleep(Duration::from_millis(120));

                // 2. Stream execution plan
                send_update(
                    &mut stdout,
                    &session_id,
                    json!({
                        "sessionUpdate": "plan",
                        "entries": [
                            { "content": "Resolve Code Connect imports & prop bindings from Design IR", "status": "completed", "priority": "high" },
                            { "content": "Generate accessible React 19 + TypeScript + Tailwind v4 component", "status": "in_progress", "priority": "high" },
                            { "content": "Write output component to workspace after permission check", "status": "pending", "priority": "medium" }
                        ]
                    }),
                );

                // 3. Tool call: inspect IR via MCP
                send_update(
                    &mut stdout,
                    &session_id,
                    json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": "tc-ir-1",
                        "title": "MCP: figforge-design-context/get_frame_ir",
                        "kind": "read",
                        "status": "completed"
                    }),
                );
                std::thread::sleep(Duration::from_millis(120));

                let (component_name, generated_tsx) = synthesize_tsx_from_prompt(prompt_text);
                let target_rel_path = format!("generated/{}.tsx", component_name);

                // 4. Request real ACP permission before writing file!
                send_update(
                    &mut stdout,
                    &session_id,
                    json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": "tc-write-1",
                        "title": format!("Write React component to {}", target_rel_path),
                        "kind": "edit",
                        "status": "pending"
                    }),
                );

                let perm_req_id = next_agent_req_id;
                next_agent_req_id += 1;
                write_json(
                    &mut stdout,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": perm_req_id,
                        "method": "session/request_permission",
                        "params": {
                            "sessionId": session_id,
                            "toolCall": {
                                "toolCallId": "tc-write-1",
                                "title": format!("Create {}", target_rel_path),
                                "kind": "edit",
                                "rawInput": {
                                    "path": target_rel_path,
                                    "cwd": cwd,
                                    "lines": generated_tsx.lines().count()
                                }
                            },
                            "options": [
                                { "optionId": "allow-once", "name": "Allow Once", "kind": "allow_once" },
                                { "optionId": "allow-always", "name": "Allow Always", "kind": "allow_always" },
                                { "optionId": "reject-once", "name": "Reject", "kind": "reject_once" }
                            ]
                        }
                    }),
                );

                // Wait for client's permission response on stdin
                let approved = wait_for_response(&mut reader, perm_req_id)
                    .and_then(|resp| {
                        resp.get("result")
                            .and_then(|r| r.get("outcome"))
                            .and_then(|o| o.get("optionId"))
                            .and_then(|s| s.as_str())
                            .map(|id| id.starts_with("allow"))
                    })
                    .unwrap_or(false);

                let write_status_note = if approved {
                    // Issue real `fs/write_text_file` RPC back to Client!
                    let write_req_id = next_agent_req_id;
                    next_agent_req_id += 1;
                    write_json(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": write_req_id,
                            "method": "fs/write_text_file",
                            "params": {
                                "sessionId": session_id,
                                "path": target_rel_path,
                                "content": generated_tsx
                            }
                        }),
                    );
                    let write_resp = wait_for_response(&mut reader, write_req_id);
                    let ok = write_resp
                        .as_ref()
                        .map(|r| r.get("error").is_none())
                        .unwrap_or(false);
                    send_update(
                        &mut stdout,
                        &session_id,
                        json!({
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "tc-write-1",
                            "status": if ok { "completed" } else { "failed" }
                        }),
                    );
                    if ok {
                        format!("Arquivo salvo em `{}` no repositório alvo.", target_rel_path)
                    } else {
                        "Permissão concedida, mas o repositório alvo não permitiu escrita (mostrando código abaixo).".to_string()
                    }
                } else {
                    send_update(
                        &mut stdout,
                        &session_id,
                        json!({
                            "sessionUpdate": "tool_call_update",
                            "toolCallId": "tc-write-1",
                            "status": "failed"
                        }),
                    );
                    "Escrita em disco recusada pelo usuário — exibindo código gerado apenas em preview.".to_string()
                };

                // 5. Stream final assistant markdown + TSX code chunks
                let full_reply = format!(
                    "### Componente gerado com Design System (`{}.tsx`)\n\n{}\n\n```tsx\n{}\n```\n\n> **Notas de aderência ao DS:** Todas as instâncias mapeadas no Code Connect usam imports reais do Design System; itens não mapeados receberam comentário `TODO(code-connect)` com classes Tailwind v4 semânticas.",
                    component_name, write_status_note, generated_tsx
                );

                for chunk in full_reply.as_bytes().chunks(180) {
                    let text = String::from_utf8_lossy(chunk);
                    send_update(
                        &mut stdout,
                        &session_id,
                        json!({
                            "sessionUpdate": "agent_message_chunk",
                            "content": { "type": "text", "text": text }
                        }),
                    );
                    std::thread::sleep(Duration::from_millis(25));
                }

                if let Some(req_id) = id {
                    write_json(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "stopReason": "end_turn" }
                        }),
                    );
                }
            }
            "session/cancel" => {}
            _ => {
                if let Some(req_id) = id {
                    write_json(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": { "code": -32601, "message": format!("Method '{}' not found", method) }
                        }),
                    );
                }
            }
        }
    }

    std::process::exit(0);
}

fn write_json(stdout: &mut io::Stdout, val: &Value) {
    if let Ok(s) = serde_json::to_string(val) {
        let _ = writeln!(stdout, "{}", s);
        let _ = stdout.flush();
    }
}

fn send_update(stdout: &mut io::Stdout, session_id: &str, update: Value) {
    write_json(
        stdout,
        &json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": session_id,
                "update": update
            }
        }),
    );
}

fn wait_for_response(reader: &mut io::StdinLock<'_>, expected_id: u64) -> Option<Value> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if let Ok(val) = serde_json::from_str::<Value>(line.trim()) {
            if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
                return Some(val);
            }
        }
    }
}

fn synthesize_tsx_from_prompt(prompt: &str) -> (String, String) {
    let frame_name = prompt
        .lines()
        .find_map(|l| {
            let trimmed = l.trim();
            trimmed
                .strip_prefix("# Design IR: `")
                .and_then(|s| s.strip_suffix('`'))
        })
        .unwrap_or("GeneratedScreen");

    let comp_name: String = frame_name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    let comp_name = if comp_name.is_empty() {
        "GeneratedScreen".to_string()
    } else {
        comp_name
    };

    // Extract any Code Connect imports present in the IR prompt
    let imports: Vec<String> = prompt
        .lines()
        .filter(|l| l.trim_start().starts_with("import "))
        .map(|l| l.trim().to_string())
        .collect();

    if prompt.contains("BillingOverview") || imports.iter().any(|i| i.contains("MetricCard")) {
        let import_block = if imports.is_empty() {
            "import { Button } from '@/components/ui/Button';\nimport { MetricCard } from '@/components/ui/MetricCard';\nimport { StatusBadge } from '@/components/ui/StatusBadge';\nimport { TextField } from '@/components/ui/TextField';".to_string()
        } else {
            imports.join("\n")
        };

        let code = format!(
            r#"import React, {{ useState }} from 'react';
{imports}

export interface {name}Props {{
  onUpgrade?: () => void;
  onExportPdf?: () => void;
}}

export function {name}({{ onUpgrade, onExportPdf }}: {name}Props) {{
  const [billingEmail, setBillingEmail] = useState('billing@acme.dev');
  const [taxId, setTaxId] = useState('');

  return (
    <section
      aria-labelledby="billing-heading"
      className="flex flex-col gap-6 rounded-2xl border border-slate-800 bg-[var(--color-surface-canvas,#0F1118)] p-8 text-[var(--color-text-primary,#F3F5FA)]"
    >
      <header className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex flex-col gap-1">
          <h1 id="billing-heading" className="text-[22px] font-bold leading-[30px]">
            Enterprise Billing &amp; Usage
          </h1>
          <p className="text-[13px] leading-[18px] text-[var(--color-text-muted,#94A3B8)]">
            Manage seats, invoices, and real-time ACP agent compute quota.
          </p>
        </div>

        <div className="flex items-center gap-3">
          <StatusBadge tone="success">Pro Active</StatusBadge>
          <Button variant="secondary" onClick={{onExportPdf}}>
            Export PDF
          </Button>
          <Button variant="primary" onClick={{onUpgrade}}>
            Upgrade Plan
          </Button>
        </div>
      </header>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
        <MetricCard label="Monthly Spend" value="$2,480" delta="+4.2%" />
        <MetricCard label="Active Seats" value="18 / 25" delta="72% utilized" />
        <MetricCard label="ACP Agent Runs" value="1,420" delta="+18.9%" />
      </div>

      <form
        className="flex flex-col gap-4 rounded-xl border border-slate-800 bg-[var(--color-surface-card,#191C27)] p-6"
        onSubmit={{(e) => e.preventDefault()}}
      >
        <h2 className="text-base font-semibold leading-6">Billing Contact &amp; Tax ID</h2>
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <TextField
            label="Billing Email"
            placeholder="billing@acme.dev"
            value={{billingEmail}}
            onChange={{(e) => setBillingEmail(e.target.value)}}
          />
          <TextField
            label="VAT / CNPJ"
            placeholder="VAT / CNPJ"
            value={{taxId}}
            onChange={{(e) => setTaxId(e.target.value)}}
          />
        </div>
      </form>

      {{/* TODO(code-connect): Map 'PromoBanner/AnnualDiscount' (external:unmapped-promo-banner) to a Design System Alert/Banner component & replace hardcoded amber fill */}}
      <aside
        role="note"
        className="flex items-center justify-between gap-3 rounded-xl border border-amber-500/60 bg-amber-500/15 px-5 py-4"
      >
        <p className="text-sm font-medium text-amber-200">
          Save 20% by switching your workspace to annual enterprise billing.
        </p>
      </aside>
    </section>
  );
}}
"#,
            imports = import_block,
            name = comp_name
        );
        return (comp_name, code);
    }

    let import_block = if imports.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", imports.join("\n"))
    };

    let code = format!(
        r#"import React from 'react';
{imports}export interface {name}Props {{
  className?: string;
}}

export function {name}({{ className = '' }}: {name}Props) {{
  return (
    <section className={{`flex flex-col gap-4 rounded-xl border border-slate-800 bg-slate-950 p-6 text-slate-100 ${{className}}`}}>
      <h1 className="text-lg font-semibold">{frame}</h1>
      <p className="text-sm text-slate-400">
        Generated via FigForge ACP Harness using Semantic Design IR and local Code Connect mappings.
      </p>
    </section>
  );
}}
"#,
        imports = import_block,
        name = comp_name,
        frame = frame_name
    );

    (comp_name, code)
}
