import {
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  Check,
  ChevronDown,
  CornerDownLeft,
  Compass,
  Globe,
  History,
  Keyboard,
  Layers,
  LayoutDashboard,
  PanelLeftClose,
  PanelLeftOpen,
  ShieldAlert,
  Tags,
  Upload,
} from "lucide-react";
import { fill } from "../format";
import { useLabels } from "../labels";
import type { ViewId } from "../types";
import { SearchField } from "./workspace-controls";

// The sidebar, menu and direct shortcuts use the same stable ordering.
const routes = [
  { id: "overview", icon: LayoutDashboard },
  { id: "estate", icon: Layers },
  { id: "topology", icon: Compass },
  { id: "regions", icon: Globe },
  { id: "findings", icon: ShieldAlert },
  { id: "governance", icon: Tags },
  { id: "history", icon: History },
  { id: "exports", icon: Upload },
] as const;
const groups = [
  { label: "browse", items: routes.slice(0, 4) },
  { label: "review", items: routes.slice(4) },
] as const;
const mac = navigator.platform.toLowerCase().includes("mac");
const modifier = mac ? "Meta" : "Control";

type NavigationProps = {
  section: ViewId;
  highFindings: number;
  onSelect: (section: ViewId) => void;
};

function Destinations({
  section,
  highFindings,
  onSelect,
  query,
  sidebar = false,
}: NavigationProps & {
  query: string;
  sidebar?: boolean;
}) {
  const { nav, shortcuts } = useLabels().desktop;
  const mod = mac ? shortcuts.mod_mac : shortcuts.mod_other;
  const needle = query.trim().toLowerCase();
  // A name match takes priority over another workspace mentioning it in a hint.
  const named = routes.filter(({ id }) =>
    nav[id].toLowerCase().includes(needle),
  );
  const matches = groups
    .map(({ label, items }) => ({
      label,
      items: items.filter((item) =>
        named.length
          ? named.includes(item)
          : [nav.hints[item.id], nav[label]].some((value) =>
              value.toLowerCase().includes(needle),
            ),
      ),
    }))
    .filter((group) => group.items.length);
  if (!matches.length)
    return (
      <p role="status" className="switcher-empty">
        {nav.no_workspace}
      </p>
    );
  return (
    <div className="destination-groups">
      {matches.map(({ label, items }) => (
        <div
          className="nav-list"
          key={label}
          role="group"
          aria-label={nav[label]}
        >
          <div className="nav-heading">{nav[label]}</div>
          {items.map((item) => {
            const { id, icon: Icon } = item;
            const selected = section === id;
            const badge = id === "findings" && highFindings > 0;
            const key = routes.indexOf(item) + 1;
            return (
              <button
                key={id}
                data-route={id}
                data-first={
                  needle && matches[0].items[0] === item ? true : undefined
                }
                className={selected ? "nav-row active" : "nav-row"}
                aria-label={nav[id]}
                aria-description={
                  [
                    !sidebar && nav.hints[id],
                    badge &&
                      fill(nav.high_findings_badge, { count: highFindings }),
                  ]
                    .filter(Boolean)
                    .join(" · ") || undefined
                }
                aria-current={selected ? "page" : undefined}
                aria-keyshortcuts={modifier + "+" + key}
                onClick={() => onSelect(id)}
              >
                <Icon size={17} aria-hidden="true" />
                <span className="destination-copy">
                  <span>
                    {nav[id]}
                    {selected && !sidebar && (
                      <Check size={14} aria-hidden="true" />
                    )}
                  </span>
                  {!sidebar && <small>{nav.hints[id]}</small>}
                </span>
                {badge && (
                  <span
                    className="nav-badge"
                    title={fill(nav.high_findings_badge, {
                      count: highFindings,
                    })}
                  >
                    {highFindings}
                  </span>
                )}
                {!sidebar && (
                  <kbd aria-hidden="true">
                    {mod}
                    {key}
                  </kbd>
                )}
                {!sidebar && needle && matches[0].items[0] === item && (
                  <CornerDownLeft
                    className="switcher-enter"
                    size={15}
                    aria-hidden="true"
                  />
                )}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}

export function WorkspaceSidebar({
  onHide,
  ...navigation
}: NavigationProps & { onHide: () => void }) {
  const { nav, shell } = useLabels().desktop;
  return (
    <nav className="side-nav" aria-label={shell.primary_navigation}>
      <Destinations {...navigation} query="" sidebar />
      <button className="nav-row sidebar-toggle" onClick={onHide}>
        <PanelLeftClose size={17} aria-hidden="true" />
        {nav.unpin}
      </button>
    </nav>
  );
}

export function WorkspaceSwitcher({
  section,
  highFindings,
  onSelect,
  onShortcuts,
  onToggleSidebar,
  pinned,
  children,
}: NavigationProps & {
  onShortcuts: () => void;
  onToggleSidebar?: () => void;
  pinned: boolean;
  children: ReactNode;
}) {
  const { nav, shell, shortcuts } = useLabels().desktop;
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);

  function dismiss() {
    setOpen(false);
    trigger.current?.focus();
  }
  function show() {
    setQuery("");
    setOpen(true);
  }
  function select(id: ViewId) {
    if (open) dismiss();
    onSelect(id);
  }

  useEffect(() => {
    if (!open) return;
    panel.current?.querySelector("input")?.focus();
    function outside(event: Event) {
      if (event.target instanceof Node && !root.current?.contains(event.target))
        setOpen(false);
    }
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside);
    };
  }, [open]);

  const shortcut = useEffectEvent((event: globalThis.KeyboardEvent) => {
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.shiftKey ||
      event.altKey ||
      !(event.metaKey || event.ctrlKey) ||
      document.querySelector('dialog[open], [aria-modal="true"]')
    )
      return;
    if (event.key.toLowerCase() === "j") {
      if (trigger.current?.checkVisibility?.() === false) return;
      event.preventDefault();
      if (!event.repeat) {
        if (open) dismiss();
        else show();
      }
    } else if (/^[1-8]$/.test(event.key)) {
      event.preventDefault();
      if (!event.repeat) select(routes[Number(event.key) - 1].id);
    }
  });
  useEffect(() => {
    const handle = (event: globalThis.KeyboardEvent) => shortcut(event);
    window.addEventListener("keydown", handle);
    return () => window.removeEventListener("keydown", handle);
  }, []);

  function navigate(event: KeyboardEvent<HTMLDivElement>) {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      dismiss();
      return;
    }
    if (
      !open &&
      event.target === trigger.current &&
      event.key === "ArrowDown"
    ) {
      event.preventDefault();
      show();
      return;
    }
    if (!open || !panel.current || !(event.target instanceof HTMLElement))
      return;
    const field = event.target instanceof HTMLInputElement;
    const destinations = Array.from(
      panel.current.querySelectorAll<HTMLButtonElement>("button[data-route]"),
    );
    if (field && event.key === "Enter") {
      event.preventDefault();
      if (query.trim()) destinations[0]?.click();
      return;
    }
    const index = destinations.findIndex((button) => button === event.target);
    if (!field && index < 0) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (!destinations.length) return;
      const next = field
        ? event.key === "ArrowUp"
          ? destinations.length - 1
          : 0
        : index + (event.key === "ArrowUp" ? -1 : 1);
      if (destinations[next]) destinations[next].focus();
      else panel.current?.querySelector("input")?.focus();
    } else if (
      !field &&
      (event.key === "ArrowRight" || event.key === "ArrowLeft")
    ) {
      const group = event.target.parentElement;
      const adjacent =
        event.key === "ArrowRight"
          ? group?.nextElementSibling
          : group?.previousElementSibling;
      const siblingIndex = Array.from(
        group?.querySelectorAll("button") ?? [],
      ).indexOf(destinations[index]);
      const buttons = adjacent?.querySelectorAll("button");
      if (buttons?.length) {
        event.preventDefault();
        buttons[Math.min(siblingIndex, buttons.length - 1)].focus();
      }
    }
  }

  return (
    <div className="workspace-switcher" ref={root} onKeyDown={navigate}>
      <button
        className="switcher-trigger"
        ref={trigger}
        aria-label={nav.switch_workspace + " · " + nav[section]}
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-controls={open ? "workspace-picker" : undefined}
        aria-keyshortcuts={modifier + "+J"}
        title={
          nav.switch_workspace +
          " · " +
          (mac ? shortcuts.mod_mac : shortcuts.mod_other) +
          " J"
        }
        onClick={() => (open ? dismiss() : show())}
      >
        <span>{nav.workspace}</span>
        <strong>{nav[section]}</strong>
        <ChevronDown size={16} aria-hidden="true" />
      </button>
      {open && (
        <div
          ref={panel}
          id="workspace-picker"
          role="dialog"
          className="workspace-picker"
          aria-label={nav.switch_workspace}
        >
          <div className="switcher-search">
            <SearchField
              value={query}
              onChange={setQuery}
              placeholder={nav.find_workspace}
            />
            {!query && (
              <kbd aria-hidden="true">
                {mac ? shortcuts.mod_mac : shortcuts.mod_other} J
              </kbd>
            )}
          </div>
          <Destinations
            section={section}
            highFindings={highFindings}
            onSelect={select}
            query={query}
          />
          <div
            className="switcher-footer"
            onClick={(event) => {
              if ((event.target as Element).closest("button")) dismiss();
            }}
          >
            {children}
            <div className="switcher-utilities">
              {onToggleSidebar && (
                <button onClick={onToggleSidebar}>
                  {pinned ? (
                    <PanelLeftClose size={16} />
                  ) : (
                    <PanelLeftOpen size={16} />
                  )}
                  {pinned ? nav.unpin : nav.pin}
                </button>
              )}
              <button
                onClick={onShortcuts}
                aria-haspopup="dialog"
                aria-label={shell.shortcuts}
                title={shell.shortcuts}
              >
                <Keyboard size={17} />
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
