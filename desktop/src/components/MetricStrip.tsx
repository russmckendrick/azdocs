import { ArrowUpRight, Check, Filter, type LucideIcon } from "lucide-react";
import type { Severity } from "../types";

type Metric = {
  label: string;
  value: number | string;
  icon: LucideIcon;
  tone?: Severity | "positive" | "accent";
} & (
  | { onClick?: undefined; pressed?: undefined }
  | { onClick: () => void; pressed?: boolean }
);

/** A pressed state identifies a reversible filter. A link opens another view. */
export function MetricStrip({
  label,
  items,
}: {
  label: string;
  items: Metric[];
}) {
  return (
    <div className="metric-strip" role="group" aria-label={label}>
      {items.map(({ icon: Icon, label, value, tone, onClick, pressed }) => {
        const content = (
          <>
            <Icon size={20} aria-hidden="true" />
            <span className="metric-text">
              <strong>{value.toLocaleString()}</strong>
              <span>{label}</span>
            </span>
          </>
        );
        if (!onClick)
          return (
            <div key={label} data-tone={tone}>
              {content}
            </div>
          );
        const Action =
          pressed === undefined ? ArrowUpRight : pressed ? Check : Filter;
        return (
          <button
            key={label}
            type="button"
            data-tone={tone}
            aria-pressed={pressed}
            onClick={onClick}
          >
            {content}
            <Action size={15} aria-hidden="true" />
          </button>
        );
      })}
    </div>
  );
}
