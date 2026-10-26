// Interacciones de ratón de la línea de tiempo. Mientras se arrastra, solo
// cambia la vista (estado local); al soltar se envía UNA operación al núcleo,
// que la valida y la convierte en un paso de deshacer.

import { computed, reactive, type Ref } from "vue";
import { clipEnd, findClip, linkedIds, maxFrames, snap, snapMove, snapPoints, trimBounds, usToFramesFloor, mediaDurationUs, mediaIdOf } from "@/lib/timeline";
import { curveRoomBefore, reshapeClip } from "@/lib/speed";
import type { Clip, Fill, Frame, LookData, MediaItem, TextSpec, Track, TrackKind, TransitionKind, Uuid } from "@/lib/types";
import type { DragPayload } from "@/components/library/useMediaDrag";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";

export const HEADER_W = 176;
export const RULER_H = 28;
const EDGE_SCROLL = 48;

export interface Row {
  track: Track;
  top: number;
  height: number;
  /** Posición entre las pistas de su tipo (0 = V1 / A1). */
  kindIndex: number;
}

export type DragState =
  | { kind: "none" }
  | { kind: "move"; ids: Uuid[]; startX: number; startY: number; delta: Frame; trackShift: number; shiftKind: TrackKind; snappedTo: Frame | null; anchorKindIndex: number; started: boolean }
  | { kind: "trim"; clipId: Uuid; edge: "start" | "end"; ripple: boolean; startX: number; origin: Frame; frame: Frame; snappedTo: Frame | null; group: Uuid[] }
  | { kind: "roll"; left: Uuid; right: Uuid; startX: number; origin: Frame; frame: Frame }
  | { kind: "slip"; clipId: Uuid; group: Uuid[]; startX: number; deltaUs: number; min: number; max: number }
  | { kind: "marquee"; x0: number; y0: number; x1: number; y1: number; base: Uuid[]; started: boolean }
  | { kind: "scrub" }
  | { kind: "drop"; mediaIds: Uuid[]; trackId: Uuid | null; trackKind: TrackKind; frame: Frame; insert: boolean; snappedTo: Frame | null }
  | { kind: "dropTitle"; text: TextSpec; look: LookData; trackId: Uuid | null; frame: Frame; snappedTo: Frame | null }
  | { kind: "dropFill"; fill: Fill; label: string; trackId: Uuid | null; frame: Frame; snappedTo: Frame | null }
  | { kind: "dropTransition"; transition: TransitionKind; left: Uuid; right: Uuid; trackId: Uuid; at: Frame }
  | { kind: "dropEffect"; label: string; patch: LookData; clipId: Uuid };

