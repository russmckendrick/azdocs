import { useRef, type ReactNode } from "react";
import { Search, X } from "lucide-react";
import { useLabels } from "../labels";

export function SearchField({
  value,
  onChange,
  placeholder,
  label = placeholder,
}: {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  label?: string;
}) {
  const input = useRef<HTMLInputElement>(null);
  const clear = useLabels().desktop.estate.clear_search;
  return (
    <div className="search-field">
      <Search size={16} aria-hidden="true" />
      <input
        ref={input}
        type="search"
        aria-label={label}
        title={label}
        placeholder={placeholder}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
      {value && (
        <button
          type="button"
          title={clear}
          aria-label={clear}
          onClick={() => {
            onChange("");
            input.current?.focus();
          }}
        >
          <X size={15} />
        </button>
      )}
    </div>
  );
}

/** Navigation changes pages. Other choices change the current view in place. */
export function SegmentedControl<T extends string>({
  label,
  options,
  value,
  onChange,
  navigation = false,
  className = "",
}: {
  label: string;
  options: readonly { value: T; label: string; icon?: ReactNode }[];
  value: T;
  onChange: (value: T) => void;
  navigation?: boolean;
  className?: string;
}) {
  const Container = navigation ? "nav" : "div";
  return (
    <Container
      className={`segments ${navigation ? "view-tabs" : className}`}
      role={navigation ? undefined : "group"}
      aria-label={label}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-current={
            navigation && option.value === value ? "page" : undefined
          }
          aria-pressed={navigation ? undefined : option.value === value}
          onClick={() => onChange(option.value)}
        >
          {option.icon}
          {option.label}
        </button>
      ))}
    </Container>
  );
}
