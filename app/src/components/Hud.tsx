import { Fragment, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useCompact } from "../lib/use-compact";
import { freeRect, freeStyle, placeBlock } from "../lib/block-layout";
import { BLOCK_IDS, EDGE_MARGIN, type BlockId, type BlockLayout } from "../lib/settings";
import { useBlockDrag } from "../lib/use-block-drag";
import type { BlockFrame } from "./Block";

interface Props {
  layout: BlockLayout;
  onLayoutChange: (next: BlockLayout) => void;
  /** Como desenhar cada bloco, já com o quadro (posição e arrasto) que o HUD manda. */
  blocks: Record<BlockId, (frame: BlockFrame) => ReactNode>;
  dragTitle: string;
  /** Nome da gaveta (celular). */
  sheetLabel: string;
  /** Gaveta recolhida (celular com a viagem em andamento: o mapa fica à vista). */
  sheetCollapsed: boolean;
  /** Texto da alça com a gaveta aberta. */
  sheetCloseLabel: string;
  /** Com o carro em movimento, a gaveta aberta recolhe sozinha depois de alguns segundos sem toque. */
  sheetAutoCollapse: boolean;
  /** Bloco que começa aberto na gaveta do celular (o Resumo; o Início enquanto não há rota). */
  sheetFirstOpen: BlockId;
  /** Viagem em andamento: limita a altura da gaveta para não encostar no cartão compacto da viagem. */
  tripActive?: boolean;
  /** Avisa a tela quando a gaveta do celular abre ou recolhe. */
  onSheetOpenChange?: (open: boolean) => void;
}

/** Largura de cada bloco (rem): a base é 14 px, então 27.14 rem são os 380 px do desenho. */
const WIDTH: Record<BlockId, string> = {
  rotas: "w-[27.14rem]",
  inicio: "w-[27.14rem]",
  paradas: "w-[27.14rem]",
  acoes: "w-[27.14rem]",
  resumo: "w-[24.29rem]",
};

/**
 * Os quatro blocos sobre o mapa, nas colunas da esquerda e da direita ou
 * soltos, conforme a pessoa arrastou. Ocupa a área do mapa e deixa o clique
 * passar entre os blocos.
 */
/** Ordem dos blocos na gaveta do celular. */
const SHEET_ORDER: BlockId[] = ["resumo", "inicio", "paradas", "acoes"];

/** Sem toque por tanto tempo (ms), com o carro andando, a gaveta aberta recolhe. */
const SHEET_IDLE_MS = 6000;

/** Seta da alça: para cima quando a gaveta está fechada, para baixo quando está aberta. */
function Chevron({ up }: { up: boolean }) {
  return (
    <svg aria-hidden="true" viewBox="0 0 24 24" className={`size-6 ${up ? "" : "rotate-180"}`} fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round">
      <path d="M6 15l6-6 6 6" />
    </svg>
  );
}

/**
 * Celular: os blocos ficam numa gaveta embaixo, um sobre o outro, sem arrastar. Com a viagem
 * em andamento ela começa recolhida, e a alça é uma faixa larga e contrastada, legível de
 * longe. Com o carro em movimento, recolhe sozinha depois de alguns segundos sem mexer nela.
 */
function Sheet({
  blocks,
  label,
  closeLabel,
  collapsed,
  autoCollapse,
  firstOpen,
  tripActive = false,
  onOpenChange,
}: {
  blocks: Props["blocks"];
  /** Bloco que começa aberto no acordeão. */
  firstOpen: BlockId;
  label: string;
  closeLabel: string;
  collapsed: boolean;
  autoCollapse: boolean;
  tripActive?: boolean;
  onOpenChange?: (open: boolean) => void;
}) {
  const [open, setOpen] = useState(!collapsed);
  // Acordeão: abrir uma seção fecha as outras; tocar na aberta fecha tudo.
  const [openBlock, setOpenBlock] = useState<string | null>(firstOpen);
  const root = useRef<HTMLDivElement>(null);
  const idle = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // Ao começar a viagem a gaveta recolhe; ao terminar, abre de novo.
  useEffect(() => setOpen(!collapsed), [collapsed]);
  useEffect(() => {
    onOpenChange?.(open);
  }, [open, onOpenChange]);
  useEffect(() => () => onOpenChange?.(false), [onOpenChange]);

  /** Qualquer toque, rolagem ou tecla na gaveta recomeça a contagem. */
  const touch = useCallback(() => {
    clearTimeout(idle.current);
    if (!open || !autoCollapse) return;
    idle.current = setTimeout(() => {
      // Digitando (teclado aberto): não recolhe no meio da frase.
      const active = document.activeElement;
      if (active && root.current?.contains(active) && active.matches("input, textarea, select")) {
        touch();
        return;
      }
      setOpen(false);
    }, SHEET_IDLE_MS);
  }, [open, autoCollapse]);
  useEffect(() => {
    touch();
    return () => clearTimeout(idle.current);
  }, [touch]);

  return (
    <div
      ref={root}
      onPointerDownCapture={touch}
      onPointerMoveCapture={touch}
      onKeyDownCapture={touch}
      onScrollCapture={touch}
      onFocusCapture={touch}
      className={`pointer-events-auto absolute inset-x-0 bottom-0 z-10 flex flex-col rounded-t-[var(--radius-lg)] border-t-2 border-accent bg-surface shadow-sheet ${
        tripActive ? "max-h-[min(56%,calc(100%-13.75rem))]" : "max-h-[62%]"
      }`}
    >
      <button
        type="button"
        aria-expanded={open}
        aria-label={open ? closeLabel : label}
        onClick={() => setOpen((o) => !o)}
        className="flex h-12 shrink-0 items-center justify-center gap-2 text-base font-semibold text-ink active:bg-hover"
      >
        <span className="text-accent">
          <Chevron up={!open} />
        </span>
        {open ? closeLabel : label}
      </button>
      {open && (
        <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto overscroll-contain bg-page/95 px-2 pb-3 pt-2">
          {SHEET_ORDER.map((id) => (
            <Fragment key={id}>
              {blocks[id]({
                className: "w-full shrink-0",
                accordion: { openId: openBlock, onToggle: (toggled) => setOpenBlock((cur) => (cur === toggled ? null : toggled)) },
              })}
            </Fragment>
          ))}
        </div>
      )}
    </div>
  );
}

