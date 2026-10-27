<script setup lang="ts">
import { computed } from "vue";
import { RotateCcw } from "@lucide/vue";
import type { Clip, ColorAdjust, ColorWheels, Track } from "@/lib/types";
import { colorMatrix, FILTERS, hasColor, lookOf, matrixValues, NEUTRAL_COLOR, NEUTRAL_WHEELS, wheelsNeutral, wheelsOf } from "@/lib/look";
import ColorWheel from "./ColorWheel.vue";
import { mediaIdOf } from "@/lib/timeline";
import { fileUrl } from "@/lib/api";
import { useTimeline } from "@/stores/timeline";
import { useProject } from "@/stores/project";
import SliderField from "./SliderField.vue";
import * as flows from "@/lib/workflows";
import { lutFor, lutMissing } from "@/lib/lutCache";

const props = defineProps<{ items: Array<{ track: Track; clip: Clip }> }>();
/** Ajustes numéricos (las ruedas de color van aparte). */
type NumKey = Exclude<keyof ColorAdjust, "wheels">;
const tl = useTimeline();
const project = useProject();

const visual = computed(() => props.items.filter((x) => x.track.kind === "video"));
// --- LUT (solo en clips de un medio, como en la exportación) ---
const mediaIds = computed(() => visual.value.filter((x) => x.clip.source.type === "media").map((x) => x.clip.id));
const luts = computed(() => project.project?.luts ?? []);
const lut = computed(() => {
  const c = visual.value.find((x) => x.clip.source.type === "media")?.clip;
  return c ? lookOf(c.look).lut : null;
});
/** El archivo de la LUT elegida no se puede leer (se movió o se borró). */
const missing = computed(() => {
  const id = lut.value?.id;
  if (!id) return false;
  lutFor(id); // la pide si aún no está cargada
  return lutMissing(id);
});

async function onLut(e: Event) {
  const el = e.target as HTMLSelectElement;
  let id: string | null = el.value || null;
  if (id === "__import") {
    id = await flows.importLut();
    // Si se cancela, el desplegable vuelve a lo que había.
    el.value = lut.value?.id ?? "";
    if (!id) return;
  }
  const name = luts.value.find((l) => l.id === id)?.name;
  await tl.updateLook(mediaIds.value, { lut: id ? { id, intensity: lut.value?.intensity ?? 1 } : null }, id ? `LUT: ${name ?? ""}` : "Quitar LUT");
}
const ids = computed(() => visual.value.map((x) => x.clip.id));
const first = computed(() => visual.value[0]?.clip);
const color = computed(() => lookOf(first.value?.look).color);
const thumb = computed(() => {
  const id = first.value ? mediaIdOf(first.value) : "";
  const t = id ? project.runtime[id]?.thumbnail : null;
  return t ? fileUrl(t) : null;
});

// Solo el ajuste que cambia: con varios clips, cada uno conserva los demás.
const preview = (c: Partial<ColorAdjust>) => tl.previewLook(ids.value, { color: c });
const commit = (c: Partial<ColorAdjust>, label = "Ajuste de color") => tl.updateLook(ids.value, { color: c }, label);

/** El filtro activo es el que coincide exactamente con los ajustes actuales. */
const activeFilter = computed(() => {
  const c = color.value;
  return FILTERS.find((f) => (Object.keys(NEUTRAL_COLOR) as NumKey[]).every((k) => Math.abs((f.color[k] ?? NEUTRAL_COLOR[k]) - c[k]) < 1e-9))?.id;
});

function applyFilter(f: (typeof FILTERS)[number]) {
  // Un filtro sustituye a los ajustes de color (no se acumulan).
  void commit({ ...NEUTRAL_COLOR, ...f.color }, f.id === "none" ? "Quitar filtro" : `Filtro: ${f.label}`);
}

// --- Ruedas de color ---
const wheels = computed(() => wheelsOf(color.value));
const WHEELS = [
  { key: "lift", label: "Sombras", neutral: 0, range: 0.15, levelRange: 0.3, log: false },
  { key: "gamma", label: "Medios", neutral: 1, range: 0.5, levelRange: 1, log: true },
  { key: "gain", label: "Luces", neutral: 1, range: 0.3, levelRange: 0.6, log: false },
] as const;
const WHEEL_LABEL = { lift: "Sombras", gamma: "Medios tonos", gain: "Luces" } as const;
const withWheel = (key: keyof ColorWheels, v: [number, number, number]): ColorWheels => ({ ...wheels.value, [key]: v });
const previewWheel = (key: keyof ColorWheels, v: [number, number, number]) => preview({ wheels: withWheel(key, v) });
const commitWheel = (key: keyof ColorWheels, v: [number, number, number]) => commit({ wheels: withWheel(key, v) }, `Rueda de color: ${WHEEL_LABEL[key]}`);

