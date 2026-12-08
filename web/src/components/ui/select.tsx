import { Check, ChevronDown } from "lucide-react";
import { Select as Radix } from "radix-ui";
import { cn } from "@/lib/utils";
import { fieldClass } from "./input";

/**
 * The one dropdown for picking a value: never a native <select> (Nathan, 8 Dec 2026: the browser's is shorter than the
 * fields and buttons beside it, with its chevron against the edge). The trigger is the height of an Input or a Button
 * of the same size, with the chevron inset; the list is styled like DropdownMenu, keyboard included.
 */
type SelectOption = { value: string; label: string };

// Radix keeps "" for "nothing chosen", so an option whose value is "" (Choose…, Email or Matrix) goes through this.
const EMPTY = "\u0000empty";

type Props = {
  value: string;
  onValueChange: (value: string) => void;
  options: readonly SelectOption[];
  size?: "sm" | "md";
  className?: string;
  disabled?: boolean;
  "aria-label"?: string;
  id?: string;
};

export function Select({ value, onValueChange, options, size = "md", className, disabled, id, ...aria }: Props) {
  return (
    <Radix.Root
      value={value === "" ? EMPTY : value}
      onValueChange={(v) => onValueChange(v === EMPTY ? "" : v)}
      disabled={disabled}
    >
      <Radix.Trigger
        id={id}
        aria-label={aria["aria-label"]}
        className={cn(
          fieldClass,
          "flex min-w-0 cursor-pointer items-center justify-between gap-2 text-left data-[placeholder]:text-neutral",
          size === "sm" ? "h-8 pr-2 text-sm" : "h-10 pr-2.5",
          className,
        )}
      >
        <span className="min-w-0 truncate">
          <Radix.Value />
        </span>
        <Radix.Icon asChild>
          <ChevronDown aria-hidden className="size-4 shrink-0 text-neutral" />
        </Radix.Icon>
      </Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          position="popper"
          sideOffset={4}
          className={
            "z-50 max-h-(--radix-select-content-available-height) min-w-(--radix-select-trigger-width) overflow-hidden " +
            "rounded-md border border-rule-strong bg-paper-3 text-sm text-ink shadow-xl shadow-black/40"
          }
        >
          <Radix.Viewport className="p-1">
            {options.map((o) => (
              <Radix.Item
                key={o.value}
                value={o.value === "" ? EMPTY : o.value}
                className={
                  "relative flex cursor-pointer select-none items-center rounded-sm py-1.5 pr-8 pl-2 outline-none " +
                  "data-[disabled]:cursor-default data-[disabled]:opacity-45 data-[highlighted]:bg-paper-2"
                }
              >
                <Radix.ItemText>{o.label}</Radix.ItemText>
                <Radix.ItemIndicator className="absolute right-2 inline-flex">
                  <Check aria-hidden className="size-4 text-accent" />
                </Radix.ItemIndicator>
              </Radix.Item>
            ))}
          </Radix.Viewport>
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}
