import type { Messages } from "../i18n";
import type { ReviewOutcome, ReviewResult } from "../lib/engine";
import { formatDuration } from "../lib/format";

/** Conferência da sugestão da IA com os tempos reais. */
export type AiVerdict =
  | { kind: "faster"; diffSeconds: number; order: string[]; locks: Record<string, number> }
  | { kind: "slower"; diffSeconds: number | null }
  | { kind: "unchecked" };

export interface AiState {
  status: "loading" | "done";
  tier: ReviewOutcome["tier"];
  review: ReviewResult | null;
  verdict: AiVerdict | null;
  /** Paradas (ids, na ordem) a que o comentário se refere: se a lista mudar, a sugestão não vale mais. */
  signature: string;
}

/** Símbolo padrão de IA: estrelas e a sigla num retângulo arredondado, só com borda azul. */
export function AiBadge({ label, tier }: { label: string; tier?: string }) {
  return (
    <span className="inline-flex h-5 items-center gap-1 rounded-md border border-accent px-1.5 text-2xs font-medium text-accent">
      <svg aria-hidden="true" viewBox="0 0 20 20" className="size-3" fill="currentColor">
        <path d="M8 3l1.4 4.1L13.5 8.5 9.4 9.9 8 14 6.6 9.9 2.5 8.5l4.1-1.4zM15 11l.8 2.2L18 14l-2.2.8L15 17l-.8-2.2L12 14l2.2-.8z" />
      </svg>
      {label}
      {tier && <span className="font-normal text-muted">· {tier}</span>}
    </span>
  );
}

interface Props {
  t: Messages;
  state: AiState;
  /** Assinatura da lista de paradas agora. */
  currentSignature: string;
  /** Nomes das paradas por id, para mostrar a nova ordem. */
  onAccept: (locks: Record<string, number>, order: string[]) => void;
}

export function AiComment({ t, state, currentSignature, onAccept }: Props) {
  const { review, verdict } = state;
  const tier = t.ai.tiers[state.tier];
  const stale = state.signature !== currentSignature;

  if (state.status === "loading") {
    return (
      <div className="mt-3 border-t border-line pt-3">
        <div className="flex items-center gap-2 text-xs text-muted">
          <AiBadge label={t.ai.badgeLoading} />
          {t.ai.loading}
        </div>
      </div>
    );
  }

  return (
    <div className="mt-3 border-t border-line pt-3">
      <div className="mb-1.5 flex items-center gap-2">
        <AiBadge label={t.ai.badgeLoading} tier={tier} />
      </div>
      {!review ? (
        <p className="text-xs text-muted">{t.ai.noAi}</p>
      ) : (
        <div className="space-y-2 text-compact">
          <p className="leading-relaxed">{review.explanation}</p>
          {review.backtracking && <p className="text-xs text-amber-700 dark:text-amber-300">{t.ai.backtracking}</p>}
          {review.suggestion && (
            <div className="rounded-[var(--radius)] bg-sunken px-3 py-2 text-xs">
              <p>
                <span className="font-medium">{t.ai.suggestion}</span> {review.suggestion}
              </p>
              {stale ? (
                <p className="mt-1 text-muted">{t.ai.stale}</p>
              ) : verdict?.kind === "faster" ? (
                <>
                  <p className="mt-1 text-muted">
                    {t.ai.newOrder} {verdict.order.join(" → ")}
                  </p>
                  <p className="mt-1 font-medium text-emerald-600 dark:text-emerald-400">
                    {t.ai.faster(formatDuration(Math.abs(verdict.diffSeconds)))}
                  </p>
                  <button
                    type="button"
                    onClick={() => onAccept(verdict.locks, verdict.order)}
                    className="mt-2 h-8 rounded-[var(--radius)] bg-accent px-3 text-xs font-medium text-on-ink hover:opacity-90"
                  >
                    {t.ai.accept}
                  </button>
                </>
              ) : verdict?.kind === "slower" ? (
                <p className="mt-1 text-muted">
                  {t.ai.slower(verdict.diffSeconds !== null && verdict.diffSeconds > 0 ? formatDuration(verdict.diffSeconds) : null)}
                </p>
              ) : verdict?.kind === "unchecked" ? (
                <p className="mt-1 text-muted">{t.ai.uncheckable}</p>
              ) : (
                <p className="mt-1 text-muted">{t.ai.checking}</p>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
