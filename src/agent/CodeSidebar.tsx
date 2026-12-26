import { useEffect, useState, type ReactNode } from "react";

const minimum = 350;

export function CodeSidebar({ visible, children }: { visible: boolean; children: ReactNode }) {
  const [viewport, setViewport] = useState(window.innerWidth);
  const [preferred, setPreferred] = useState<number>();
  // Keep room for the repository tree and file viewer at the minimum window size.
  const maximum = Math.max(minimum, Math.min(600, viewport - 750));
  const clamp = (value: number) => Math.max(minimum, Math.min(value, maximum));
  const width = clamp(preferred ?? Math.round(viewport * 0.32));

  useEffect(() => {
    const resize = () => setViewport(window.innerWidth);
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);

  return (
    <aside
      aria-label="Assistente de implementação"
      className={visible ? "relative flex shrink-0 border-r border-line" : "hidden"}
      style={{ width }}
    >
      {children}
      {maximum > minimum && (
        <div
          className="agent-divider"
          role="separator"
          aria-label="Largura do agente"
          aria-orientation="vertical"
          aria-valuemin={minimum}
          aria-valuemax={maximum}
          aria-valuenow={width}
          title="Arraste para redimensionar ou clique duas vezes para restaurar"
          tabIndex={0}
          onDoubleClick={() => setPreferred(undefined)}
          onPointerDown={(event) => {
            if (event.button === 0) event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={(event) => {
            if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
            const left = event.currentTarget.parentElement!.getBoundingClientRect().left;
            setPreferred(clamp(event.clientX - left));
          }}
          onKeyDown={(event) => {
            switch (event.key) {
              case "ArrowLeft": setPreferred(clamp(width - 16)); break;
              case "ArrowRight": setPreferred(clamp(width + 16)); break;
              case "Home": setPreferred(minimum); break;
              case "End": setPreferred(maximum); break;
              case "Enter": setPreferred(undefined); break;
              default: return;
            }
            event.preventDefault();
          }}
        />
      )}
    </aside>
  );
}
