import { Fragment, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Messages } from "../i18n";
import {
  libraryListGrouped,
  libraryMap,
  libraryOpenDir,
  libraryOptimize,
  librarySetEnabled,
  librarySetMeta,
  type GroupBy,
  type GroupKey,
  type LibraryInfo,
  type ListQuery,
  type ManagerWindowState,
  type RouteGroup,
  type RouteSummary,
  type SortBy,
  type ViewMode,
} from "../lib/engine";
import { formatBytes, relativeDate, routeTitle } from "../lib/library";
import { formatDuration, formatKm } from "../lib/format";
import { ConfirmDialog } from "./ConfirmDialog";
import {
  BroomIcon,
  ChevronSmallIcon,
  ClockIcon,
  CloseIcon,
  EditIcon,
  FolderIcon,
  ListIcon,
  LockIcon,
  MaximizeIcon,
  PinIcon,
  PlayIcon,
  ReportIcon,
  RestoreIcon,
  RouteIcon,
  SearchIcon,
  SortIcon,
  StarIcon,
  TrashIcon,
  ViewDetailsIcon,
  ViewIconsIcon,
  ViewThumbnailsIcon,
  WindowRestoreIcon,
} from "./icons";

interface Props {
  t: Messages;
  locale: string;
  info: LibraryInfo | null;
  windowState: ManagerWindowState;
  onWindowStateChange: (next: ManagerWindowState) => void;
  onClose: () => void;
  /** Abre a rota salva no planejador (e, com `follow`, já começa a viagem). */
  onOpenRoute: (id: string, follow: boolean) => void;
  /** Gera o relatório da rota, do banco local. */
  onReport: (id: string) => void;
  /** Mudou o que está salvo (excluiu, restaurou, apelido…): a tela atualiza o bloco das últimas rotas. */
  onChanged: () => void;
  say: (message: string) => void;
}

type Tab = "active" | "trash";
type Chip = "favorites" | "roundTrip" | "oneWay" | "manyStops";
type Corner = "nw" | "ne" | "sw" | "se";

interface WindowRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

const MIN_WIDTH = 560;
const MIN_HEIGHT = 380;
const SORTS: SortBy[] = ["updated", "created", "name", "stops", "duration", "distance"];
const GROUPS: GroupBy[] = ["date", "duration", "distance", "region", "stops", "routeType", "none"];

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function initialRect(stageW: number, stageH: number, state: ManagerWindowState): WindowRect {
  const minW = Math.min(MIN_WIDTH, Math.max(320, stageW - 16));
  const minH = Math.min(MIN_HEIGHT, Math.max(280, stageH - 16));
  const defW = Math.min(1140, Math.round(stageW * 0.92));
  const defH = Math.min(680, Math.round(stageH * 0.88));
  const width = clamp(state.width ?? defW, minW, stageW);
  const height = clamp(state.height ?? defH, minH, stageH);
  const x =
    state.pinned && state.x !== null
      ? clamp(state.x, 0, Math.max(0, stageW - width))
      : Math.max(0, Math.round((stageW - width) / 2));
  const y =
    state.pinned && state.y !== null
      ? clamp(state.y, 0, Math.max(0, stageH - height))
      : Math.max(0, Math.round((stageH - height) / 2));
  return { x, y, width, height };
}

/** Miniatura do mapa salvo, decodificada só quando o cartão aparece na tela. */
function Thumb({ id, hasMap, alt, cache }: { id: string; hasMap: boolean; alt: string; cache: React.MutableRefObject<Map<string, string | null>> }) {
  const ref = useRef<HTMLDivElement>(null);
  const [src, setSrc] = useState<string | null>(cache.current.get(id) ?? null);

  useEffect(() => {
    if (!hasMap || src !== null || cache.current.has(id)) return;
    const el = ref.current;
    if (!el) return;
    let cancelled = false;
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      observer.disconnect();
      void libraryMap(id)
        .then((b64) => {
          const url = b64 ? `data:image/jpeg;base64,${b64}` : null;
          cache.current.set(id, url);
          if (!cancelled) setSrc(url);
        })
        .catch(() => cache.current.set(id, null));
    });
    observer.observe(el);
    return () => {
      cancelled = true;
      observer.disconnect();
    };
  }, [cache, hasMap, id, src]);

  return (
    <div ref={ref} className="grid aspect-[16/9] w-full place-items-center overflow-hidden bg-sunken text-faint">
      {src ? <img src={src} alt={alt} className="size-full object-cover" draggable={false} /> : <RouteIcon />}
    </div>
  );
}

const iconButton =
  "grid size-8 place-items-center rounded-[var(--radius)] text-muted hover:bg-hover hover:text-ink disabled:opacity-40";
const compactIconButton =
  "grid size-7 place-items-center rounded-[var(--radius)] text-muted hover:bg-hover hover:text-ink disabled:opacity-40";

function formatMonthYear(year: number, month: number, locale: string): string {
  const text = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric", timeZone: "UTC" }).format(
    new Date(Date.UTC(year, month - 1, 15)),
  );
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/**
 * Gestor de rotas: todas as rotas salvas, com busca, filtros, agrupamento, modos de visualização
 * (miniatura, ícone, lista e detalhes) e ações de cada rota (seguir, abrir, relatório, apelido,
 * favorita, excluir). Lê só do banco local: nada aqui chama serviço externo.
 */
