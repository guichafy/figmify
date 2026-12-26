import { Menu as DropdownMenuPrimitive } from "@base-ui/react/menu";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface DropdownMenuProps
  extends ComponentProps<typeof DropdownMenuPrimitive.Root> {
  open?: boolean;
  defaultOpen?: boolean;
  children?: ReactNode;
}

export function DropdownMenu(props: DropdownMenuProps) {
  return <DropdownMenuPrimitive.Root {...props} />;
}

export function DropdownMenuTrigger(
  props: ComponentProps<typeof DropdownMenuPrimitive.Trigger>,
) {
  return <DropdownMenuPrimitive.Trigger {...props} />;
}

export function DropdownMenuContent({
  className,
  sideOffset = 4,
  ...props
}: Omit<ComponentProps<typeof DropdownMenuPrimitive.Popup>, "className"> & { className?: string; sideOffset?: number }) {
  return (
    <DropdownMenuPrimitive.Portal>
      <DropdownMenuPrimitive.Positioner className="z-50" sideOffset={sideOffset}>
        <DropdownMenuPrimitive.Popup
          {...props}
          className={cn(
            "z-50 min-w-40 overflow-hidden rounded-md border border-border bg-popover p-1 text-popover-foreground shadow-md",
            className,
          )}
        />
      </DropdownMenuPrimitive.Positioner>
    </DropdownMenuPrimitive.Portal>
  );
}

export function DropdownMenuItem({
  className,
  ...props
}: Omit<ComponentProps<typeof DropdownMenuPrimitive.Item>, "className"> & { className?: string }) {
  return (
    <DropdownMenuPrimitive.Item
      {...props}
      className={cn(
        "relative flex cursor-default items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:pointer-events-none data-disabled:opacity-50",
        className,
      )}
    />
  );
}

export function DropdownMenuLabel({
  className,
  ...props
}: ComponentProps<"div">) {
  return (
    <div
      {...props}
      className={cn("px-2 py-1.5 text-sm font-medium", className)}
    />
  );
}

export function DropdownMenuSeparator({
  className,
  ...props
}: Omit<ComponentProps<typeof DropdownMenuPrimitive.Separator>, "className"> & { className?: string }) {
  return (
    <DropdownMenuPrimitive.Separator
      {...props}
      className={cn("-mx-1 my-1 h-px bg-border", className)}
    />
  );
}
