import type { ReactNode } from "react";
import type { Messages } from "../i18n";
import { formatLatLng } from "../lib/format";

export interface PopupAction {
  /** Texto do círculo à esquerda: número da parada, "A" ou "B". */
  badge: string;
  title: string;
  description: string;
  onClick: () => void;
  primary?: boolean;
  disabled?: boolean;
}

interface Props {
  t: Messages;
  /** Nome do local, ou null enquanto o endereço não chega. */
  title: string | null;
  /** Papel na rota ("Início da rota", "Parada 2"…), para locais que já estão nela. */
  role?: string;
  /** undefined = buscando; null = não encontrado. */
  address: string | null | undefined;
  lat: number;
  lng: number;
  onCopy: () => void;
  actions: PopupAction[];
  /** Ação secundária no rodapé (ex.: remover parada). */
  footer?: ReactNode;
}

function Pin() {
  return (
    <svg aria-hidden="true" viewBox="0 0 20 20" className="size-5" fill="currentColor">
      <path
        fillRule="evenodd"
        d="M10 1.5a6 6 0 00-6 6c0 4.2 4.9 9.5 5.5 10.2a.7.7 0 001 0C11.1 17 16 11.7 16 7.5a6 6 0 00-6-6zm0 8.2a2.2 2.2 0 110-4.4 2.2 2.2 0 010 4.4z"
        clipRule="evenodd"
      />
    </svg>
  );
}

/** Balão do clique no mapa: mostra o local e pergunta o que fazer com ele (igual ao do site). */
export function PlacePopup({ t, title, role, address, lat, lng, onCopy, actions, footer }: Props) {
  const loading = address === undefined;
  const heading = title ?? (loading ? null : t.popup.noAddress);

  return (
    <div className="flex w-64 max-w-full flex-col gap-3 text-sm">
      <header className="flex items-start gap-2.5 pr-5">
        <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-full bg-surface-2 text-accent">
          <Pin />
        </span>
        <div className="min-w-0 flex-1" aria-live="polite">
          {role && <p className="text-xs font-medium text-accent">{role}</p>}
          {heading ? (
            <p className="text-md font-semibold leading-snug">{heading}</p>
          ) : (
            // Enquanto o endereço não chega, um traço pulsando no lugar do título.
            <p className="h-4 w-40 animate-pulse rounded bg-sunken">
              <span className="sr-only">{t.popup.loadingAddress}</span>
            </p>
          )}
          {role && address && address !== title && <p className="text-xs text-muted">{address}</p>}
          <button
            type="button"
            onClick={onCopy}
            title={t.popup.copyCoords}
            className="tabular mt-0.5 flex items-center gap-1 rounded font-mono text-xs text-muted hover:text-ink"
          >
            {formatLatLng(lat, lng)}
            <svg aria-hidden="true" viewBox="0 0 20 20" className="size-3.5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <rect x="7" y="7" width="9" height="9" rx="1.5" />
              <path d="M4 13V5a1 1 0 011-1h8" />
            </svg>
            <span className="sr-only">{t.popup.copyCoords}</span>
          </button>
        </div>
      </header>

      {actions.length > 0 && (
        <div className="flex flex-col gap-1 border-t border-line pt-3">
          <p className="mb-0.5 text-xs font-medium text-muted">{t.popup.whatToDo}</p>
          {actions.map((action) => (
            <button
              key={action.title}
              type="button"
              onClick={action.onClick}
              disabled={action.disabled}
              className={`flex w-full items-center gap-2.5 rounded-[var(--radius)] border px-2.5 py-2 text-left disabled:cursor-not-allowed disabled:opacity-50 ${
                action.primary ? "border-ink bg-ink text-on-ink hover:opacity-90" : "border-transparent hover:bg-hover"
              }`}
            >
              <span
                aria-hidden="true"
                className={`grid size-6 shrink-0 place-items-center rounded-full text-2xs font-semibold text-white ring-2 ${
                  /^\d+$/.test(action.badge) ? "bg-accent" : "bg-[#1c1b19]"
                } ${action.primary ? "ring-on-ink/25" : "ring-line-strong"}`}
              >
                {action.badge}
              </span>
              <span className="min-w-0">
                <span className="block text-compact font-medium leading-tight">{action.title}</span>
                <span className={`block truncate text-xs ${action.primary ? "text-on-ink/70" : "text-muted"}`}>
                  {action.description}
                </span>
              </span>
            </button>
          ))}
        </div>
      )}

      {footer}
    </div>
  );
}
