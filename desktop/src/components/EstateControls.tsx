import { SegmentedControl } from "./workspace-controls";
import { useRef, useState, type ReactNode } from "react";
import { Database, Layers3, PanelLeftOpen, X } from "lucide-react";
import { useLabels } from "../labels";
import { useEscapeKey } from "../estate-lookups";

export type EstateView = "estate" | "inventory";

export function EstateSidebar({
  active,
  onChangeView,
  children,
}: {
  active: EstateView;
  onChangeView?: (view: EstateView) => void;
  children: ReactNode;
}) {
  const { estate, nav } = useLabels().desktop;
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  function close() {
    setOpen(false);
    if (trigger.current) trigger.current.focus();
  }
  useEscapeKey(open, close);
  return (
    <>
      <button
        ref={trigger}
        className="estate-reveal"
        aria-label={estate.toggle_navigation}
        aria-expanded={open}
        onClick={() => setOpen(true)}
      >
        <PanelLeftOpen size={18} />
      </button>
      {open && (
        <button
          className="estate-scrim"
          aria-label={estate.toggle_navigation}
          onClick={close}
        />
      )}
      <aside
        className="scope-pane"
        data-open={open}
        aria-label={estate.hierarchy_aria}
        onClick={(event) => {
          if (
            open &&
            (event.target as Element).closest(
              ".tree-selection,.scope-all,.tree-resource-row,.cat-row",
            )
          )
            close();
        }}
      >
        <h1 className="sr-only">{nav.estate}</h1>
        <div className="rail-tools">
          <button
            className="estate-dismiss"
            aria-label={estate.toggle_navigation}
            onClick={close}
          >
            <X size={17} />
          </button>
        {onChangeView && (
          <SegmentedControl
            navigation
            label={estate.tabs_aria}
            value={active}
            onChange={onChangeView}
            options={[
              {
                value: "estate",
                label: estate.tab_resources,
                icon: <Layers3 size={15} />,
              },
              {
                value: "inventory",
                label: nav.inventory,
                icon: <Database size={15} />,
              },
            ]}
          />
        )}
        </div>
        {children}
      </aside>
    </>
  );
}