const changed = computed(() => hasColor(color.value) || color.value.blur > 0 || color.value.vignette > 0);

const SLIDERS: Array<{ key: NumKey; label: string; min: number; max: number; step: number; pct?: boolean; unit?: string; scale?: number; decimals?: number }> = [
  { key: "brightness", label: "Brillo", min: 0, max: 2, step: 0.01, pct: true },
  { key: "contrast", label: "Contraste", min: 0, max: 2, step: 0.01, pct: true },
  { key: "saturation", label: "Saturación", min: 0, max: 2, step: 0.01, pct: true },
  { key: "temperature", label: "Temperatura", min: -1, max: 1, step: 0.01, scale: 100 },
  { key: "tint", label: "Matiz", min: -1, max: 1, step: 0.01, scale: 100 },
  { key: "hue", label: "Tono", min: -180, max: 180, step: 1, unit: "°" },
  { key: "sepia", label: "Sepia", min: 0, max: 1, step: 0.01, pct: true },
];
</script>

<template>
  <div v-if="first" class="color-panel">
    <svg width="0" height="0" class="defs" aria-hidden="true">
      <defs>
        <filter v-for="f in FILTERS" :id="`pf-${f.id}`" :key="f.id" color-interpolation-filters="sRGB">
          <feColorMatrix type="matrix" :values="matrixValues(colorMatrix({ ...NEUTRAL_COLOR, ...f.color }))" />
        </filter>
      </defs>
    </svg>
    <section class="group">
      <h3>Filtros</h3>
      <div class="filters">
        <button
          v-for="f in FILTERS"
          :key="f.id"
          type="button"
          class="filter"
          :class="{ on: activeFilter === f.id }"
          :aria-pressed="activeFilter === f.id"
          @click="applyFilter(f)"
        >
          <span class="swatch" :style="{ filter: `url(#pf-${f.id})` }">
            <img v-if="thumb" :src="thumb" alt="" draggable="false" />
            <span v-else class="gradient" />
            <span v-if="f.color.vignette" class="vig" :style="{ background: `radial-gradient(ellipse farthest-corner, transparent 50%, rgba(0,0,0,${f.color.vignette}) 100%)` }" />
          </span>
          <span class="f-name">{{ f.label }}</span>
        </button>
      </div>
    </section>

    <section v-if="mediaIds.length" class="group">
      <h3>LUT</h3>
      <select class="select" aria-label="LUT" :value="lut?.id ?? ''" @change="onLut">
        <option value="">Sin LUT</option>
        <option v-for="l in luts" :key="l.id" :value="l.id">{{ l.name }}</option>
        <option value="__import">Importar archivo .cube…</option>
      </select>
      <p v-if="missing" class="missing">No se encuentra el archivo de esta LUT: la exportación no puede usarla hasta que la localices.</p>
      <div v-if="lut" class="lut-actions">
        <button v-if="missing" type="button" class="btn small" @click="flows.relinkLut(lut.id)">Localizar…</button>
        <button
          type="button"
          class="link"
          title="La quita de la lista del proyecto y de todos los clips que la usan"
          @click="flows.removeLut(lut.id)"
        >
          Quitar del proyecto
        </button>
      </div>
      <SliderField
        v-if="lut"
        label="Intensidad"
        :model-value="lut.intensity"
        :min="0"
        :max="1"
        :step="0.01"
        :neutral="1"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @preview="(v) => tl.previewLook(mediaIds, { lut: { id: lut!.id, intensity: v } })"
        @commit="(v) => tl.updateLook(mediaIds, { lut: { id: lut!.id, intensity: v } }, 'Intensidad de la LUT')"
      />
      <p class="hint faint">Una LUT (.cube) da un estilo de color de cine o convierte el perfil «log» de una cámara. Se aplica antes de los ajustes de abajo.</p>
    </section>

    <section class="group">
      <header class="g-head">
        <h3>Ajustes</h3>
        <button v-if="changed" type="button" class="link" @click="commit({ ...NEUTRAL_COLOR }, 'Restablecer color')"><RotateCcw :size="12" />Restablecer</button>
      </header>
      <SliderField
        v-for="s in SLIDERS"
        :key="s.key"
        :label="s.label"
        :model-value="color[s.key]"
        :min="s.min"
        :max="s.max"
        :step="s.step"
        :neutral="NEUTRAL_COLOR[s.key]"
        :to-display="(v) => (s.pct ? v * 100 : v * (s.scale ?? 1))"
        :from-display="(v) => (s.pct ? v / 100 : v / (s.scale ?? 1))"
        :unit="s.pct ? ' %' : (s.unit ?? '')"
        @preview="(v) => preview({ [s.key]: v })"
        @commit="(v) => commit({ [s.key]: v })"
      />
    </section>

    <section class="group">
      <header class="g-head">
        <h3>Ruedas de color</h3>
        <button v-if="!wheelsNeutral(color.wheels)" type="button" class="link" aria-label="Restablecer ruedas de color" @click="commit({ wheels: { ...NEUTRAL_WHEELS } }, 'Restablecer ruedas de color')">
          <RotateCcw :size="12" />Restablecer
        </button>
      </header>
      <div class="wheels">
        <ColorWheel
          v-for="w in WHEELS"
          :key="w.key"
          :label="w.label"
          :model-value="wheels[w.key]"
          :neutral="w.neutral"
          :range="w.range"
          :level-range="w.levelRange"
          :log="w.log"
          @preview="(v) => previewWheel(w.key, v)"
          @commit="(v) => commitWheel(w.key, v)"
        />
      </div>
      <p class="hint faint">Arrastra el punto hacia un color para teñir las sombras, los medios tonos o las luces; la barra sube o baja su nivel. Doble clic para dejarla como estaba.</p>
    </section>

    <section class="group">
      <h3>Efectos</h3>
      <SliderField
        label="Desenfoque"
        :model-value="color.blur"
        :min="0"
        :max="0.03"
        :step="0.0005"
        :neutral="0"
        :to-display="(v) => (v / 0.03) * 100"
        :from-display="(v) => (v / 100) * 0.03"
        unit=" %"
        @preview="(v) => preview({ blur: v })"
        @commit="(v) => commit({ blur: v }, 'Desenfoque')"
      />
      <SliderField
        label="Viñeta"
        :model-value="color.vignette"
        :min="0"
        :max="1"
        :step="0.01"
        :neutral="0"
        :to-display="(v) => v * 100"
        :from-display="(v) => v / 100"
        unit=" %"
        @preview="(v) => preview({ vignette: v })"
        @commit="(v) => commit({ vignette: v }, 'Viñeta')"
      />
    </section>
  </div>