export function Hud({
  layout,
  onLayoutChange,
  blocks,
  dragTitle,
  sheetLabel,
  sheetCollapsed,
  sheetCloseLabel,
  sheetAutoCollapse,
  sheetFirstOpen,
  tripActive = false,
  onSheetOpenChange,
}: Props) {
  const compact = useCompact();
  const area = useRef<HTMLDivElement>(null);
  const blockDrag = useBlockDrag(area, layout, (id, target) => onLayoutChange(placeBlock(layout, id, target)));
  const drag = blockDrag.drag;

  const frame = (id: BlockId, extra: Partial<BlockFrame> = {}): BlockFrame => ({
    headerDrag: blockDrag.headerDrag(id),
    blockRef: blockDrag.register(id),
    dragTitle,
    ...extra,
    className: `${WIDTH[id]} ${extra.className ?? ""}`,
  });

  const column = (side: "left" | "right") => {
    const ids = layout[side].filter((id) => id !== drag?.id);
    const items: ReactNode[] = ids.map((id) => <Fragment key={id}>{blocks[id](frame(id))}</Fragment>);
    if (drag?.target.kind === "dock" && drag.target.side === side) {
      items.splice(
        Math.min(drag.target.index, items.length),
        0,
        <div
          key="lugar"
          aria-hidden="true"
          className={`${WIDTH[drag.id]} shrink-0 rounded-[var(--radius-lg)] border-2 border-dashed border-accent/60 bg-accent/5`}
          style={{ height: Math.min(drag.rect.height, 160) }}
        />,
      );
    }
    if (items.length === 0) return null;
    return (
      <div
        key={side}
        className="pointer-events-none absolute inset-y-4 z-10 flex flex-col gap-3 overflow-y-auto overscroll-contain [scrollbar-width:none]"
        style={{ [side]: EDGE_MARGIN }}
      >
        {items}
      </div>
    );
  };

  const freeBlocks = BLOCK_IDS.filter((id) => layout.free[id] && id !== drag?.id).map((id) => (
    <Fragment key={id}>{blocks[id](frame(id, { className: "absolute z-10", style: freeStyle(layout.free[id]!) }))}</Fragment>
  ));

  /** O bloco sendo arrastado: segue o ponteiro, ou já gruda na margem quando o ímã pega. */
  const dragged = (() => {
    if (!drag || !area.current) return null;
    const viewport = { width: area.current.clientWidth, height: area.current.clientHeight };
    const rect = drag.target.kind === "free" ? freeRect(drag.target.position, drag.rect, viewport) : drag.rect;
    return blocks[drag.id](
      frame(drag.id, {
        className: "absolute z-30 ring-2 ring-accent/40 shadow-[0_16px_40px_rgb(0_0_0/0.25)] transition-[left,top] duration-75",
        style: { left: rect.left, top: rect.top },
      }),
    );
  })();

  if (compact) {
    return (
      <Sheet
        blocks={blocks}
        label={sheetLabel}
        closeLabel={sheetCloseLabel}
        collapsed={sheetCollapsed}
        autoCollapse={sheetAutoCollapse}
        firstOpen={sheetFirstOpen}
        tripActive={tripActive}
        onOpenChange={onSheetOpenChange}
      />
    );
  }

  return (
    <div ref={area} className="pointer-events-none absolute inset-0 z-10">
      {column("left")}
      {column("right")}
      {freeBlocks}
      {dragged}
    </div>
  );
}
