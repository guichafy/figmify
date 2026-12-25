import { Fragment, memo, useMemo, type ReactNode } from "react";
import { highlightCode, type HighlightNode } from "../lib/codeHighlight";

function renderNodes(nodes: HighlightNode[]): ReactNode[] {
  return nodes.map((node, index) =>
    node.type === "text" ? (
      <Fragment key={index}>{node.value}</Fragment>
    ) : (
      <span key={index} className={node.className}>
        {renderNodes(node.children)}
      </span>
    ),
  );
}

interface Props {
  code: string;
  language?: string | null;
  className?: string;
}

export const HighlightedCode = memo(function HighlightedCode({ code, language, className }: Props) {
  const result = useMemo(() => highlightCode(code, language), [code, language]);
  const highlighted = !result.skippedReason;
  const mergedClass = ["figmify-code", highlighted ? "hljs" : "", className ?? ""]
    .filter(Boolean)
    .join(" ");

  return (
    <code
      className={mergedClass}
      data-language={result.language ?? undefined}
      data-highlighted={highlighted ? "true" : "false"}
    >
      {renderNodes(result.nodes)}
    </code>
  );
});