</template>

<style scoped>
.defs {
  position: absolute;
}

.select {
  height: 26px;
  font-size: var(--fs-12);
}

.hint {
  font-size: var(--fs-11);
  line-height: 1.45;
}

.missing {
  color: var(--warning, #f2b53d);
  font-size: var(--fs-11);
  line-height: 1.45;
}

.lut-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}

.group {
  display: grid;
  gap: 8px;
  padding: 12px 14px;
  border-top: 1px solid var(--line);
}

.g-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

h3 {
  font-size: var(--fs-12);
  font-weight: var(--fw-semibold);
}

.link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-3);
  font-size: var(--fs-11);
  cursor: pointer;
}

.link:hover {
  color: var(--accent);
}

.filters {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(72px, 1fr));
  gap: 8px;
}

.filter {
  display: grid;
  gap: 4px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-2);
  font-size: var(--fs-11);
  text-align: center;
  cursor: pointer;
}

.swatch {
  position: relative;
  display: block;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border-radius: 6px;
  box-shadow: inset 0 0 0 1px var(--line);
}

.swatch img,
.gradient,
.vig {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.gradient {
  background: linear-gradient(135deg, #e8734a, #f2c14e 35%, #4ea3d8 70%, #3a5bbf);
}

.filter:hover .swatch {
  box-shadow: 0 0 0 1px var(--text-3);
}

.filter.on .swatch {
  box-shadow: 0 0 0 2px var(--accent);
}

.filter.on {
  color: var(--text);
}

.f-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wheels {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}
</style>
