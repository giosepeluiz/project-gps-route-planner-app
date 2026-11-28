import { useEffect, useRef, useState } from "react";
import { MenuIcon } from "./icons";

interface Props {
  /** Texto do botão do menu. */
  label: string;
  items: { label: string; onSelect: () => void }[];
  /** "caption": botão da barra de título. "floating": botão sobre o mapa. */
  variant: "caption" | "floating";
}

/** Menu do sanduíche: Configurações e Sobre. */
export function AppMenu({ label, items, variant }: Props) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", key);
    };
  }, [open]);

  const caption = variant === "caption";
  return (
    <div ref={root} className={caption ? "relative" : "absolute left-4 top-4 z-20"}>
      <button
        id="botao-menu"
        type="button"
        aria-label={label}
        title={label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
        className={
          caption
            ? "caption-button"
            : "glass grid size-10 place-items-center rounded-[var(--radius)] border border-line text-ink-2 shadow-panel hover:text-accent"
        }
      >
        <MenuIcon className="size-4" />
      </button>
      {open && (
        <ul
          role="menu"
          className={`glass absolute z-30 w-52 overflow-hidden rounded-[var(--radius)] border border-line py-1 shadow-panel ${
            caption ? "right-0 top-full" : "left-0 top-full mt-1"
          }`}
        >
          {items.map((item) => (
            <li key={item.label} role="none">
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  setOpen(false);
                  item.onSelect();
                }}
                className="block w-full px-4 py-2 text-left text-compact hover:bg-hover"
              >
                {item.label}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
