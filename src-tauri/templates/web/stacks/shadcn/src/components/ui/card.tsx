import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface CardProps extends ComponentProps<"div"> {
  label?: string;
  value?: string;
}

/** `label` and `value` are a shortcut for a header. For anything else, compose with the parts below. */
export function Card({ label, value, className, children, ...props }: CardProps) {
  return (
    <div
      {...props}
      className={cn(
        "flex flex-col gap-6 rounded-xl border bg-card py-6 text-card-foreground",
        className,
      )}
    >
      {(label || value) && (
        <CardHeader>
          {label && <CardDescription>{label}</CardDescription>}
          {value && <CardTitle className="text-2xl">{value}</CardTitle>}
        </CardHeader>
      )}
      {children}
    </div>
  );
}

export function CardHeader({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("flex flex-col gap-2 px-6", className)} />;
}

export function CardTitle({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("leading-none font-semibold", className)} />;
}

export function CardDescription({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("text-sm text-muted-foreground", className)} />;
}

export function CardContent({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("px-6", className)} />;
}

export function CardFooter({ className, ...props }: ComponentProps<"div">) {
  return <div {...props} className={cn("flex items-center px-6", className)} />;
}
