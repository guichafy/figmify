import { cva } from "class-variance-authority";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface AlertProps extends ComponentProps<"div"> {
  variant?: "default" | "destructive";
  children?: ReactNode;
}

const alertVariants = cva(
  "flex w-full flex-col gap-1 rounded-lg border px-4 py-3 text-sm text-card-foreground",
  {
    variants: {
      variant: {
        default: "bg-card",
        destructive: "border-destructive bg-card dark:bg-destructive/20",
      },
    },
  },
);

export function Alert({ variant = "default", className, ...props }: AlertProps) {
  return <div role="alert" {...props} className={cn(alertVariants({ variant }), className)} />;
}

export function AlertTitle({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("font-medium", className)} />;
}

export function AlertDescription({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("text-muted-foreground", className)} />;
}
