import { Check, ChevronDown, X } from "lucide-react";
import { type KeyboardEvent, useId, useLayoutEffect, useRef, useState } from "react";
import type { AgentModel } from "../services/agentModels";

interface Props {
  value: string;
  models: readonly AgentModel[];
  onChange: (model: string) => void;
}

const defaultModel = { id: "", name: "跟随智能体" };

interface ListProps {
  id: string;
  options: readonly Pick<AgentModel, "id" | "name">[];
  selected: string;
  active: number;
  onSelect: (id: string) => void;
}

function ModelList({ id, options, selected, active, onSelect }: ListProps) {
  const list = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const menu = list.current;
    const anchor = menu?.parentElement;
    if (!menu || !anchor) return;

    // Keep the popup outside the settings pane's clipping rectangle.
    const position = () => {
      const rect = anchor.getBoundingClientRect();
      const below = window.innerHeight - rect.bottom;
      const above = below < 232 && rect.top > below;
      Object.assign(menu.style, {
        left: `${rect.left}px`,
        width: `${rect.width}px`,
        top: above ? "auto" : `${rect.bottom + 4}px`,
        bottom: above ? `${window.innerHeight - rect.top + 4}px` : "auto",
        maxHeight: `${Math.min(220, (above ? rect.top : below) - 12)}px`,
      });
    };
    position();
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    return () => {
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", position, true);
    };
  }, []);

  useLayoutEffect(() => {
    list.current?.children[Math.max(0, active)]?.scrollIntoView({ block: "nearest" });
  }, [active]);

  return (
    <div
      id={id}
      ref={list}
      role="listbox"
      tabIndex={-1}
      aria-label="模型"
      className="fixed z-20 overflow-y-auto overscroll-contain rounded-lg border border-line bg-paper p-1 shadow-lg"
      onMouseDown={(event) => event.preventDefault()}
    >
      {options.map((item, index) => (
        <button
          type="button"
          role="option"
          key={item.id}
          id={`${id}-${index}`}
          tabIndex={-1}
          aria-selected={item.id === selected}
          data-active={index === active}
          className="flex min-h-8 w-full items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-track/60 data-[active=true]:bg-accent/10 data-[active=true]:text-accent"
          title={item.id || item.name}
          onClick={() => onSelect(item.id)}
        >
          <span className="grid min-w-0 flex-1">
            <span className="truncate">{item.name || item.id}</span>
            {item.id && item.name && item.name !== item.id && (
              <span className="truncate font-mono text-muted text-xs font-normal">{item.id}</span>
            )}
          </span>
          {item.id === selected && <Check size={14} className="text-accent" />}
        </button>
      ))}
    </div>
  );
}

interface Menu {
  filtering?: boolean;
  activeId?: string;
}

export function ModelCombobox({ value, models, onChange }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const id = useId();
  const listId = `${id}-models`;
  const [menu, setMenu] = useState<Menu | null>(null);
  const query = menu?.filtering ? value.trim().toLowerCase() : "";
  const options = [
    defaultModel,
    ...models.filter(
      ({ id, name }) =>
        !query || id.toLowerCase().includes(query) || name.toLowerCase().includes(query),
    ),
  ];
  const active = options.findIndex((item) => item.id === (menu?.activeId ?? value));

  function open() {
    setMenu((current) => current ?? {});
  }

  function choose(model: string) {
    if (model !== value) onChange(model);
    setMenu(null);
  }

  function navigate(event: KeyboardEvent<HTMLInputElement>) {
    // WebKit may finish composition immediately before dispatching Enter.
    if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
    const { key } = event;
    if (key === "ArrowDown" || key === "ArrowUp") {
      event.preventDefault();
      const step = key === "ArrowDown" ? 1 : -1;
      const next = (Math.max(0, active) + step + options.length) % options.length;
      setMenu({ ...menu, activeId: options[next].id });
    } else if (menu && key === "Enter") {
      event.preventDefault();
      choose(options[active]?.id ?? value);
    } else if (key === "Tab") {
      setMenu(null);
    } else if (menu && key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setMenu(null);
    }
  }

  return (
    <div className="field min-w-0 flex-1">
      <label htmlFor={id}>模型</label>
      <div className="relative min-w-0">
        <input
          ref={input}
          id={id}
          role="combobox"
          aria-autocomplete="list"
          aria-controls={menu ? listId : undefined}
          aria-expanded={!!menu}
          aria-activedescendant={menu && active >= 0 ? `${listId}-${active}` : undefined}
          className="w-full pr-14!"
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder={defaultModel.name}
          value={value}
          onFocus={open}
          onClick={open}
          onBlur={() => setMenu(null)}
          onKeyDown={navigate}
          onChange={(event) => {
            onChange(event.currentTarget.value);
            setMenu({ filtering: true });
          }}
        />
        <div className="absolute inset-y-0 right-1 flex items-center text-muted">
          {value && (
            <button
              type="button"
              tabIndex={-1}
              aria-label="清空模型"
              className="grid size-6 place-items-center rounded hover:bg-track hover:text-ink"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                input.current?.focus();
                onChange("");
                setMenu({});
              }}
            >
              <X size={13} />
            </button>
          )}
          <button
            type="button"
            tabIndex={-1}
            aria-label={menu ? "收起模型列表" : "展开模型列表"}
            className="grid size-6 place-items-center rounded hover:bg-track hover:text-ink"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              input.current?.focus();
              setMenu(menu ? null : {});
            }}
          >
            <ChevronDown size={14} className={menu ? "rotate-180" : ""} />
          </button>
        </div>
        {menu && (
          <ModelList
            id={listId}
            options={options}
            selected={value}
            active={active}
            onSelect={choose}
          />
        )}
      </div>
    </div>
  );
}
