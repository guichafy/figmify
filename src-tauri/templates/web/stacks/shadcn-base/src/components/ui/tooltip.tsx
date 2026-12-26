import { Tooltip as TooltipPrimitive } from "@base-ui/react/tooltip";
import { createContext, useContext, useId, type ComponentProps, type ReactNode } from "react";
import { cn } from "@/lib/utils";

const TooltipId = createContext<string | undefined>(undefined);

export function TooltipProvider(
  props: ComponentProps<typeof TooltipPrimitive.Provider>,
) {
  return <TooltipPrimitive.Provider delay={0} {...props} />;
}

export interface TooltipProps
  extends ComponentProps<typeof TooltipPrimitive.Root> {
  open?: boolean;
  defaultOpen?: boolean;
  children?: ReactNode;
}

export function Tooltip(props: TooltipProps) {
  const id = useId();
  return (
    <TooltipProvider>
      <TooltipId.Provider value={id}>
        <TooltipPrimitive.Root {...props} />
      </TooltipId.Provider>
    </TooltipProvider>
  );
}

export function TooltipTrigger(
  props: ComponentProps<typeof TooltipPrimitive.Trigger>,
) {
  const id = useContext(TooltipId);
  return <TooltipPrimitive.Trigger aria-describedby={id} {...props} />;
}

export function TooltipContent({
  className,
  sideOffset = 6,
  ...props
}: Omit<ComponentProps<typeof TooltipPrimitive.Popup>, "className"> & { className?: string; sideOffset?: number }) {
  const id = useContext(TooltipId);
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Positioner className="z-50" sideOffset={sideOffset}>
        <TooltipPrimitive.Popup
          id={id}
          role="tooltip"
          {...props}
          className={cn(
            "z-50 overflow-hidden rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground shadow-md",
            className,
          )}
        />
      </TooltipPrimitive.Positioner>
    </TooltipPrimitive.Portal>
  );
}
