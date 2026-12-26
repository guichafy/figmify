import { Tabs as TabsPrimitive } from "@base-ui/react/tabs";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface TabsProps extends Omit<ComponentProps<typeof TabsPrimitive.Root>, "className"> {
  className?: string;
  defaultValue?: string;
  children?: ReactNode;
}

export function Tabs({ className, ...props }: TabsProps) {
  return (
    <TabsPrimitive.Root
      {...props}
      className={cn("flex flex-col gap-2", className)}
    />
  );
}

export function TabsList({
  className,
  ...props
}: Omit<ComponentProps<typeof TabsPrimitive.List>, "className"> & { className?: string }) {
  return (
    <TabsPrimitive.List
      {...props}
      className={cn(
        "inline-flex h-9 w-fit items-center justify-center rounded-lg bg-muted p-1 text-muted-foreground",
        className,
      )}
    />
  );
}

export function TabsTrigger({
  className,
  ...props
}: Omit<ComponentProps<typeof TabsPrimitive.Tab>, "className"> & { className?: string }) {
  return (
    <TabsPrimitive.Tab
      {...props}
      className={cn(
        "inline-flex items-center justify-center rounded-md px-3 py-1 text-sm font-medium whitespace-nowrap transition-all outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 data-active:bg-background data-active:text-foreground data-active:shadow-xs",
        className,
      )}
    />
  );
}

export function TabsContent({
  className,
  ...props
}: Omit<ComponentProps<typeof TabsPrimitive.Panel>, "className"> & { className?: string }) {
  return (
    <TabsPrimitive.Panel
      {...props}
      className={cn("flex-1 outline-none", className)}
    />
  );
}