export function useTimelineInteractions(opts: {
  scroller: Ref<HTMLElement | null>;
  rows: Ref<Row[]>;
  media: Ref<Map<Uuid, MediaItem>>;
}) {
  const tl = useTimeline();
  const project = useProject();
  const drag = reactive<{ s: DragState }>({ s: { kind: "none" } });

  const zoom = () => tl.zoom;
  const threshold = () => Math.max(1, Math.round(8 / zoom()));

  // --- Geometría ---
  function frameAtClient(clientX: number): number {
    const el = opts.scroller.value!;
    const r = el.getBoundingClientRect();
    return (clientX - r.left - HEADER_W + el.scrollLeft) / zoom();
  }

  function canvasY(clientY: number): number {
    const el = opts.scroller.value!;
    return clientY - el.getBoundingClientRect().top + el.scrollTop - RULER_H;
  }

  function rowAt(clientY: number): Row | null {
    const y = canvasY(clientY);
    return opts.rows.value.find((r) => y >= r.top && y < r.top + r.height) ?? null;
  }

  function insideLanes(clientX: number, clientY: number): boolean {
    const el = opts.scroller.value;
    if (!el) return false;
    const r = el.getBoundingClientRect();
    return clientX >= r.left + HEADER_W && clientX <= r.right && clientY >= r.top + RULER_H && clientY <= r.bottom;
  }

  // --- Desplazamiento automático en los bordes ---
  let lastPointer: PointerEvent | null = null;
  let scrollRaf = 0;
  function autoScroll() {
    const el = opts.scroller.value;
    if (!el || !lastPointer || drag.s.kind === "none") return;
    const r = el.getBoundingClientRect();
    const x = lastPointer.clientX;
    let dx = 0;
    if (x < r.left + HEADER_W + EDGE_SCROLL) dx = -Math.ceil((r.left + HEADER_W + EDGE_SCROLL - x) / 4);
    else if (x > r.right - EDGE_SCROLL) dx = Math.ceil((x - (r.right - EDGE_SCROLL)) / 4);
    if (dx !== 0 && drag.s.kind !== "marquee") {
      el.scrollLeft += dx;
      onMove(lastPointer);
    }
    scrollRaf = requestAnimationFrame(autoScroll);
  }

  // --- Inicio de cada gesto ---

  function startClip(e: PointerEvent, clip: Clip, track: Track, handle: "start" | "end" | null) {
    if (e.button !== 0) return;
    tl.monitor = "program";
    const t = tl.timeline;
    if (e.shiftKey) tl.select(clip.id, "add");
    else if (e.ctrlKey || e.metaKey) tl.select(clip.id, "toggle");
    else if (!tl.selection.includes(clip.id)) tl.select(clip.id);
    if (track.locked) return;

    if (handle) {
      // Alt en un borde compartido con el clip vecino: roll (mueve el punto de edición).
      const neighbour = track.clips.find((c) => (handle === "end" ? c.start === clipEnd(clip) : clipEnd(c) === clip.start));
      if (e.altKey && neighbour) {
        const [left, right] = handle === "end" ? [clip, neighbour] : [neighbour, clip];
        const origin = clipEnd(left);
        drag.s = { kind: "roll", left: left.id, right: right.id, startX: e.clientX, origin, frame: origin };
      } else {
        const origin = handle === "start" ? clip.start : clipEnd(clip);
        const group = linkedIds(t, [clip.id]).filter((id) => {
          const f = findClip(t, id);
          return f && (handle === "start" ? f.clip.start === clip.start : clipEnd(f.clip) === clipEnd(clip));
        });
        drag.s = { kind: "trim", clipId: clip.id, edge: handle, ripple: e.ctrlKey || e.metaKey, startX: e.clientX, origin, frame: origin, snappedTo: null, group };
      }
    } else if (e.altKey) {
      const group = linkedIds(t, [clip.id]);
      let min = -Infinity;
      let max = Infinity;
      for (const id of group) {
        const f = findClip(t, id);
        if (!f) continue;
        const total = mediaDurationUs(opts.media.value.get(mediaIdOf(f.clip)));
        if (total == null) continue;
        min = Math.max(min, -f.clip.sourceInUs);
        // (Con curva el tramo de medio es el mismo: la velocidad del clip es su media.)
        max = Math.min(max, total - f.clip.sourceInUs - Math.round((f.clip.duration / tl.fps) * 1e6 * f.clip.speed));
      }
      drag.s = { kind: "slip", clipId: clip.id, group, startX: e.clientX, deltaUs: 0, min, max };
    } else {
      const row = opts.rows.value.find((r) => r.track.id === track.id)!;
      drag.s = {
        kind: "move",
        ids: tl.selection.length ? linkedIds(t, tl.selection) : [clip.id],
        startX: e.clientX,
        startY: e.clientY,
        delta: 0,
        trackShift: 0,
        shiftKind: track.kind,
        snappedTo: null,
        anchorKindIndex: row.kindIndex,
        started: false,
      };
    }
    begin(e);
  }

  function startLane(e: PointerEvent) {
    if (e.button !== 0) return;
    tl.monitor = "program";
    const el = opts.scroller.value!;
    const r = el.getBoundingClientRect();
    const x = e.clientX - r.left + el.scrollLeft;
    const y = e.clientY - r.top + el.scrollTop;
    drag.s = { kind: "marquee", x0: x, y0: y, x1: x, y1: y, base: e.shiftKey || e.ctrlKey ? [...tl.selection] : [], started: false };
    begin(e);
  }

  function startScrub(e: PointerEvent) {
    if (e.button !== 0) return;
    tl.monitor = "program";
    drag.s = { kind: "scrub" };
    scrubTo(e);
    begin(e);
  }

  function begin(e: PointerEvent) {
    lastPointer = e;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    // En captura: el panel de la línea de tiempo también usa Escape (deseleccionar) y
    // detiene la propagación; durante un arrastre, Escape debe cancelarlo.
    window.addEventListener("keydown", onKey, true);
    cancelAnimationFrame(scrollRaf);
    scrollRaf = requestAnimationFrame(autoScroll);
  }

  function end() {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("keydown", onKey, true);
    cancelAnimationFrame(scrollRaf);
    drag.s = { kind: "none" };
    lastPointer = null;
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopImmediatePropagation();
      end();
    }
  }

  function scrubTo(e: PointerEvent) {
    let f = Math.max(0, Math.round(frameAtClient(e.clientX)));
    if (tl.snapping && !e.altKey) f = snap(f, snapPoints(tl.timeline, -1, new Set(), [tl.inPoint ?? 0, tl.outPoint ?? 0]), threshold()).frame;
    tl.seek(f);
  }

  // --- Durante el gesto ---

  function onMove(e: PointerEvent) {
    lastPointer = e;
    const s = drag.s;
    const t = tl.timeline;
    const useSnap = tl.snapping && !e.altKey;
    switch (s.kind) {
      case "scrub":
        scrubTo(e);
        break;
      case "move": {
        if (!s.started && Math.hypot(e.clientX - s.startX, e.clientY - s.startY) < 4) return;
        s.started = true;
        let delta = Math.round((e.clientX - s.startX) / zoom());
        const moving = s.ids.map((id) => findClip(t, id)?.clip).filter((c): c is Clip => !!c);
        const minStart = Math.min(...moving.map((c) => c.start));
        delta = Math.max(delta, -minStart);
        if (useSnap) {
          const r = snapMove(moving, delta, snapPoints(t, tl.playhead, new Set(s.ids)), threshold());
          s.delta = Math.max(r.delta, -minStart);
          s.snappedTo = r.snappedTo;
        } else {
          s.delta = delta;
          s.snappedTo = null;
        }
        // Cambio de pista: solo entre pistas del mismo tipo que el clip arrastrado.
        const row = rowAt(e.clientY);
        if (row && row.track.kind === s.shiftKind) s.trackShift = row.kindIndex - s.anchorKindIndex;
        else if (!row && canvasY(e.clientY) < 0 && s.shiftKind === "video") {
          // Por encima de la pista de vídeo superior: se creará una nueva.
          const top = opts.rows.value.filter((r) => r.track.kind === "video").length;
          s.trackShift = top - s.anchorKindIndex;
        }
        break;
      }
      case "trim": {
        let f = Math.round(s.origin + (e.clientX - s.startX) / zoom());
        s.ripple = e.ctrlKey || e.metaKey;
        if (useSnap) {
          const r = snap(f, snapPoints(t, tl.playhead, new Set(s.group)), threshold());
          f = r.frame;
          s.snappedTo = r.snappedTo;
        }
        const [lo, hi] = trimBounds(t, s.clipId, s.edge, s.ripple, opts.media.value, tl.rate);
        s.frame = Math.min(hi, Math.max(lo, f));
        if (s.snappedTo != null && s.frame !== s.snappedTo) s.snappedTo = null;
        break;
      }
      case "roll": {
        const left = findClip(t, s.left)!.clip;
        const right = findClip(t, s.right)!.clip;
        let f = Math.round(s.origin + (e.clientX - s.startX) / zoom());
        const lm = opts.media.value.get(mediaIdOf(left));
        const rm = opts.media.value.get(mediaIdOf(right));
        let lo = left.start + 1;
        let hi = clipEnd(right) - 1;
        const lTotal = mediaDurationUs(lm);
        if (lTotal != null) hi = Math.min(hi, left.start + (maxFrames(left, lm, tl.rate) ?? Infinity));
        if (mediaDurationUs(rm) != null) {
          const room = right.speedCurve && !right.freeze ? curveRoomBefore(right, tl.rate) : usToFramesFloor(Math.floor(right.sourceInUs / right.speed), tl.rate);
          lo = Math.max(lo, s.origin - room);
        }
        if (useSnap) f = snap(f, snapPoints(t, tl.playhead, new Set([s.left, s.right])), threshold()).frame;
        s.frame = Math.min(hi, Math.max(lo, f));
        break;
      }
      case "slip": {
        // Arrastrar a la derecha desplaza el contenido hacia la derecha (se ve material anterior).
        const us = -Math.round(((e.clientX - s.startX) / zoom() / tl.fps) * 1e6);
        s.deltaUs = Math.min(s.max, Math.max(s.min, us));
        break;
      }
      case "marquee": {
        const el = opts.scroller.value!;
        const r = el.getBoundingClientRect();
        s.x1 = e.clientX - r.left + el.scrollLeft;
        s.y1 = e.clientY - r.top + el.scrollTop;
        if (!s.started && Math.hypot(s.x1 - s.x0, s.y1 - s.y0) > 4) s.started = true;
        if (s.started) tl.selection = [...new Set([...s.base, ...clipsInMarquee(s)])];
        break;
      }
    }
  }

  function clipsInMarquee(s: Extract<DragState, { kind: "marquee" }>): Uuid[] {
    const x0 = Math.min(s.x0, s.x1) - HEADER_W;
    const x1 = Math.max(s.x0, s.x1) - HEADER_W;
    const y0 = Math.min(s.y0, s.y1) - RULER_H;
    const y1 = Math.max(s.y0, s.y1) - RULER_H;
    const out: Uuid[] = [];
    for (const row of opts.rows.value) {
      if (row.top + row.height < y0 || row.top > y1) continue;
      for (const c of row.track.clips) {
        const cx0 = c.start * zoom();
        const cx1 = clipEnd(c) * zoom();
        if (cx1 >= x0 && cx0 <= x1) out.push(c.id);
      }
    }
    return out;
  }

  async function onUp(e: PointerEvent) {
    const s = drag.s;
    end();
    switch (s.kind) {
      case "move":
        if (s.started && (s.delta !== 0 || s.trackShift !== 0)) {
          await tl.edit({ op: "moveClips", clipIds: s.ids, delta: s.delta, trackShift: s.trackShift, shiftKind: s.shiftKind });
        }
        break;
      case "trim":
        if (s.frame !== s.origin) await tl.edit({ op: "trimClip", clipId: s.clipId, edge: s.edge, frame: s.frame, ripple: s.ripple }, { select: false });
        break;
      case "roll":
        if (s.frame !== s.origin) await tl.edit({ op: "roll", leftClipId: s.left, rightClipId: s.right, frame: s.frame }, { select: false });
        break;
      case "slip":
        if (s.deltaUs !== 0) await tl.edit({ op: "slip", clipId: s.clipId, deltaUs: s.deltaUs }, { select: false });
        break;
      case "marquee":
        if (!s.started) {
          // Clic sin arrastrar en una zona vacía: deselecciona y lleva el cabezal allí.
          tl.clearSelection();
          tl.seek(frameAtClient(e.clientX));
        }
        break;
    }
  }

  // --- Vista durante el arrastre ---

  /** Posición mostrada de un clip mientras se recorta o se hace roll. */
  function displayed(clip: Clip): Pick<Clip, "start" | "duration" | "sourceInUs"> & Partial<Pick<Clip, "speed" | "speedCurve">> {
    const s = drag.s;
    // (Con curva de velocidad, cada parte se queda con su trozo de curva, como en el núcleo.)
    if (s.kind === "trim" && s.group.includes(clip.id)) {
      if (s.edge === "end") return { start: clip.start, ...reshapeClip(clip, 0, clip.duration + (s.frame - s.origin), tl.rate) };
      const d = s.frame - s.origin;
      // Con ripple el inicio del clip se queda en su sitio.
      return { start: s.ripple ? clip.start : clip.start + d, ...reshapeClip(clip, d, clip.duration, tl.rate) };
    }
    if (s.kind === "roll") {
      const d = s.frame - s.origin;
      if (clip.id === s.left) return { start: clip.start, ...reshapeClip(clip, 0, clip.duration + d, tl.rate) };
      if (clip.id === s.right) return { start: clip.start + d, ...reshapeClip(clip, d, clip.duration, tl.rate) };
    }
    if (s.kind === "slip" && s.group.includes(clip.id)) return { start: clip.start, duration: clip.duration, sourceInUs: clip.sourceInUs + s.deltaUs };
    return { start: clip.start, duration: clip.duration, sourceInUs: clip.sourceInUs };
  }

  /** Fantasmas de los clips que se mueven (posición final prevista). */
  const moveGhosts = computed(() => {
    const s = drag.s;
    if (s.kind !== "move" || !s.started) return [];
    const t = tl.timeline;
    const out: Array<{ id: Uuid; left: number; width: number; top: number; height: number; newTrack: boolean }> = [];
    for (const id of s.ids) {
      const f = findClip(t, id);
      if (!f) continue;
      const row = opts.rows.value.find((r) => r.track.id === f.track.id)!;
      let target = row;
      let newTrack = false;
      if (f.track.kind === s.shiftKind && s.trackShift !== 0) {
        const kindRows = opts.rows.value.filter((r) => r.track.kind === s.shiftKind);
        const idx = row.kindIndex + s.trackShift;
        const found = kindRows.find((r) => r.kindIndex === idx);
        if (found) target = found;
        else {
          newTrack = true;
          target = kindRows.reduce((a, b) => (s.shiftKind === "video" ? (a.top < b.top ? a : b) : a.top > b.top ? a : b));
        }
      }
      out.push({
        id,
        left: (f.clip.start + s.delta) * zoom(),
        width: f.clip.duration * zoom(),
        top: target.top + (newTrack ? (s.shiftKind === "video" ? -target.height / 2 : target.height / 2) : 0),
        height: target.height,
        newTrack,
      });
    }
    return out;
  });

  const snapLine = computed<Frame | null>(() => {
    const s = drag.s;
    if (s.kind === "move" || s.kind === "trim" || s.kind === "drop" || s.kind === "dropTitle" || s.kind === "dropFill") return s.snappedTo;
    return null;
  });

  // --- Soltar medios desde la biblioteca ---

  function naturalFrames(m: MediaItem): Frame {
    if (m.kind === "image") return Math.round(5 * tl.fps);
    return Math.max(1, usToFramesFloor(Math.round((m.info.duration ?? 0) * 1e6), tl.rate));
  }

  /** Corte entre dos clips seguidos más cercano al puntero en una pista de vídeo. */
  function cutAt(x: number, y: number): { left: Uuid; right: Uuid; trackId: Uuid; at: Frame } | null {
    const row = rowAt(y);
    // En las pistas de audio, cualquier transición se convierte en un fundido cruzado.
    if (!row || row.track.locked) return null;
    const f = frameAtClient(x);
    const maxDist = 24 / zoom();
    let best: { left: Uuid; right: Uuid; trackId: Uuid; at: Frame } | null = null;
    let dist = Infinity;
    const clips = row.track.clips;
    for (let i = 0; i + 1 < clips.length; i++) {
      const a = clips[i]!;
      const b = clips[i + 1]!;
      if (clipEnd(a) !== b.start) continue;
      const d = Math.abs(f - b.start);
      if (d < dist && d <= Math.max(maxDist, Math.min(a.duration, b.duration) / 2)) {
        dist = d;
        best = { left: a.id, right: b.id, trackId: row.track.id, at: b.start };
      }
    }
    return best;
  }

  /** Clip de vídeo bajo el puntero. */
  function clipAtPointer(x: number, y: number): Clip | null {
    const row = rowAt(y);
    if (!row || row.track.kind !== "video" || row.track.locked) return null;
    const f = frameAtClient(x);
    return row.track.clips.find((c) => f >= c.start && f < clipEnd(c)) ?? null;
  }

  function dropHover(x: number, y: number, payload: DragPayload, ev: PointerEvent): boolean {
    if (!insideLanes(x, y)) return false;
    if (payload.type === "transition") {
      const cut = cutAt(x, y);
      drag.s = cut ? { kind: "dropTransition", transition: payload.kind, ...cut } : { kind: "none" };
      return true;
    }
    if (payload.type === "effect") {
      const c = clipAtPointer(x, y);
      drag.s = c ? { kind: "dropEffect", label: payload.label, patch: payload.patch, clipId: c.id } : { kind: "none" };
      return true;
    }
    if (payload.type === "title" || payload.type === "fill") {
      // Títulos y fondos: un clip de 5 s en la pista de vídeo de debajo del puntero.
      const row = rowAt(y);
      const trackId = row && row.track.kind === "video" && !row.track.locked ? row.track.id : null;
      let frame = Math.max(0, Math.round(frameAtClient(x)));
      let snappedTo: Frame | null = null;
      if (tl.snapping && !ev.altKey) {
        const fake = [{ start: frame, duration: Math.round(5 * tl.fps) } as Clip];
        const r = snapMove(fake, 0, snapPoints(tl.timeline, tl.playhead, new Set()), threshold());
        frame = Math.max(0, frame + r.delta);
        snappedTo = r.snappedTo;
      }
      drag.s =
        payload.type === "title"
          ? { kind: "dropTitle", text: payload.text, look: payload.look, trackId, frame, snappedTo }
          : { kind: "dropFill", fill: payload.fill, label: payload.label, trackId, frame, snappedTo };
      return true;
    }
    const ids = payload.ids;
    const items = ids.map((id) => project.mediaById.get(id)).filter((m): m is MediaItem => !!m);
    if (!items.length) return false;
    const kind: TrackKind = items[0]!.kind === "audio" ? "audio" : "video";
    const row = rowAt(y);
    // Fila del tipo adecuado, o la pista principal de ese tipo.
    const trackId = row && row.track.kind === kind && !row.track.locked ? row.track.id : null;
    let frame = Math.max(0, Math.round(frameAtClient(x)));
    let snappedTo: Frame | null = null;
    if (tl.snapping && !ev.altKey) {
      const total = items.reduce((s, m) => s + naturalFrames(m), 0);
      const fake = [{ start: frame, duration: total } as Clip];
      const r = snapMove(fake, 0, snapPoints(tl.timeline, tl.playhead, new Set()), threshold());
      frame = Math.max(0, frame + r.delta);
      snappedTo = r.snappedTo;
    }
    drag.s = { kind: "drop", mediaIds: items.map((m) => m.id), trackId, trackKind: kind, frame, insert: ev.ctrlKey || ev.metaKey, snappedTo };
    return true;
  }

  async function dropCommit() {
    const s = drag.s;
    if (s.kind === "dropTransition") {
      drag.s = { kind: "none" };
      const left = findClip(tl.timeline, s.left)?.clip;
      const right = findClip(tl.timeline, s.right)?.clip;
      const frames = Math.max(2, Math.min(Math.round(tl.fps), 2 * Math.min(left?.duration ?? 2, right?.duration ?? 2)));
      tl.monitor = "program";
      await tl.edit({ op: "addTransition", leftClipId: s.left, rightClipId: s.right, kind: s.transition, frames }, { select: false });
      tl.seek(s.at - Math.floor(frames / 2));
      return;
    }
    if (s.kind === "dropEffect") {
      drag.s = { kind: "none" };
      tl.select(s.clipId);
      await tl.updateLook([s.clipId], s.patch, s.label);
      return;
    }
    if (s.kind === "dropTitle") {
      drag.s = { kind: "none" };
      tl.monitor = "program";
      await tl.edit({ op: "addText", text: s.text, look: s.look, trackId: s.trackId, start: s.frame });
      return;
    }
    if (s.kind === "dropFill") {
      drag.s = { kind: "none" };
      tl.monitor = "program";
      await tl.edit({ op: "addFill", fill: s.fill, trackId: s.trackId, start: s.frame });
      return;
    }
    if (s.kind !== "drop") return;
    drag.s = { kind: "none" };
    tl.monitor = "program";
    const items = s.mediaIds.map((id, i) => ({ mediaId: id, trackId: s.trackId, start: i === 0 ? s.frame : null }));
    await tl.edit({ op: "addClips", items, mode: s.insert ? "insert" : "overwrite" });
  }

  function dropLeave() {
    if (["drop", "dropTitle", "dropFill", "dropTransition", "dropEffect"].includes(drag.s.kind)) drag.s = { kind: "none" };
  }

  const dropGhosts = computed(() => {
    const s = drag.s;
    if (s.kind === "dropTitle" || s.kind === "dropFill") {
      const row = opts.rows.value.find((r) => r.track.id === s.trackId);
      const top = row?.top ?? 0;
      const name = s.kind === "dropTitle" ? (s.text.content.split("\n")[0] ?? "Texto") : s.label;
      return [{ id: "title", name, left: s.frame * zoom(), width: Math.round(5 * tl.fps) * zoom(), top: row ? top : -4, height: row?.height ?? 8 }];
    }
    if (s.kind !== "drop") return [];
    const row =
      opts.rows.value.find((r) => r.track.id === s.trackId) ??
      opts.rows.value.filter((r) => r.track.kind === s.trackKind && !r.track.locked).sort((a, b) => a.kindIndex - b.kindIndex)[0];
    let f = s.frame;
    return s.mediaIds.map((id) => {
      const m = project.mediaById.get(id)!;
      const d = naturalFrames(m);
      const g = { id, name: m.name, left: f * zoom(), width: d * zoom(), top: row?.top ?? 0, height: row?.height ?? 40 };
      f += d;
      return g;
    });
  });

  return {
    drag,
    startClip,
    startLane,
    startScrub,
    displayed,
    moveGhosts,
    dropGhosts,
    snapLine,
    frameAtClient,
    dropHover,
    dropCommit,
    dropLeave,
  };
}
