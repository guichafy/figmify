interface SidebarDividerProps {
  label: string;
  min: number;
  max: number;
  value: number;
  /** `undefined` restores the default width. */
  onChange: (width: number | undefined) => void;
}

export function SidebarDivider({ label, min, max, value, onChange }: SidebarDividerProps) {
  const resize = (width: number) => onChange(Math.max(min, Math.min(width, max)));
  return (
    <div
      className="agent-divider"
      role="separator"
      aria-label={label}
      aria-orientation="vertical"
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      title="Arraste para redimensionar ou clique duas vezes para restaurar"
      tabIndex={0}
      onDoubleClick={() => onChange(undefined)}
      onPointerDown={(event) => {
        if (event.button === 0) event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={(event) => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
        const left = event.currentTarget.parentElement!.getBoundingClientRect().left;
        resize(event.clientX - left);
      }}
      onKeyDown={(event) => {
        switch (event.key) {
          case "ArrowLeft":
            resize(value - 16);
            break;
          case "ArrowRight":
            resize(value + 16);
            break;
          case "Home":
            resize(min);
            break;
          case "End":
            resize(max);
            break;
          case "Enter":
            onChange(undefined);
            break;
          default:
            return;
        }
        event.preventDefault();
      }}
    />
  );
}
