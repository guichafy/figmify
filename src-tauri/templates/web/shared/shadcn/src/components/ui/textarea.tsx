import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface TextareaProps extends ComponentProps<"textarea"> {
  placeholder?: string;
  disabled?: boolean;
}

export function Textarea({ className, ...props }: TextareaProps) {
  return (
    <textarea
      {...props}
      className={cn(
        "flex min-h-20 w-full rounded-md border border-input bg-background px-3 py-2 text-sm text-foreground placeholder:text-muted-foreground focus-visible:outline-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive",
        className,
      )}
    />
  );
}
