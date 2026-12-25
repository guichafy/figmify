import { type ComponentProps, useId } from "react";

export interface TextFieldProps extends Omit<ComponentProps<"input">, "children"> {
  label: string;
  placeholder?: string;
  error?: string;
}

export function TextField({
  label,
  error,
  id,
  className = "",
  "aria-describedby": describedBy,
  "aria-invalid": invalid,
  ...props
}: TextFieldProps) {
  const generatedId = useId();
  const inputId = id ?? generatedId;
  const errorId = `${inputId}-error`;

  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={inputId} className="text-sm font-medium">
        {label}
      </label>
      <input
        {...props}
        id={inputId}
        aria-invalid={error ? true : invalid}
        aria-describedby={error ? [describedBy, errorId].filter(Boolean).join(" ") : describedBy}
        className={`rounded-lg border border-slate-400 bg-white px-3 py-2 text-sm placeholder:text-slate-500 focus-visible:outline-2 focus-visible:outline-slate-900 aria-invalid:border-rose-600 ${className}`}
      />
      {error && (
        <p id={errorId} className="text-sm text-rose-700">
          {error}
        </p>
      )}
    </div>
  );
}
