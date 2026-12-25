import { mergeProps } from "@base-ui/react/merge-props";
import { useRender } from "@base-ui/react/use-render";
import { cva } from "class-variance-authority";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

/** `render` replaces the element and keeps the look, as in `render={<a href="/" />}`. */
export interface ButtonProps extends useRender.ComponentProps<"button"> {
  variant?: "primary" | "secondary" | "ghost" | "destructive";
  size?: "sm" | "md" | "lg";
  children: ReactNode;
}

const buttonVariants = cva(
  "inline-flex shrink-0 items-center justify-center gap-2 rounded-lg border border-transparent font-medium whitespace-nowrap focus-visible:outline-3 focus-visible:outline-offset-1 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-50",
  {
    variants: {
      variant: {
        primary: "bg-primary text-primary-foreground shadow-sm hover:bg-primary/90",
        secondary: "border-border bg-secondary text-secondary-foreground shadow-sm hover:bg-secondary/80",
        ghost: "hover:bg-accent hover:text-accent-foreground",
        destructive: "bg-destructive text-destructive-foreground shadow-sm hover:bg-destructive/90",
      },
      size: {
        sm: "h-7 px-3 text-xs",
        md: "h-9 px-4 text-sm",
        lg: "h-11 px-6 text-base",
      },
    },
  },
);

export function Button({ variant = "primary", size = "md", render, className, ...props }: ButtonProps) {
  // Not the Base UI Button, which would give a link the role of a button.
  return useRender({
    defaultTagName: "button",
    render,
    props: mergeProps<"button">(render ? {} : { type: "button" }, props, {
      className: cn(buttonVariants({ variant, size }), className),
    }),
  });
}
