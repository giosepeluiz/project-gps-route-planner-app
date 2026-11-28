import { useState, type CSSProperties, type MouseEvent, type PointerEvent, type ReactNode } from "react";

function Chevron({ open }: { open: boolean }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 20 20"
      className={`size-4 shrink-0 transition-transform duration-200 ${open ? "rotate-180" : ""}`}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="m5 12 5-5 5 5" />
    </svg>
  );
}

function MoveGrip() {
  return (
    <svg aria-hidden="true" viewBox="0 0 20 20" className="size-3.5 shrink-0" fill="currentColor">
      {[6, 10, 14].flatMap((y) => [7.5, 12.5].map((x) => <circle key={`${x}-${y}`} cx={x} cy={y} r="1.3" />))}
    </svg>
  );
}

/** Eventos do título quando o bloco pode ser arrastado por ele. */
export interface HeaderDrag {
  onPointerDown: (event: PointerEvent<HTMLElement>) => void;
  /** Cancela o clique (abrir ou fechar) que vem no fim de um arrasto. */
  onClickCapture: (event: MouseEvent<HTMLElement>) => void;
}

/** O que o HUD controla de cada bloco: arrasto, posição e largura. */
export interface BlockFrame {
  headerDrag?: HeaderDrag;
  /** Elemento do bloco, para medir a posição durante o arrasto. */
  blockRef?: (element: HTMLElement | null) => void;
  className?: string;
  style?: CSSProperties;
  dragTitle?: string;
  /** Gaveta do celular: só um bloco aberto por vez (abrir um fecha os outros). */
  accordion?: { openId: string | null; onToggle: (id: string) => void };
}

interface Props {
  /** Identifica o bloco: o aberto ou fechado sobrevive a mudar de lugar na tela. */
  id: string;
  title: string;
  /** Resumo curto mostrado quando o bloco está recolhido. */
  summary?: string;
  defaultOpen?: boolean;
  /** Ocupa o espaço que sobra na coluna; o conteúdo pode ter a própria rolagem (ex.: lista de paradas). */
  fill?: boolean;
  frame?: BlockFrame;
  children: ReactNode;
}

/** Quais blocos estão abertos. Fica fora do componente porque o bloco é remontado quando muda de coluna. */
const openState = new Map<string, boolean>();

/**
 * Bloco recolhível, no formato dos blocos do site: título, resumo quando
 * recolhido e seta. Só o acabamento muda: translúcido sobre o mapa.
 * Arrasta-se pelo título (o HUD decide onde ele cai).
 */
export function Block({ id, title, summary, defaultOpen = true, fill = false, frame, children }: Props) {
  const [localOpen, setOpenState] = useState(() => openState.get(id) ?? defaultOpen);
  const accordion = frame?.accordion;
  const open = accordion ? accordion.openId === id : localOpen;
  const setOpen = (next: boolean) => {
    if (accordion) {
      accordion.onToggle(id);
      return;
    }
    openState.set(id, next);
    setOpenState(next);
  };
  const draggable = frame?.headerDrag !== undefined;

  return (
    <section
      id={`bloco-${id}`}
      ref={frame?.blockRef}
      style={frame?.style}
      className={`glass pointer-events-auto flex max-h-full flex-col overflow-hidden rounded-[var(--radius-lg)] border border-line shadow-panel ${
        fill && open ? "min-h-[14rem] min-w-0 shrink" : "shrink-0"
      } ${frame?.className ?? ""}`}
    >
      <h2 className="shrink-0">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          {...frame?.headerDrag}
          title={draggable ? frame?.dragTitle : undefined}
          className={`group flex w-full items-center gap-2 px-4 py-3 text-left ${draggable ? "cursor-grab touch-none active:cursor-grabbing" : ""}`}
        >
          {draggable && (
            <span className="-ml-1.5 text-faint group-hover:text-muted">
              <MoveGrip />
            </span>
          )}
          <span className="shrink-0 text-sm font-medium">{title}</span>
          {!open && summary && <span className="min-w-0 flex-1 truncate text-xs text-muted">{summary}</span>}
          <span className="ml-auto text-muted">
            <Chevron open={open} />
          </span>
        </button>
      </h2>
      {open && <div className={`px-4 pb-4 ${fill ? "flex min-h-0 flex-col" : "min-h-0 overflow-y-auto"}`}>{children}</div>}
    </section>
  );
}
