import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface InputProps extends ComponentProps<"input"> {
  placeholder?: string;
}

export function Input({ className, ...props }: InputProps) {
  return (
    <input
      {...props}
      className={cn(
        "h-9 w-full min-w-0 rounded-md border border-input bg-black/5 dark:bg-black/25 px-3 text-sm text-foreground inset-shadow-sm placeholder:text-muted-foreground focus-visible:outline-3 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-50 aria-invalid:border-destructive",
        className,
      )}
    />
  );
}
