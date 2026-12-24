import { colorSuggestions, figmaColors, matchingColorToken, replacementFor, solidBackground } from "./connectColor.ts";
import { figmaMetrics, metricLabels, metricSuggestions, sameValue } from "./connectMetrics.ts";
import type { LinkedReading } from "./componentWorkbench.ts";
import type { ComponentStyleChange, ComponentStylePlan, DesignSystemProfile, DesignToken, FigNode, StyleChannel } from "../types/index.ts";

export interface LinkTarget {
  id: string;
  label: string;
  component: string;
  componentId?: string;
  path?: string;
  node?: FigNode;
  issue?: string;
}

type Finding = {
  label: string;
  actual: string;
  target: string;
  reason?: string;
  key?: string;
};

export interface ReportRow {
  source?: "isolated" | "page";
  id: string;
  label: string;
  component: string;
  path?: string;
  issue?: string;
  compared: number;
  check: Finding[];
  matched: StyleChannel[];
  unknown: string[];
  differences: Finding[];
}

export interface LinkedFix {
  key: string;
  componentId: string;
  revision: string;
  edit: number;
  path: string;
  line: number;
  property: string;
  before: string;
  actual: string;
  target: string;
  label: string;
  links: string[];
  channels: StyleChannel[];
  options: string[];
  suggested: string;
  fontSize: boolean;
  relative: string[];
}

const issues: Record<string, string> = {
  missing: "Não montado nesta página", hidden: "Instância oculta",
  variant: "Variante não encontrada", root: "Sem uma raiz visível única",
  props: "Confira as props obrigatórias e os tipos do vínculo",
  render: "Falha ao renderizar. Confira as props ou abra a tela com os providers do projeto.",
  timeout: "Tempo esgotado na montagem isolada",
  load: "O Vite não conseguiu carregar o componente ou os estilos",
  provider: "Provider indisponível. Confira o export em Contexto.",
  providerTimeout: "Tempo esgotado. Confira se os providers renderizam children e se os dados iniciais estão disponíveis.",
  context: "Falha na montagem. Confira a ordem, as props e os providers em Contexto.",
  instances: "Instâncias com estilos diferentes. Revise as props ou use “Isolar todos os vínculos” em Contexto.",
};
const colors = { background: "Fundo", text: "Texto", border: "Borda" };

