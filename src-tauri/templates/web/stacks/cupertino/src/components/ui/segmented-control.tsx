import { Radio } from "@base-ui/react/radio";
import { RadioGroup } from "@base-ui/react/radio-group";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

/** Without `value`, the control keeps its own selection. */
export interface SegmentedControlProps extends Omit<ComponentProps<"div">, "children" | "defaultValue"> {
  value?: "day" | "week" | "month";
  onValueChange?: (value: Period) => void;
}

type Period = NonNullable<SegmentedControlProps["value"]>;

const segments: { value: Period; label: string }[] = [
  { value: "day", label: "Dia" },
  { value: "week", label: "Semana" },
  { value: "month", label: "Mês" },
];

export function SegmentedControl({ onValueChange, className, ...props }: SegmentedControlProps) {
  return (
    <RadioGroup<Period>
      aria-label="Período"
      defaultValue="week"
      {...props}
      onValueChange={(value) => onValueChange?.(value)}
      className={cn("inline-flex w-fit rounded-lg border bg-black/10 dark:bg-black/25 p-0.5", className)}
    >
      {segments.map(({ value, label }) => (
        <Radio.Root
          key={value}
          value={value}
          className="cursor-default rounded-md px-4 py-1 text-sm font-medium text-muted-foreground select-none focus-visible:outline-3 focus-visible:outline-ring data-checked:bg-white dark:data-checked:bg-secondary data-checked:text-secondary-foreground data-checked:shadow-sm"
        >
          {label}
        </Radio.Root>
      ))}
    </RadioGroup>
  );
}
