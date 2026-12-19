import type { ReactNode } from "react";
import { AlertTriangle } from "lucide-react";
import { useLabels } from "../labels";

/**
 * "Nothing here" for a pane, shelf or canvas.
 *
 * Seven of these existed with the same `icon + <strong> + <span>` shape. The
 * container class stays a prop rather than being unified: `no-results`,
 * `graph-empty-state` and `tree-empty-row` are deliberately styled differently
 * — a full pane, a canvas overlay and a one-line shelf row are not the same
 * thing, and collapsing their CSS would change how the app looks.
 *
 * `App`'s `empty-workspace` is not built from this: it carries actions and an
 * `h1/p` pair, so it is a different component rather than a variant.
 */
export function EmptyState({
  className,
  icon,
  title,
  detail,
  detailClassName,
  role,
}: {
  className: string;
  icon?: ReactNode;
  title?: string;
  detail?: ReactNode;
  /** e.g. `muted-copy` on the inventory variant. */
  detailClassName?: string;
  role?: "status";
}) {
  return (
    <div className={className} role={role}>
      {icon}
      {title ? <strong>{title}</strong> : null}
      {detail === undefined ? null : <span className={detailClassName}>{detail}</span>}
    </div>
  );
}

/**
 * A failure the reader can dismiss, shown above whatever the view was
 * already showing. Views keep their last good result underneath it: a
 * failed refresh must not blank a table the reader was in the middle of.
 */
export function ErrorStrip({ message, onDismiss }: { message: string; onDismiss: () => void }) {
  const { shell } = useLabels().desktop;
  return (
    <div className="error-strip" role="alert">
      <AlertTriangle size={16} />
      <span>{message}</span>
      <button onClick={onDismiss}>{shell.dismiss}</button>
    </div>
  );
}
