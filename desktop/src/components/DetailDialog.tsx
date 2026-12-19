import { useEffect, useId, useRef, type ReactNode } from "react";
import { X } from "lucide-react";
import { useLabels } from "../labels";

export function DetailDialog({
  className,
  title,
  description,
  icon,
  children,
  onClose,
}: {
  className: string;
  title: string;
  description?: ReactNode;
  icon?: string;
  children: ReactNode;
  onClose: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const heading = useId();
  const detail = useId();
  const { close } = useLabels().desktop.overview.dashboard;
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    // React may have tried to focus a search field while the dialog was hidden.
    element?.querySelector<HTMLInputElement>('input[type="search"]')?.focus();
  }, []);

  return (
    <dialog
      ref={dialog}
      className={`detail-dialog ${className}`}
      aria-labelledby={heading}
      aria-describedby={description ? detail : undefined}
      onClose={onClose}
      onKeyDown={(event) => {
        if (event.key === "Escape") event.stopPropagation();
      }}
      onCancel={(event) => event.stopPropagation()}
      onClick={(event) => {
        if (event.target !== event.currentTarget) return;
        const box = event.currentTarget.getBoundingClientRect();
        if (
          event.clientX < box.left ||
          event.clientX > box.right ||
          event.clientY < box.top ||
          event.clientY > box.bottom
        )
          event.currentTarget.close();
      }}
    >
      <header>
        {icon && <img src={icon} alt="" />}
        <div>
          <h2 id={heading}>{title}</h2>
          {description && <p id={detail}>{description}</p>}
        </div>
        <button
          type="button"
          className="icon-button"
          aria-label={close}
          onClick={() => dialog.current?.close()}
        >
          <X size={20} />
        </button>
      </header>
      {children}
    </dialog>
  );
}
