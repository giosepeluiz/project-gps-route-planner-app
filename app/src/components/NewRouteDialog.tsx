import { useEffect, useId, useRef, useState } from "react";
import type { Messages } from "../i18n";
import { isRotasDomainRouteUrl, isSharedRouteUrl } from "../lib/route";
import { CloseIcon, LinkIcon, PlusIcon } from "./icons";

interface Props {
  t: Messages;
  /** Há uma rota na tela que seria apagada ao começar do zero (pede confirmação no celular). */
  confirmBeforeClear: boolean;
  onStartNew: () => void;
  onOpenLink: (url: string) => void;
  onClose: () => void;
}

/**
 * Modal do botão "+": escolhe entre iniciar uma nova rota ou abrir a partir de um link
 * de rotas.arqueirover.de. Sem botão Cancelar: o fechamento fica no "X" à direita do título.
 */
export function NewRouteDialog({ t, confirmBeforeClear, onStartNew, onOpenLink, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const titleId = useId();
  const linkInputId = useId();
  const [step, setStep] = useState<"choose" | "confirm" | "link">("choose");
  const [url, setUrl] = useState("");
  const [error, setError] = useState(false);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  useEffect(() => {
    if (step === "link") {
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [step]);

  const close = () => {
    ref.current?.close();
  };

  const handleStartNew = () => {
    if (confirmBeforeClear) {
      setStep("confirm");
      return;
    }
    ref.current?.close();
    onStartNew();
  };

  const submitLink = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = url.trim();
    if (!isRotasDomainRouteUrl(trimmed) && !isSharedRouteUrl(trimmed)) {
      setError(true);
      return;
    }
    ref.current?.close();
    onOpenLink(trimmed);
  };

  const headerTitle =
    step === "confirm" ? t.mobile.newRouteTitle : step === "link" ? t.mobile.plusOpenLink : t.mobile.plusTitle;

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onClose={onClose}
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
      className="m-auto w-[min(28rem,calc(100vw-2rem))] overflow-hidden rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50"
    >
      <header className="flex items-center justify-between gap-3 border-b border-line px-5 py-3.5">
        <h2 id={titleId} className="text-base font-semibold">
          {headerTitle}
        </h2>
        <button
          type="button"
          onClick={close}
          aria-label={t.common.close}
          title={t.common.close}
          className="grid size-8 shrink-0 place-items-center rounded-[var(--radius)] text-muted hover:bg-hover hover:text-ink"
        >
          <CloseIcon />
        </button>
      </header>

      {step === "choose" && (
        <div className="flex flex-col gap-2.5 p-5">
          <button
            type="button"
            onClick={handleStartNew}
            className="flex items-start gap-3.5 rounded-[var(--radius)] border border-line bg-surface-2 px-4 py-3.5 text-left transition-colors hover:border-accent hover:bg-hover"
          >
            <span className="mt-0.5 grid size-9 shrink-0 place-items-center rounded-[var(--radius)] bg-accent/12 text-accent">
              <PlusIcon />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block text-sm font-semibold text-ink">{t.mobile.plusStartNew}</span>
              <span className="mt-0.5 block text-xs text-muted">{t.mobile.plusStartNewDesc}</span>
            </span>
          </button>

          <button
            type="button"
            onClick={() => {
              setError(false);
              setStep("link");
            }}
            className="flex items-start gap-3.5 rounded-[var(--radius)] border border-line bg-surface-2 px-4 py-3.5 text-left transition-colors hover:border-accent hover:bg-hover"
          >
            <span className="mt-0.5 grid size-9 shrink-0 place-items-center rounded-[var(--radius)] bg-accent/12 text-accent">
              <LinkIcon />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block text-sm font-semibold text-ink">{t.mobile.plusOpenLink}</span>
              <span className="mt-0.5 block text-xs text-muted">{t.mobile.plusOpenLinkDesc}</span>
            </span>
          </button>
        </div>
      )}

      {step === "confirm" && (
        <div className="flex flex-col gap-4 p-5">
          <p className="text-sm text-ink-2">{t.mobile.newRouteBody}</p>
          <button
            type="button"
            autoFocus
            onClick={() => {
              ref.current?.close();
              onStartNew();
            }}
            className="min-h-10 w-full rounded-[var(--radius)] bg-ink px-4 py-2 text-sm font-semibold text-on-ink hover:opacity-90"
          >
            {t.mobile.newRouteYes}
          </button>
        </div>
      )}

      {step === "link" && (
        <form onSubmit={submitLink} className="flex flex-col gap-3.5 p-5">
          <div className="flex flex-col gap-1.5">
            <label htmlFor={linkInputId} className="text-xs font-medium text-ink-2">
              {t.mobile.plusLinkLabel}
            </label>
            <input
              ref={inputRef}
              id={linkInputId}
              type="url"
              inputMode="url"
              autoComplete="off"
              spellCheck={false}
              placeholder={t.mobile.plusLinkPlaceholder}
              value={url}
              aria-invalid={error || undefined}
              onChange={(e) => {
                setUrl(e.target.value);
                if (error) setError(false);
              }}
              className="h-10 w-full rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm text-ink outline-none focus:border-accent"
            />
            {error && (
              <p role="alert" className="text-xs text-red-700 dark:text-red-400">
                {t.mobile.plusLinkInvalid}
              </p>
            )}
          </div>
          <button
            type="submit"
            disabled={!url.trim()}
            className="min-h-10 w-full rounded-[var(--radius)] bg-accent px-4 py-2 text-sm font-semibold text-on-ink hover:opacity-90 disabled:opacity-50"
          >
            {t.mobile.plusLinkConfirm}
          </button>
        </form>
      )}
    </dialog>
  );
}
