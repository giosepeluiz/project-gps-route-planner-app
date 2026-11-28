import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import type { Messages } from "../i18n";
import { BroomIcon } from "./icons";

/** Caixa modal no estilo das outras do app. */
function Modal({ title, onClose, children, wide = false }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onClose={onClose}
      onClick={(e) => {
        if (e.target === e.currentTarget) ref.current?.close();
      }}
      className={`m-auto max-h-[calc(100dvh-2rem)] ${wide ? "w-[min(34rem,calc(100vw-2rem))]" : "w-[min(28rem,calc(100vw-2rem))]"} overflow-y-auto rounded-[var(--radius-lg)] border border-line bg-surface p-0 text-ink shadow-panel backdrop:bg-black/50`}
    >
      <div className="flex flex-col gap-4 px-6 pb-5 pt-6">
        <h2 id={titleId} className="text-lg font-semibold">
          {title}
        </h2>
        {children}
      </div>
    </dialog>
  );
}

const primary = "min-h-10 rounded-[var(--radius)] bg-accent px-4 py-2 text-sm font-semibold text-on-ink hover:opacity-90 disabled:opacity-60";
const secondary = "min-h-10 rounded-[var(--radius)] border border-line-strong px-4 py-2 text-sm font-medium text-ink-2 hover:bg-hover";

/**
 * A primeira vez que a pessoa salva uma rota: explica, em linguagem simples, que tudo fica só no
 * computador dela (banco local e pasta de mapas), o que se guarda e que ela controla.
 */
export function PrivacyConsentDialog({ t, path, onAccept, onDecline }: { t: Messages; path: string; onAccept: () => void; onDecline: () => void }) {
  const L = t.library;
  const choseRef = useRef(false);
  return (
    <Modal
      wide
      title={L.consentTitle}
      onClose={() => {
        if (!choseRef.current) onDecline();
      }}
    >
      <div className="flex flex-col gap-3 text-sm text-ink-2">
        <p className="font-medium text-ink">{L.consentLead}</p>
        <ul className="flex flex-col gap-2.5">
          {[L.consentLocal(path), L.consentWhat, L.consentControl].map((line) => (
            <li key={line} className="flex gap-2.5">
              <span aria-hidden="true" className="mt-1.5 size-1.5 shrink-0 rounded-full bg-accent" />
              <span className="break-words">{line}</span>
            </li>
          ))}
        </ul>
      </div>
      <div className="flex flex-row-reverse gap-2">
        <button
          type="button"
          autoFocus
          className={`${primary} flex-1`}
          onClick={() => {
            choseRef.current = true;
            onAccept();
          }}
        >
          {L.consentAccept}
        </button>
        <button type="button" className={`${secondary} flex-1`} onClick={onDecline}>
          {L.consentDecline}
        </button>
      </div>
    </Modal>
  );
}

/** Salvar a rota: apelido e, se ela já foi salva, atualizar a mesma ou criar uma nova. */
export function SaveRouteDialog({
  t,
  existing,
  defaultNickname,
  busy,
  onSave,
  onCancel,
}: {
  t: Messages;
  /** A rota já salva que está aberta, se houver. */
  existing: { id: string; nickname: string } | null;
  defaultNickname: string;
  busy: boolean;
  onSave: (mode: "same" | "new", nickname: string) => void;
  onCancel: () => void;
}) {
  const L = t.library;
  const [nickname, setNickname] = useState(() => (existing !== null ? existing.nickname : defaultNickname));
  const [mode, setMode] = useState<"same" | "new">(existing ? "same" : "new");
  const [touched, setTouched] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const nicknameId = useId();

  const selectMode = (next: "same" | "new") => {
    setMode(next);
    if (!touched && existing !== null) {
      setNickname(next === "new" ? defaultNickname : existing.nickname);
    }
  };

  return (
    <Modal title={L.saveTitle} onClose={onCancel}>
      <form
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (!busy) onSave(mode, nickname);
        }}
      >
        {existing && (
          <div role="radiogroup" aria-label={L.saveTitle} className="flex flex-col gap-2">
            {(["same", "new"] as const).map((value) => (
              <label
                key={value}
                className={`flex cursor-pointer items-center gap-2.5 rounded-[var(--radius)] border px-3 py-2.5 text-sm ${
                  mode === value ? "border-accent bg-accent/5" : "border-line hover:bg-hover"
                }`}
              >
                <input type="radio" name="modo-salvar" checked={mode === value} onChange={() => selectMode(value)} className="accent-[var(--accent)]" />
                {value === "same" ? L.saveSame : L.saveNew}
              </label>
            ))}
          </div>
        )}
        <div className="flex flex-col gap-1">
          <label htmlFor={nicknameId} className="text-xs font-medium text-ink-2">
            {L.nickname}
          </label>
          <div className="flex items-center gap-2">
            <input
              ref={inputRef}
              id={nicknameId}
              autoFocus
              value={nickname}
              maxLength={80}
              placeholder={L.renamePlaceholder}
              onChange={(e) => {
                setTouched(true);
                setNickname(e.target.value);
              }}
              className="h-10 min-w-0 flex-1 rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm outline-none focus:border-accent"
            />
            <button
              type="button"
              disabled={nickname === "" || busy}
              onClick={() => {
                setTouched(true);
                setNickname("");
                inputRef.current?.focus();
              }}
              title={L.clearNickname}
              aria-label={L.clearNickname}
              className="grid size-10 shrink-0 place-items-center rounded-[var(--radius)] border border-line bg-surface-2 text-muted hover:border-line-strong hover:bg-hover hover:text-ink disabled:pointer-events-none disabled:opacity-40"
            >
              <BroomIcon />
            </button>
          </div>
          <p className="text-2xs text-muted">{L.nicknameHint}</p>
        </div>
        <div className="flex flex-row-reverse gap-2">
          <button type="submit" disabled={busy} className={`${primary} flex-1`}>
            {busy ? L.savingMap : L.saveConfirm}
          </button>
          <button type="button" onClick={onCancel} className={`${secondary} flex-1`}>
            {L.cancel}
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** Ao fechar ou trocar de rota com alterações não salvas: salvar (na mesma ou numa nova), descartar ou cancelar. */
export function UnsavedDialog({
  t,
  existingName,
  onSaveSame,
  onSaveNew,
  onDiscard,
  onCancel,
}: {
  t: Messages;
  /** Nome da rota salva que foi alterada; null = rota nova, nunca salva. */
  existingName: string | null;
  onSaveSame: () => void;
  onSaveNew: () => void;
  onDiscard: () => void;
  onCancel: () => void;
}) {
  const L = t.library;
  return (
    <Modal title={L.unsavedTitle} onClose={onCancel}>
      <p className="text-sm text-ink-2">{existingName === null ? L.unsavedNew : L.unsavedChanged(existingName)}</p>
      <div className="flex flex-col gap-2">
        {existingName !== null && (
          <button type="button" autoFocus className={primary} onClick={onSaveSame}>
            {L.saveSame}
          </button>
        )}
        <button type="button" autoFocus={existingName === null} className={existingName === null ? primary : secondary} onClick={onSaveNew}>
          {existingName === null ? L.saveConfirm : L.saveNew}
        </button>
        <div className="flex gap-2">
          <button type="button" className={`${secondary} flex-1`} onClick={onDiscard}>
            {L.discard}
          </button>
          <button type="button" className={`${secondary} flex-1`} onClick={onCancel}>
            {L.cancel}
          </button>
        </div>
      </div>
    </Modal>
  );
}
