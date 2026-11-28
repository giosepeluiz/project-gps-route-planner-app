import { useEffect, useRef, useState } from "react";
import { useCompact } from "../lib/use-compact";
import { suggestPlaces, type LatLng, type Suggestion } from "../lib/engine";

interface Props {
  id: string;
  value: string;
  placeholder: string;
  /** Texto do campo mudou (a rota só muda quando a pessoa confirma). */
  onChange?: (text: string) => void;
  /** Enter ou clique numa sugestão: o texto pedido para virar local. */
  onSubmit: (text: string) => void;
  /** Sugestão escolhida (já traz as coordenadas). */
  onPick?: (s: Suggestion) => void;
  busy?: boolean;
  busyText: string;
  suggestionsLabel: string;
  /** Há serviço de sugestões ligado? Sem ele, o campo só espera o Enter. */
  suggestionsEnabled: boolean;
  near?: LatLng | null;
  /** Limpa o campo depois de enviar (campo de adicionar parada). */
  clearOnSubmit?: boolean;
  trailing?: React.ReactNode;
  /** Texto do botão que confirma o que foi digitado (o Enter nem sempre existe no teclado do celular). */
  confirmLabel?: string;
}

/** Campo de local: endereço, coordenadas ou link. Sugestões a partir de 3 letras. */
export function PlaceField({
  id,
  value,
  placeholder,
  onChange,
  onSubmit,
  onPick,
  busy,
  busyText,
  suggestionsLabel,
  suggestionsEnabled,
  near,
  clearOnSubmit,
  trailing,
  confirmLabel,
}: Props) {
  const compact = useCompact();
  const [text, setText] = useState(value);
  const [items, setItems] = useState<Suggestion[]>([]);
  const [active, setActive] = useState(-1);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  // O pai pode trocar o valor (ex.: depois de resolver o endereço).
  useEffect(() => setText(value), [value]);

  useEffect(() => {
    clearTimeout(timer.current);
    if (!suggestionsEnabled || text.trim().length < 3 || text === value) {
      setItems([]);
      return;
    }
    // Espera a pessoa parar de digitar: cada pedido gasta cota do serviço.
    timer.current = setTimeout(() => {
      suggestPlaces(text, near)
        .then((list) => {
          setItems(list);
          setActive(-1);
        })
        .catch(() => setItems([]));
    }, 350);
    return () => clearTimeout(timer.current);
  }, [text, value, suggestionsEnabled, near]);

  const submit = (t: string) => {
    const trimmed = t.trim();
    if (!trimmed) return;
    setItems([]);
    onSubmit(trimmed);
    if (clearOnSubmit) setText("");
  };

  const pick = (s: Suggestion) => {
    setItems([]);
    if (clearOnSubmit) setText("");
    else setText(s.detail ? `${s.label}, ${s.detail}` : s.label);
    onPick?.(s);
  };

  // O + confirma o que foi digitado (o Enter nem sempre existe no teclado do celular). No campo de
  // parada fica sempre; no início e no fim aparece no lugar do botão do GPS enquanto há texto novo,
  // e o GPS volta quando o campo é apagado ou o texto já foi confirmado.
  const confirmButton = Boolean(confirmLabel) && (clearOnSubmit || (text.trim() !== "" && text !== value));

  return (
    <div className="relative">
      <div className="flex gap-2">
        <input
          id={id}
          value={text}
          placeholder={placeholder}
          aria-busy={busy}
          aria-autocomplete="list"
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => {
            setText(e.target.value);
            onChange?.(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" && items.length) {
              e.preventDefault();
              setActive((a) => (a + 1) % items.length);
            } else if (e.key === "ArrowUp" && items.length) {
              e.preventDefault();
              setActive((a) => (a <= 0 ? items.length - 1 : a - 1));
            } else if (e.key === "Escape") {
              setItems([]);
            } else if (e.key === "Enter") {
              e.preventDefault();
              if (active >= 0 && items[active]) pick(items[active]);
              else submit(text);
            }
          }}
          className="h-10 min-w-0 flex-1 rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm text-ink outline-none placeholder:text-faint focus:border-accent"
        />
        {confirmButton ? (
          <button
            type="button"
            aria-label={confirmLabel}
            title={confirmLabel}
            disabled={busy || text.trim() === ""}
            // Não tira o foco do campo antes do clique (a lista de sugestões fecharia).
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => submit(text)}
            className="grid size-10 shrink-0 place-items-center rounded-[var(--radius)] bg-accent text-on-ink hover:opacity-90 disabled:opacity-40"
          >
            <svg aria-hidden="true" viewBox="0 0 20 20" className="size-5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M10 4.5v11M4.5 10h11" />
            </svg>
          </button>
        ) : (
          trailing
        )}
      </div>
      {busy && <p className="mt-1 text-xs text-muted">{busyText}</p>}
      {items.length > 0 && (
        <ul
          role="listbox"
          aria-label={suggestionsLabel}
          className={`max-h-64 overflow-auto rounded-[var(--radius)] border border-line bg-surface py-1 shadow-panel ${compact ? "mt-1" : "absolute inset-x-0 top-11 z-30"}`}
        >
          {items.map((s, i) => (
            <li key={`${s.label}|${s.detail}`} role="option" aria-selected={i === active}>
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => pick(s)}
                className={`block w-full px-3 py-2 text-left ${i === active ? "bg-hover" : "hover:bg-hover"}`}
              >
                <span className="block truncate text-sm">{s.label}</span>
                {s.detail && <span className="block truncate text-xs text-muted">{s.detail}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
