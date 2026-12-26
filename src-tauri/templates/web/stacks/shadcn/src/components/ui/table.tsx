import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface TableProps extends ComponentProps<"table"> {
  density?: "default" | "compact";
  children?: ReactNode;
}

export function Table({
  density = "default",
  className,
  ...props
}: TableProps) {
  return (
    <div className="relative w-full overflow-x-auto rounded-lg border border-border">
      <table
        data-density={density}
        {...props}
        className={cn(
          "w-full caption-bottom text-sm text-foreground",
          density === "compact" ? "[&_td]:py-1.5 [&_th]:py-1.5" : "[&_td]:py-3 [&_th]:py-2.5",
          className,
        )}
      />
    </div>
  );
}

export function TableHeader({ className, ...props }: ComponentProps<"thead">) {
  return <thead {...props} className={cn("border-b border-border bg-muted/50", className)} />;
}

export function TableBody({ className, ...props }: ComponentProps<"tbody">) {
  return <tbody {...props} className={cn("[&_tr:last-child]:border-0", className)} />;
}

export function TableFooter({ className, ...props }: ComponentProps<"tfoot">) {
  return (
    <tfoot
      {...props}
      className={cn("border-t border-border bg-muted/50 font-medium", className)}
    />
  );
}

export function TableRow({ className, ...props }: ComponentProps<"tr">) {
  return (
    <tr
      {...props}
      className={cn(
        "border-b border-border transition-colors hover:bg-muted/50",
        className,
      )}
    />
  );
}

export function TableHead({ className, ...props }: ComponentProps<"th">) {
  return (
    <th
      {...props}
      className={cn(
        "px-4 text-left align-middle text-xs font-medium text-muted-foreground",
        className,
      )}
    />
  );
}

export function TableCell({ className, ...props }: ComponentProps<"td">) {
  return <td {...props} className={cn("px-4 align-middle", className)} />;
}

export function TableCaption({
  className,
  ...props
}: ComponentProps<"caption">) {
  return (
    <caption
      {...props}
      className={cn("mt-3 text-sm text-muted-foreground", className)}
    />
  );
}
