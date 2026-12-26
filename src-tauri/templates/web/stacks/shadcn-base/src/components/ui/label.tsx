import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/** Base UI has no label of its own: the native one already works with its fields. */
export function Label({ className, ...props }: ComponentProps<"label">) {
  return (
    <label
      {...props}
      className={cn("text-sm leading-none font-medium select-none", className)}
    />
  );
}