export function RouteManager({ t, locale, info, windowState, onWindowStateChange, onClose, onOpenRoute, onReport, onChanged, say }: Props) {
  const L = t.library;
  const stageRef = useRef<HTMLDivElement>(null);
  const thumbs = useRef(new Map<string, string | null>());
  const [tab, setTab] = useState<Tab>("active");
  const [text, setText] = useState("");
  const [chips, setChips] = useState<Set<Chip>>(new Set());
  const [sort, setSort] = useState<SortBy>("updated");
  const [descending, setDescending] = useState(true);
  const [groupBy, setGroupBy] = useState<GroupBy>(windowState.groupBy ?? "date");
  const [viewMode, setViewMode] = useState<ViewMode>(windowState.viewMode ?? "thumbnails");
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [groups, setGroups] = useState<RouteGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const [stats, setStats] = useState(info?.stats ?? null);
  const [renaming, setRenaming] = useState<RouteSummary | null>(null);
  const [nickname, setNickname] = useState("");
  const [optimizing, setOptimizing] = useState(false);

  const [pinned, setPinned] = useState(windowState.pinned);
  const [maximized, setMaximized] = useState(windowState.maximized);
  const [rect, setRect] = useState<WindowRect>(() => initialRect(window.innerWidth, Math.max(400, window.innerHeight - 40), windowState));
  const rectRef = useRef(rect);
  rectRef.current = rect;
  const pinnedRef = useRef(pinned);
  pinnedRef.current = pinned;
  const maxRef = useRef(maximized);
  maxRef.current = maximized;
  const groupRef = useRef(groupBy);
  groupRef.current = groupBy;
  const viewRef = useRef(viewMode);
  viewRef.current = viewMode;
  const now = Date.now();

  const syncState = useCallback(
    (nextRect: WindowRect, nextPinned: boolean, nextMax: boolean, nextGroup: GroupBy, nextView: ViewMode) => {
      onWindowStateChange({
        pinned: nextPinned,
        maximized: nextMax,
        x: Math.round(nextRect.x),
        y: Math.round(nextRect.y),
        width: Math.round(nextRect.width),
        height: Math.round(nextRect.height),
        groupBy: nextGroup,
        viewMode: nextView,
      });
    },
    [onWindowStateChange],
  );

  // Ajusta ao tamanho real da área útil ao montar e quando a janela principal muda de tamanho.
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;
    const fit = () => {
      const sw = el.clientWidth;
      const sh = el.clientHeight;
      if (sw <= 0 || sh <= 0) return;
      setRect((cur) => {
        const minW = Math.min(MIN_WIDTH, Math.max(320, sw - 16));
        const minH = Math.min(MIN_HEIGHT, Math.max(280, sh - 16));
        const width = clamp(cur.width, minW, sw);
        const height = clamp(cur.height, minH, sh);
        const x = clamp(cur.x, 0, Math.max(0, sw - width));
        const y = clamp(cur.y, 0, Math.max(0, sh - height));
        return x === cur.x && y === cur.y && width === cur.width && height === cur.height ? cur : { x, y, width, height };
      });
    };
    setRect(initialRect(el.clientWidth || window.innerWidth, el.clientHeight || window.innerHeight, windowState));
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
    // Só usa `windowState` inicial ao abrir o gestor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Esc fecha o subdiálogo aberto ou o próprio gestor.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      if (renaming) setRenaming(null);
      else if (optimizing) setOptimizing(false);
      else onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, optimizing, renaming]);

  const toggleMaximize = () => {
    const next = !maximized;
    setMaximized(next);
    syncState(rectRef.current, pinnedRef.current, next, groupRef.current, viewRef.current);
  };

  const togglePin = () => {
    const next = !pinned;
    setPinned(next);
    syncState(rectRef.current, next, maxRef.current, groupRef.current, viewRef.current);
  };

  const changeGroupBy = (next: GroupBy) => {
    setGroupBy(next);
    groupRef.current = next;
    setCollapsed(new Set());
    syncState(rectRef.current, pinnedRef.current, maxRef.current, next, viewRef.current);
  };

  const changeViewMode = (next: ViewMode) => {
    setViewMode(next);
    viewRef.current = next;
    syncState(rectRef.current, pinnedRef.current, maxRef.current, groupRef.current, next);
  };

  const toggleGroup = (id: string) =>
    setCollapsed((cur) => {
      const next = new Set(cur);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  /** Arrasta a janela pela barra de título quando não está maximizada. */
  const startMove = (e: React.PointerEvent<HTMLElement>) => {
    if (maximized || e.button !== 0) return;
    if ((e.target as HTMLElement).closest("button, [role='tablist'], input, select, a")) return;
    const stage = stageRef.current;
    if (!stage) return;
    e.preventDefault();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const startY = e.clientY;
    const base = rectRef.current;
    const sw = stage.clientWidth;
    const sh = stage.clientHeight;

    const onMove = (ev: PointerEvent) => {
      const next: WindowRect = {
        ...base,
        x: clamp(base.x + (ev.clientX - startX), 0, Math.max(0, sw - base.width)),
        y: clamp(base.y + (ev.clientY - startY), 0, Math.max(0, sh - base.height)),
      };
      rectRef.current = next;
      setRect(next);
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      target.removeEventListener("pointercancel", onUp);
      syncState(rectRef.current, pinnedRef.current, maxRef.current, groupRef.current, viewRef.current);
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
    target.addEventListener("pointercancel", onUp);
  };

  /** Redimensiona pelos 4 cantos (nw, ne, sw, se), mantendo o canto oposto fixo. */
  const startResize = (corner: Corner) => (e: React.PointerEvent<HTMLDivElement>) => {
    if (maximized || e.button !== 0) return;
    const stage = stageRef.current;
    if (!stage) return;
    e.preventDefault();
    e.stopPropagation();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const startY = e.clientY;
    const base = rectRef.current;
    const sw = stage.clientWidth;
    const sh = stage.clientHeight;
    const minW = Math.min(MIN_WIDTH, Math.max(320, sw - 16));
    const minH = Math.min(MIN_HEIGHT, Math.max(280, sh - 16));
    const right = base.x + base.width;
    const bottom = base.y + base.height;

    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      const dy = ev.clientY - startY;
      let { x, y, width, height } = base;
      if (corner === "ne" || corner === "se") {
        width = clamp(base.width + dx, minW, sw - base.x);
      } else {
        width = clamp(base.width - dx, minW, right);
        x = right - width;
      }
      if (corner === "sw" || corner === "se") {
        height = clamp(base.height + dy, minH, sh - base.y);
      } else {
        height = clamp(base.height - dy, minH, bottom);
        y = bottom - height;
      }
      const next = { x, y, width, height };
      rectRef.current = next;
      setRect(next);
    };
    const onUp = () => {
      target.removeEventListener("pointermove", onMove);
      target.removeEventListener("pointerup", onUp);
      target.removeEventListener("pointercancel", onUp);
      syncState(rectRef.current, pinnedRef.current, maxRef.current, groupRef.current, viewRef.current);
    };
    target.addEventListener("pointermove", onMove);
    target.addEventListener("pointerup", onUp);
    target.addEventListener("pointercancel", onUp);
  };

  const query = useMemo<ListQuery>(
    () => ({
      text,
      trash: tab === "trash",
      onlyFavorites: chips.has("favorites"),
      roundTrip: chips.has("roundTrip") ? true : chips.has("oneWay") ? false : null,
      minStops: chips.has("manyStops") ? 5 : null,
      sort,
      descending,
    }),
    [text, tab, chips, sort, descending],
  );

  const reload = useCallback(async (q: ListQuery, g: GroupBy) => {
    try {
      setGroups(
        await libraryListGrouped({
          query: q,
          groupBy: g,
          nowMs: Date.now(),
          tzOffsetMinutes: -new Date().getTimezoneOffset(),
        }),
      );
    } catch {
      setGroups([]);
    } finally {
      setLoading(false);
    }
    // As contagens (rotas, lixeira, espaço) mudam com cada ação.
    void import("../lib/engine").then(({ libraryInfo }) => libraryInfo().then((i) => setStats(i.stats)).catch(() => null));
  }, []);

  // A busca espera a pessoa parar de digitar; o resto recarrega na hora.
  useEffect(() => {
    const id = setTimeout(() => void reload(query, groupBy), text === "" ? 0 : 180);
    return () => clearTimeout(id);
  }, [query, groupBy, reload, text]);

  const toggleChip = (chip: Chip) =>
    setChips((cur) => {
      const next = new Set(cur);
      if (next.has(chip)) next.delete(chip);
      else {
        next.add(chip);
        // Ida e volta e só ida se excluem.
        if (chip === "roundTrip") next.delete("oneWay");
        if (chip === "oneWay") next.delete("roundTrip");
      }
      return next;
    });

  const changed = () => {
    onChanged();
    void reload(query, groupBy);
  };

  const remove = async (row: RouteSummary) => {
    if (await librarySetEnabled(row.id, false).catch(() => false)) {
      say(L.deleted);
      changed();
    }
  };
  const restore = async (row: RouteSummary) => {
    if (await librarySetEnabled(row.id, true).catch(() => false)) {
      say(L.restored);
      changed();
    }
  };
  const toggleFavorite = async (row: RouteSummary) => {
    await librarySetMeta(row.id, row.nickname, !row.favorite).catch(() => null);
    changed();
  };
  const saveNickname = async () => {
    if (!renaming) return;
    await librarySetMeta(renaming.id, nickname.trim(), renaming.favorite).catch(() => null);
    setRenaming(null);
    changed();
  };
  const optimize = async () => {
    setOptimizing(false);
    try {
      const result = await libraryOptimize();
      say(L.optimizeDone(formatBytes(result.bytesFreed)));
    } catch {
      say(L.saveFail);
    }
    changed();
  };

  const stopsText = t.common.stops;
  const trashCount = stats?.trash ?? 0;
  const totalShown = useMemo(() => groups.reduce((acc, g) => acc + g.items.length, 0), [groups]);

  const groupHeading = (key: GroupKey): string => {
    switch (key.kind) {
      case "all":
        return "";
      case "dateBucket":
        return L.dateGroups[key.bucket];
      case "dateMonth":
        return formatMonthYear(key.year, key.month, locale);
      case "durationBucket":
        return L.durationGroups[key.bucket];
      case "distanceBucket":
        return L.distanceGroups[key.bucket];
      case "region":
        return key.name ?? L.noRegion;
      case "stopsBucket":
        return L.stopsGroups[key.bucket];
      case "routeType":
        return key.roundTrip ? L.roundTrip : L.oneWay;
    }
  };

  const onRowDoubleClick = (e: React.MouseEvent<HTMLElement>, id: string) => {
    if (tab !== "active") return;
    if ((e.target as HTMLElement).closest("button, a, input")) return;
    onOpenRoute(id, false);
  };

  const sortByColumn = (col: SortBy) => {
    if (sort === col) setDescending((d) => !d);
    else {
      setSort(col);
      setDescending(col !== "name");
    }
  };

  const renderActions = (row: RouteSummary, compact = false) => {
    const btn = compact ? compactIconButton : iconButton;
    if (tab !== "active") {
      return (
        <button
          type="button"
          className="inline-flex h-7 items-center gap-1.5 rounded-[var(--radius)] px-2 text-xs text-muted hover:bg-hover hover:text-ink"
          onClick={() => void restore(row)}
        >
          <RestoreIcon />
          {L.restore}
        </button>
      );
    }
    return (
      <>
        <button type="button" className={`${btn} text-accent hover:text-accent`} title={L.follow} aria-label={L.follow} onClick={() => onOpenRoute(row.id, true)}>
          <PlayIcon />
        </button>
        <button type="button" className={btn} title={L.open} aria-label={L.open} onClick={() => onOpenRoute(row.id, false)}>
          <RouteIcon />
        </button>
        <button type="button" className={btn} title={L.report} aria-label={L.report} onClick={() => onReport(row.id)}>
          <ReportIcon />
        </button>
        <button
          type="button"
          className={btn}
          title={L.rename}
          aria-label={L.rename}
          onClick={() => {
            setNickname(row.nickname);
            setRenaming(row);
          }}
        >
          <EditIcon />
        </button>
        <button type="button" className={`${btn} ${compact ? "" : "ml-auto"} hover:text-red-700`} title={L.delete} aria-label={L.delete} onClick={() => void remove(row)}>
          <TrashIcon />
        </button>
      </>
    );
  };

  const chipButton = (chip: Chip, label: string, icon?: ReactNode) => (
    <button
      key={chip}
      type="button"
      aria-pressed={chips.has(chip)}
      onClick={() => toggleChip(chip)}
      className={`inline-flex h-8 items-center gap-1.5 rounded-full border px-3 text-xs font-medium ${
        chips.has(chip) ? "border-accent bg-accent/10 text-accent" : "border-line text-ink-2 hover:bg-hover"
      }`}
    >
      {icon}
      {label}
    </button>
  );

  const views: { mode: ViewMode; icon: ReactNode }[] = [
    { mode: "thumbnails", icon: <ViewThumbnailsIcon /> },
    { mode: "icons", icon: <ViewIconsIcon /> },
    { mode: "list", icon: <ListIcon /> },
    { mode: "details", icon: <ViewDetailsIcon /> },
  ];

  const renderGroupItems = (items: RouteSummary[]) => {
    if (viewMode === "thumbnails") {
      return (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(17.5rem,1fr))] gap-4">
          {items.map((row) => {
            const title = routeTitle(row, stopsText, L.roundBack);
            const dateMs = sort === "created" ? row.createdAt : row.updatedAt;
            return (
              <li
                key={row.id}
                onDoubleClick={(e) => onRowDoubleClick(e, row.id)}
                className="group flex flex-col overflow-hidden rounded-[var(--radius-lg)] border border-line bg-surface-2 transition-shadow hover:shadow-panel"
              >
                <div className="relative">
                  <Thumb id={row.id} hasMap={row.hasMap} alt={title.line} cache={thumbs} />
                  {tab === "active" && (
                    <button
                      type="button"
                      onClick={() => void toggleFavorite(row)}
                      aria-pressed={row.favorite}
                      title={row.favorite ? L.unfavorite : L.favorite}
                      aria-label={row.favorite ? L.unfavorite : L.favorite}
                      className={`absolute right-2 top-2 grid size-8 place-items-center rounded-full bg-surface/90 shadow-sm ${
                        row.favorite ? "text-amber-500" : "text-muted hover:text-ink"
                      }`}
                    >
                      <StarIcon filled={row.favorite} />
                    </button>
                  )}
                </div>
                <div className="flex min-w-0 flex-1 flex-col gap-1.5 p-3">
                  {title.nickname !== "" && <p className="truncate text-sm font-semibold">{title.nickname}</p>}
                  <p className={`truncate ${title.nickname !== "" ? "text-xs text-muted" : "text-sm font-semibold"}`} title={title.line}>
                    {title.line}
                  </p>
                  <p className="tabular flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-ink-2">
                    <span className="inline-flex items-center gap-1">
                      <ClockIcon />
                      {formatDuration(row.totalSeconds)}
                    </span>
                    <span>{formatKm(row.totalMeters)}</span>
                    {row.lockedCount > 0 && (
                      <span className="inline-flex items-center gap-1 text-amber-700 dark:text-amber-300" title={L.locked(row.lockedCount)}>
                        <LockIcon locked />
                        {row.lockedCount}
                      </span>
                    )}
                  </p>
                  <p className="flex flex-wrap items-center gap-x-2 text-2xs text-muted">
                    <span>{L.savedAgo(relativeDate(dateMs, now, locale))}</span>
                    {row.region && <span>· {row.region}</span>}
                    {row.hasAi && <span className="rounded border border-accent/40 px-1 text-accent">IA</span>}
                    {!row.hasMap && <span>{L.noMap}</span>}
                  </p>
                  <div className="mt-auto flex items-center gap-0.5 pt-1.5">{renderActions(row)}</div>
                </div>
              </li>
            );
          })}
        </ul>
      );
    }

    if (viewMode === "icons") {
      return (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-2.5">
          {items.map((row) => {
            const title = routeTitle(row, stopsText, L.roundBack);
            const mainLabel = title.nickname !== "" ? title.nickname : title.line;
            return (
              <li
                key={row.id}
                onDoubleClick={(e) => onRowDoubleClick(e, row.id)}
                className="group relative flex flex-col items-center rounded-[var(--radius-lg)] border border-line bg-surface-2 p-3 text-center transition-colors hover:border-line-strong hover:bg-hover/40"
              >
                {row.hasAi && (
                  <span className="absolute left-2 top-2 rounded border border-accent/40 px-1 text-2xs text-accent">IA</span>
                )}
                {tab === "active" && (
                  <button
                    type="button"
                    onClick={() => void toggleFavorite(row)}
                    aria-pressed={row.favorite}
                    title={row.favorite ? L.unfavorite : L.favorite}
                    aria-label={row.favorite ? L.unfavorite : L.favorite}
                    className={`absolute right-1.5 top-1.5 grid size-7 place-items-center rounded-full ${
                      row.favorite ? "text-amber-500" : "text-muted opacity-70 hover:opacity-100 hover:text-ink"
                    }`}
                  >
                    <StarIcon filled={row.favorite} />
                  </button>
                )}
                <div className="mt-1 grid size-11 place-items-center rounded-[var(--radius)] border border-line bg-surface text-accent">
                  <RouteIcon />
                </div>
                <p className="mt-2 w-full truncate text-xs font-semibold" title={mainLabel}>
                  {mainLabel}
                </p>
                {title.nickname !== "" && (
                  <p className="w-full truncate text-2xs text-muted" title={title.line}>
                    {title.line}
                  </p>
                )}
                <p className="tabular mt-1 text-2xs text-ink-2">
                  {formatDuration(row.totalSeconds)} · {formatKm(row.totalMeters)}
                </p>
                <div className="mt-2 flex items-center justify-center gap-0.5 border-t border-line/70 pt-1.5 w-full">
                  {renderActions(row, true)}
                </div>
              </li>
            );
          })}
        </ul>
      );
    }

    // viewMode === "list"
    return (
      <ul className="divide-y divide-line overflow-hidden rounded-[var(--radius)] border border-line bg-surface-2">
        {items.map((row) => {
          const title = routeTitle(row, stopsText, L.roundBack);
          const dateMs = sort === "created" ? row.createdAt : row.updatedAt;
          return (
            <li
              key={row.id}
              onDoubleClick={(e) => onRowDoubleClick(e, row.id)}
              className="flex min-h-11 items-center gap-2.5 px-3 py-1.5 hover:bg-hover/60"
            >
              {tab === "active" ? (
                <button
                  type="button"
                  onClick={() => void toggleFavorite(row)}
                  aria-pressed={row.favorite}
                  title={row.favorite ? L.unfavorite : L.favorite}
                  aria-label={row.favorite ? L.unfavorite : L.favorite}
                  className={`grid size-7 shrink-0 place-items-center rounded-full ${
                    row.favorite ? "text-amber-500" : "text-muted hover:text-ink"
                  }`}
                >
                  <StarIcon filled={row.favorite} />
                </button>
              ) : (
                <span className="grid size-7 shrink-0 place-items-center text-muted">
                  <RouteIcon />
                </span>
              )}
              <div className="min-w-0 flex-1 flex items-baseline gap-2">
                {title.nickname !== "" && <span className="truncate text-sm font-semibold">{title.nickname}</span>}
                <span className={`truncate ${title.nickname !== "" ? "text-xs text-muted" : "text-sm font-medium"}`} title={title.line}>
                  {title.line}
                </span>
                {row.hasAi && <span className="shrink-0 rounded border border-accent/40 px-1 text-2xs text-accent">IA</span>}
                {row.lockedCount > 0 && (
                  <span className="inline-flex shrink-0 items-center gap-0.5 text-2xs text-amber-700 dark:text-amber-300" title={L.locked(row.lockedCount)}>
                    <LockIcon locked />
                    {row.lockedCount}
                  </span>
                )}
              </div>
              <div className="tabular hidden sm:flex shrink-0 items-center gap-3 text-xs text-muted">
                <span>{formatDuration(row.totalSeconds)}</span>
                <span>{formatKm(row.totalMeters)}</span>
                <span className="text-2xs">{relativeDate(dateMs, now, locale)}</span>
              </div>
              <div className="flex shrink-0 items-center gap-0.5">{renderActions(row, true)}</div>
            </li>
          );
        })}
      </ul>
    );
  };

  const sortHeader = (label: string, col: SortBy, alignRight = false) => {
    const active = sort === col;
    return (
      <th
        scope="col"
        aria-sort={active ? (descending ? "descending" : "ascending") : "none"}
        className={`py-2 px-2.5 font-semibold select-none ${alignRight ? "text-right" : "text-left"}`}
      >
        <button
          type="button"
          onClick={() => sortByColumn(col)}
          className={`inline-flex items-center gap-1 hover:text-ink ${active ? "text-accent" : "text-muted"}`}
        >
          {label}
          {active && <span aria-hidden="true">{descending ? "↓" : "↑"}</span>}
        </button>
      </th>
    );
  };

  return (
    <div ref={stageRef} className="pointer-events-auto absolute inset-0 z-40 bg-black/35">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="gestor-titulo"
        style={
          maximized
            ? { left: 0, top: 0, width: "100%", height: "100%" }
            : { left: rect.x, top: rect.y, width: rect.width, height: rect.height }
        }
        className="absolute text-ink"
      >
        {/* Alças de redimensionamento nos 4 cantos */}
        {!maximized && (
          <>
            <div onPointerDown={startResize("nw")} className="absolute -left-1.5 -top-1.5 z-20 size-4 cursor-nwse-resize" />
            <div onPointerDown={startResize("ne")} className="absolute -right-1.5 -top-1.5 z-20 size-4 cursor-nesw-resize" />
            <div onPointerDown={startResize("sw")} className="absolute -bottom-1.5 -left-1.5 z-20 size-4 cursor-nesw-resize" />
            <div onPointerDown={startResize("se")} className="absolute -bottom-1.5 -right-1.5 z-20 size-4 cursor-nwse-resize" />
          </>
        )}

        <div
          className={`flex size-full flex-col overflow-hidden border border-line bg-surface shadow-panel ${
            maximized ? "rounded-none" : "rounded-[var(--radius-lg)]"
          }`}
        >
          {/* Cabeçalho: arrastar, título, abas, fixar, maximizar/restaurar e fechar */}
          <header
            onPointerDown={startMove}
            onDoubleClick={(e) => {
              if (!(e.target as HTMLElement).closest("button, [role='tablist']")) toggleMaximize();
            }}
            className={`flex shrink-0 items-center gap-3 border-b border-line px-5 py-3 ${maximized ? "" : "cursor-move"}`}
          >
            <h2 id="gestor-titulo" className="text-base font-semibold">
              {L.managerTitle}
            </h2>
            <div role="tablist" className="ml-3 flex gap-1 rounded-[var(--radius)] bg-sunken p-0.5 cursor-default">
              {(["active", "trash"] as const).map((value) => (
                <button
                  key={value}
                  type="button"
                  role="tab"
                  aria-selected={tab === value}
                  onClick={() => setTab(value)}
                  className={`flex h-8 items-center gap-1.5 rounded-[6px] px-3 text-xs font-medium ${
                    tab === value ? "bg-surface text-ink shadow-sm" : "text-muted hover:text-ink"
                  }`}
                >
                  {value === "trash" && <TrashIcon />}
                  {value === "active" ? L.tabActive : L.tabTrash}
                  <span className="tabular text-2xs text-faint">{value === "active" ? (stats?.active ?? "") : trashCount}</span>
                </button>
              ))}
            </div>
            <div className="ml-auto flex items-center gap-1 cursor-default">
              <button
                type="button"
                aria-pressed={pinned}
                onClick={togglePin}
                aria-label={pinned ? L.unpinWindow : L.pinWindow}
                title={pinned ? L.unpinWindow : L.pinWindow}
                className={`${iconButton} ${pinned ? "bg-accent/12 text-accent hover:text-accent" : ""}`}
              >
                <PinIcon pinned={pinned} />
              </button>
              <button
                type="button"
                onClick={toggleMaximize}
                aria-label={maximized ? L.restoreWindow : L.maximizeWindow}
                title={maximized ? L.restoreWindow : L.maximizeWindow}
                className={iconButton}
              >
                {maximized ? <WindowRestoreIcon /> : <MaximizeIcon />}
              </button>
              <button
                type="button"
                onClick={onClose}
                aria-label={L.closeManager}
                title={L.closeManager}
                className={iconButton}
              >
                <CloseIcon />
              </button>
            </div>
          </header>

          {/* Busca, filtros, agrupamento, ordem e modo de visualização */}
          <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-line px-5 py-3">
            <label className="relative min-w-[13rem] flex-1">
              <span className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted">
                <SearchIcon />
              </span>
              <input
                type="search"
                value={text}
                placeholder={L.search}
                aria-label={L.search}
                onChange={(e) => setText(e.target.value)}
                className="h-9 w-full rounded-[var(--radius)] border border-line bg-surface-2 pl-9 pr-3 text-sm outline-none focus:border-accent"
              />
            </label>
            {tab === "active" && (
              <>
                {chipButton("favorites", L.favorites, <StarIcon filled={chips.has("favorites")} />)}
                {chipButton("roundTrip", L.roundTrip)}
                {chipButton("oneWay", L.oneWay)}
                {chipButton("manyStops", L.manyStops)}
              </>
            )}
            {chips.size > 0 && (
              <button type="button" onClick={() => setChips(new Set())} className="h-8 px-2 text-xs text-muted underline hover:text-ink">
                {L.clearFilters}
              </button>
            )}
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              <label className="inline-flex h-9 items-center gap-1 rounded-[var(--radius)] border border-line bg-surface-2 pl-2.5 pr-1 text-xs focus-within:border-accent">
                <span className="select-none text-muted">{L.groupLabel}:</span>
                <select
                  value={groupBy}
                  aria-label={L.groupLabel}
                  onChange={(e) => changeGroupBy(e.target.value as GroupBy)}
                  className="h-full cursor-pointer bg-surface-2 pr-1 font-medium text-ink outline-none"
                >
                  {GROUPS.map((g) => (
                    <option key={g} value={g}>
                      {L.groups[g]}
                    </option>
                  ))}
                </select>
              </label>

              <label className="inline-flex h-9 items-center gap-1 rounded-[var(--radius)] border border-line bg-surface-2 pl-2.5 pr-1 text-xs focus-within:border-accent">
                <span className="select-none text-muted">{L.sortLabel}:</span>
                <select
                  value={sort}
                  aria-label={L.sortLabel}
                  onChange={(e) => setSort(e.target.value as SortBy)}
                  className="h-full cursor-pointer bg-surface-2 pr-1 font-medium text-ink outline-none"
                >
                  {SORTS.map((s) => (
                    <option key={s} value={s}>
                      {L.sorts[s]}
                    </option>
                  ))}
                </select>
              </label>

              <button
                type="button"
                aria-pressed={descending}
                title={L.sortDesc}
                aria-label={L.sortDesc}
                onClick={() => setDescending((d) => !d)}
                className={`${iconButton} h-9 w-9 border border-line ${descending ? "text-accent" : ""}`}
              >
                <SortIcon />
              </button>

              <div role="group" aria-label={L.viewLabel} className="flex h-9 items-center gap-0.5 rounded-[var(--radius)] border border-line bg-sunken p-0.5">
                {views.map(({ mode, icon }) => (
                  <button
                    key={mode}
                    type="button"
                    aria-pressed={viewMode === mode}
                    title={L.views[mode]}
                    aria-label={L.views[mode]}
                    onClick={() => changeViewMode(mode)}
                    className={`grid size-7 place-items-center rounded-[6px] ${
                      viewMode === mode ? "bg-surface text-ink shadow-sm" : "text-muted hover:text-ink"
                    }`}
                  >
                    {icon}
                  </button>
                ))}
              </div>
            </div>
          </div>

          {/* Conteúdo: grupos e modos de visualização */}
          <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
            {totalShown === 0 ? (
              <p className="grid h-full place-items-center p-5 text-sm text-muted">
                {loading ? "…" : tab === "trash" ? L.emptyTrash : L.empty}
              </p>
            ) : viewMode === "details" ? (
              <div className="overflow-x-auto px-5 pb-5">
                <table className="w-full border-collapse text-left text-xs">
                  <thead className="sticky top-0 z-10 bg-surface text-xs text-muted shadow-[0_1px_0_var(--line)]">
                    <tr>
                      <th scope="col" className="w-9 py-2 pl-2 pr-1" aria-label={L.favorites} />
                      {sortHeader(L.columns.route, "name")}
                      <th scope="col" className="py-2 px-2.5 font-semibold text-muted">
                        {L.columns.region}
                      </th>
                      {sortHeader(L.columns.stops, "stops", true)}
                      {sortHeader(L.columns.duration, "duration", true)}
                      {sortHeader(L.columns.distance, "distance", true)}
                      {sortHeader(L.columns.date, sort === "created" ? "created" : "updated", true)}
                      <th scope="col" className="py-2 pl-2.5 pr-2 text-right font-semibold text-muted">
                        {L.columns.actions}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {groups.map((group) => {
                      const isCollapsed = collapsed.has(group.id);
                      const showHeader = group.key.kind !== "all";
                      const dateField = sort === "created" ? "createdAt" : "updatedAt";
                      return (
                        <Fragment key={group.id}>
                          {showHeader && (
                            <tr className="border-b border-line bg-sunken/60">
                              <td colSpan={8} className="px-2 py-1.5">
                                <button
                                  type="button"
                                  aria-expanded={!isCollapsed}
                                  onClick={() => toggleGroup(group.id)}
                                  className="flex w-full items-center gap-2 text-left font-semibold text-ink-2 hover:text-accent"
                                >
                                  <span className="text-muted">
                                    <ChevronSmallIcon open={!isCollapsed} />
                                  </span>
                                  <span>{groupHeading(group.key)}</span>
                                  <span className="tabular rounded-full bg-surface px-2 py-0.5 text-2xs font-normal text-muted">
                                    {group.items.length}
                                  </span>
                                </button>
                              </td>
                            </tr>
                          )}
                          {(!showHeader || !isCollapsed) &&
                            group.items.map((row) => {
                              const title = routeTitle(row, stopsText, L.roundBack);
                              return (
                                <tr
                                  key={row.id}
                                  onDoubleClick={(e) => onRowDoubleClick(e, row.id)}
                                  className="h-11 border-b border-line/70 hover:bg-hover/60"
                                >
                                  <td className="pl-2 pr-1">
                                    {tab === "active" && (
                                      <button
                                        type="button"
                                        onClick={() => void toggleFavorite(row)}
                                        aria-pressed={row.favorite}
                                        title={row.favorite ? L.unfavorite : L.favorite}
                                        aria-label={row.favorite ? L.unfavorite : L.favorite}
                                        className={`grid size-7 place-items-center rounded-full ${
                                          row.favorite ? "text-amber-500" : "text-muted hover:text-ink"
                                        }`}
                                      >
                                        <StarIcon filled={row.favorite} />
                                      </button>
                                    )}
                                  </td>
                                  <td className="max-w-[22rem] py-1.5 px-2.5">
                                    <div className="flex items-center gap-1.5">
                                      <span className="truncate font-semibold text-ink" title={title.nickname || title.line}>
                                        {title.nickname || title.line}
                                      </span>
                                      {row.hasAi && <span className="shrink-0 rounded border border-accent/40 px-1 text-2xs text-accent">IA</span>}
                                    </div>
                                    {title.nickname !== "" && (
                                      <div className="truncate text-2xs text-muted" title={title.line}>
                                        {title.line}
                                      </div>
                                    )}
                                  </td>
                                  <td className="max-w-[11rem] truncate py-1.5 px-2.5 text-muted" title={row.region ?? ""}>
                                    {row.region ?? "—"}
                                  </td>
                                  <td className="tabular whitespace-nowrap py-1.5 px-2.5 text-right text-ink-2">
                                    {row.stopsCount}
                                  </td>
                                  <td className="tabular whitespace-nowrap py-1.5 px-2.5 text-right text-ink-2">
                                    {formatDuration(row.totalSeconds)}
                                  </td>
                                  <td className="tabular whitespace-nowrap py-1.5 px-2.5 text-right text-ink-2">
                                    {formatKm(row.totalMeters)}
                                  </td>
                                  <td className="tabular whitespace-nowrap py-1.5 px-2.5 text-right text-muted">
                                    {relativeDate(row[dateField], now, locale)}
                                  </td>
                                  <td className="whitespace-nowrap py-1 pl-2.5 pr-2 text-right">
                                    <div className="inline-flex items-center justify-end gap-0.5">{renderActions(row, true)}</div>
                                  </td>
                                </tr>
                              );
                            })}
                        </Fragment>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            ) : (
              <div className="flex flex-col gap-5 p-5">
                {groups.map((group) => {
                  const isCollapsed = collapsed.has(group.id);
                  const showHeader = group.key.kind !== "all";
                  return (
                    <section key={group.id}>
                      {showHeader && (
                        <button
                          type="button"
                          aria-expanded={!isCollapsed}
                          onClick={() => toggleGroup(group.id)}
                          className="mb-2.5 flex w-full items-center gap-2 rounded-[var(--radius)] py-1 text-left hover:text-accent"
                        >
                          <span className="text-muted">
                            <ChevronSmallIcon open={!isCollapsed} />
                          </span>
                          <span className="text-xs font-semibold text-ink-2">{groupHeading(group.key)}</span>
                          <span className="tabular rounded-full bg-sunken px-2 py-0.5 text-2xs text-muted">{group.items.length}</span>
                          <span aria-hidden="true" className="h-px flex-1 bg-line" />
                        </button>
                      )}
                      {(!showHeader || !isCollapsed) && renderGroupItems(group.items)}
                    </section>
                  );
                })}
              </div>
            )}
          </div>

          {/* Rodapé: números, pasta e "Otimizar" */}
          <footer className="flex shrink-0 flex-wrap items-center gap-3 border-t border-line px-5 py-2.5 text-xs text-muted">
            <button type="button" onClick={() => void libraryOpenDir().catch(() => null)} className="inline-flex h-8 items-center gap-1.5 rounded-[var(--radius)] px-2 hover:bg-hover hover:text-ink" title={L.openFolder}>
              <FolderIcon />
              <span className="max-w-[24rem] truncate">{stats?.path ?? info?.dir ?? ""}</span>
            </button>
            {stats && <span className="tabular">{L.footerStats(stats.active, stats.trash, formatBytes(stats.mapsBytes))}</span>}
            <button
              type="button"
              onClick={() => (trashCount > 0 ? setOptimizing(true) : say(L.optimizeNothing))}
              title={L.optimizeHint}
              className="ml-auto inline-flex h-8 items-center gap-1.5 rounded-[var(--radius)] border border-line-strong px-3 font-medium text-ink-2 hover:bg-hover"
            >
              <BroomIcon />
              {L.optimize}
            </button>
          </footer>

          {renaming && (
            <dialog
              open
              className="absolute inset-0 z-10 m-auto h-fit w-[min(24rem,90%)] rounded-[var(--radius-lg)] border border-line bg-surface p-5 text-ink shadow-panel"
              aria-label={L.renameTitle}
            >
              <form
                className="flex flex-col gap-3"
                onSubmit={(e) => {
                  e.preventDefault();
                  void saveNickname();
                }}
              >
                <h3 className="text-sm font-semibold">{L.renameTitle}</h3>
                <input
                  autoFocus
                  value={nickname}
                  maxLength={80}
                  placeholder={L.renamePlaceholder}
                  onChange={(e) => setNickname(e.target.value)}
                  className="h-10 rounded-[var(--radius)] border border-line bg-surface-2 px-3 text-sm outline-none focus:border-accent"
                />
                <div className="flex justify-end gap-2">
                  <button type="button" onClick={() => setRenaming(null)} className="h-9 rounded-[var(--radius)] border border-line-strong px-4 text-sm hover:bg-hover">
                    {L.cancel}
                  </button>
                  <button type="submit" className="h-9 rounded-[var(--radius)] bg-accent px-4 text-sm font-medium text-on-ink hover:opacity-90">
                    {L.renameSave}
                  </button>
                </div>
              </form>
            </dialog>
          )}

          {optimizing && (
            <ConfirmDialog
              danger
              title={L.optimizeTitle}
              body={L.optimizeBody(trashCount, formatBytes(stats?.reclaimableBytes ?? 0))}
              yes={L.optimizeYes}
              no={L.cancel}
              onYes={() => void optimize()}
              onNo={() => setOptimizing(false)}
            />
          )}
        </div>
      </div>
    </div>
  );
}