export function analyzeLinks(targets: LinkTarget[], readings: (LinkedReading | undefined)[],
  plans: Record<string, ComponentStylePlan>, tokens: DesignToken[], profile: DesignSystemProfile | null) {
  const fixes = new Map<string, LinkedFix>();
  const claims = new Map<string, { target: string; options: string[]; preferred: string; links: Set<string> }>();
  const blocked = new Set<string>();
  const ambiguous = new Set<string>();
  const rows: ReportRow[] = targets.map(({ id, label, component, componentId, path, node, issue }, index) => {
    const row: ReportRow = { id, label, component, path, issue, compared: 0, matched: [], unknown: [], differences: [], check: [] };
    if (issue || !node || !componentId) return row;
    const reading = readings[index];
    if (reading?.isolated) row.source = "isolated";
    else if (reading && !reading.issue) row.source = "page";
    if (!reading || reading.issue) {
      if (reading?.issue === "instances") ambiguous.add(componentId);
      row.issue = reading?.issue && Object.hasOwn(issues, reading.issue) ? issues[reading.issue] : "Prévia indisponível";
      return row;
    }
    const { evidence } = reading;
    const plan = plans[componentId];
    const design = figmaMetrics(node);
    const paints = figmaColors(node);
    const measured = { ...reading.colors, ...reading.metrics };
    const values = { ...paints, ...design.values };
    const seen = new Set<string>();
    for (const channel of Object.keys(values) as StyleChannel[]) {
      const color = channel === "background" || channel === "text" || channel === "border";
      const target = values[channel];
      const actual = measured[channel];
      const name = color ? colors[channel] : metricLabels[channel];
      if (color && !target) continue;
      if (!actual || !target) {
        row.unknown.push(name);
        continue;
      }
      const different = !sameValue(actual, target);
      const finding: Finding = { label: name, actual, target };
      const current = plan && evidence && evidence.revision === plan.revision && plan.filePath === path;
      const matched = current ? evidence.matches.filter((i) => color ? plan.edits[i]?.channel === channel
        : plan.edits[i]?.metric?.affects.includes(channel)) : [];
      if (different && !color) {
        const inset = reading.insets?.[channel];
        // Editing padding could double space already provided by a centered layout.
        const centered = channel.startsWith("padding") && inset != null && Math.abs(inset - parseFloat(target)) <= 0.5;
        const inherited = !matched.length && reading.inherited?.includes(channel);
        if (centered || inherited) {
          finding.reason = centered ? "Conteúdo centralizado com o recuo esperado. Confira as dimensões e o alinhamento."
            : "Valor igual ao do elemento pai. Confira o tema e a tipografia herdada.";
          row.check.push(finding);
          for (const i of matched) blocked.add(JSON.stringify([componentId, i]));
          continue;
        }
      }
      row.compared++;
      if (!different) row.matched.push(channel);
      if (different) row.differences.push(finding);
      if (!current) {
        finding.reason = "Sem edição segura no TSX";
        continue;
      }
      const binding = color ? undefined : design.bindings[channel];
      const reference = color ? matchingColorToken(tokens, target, channel === "background" ? solidBackground(node)?.variable : null)
        : binding ? tokens.find((t) => [t.id, t.name, t.cssVar].includes(binding)) : undefined;
      const preferred = profile?.tokenConfig?.mappings.find((item) => item.figmaTokenName === (reference?.name ?? binding))?.codeToken
        ?? reference?.mappedCodeToken ?? reference?.cssVar;
      const suggestion = color ? colorSuggestions(plan, evidence, channel, target, preferred)
        : metricSuggestions(plan, evidence, channel, design.values, preferred);
      if (!suggestion || suggestion.edit === null) {
        finding.reason = !matched.length ? "Sem declaração direta identificada. Confira o CSS ou as classes dinâmicas."
          : matched.length > 1 ? "Várias declarações correspondem ao valor. Confira a precedência no TSX."
          : "A mesma declaração afeta outras medidas. Separe os valores no TSX.";
        for (const i of matched) blocked.add(JSON.stringify([componentId, i]));
        continue;
      }
      const { edit, options, suggested } = suggestion;
      const key = JSON.stringify([componentId, edit]);
      // Include matching variants in the checks: a correction must not break a sibling.
      const claim = claims.get(key) ?? { target, options, preferred: suggested, links: new Set<string>() };
      if (!sameValue(target, claim.target) || (claim.preferred && suggested && claim.preferred !== suggested)) blocked.add(key);
      claim.preferred ||= suggested;
      claim.options = claim.options.filter((option) => options.includes(option));
      claim.links.add(id);
      claims.set(key, claim);
      if (!different) continue;
      finding.key = key;
      const source = plan.edits[edit];
      const item = fixes.get(key) ?? {
        key, componentId, revision: plan.revision, edit, path, line: source.line, property: source.property,
        before: source.before, actual, target, label: name, links: [], options, suggested,
        channels: source.metric?.affects.filter((key) => design.values[key] != null) ?? [channel], fontSize: channel === "fontSize",
        relative: [] as string[],
      };
      item.relative = [...new Set([...item.relative, ...evidence.fontRelative])];
      fixes.set(key, item);
      if (seen.has(key)) {
        row.differences.pop();
        const first = row.differences.find((d) => d.key === key)!;
        first.label = channel.startsWith("border") ? "Raio dos cantos"
          : item.channels.length === 4 ? "Padding" : item.channels.includes("paddingTop") ? "Padding vertical" : "Padding horizontal";
        item.label = first.label;
      }
      seen.add(key);
    }
    if (!row.compared && !row.check.length) row.issue = "Sem propriedades comparáveis";
    return row;
  });
  for (const [key, item] of fixes) {
    const claim = claims.get(key)!;
    item.links = [...claim.links];
    item.options = claim.options;
    item.suggested = claim.options.includes(claim.preferred) ? claim.preferred : claim.options.length === 1 ? claim.options[0] : "";
    if (ambiguous.has(item.componentId) || blocked.has(key) || !item.options.length) {
      const reason = ambiguous.has(item.componentId) ? "Outro vínculo deste componente tem instâncias diferentes. Isole os vínculos antes de aplicar."
        : blocked.has(key) ? "Conflito entre vínculos" : claim.links.size > 1
        ? "Sem token compatível em comum" : "Sem token compatível no tema ativo. Confira os tokens do projeto.";
      for (const row of rows) for (const diff of row.differences) if (diff.key === key) diff.reason = reason;
      fixes.delete(key);
    }
  }
  return { rows, fixes: [...fixes.values()] };
}

export type LinkedReport = ReturnType<typeof analyzeLinks>;

export function confirmedFixes(report: LinkedReport, selected: LinkedFix[]) {
  const rows = new Map(report.rows.map((row) => [row.id, row]));
  return selected.filter((fix) => fix.links.every((id) =>
    fix.channels.every((channel) => rows.get(id)?.matched.includes(channel)))).length;
}

export function linkedSelection(report: LinkedReport, choices: Record<string, string>, excluded: Set<string>,
  plans: Record<string, ComponentStylePlan>) {
  const items = report.fixes.map((fix) => {
    const token = choices[fix.key] ?? fix.suggested;
    const valid = fix.options.includes(token);
    const selected = valid && !excluded.has(fix.key);
    const after = valid ? replacementFor(plans[fix.componentId].edits[fix.edit], token) : "";
    return { ...fix, selected, token, after };
  });
  const selected = items.filter((item) => item.selected);
  const fonts = new Set(selected.filter((item) => item.fontSize).map((item) => item.componentId));
  const conflict = selected.some((item) => fonts.has(item.componentId) && item.relative.includes(item.token));
  const inputs: ComponentStyleChange[] = selected.map(({ componentId, revision, edit, token }) =>
    ({ componentId, revision, edits: [{ edit, token }] }));
  return { items, selected, inputs, conflict, paths: [...new Set(selected.map((item) => item.path))] };
}
