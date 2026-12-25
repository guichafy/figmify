import { memo, useEffect, useMemo, useRef, useState } from "react";
import Markdown, { type Options } from "react-markdown";
import remarkGfm from "remark-gfm";
import { Check, Copy, ExternalLink } from "lucide-react";
import { agentFences, safeMarkdownHref } from "../lib/agentMarkdown";
import { openExternalUrl } from "../lib/tauri";
import { HighlightedCode } from "./HighlightedCode";

type PluggableList = NonNullable<Options["remarkPlugins"]>;

interface HastLikeNode {
  type?: string;
  tagName?: string;
  value?: string;
  properties?: { className?: string[] | string };
  children?: HastLikeNode[];
}

function extractHastText(node: HastLikeNode | undefined): string {
  if (!node) return "";
  if (node.type === "text" && typeof node.value === "string") return node.value;
  if (!Array.isArray(node.children)) return "";
  return node.children.map(extractHastText).join("");
}

function InlineCodeBlock({
  language,
  code,
  notify,
}: {
  language: string;
  code: string;
  notify: (message: string) => void;
}) {
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const displayLang = language || "text";

  return (
    <div className="agent-code-block">
      <div className="agent-code-head">
        <span>{displayLang}</span>
        <button
          type="button"
          className="min-h-6 px-2 py-0.5 text-[11px]"
          aria-label={copied ? "Código copiado" : `Copiar código ${displayLang}`}
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(code);
              if (timerRef.current !== null) window.clearTimeout(timerRef.current);
              setCopied(true);
              timerRef.current = window.setTimeout(() => {
                setCopied(false);
                timerRef.current = null;
              }, 1600);
            } catch (err) {
              notify(String(err));
            }
          }}
        >
          {copied ? <Check size={12} aria-hidden="true" /> : <Copy size={12} aria-hidden="true" />}
          {copied ? "Copiado" : "Copiar"}
        </button>
      </div>
      <pre className="figmify-scroll">
        <HighlightedCode code={code} language={language} />
      </pre>
    </div>
  );
}

interface Props {
  content: string;
  // The answer is still arriving.
  streaming: boolean;
  notify: (message: string) => void;
}

const FINISHED: PluggableList = [remarkGfm, agentFences];
const STREAMING: PluggableList = [remarkGfm, [agentFences, { streaming: true }]];

export const AgentMarkdown = memo(function AgentMarkdown({ content, streaming, notify }: Props) {
  const components = useMemo(
    () => ({
      h1: ({ children }: { children?: React.ReactNode }) => (
        <h4 className="agent-md-h1">{children}</h4>
      ),
      h2: ({ children }: { children?: React.ReactNode }) => (
        <h5 className="agent-md-h2">{children}</h5>
      ),
      h3: ({ children }: { children?: React.ReactNode }) => (
        <h6 className="agent-md-h3">{children}</h6>
      ),
      h4: ({ children }: { children?: React.ReactNode }) => (
        <h6 className="agent-md-h3">{children}</h6>
      ),
      h5: ({ children }: { children?: React.ReactNode }) => (
        <h6 className="agent-md-h3">{children}</h6>
      ),
      h6: ({ children }: { children?: React.ReactNode }) => (
        <h6 className="agent-md-h3">{children}</h6>
      ),
      pre: ({ node, children }: { node?: HastLikeNode; children?: React.ReactNode }) => {
        const codeNode = node?.children?.find(
          (child) => child.type === "element" && child.tagName === "code",
        );
        if (codeNode) {
          const rawClasses = codeNode.properties?.className;
          const classes = Array.isArray(rawClasses)
            ? rawClasses.map(String)
            : typeof rawClasses === "string"
              ? rawClasses.split(/\s+/)
              : [];
          const langClass = classes.find((cls) => cls.startsWith("language-"));
          const language = langClass ? langClass.slice("language-".length).toLowerCase() : "text";
          const code = extractHastText(codeNode).replace(/\n$/, "");
          if (code) {
            return <InlineCodeBlock language={language} code={code} notify={notify} />;
          }
        }
        return <pre className="figmify-scroll">{children}</pre>;
      },
      code: ({ children, className }: { children?: React.ReactNode; className?: string }) => (
        <code className={className ? `agent-md-inline-code ${className}` : "agent-md-inline-code"}>
          {children}
        </code>
      ),
      a: ({ href, children }: { href?: string; children?: React.ReactNode }) => {
        const safe = safeMarkdownHref(href);
        if (!safe) return <span>{children}</span>;
        return (
          <a
            href={safe}
            target="_blank"
            rel="noopener noreferrer"
            className="agent-md-link"
            onClick={(event) => {
              event.preventDefault();
              void openExternalUrl(safe).catch((err) => notify(String(err)));
            }}
          >
            {children}
            <ExternalLink className="agent-md-link-icon" aria-hidden="true" />
          </a>
        );
      },
      // Strict CSP blocks external images; render alt text cleanly instead of triggering violations.
      img: ({ alt }: { alt?: string }) => (
        <span className="agent-md-img-fallback">{alt ? `[Imagem: ${alt}]` : "[Imagem]"}</span>
      ),
      table: ({ children }: { children?: React.ReactNode }) => (
        <div className="agent-md-table-wrap figmify-scroll">
          <table>{children}</table>
        </div>
      ),
      th: ({ children }: { children?: React.ReactNode }) => <th scope="col">{children}</th>,
      input: ({ type, checked }: { type?: string; checked?: boolean }) =>
        type === "checkbox" ? (
          <input
            type="checkbox"
            checked={Boolean(checked)}
            readOnly
            disabled
            className="agent-md-task-check"
          />
        ) : null,
    }),
    [notify],
  );

  return (
    <div className="agent-md">
      <Markdown remarkPlugins={streaming ? STREAMING : FINISHED} components={components}>
        {content}
      </Markdown>
    </div>
  );
});
