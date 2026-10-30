<script setup lang="ts">
// Plano de muestra para las miniaturas de transiciones, animaciones y efectos.
// «a» es un atardecer de montaña y «b» una ciudad junto al agua de noche: dos planos
// que se distinguen a simple vista (cálido / frío, claro / oscuro) para que se vea
// bien qué hace cada transición. Si se da `src` (una imagen de los clips del
// usuario), se muestra esa imagen en su lugar.

const props = defineProps<{ variant: "a" | "b"; src?: string | null }>();
const id = `ps-${Math.random().toString(36).slice(2, 9)}`;

// Ventanas encendidas de la ciudad (fijas: la misma escena en todas las miniaturas).
const WINDOWS = Array.from({ length: 46 }, (_, i) => {
  const r = Math.sin(i * 12.9898) * 43758.5453;
  const f = r - Math.floor(r);
  return { x: 8 + ((i * 37) % 140) + f * 2, y: 44 + ((i * 53) % 22), on: f > 0.35 };
});
const STARS = Array.from({ length: 28 }, (_, i) => {
  const r = Math.sin(i * 78.233) * 12543.21;
  const f = r - Math.floor(r);
  return { x: (i * 41 + f * 30) % 160, y: (f * 38 + i * 7) % 40, r: f > 0.8 ? 0.7 : 0.4 };
});
</script>

<template>
  <img v-if="props.src" class="scene-img" :src="props.src" alt="" draggable="false" />
  <svg v-else-if="props.variant === 'a'" class="scene" viewBox="0 0 160 100" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs>
      <linearGradient :id="`${id}-sky`" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#3b2a63" />
        <stop offset="0.45" stop-color="#c2567a" />
        <stop offset="0.72" stop-color="#ff9a5a" />
        <stop offset="1" stop-color="#ffd27f" />
      </linearGradient>
      <radialGradient :id="`${id}-sun`" cx="0.5" cy="0.5" r="0.5">
        <stop offset="0" stop-color="#fff6d6" />
        <stop offset="0.35" stop-color="#ffe29a" />
        <stop offset="1" stop-color="#ffb46b" stop-opacity="0" />
      </radialGradient>
      <linearGradient :id="`${id}-lake`" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#e98a66" />
        <stop offset="1" stop-color="#4b2f5e" />
      </linearGradient>
    </defs>
    <rect width="160" height="100" :fill="`url(#${id}-sky)`" />
    <circle cx="104" cy="58" r="26" :fill="`url(#${id}-sun)`" />
    <circle cx="104" cy="58" r="9" fill="#fff4cf" />
    <path d="M0 62 L18 48 L30 55 L46 38 L62 52 L76 44 L92 56 L110 42 L128 54 L144 46 L160 52 V100 H0Z" fill="#8c4a78" opacity="0.75" />
    <path d="M0 68 L14 60 L28 64 L40 54 L56 66 L70 58 L88 66 L104 60 L120 68 L138 58 L160 64 V100 H0Z" fill="#5d2f63" />
    <path d="M0 72 L22 66 L44 71 L66 65 L90 71 L114 66 L138 72 L160 68 V100 H0Z" fill="#3a1f4a" />
    <rect y="72" width="160" height="28" :fill="`url(#${id}-lake)`" />
    <g fill="#fff1c4" opacity="0.8">
      <rect x="96" y="75" width="16" height="1.2" rx="0.6" />
      <rect x="98" y="79" width="12" height="1" rx="0.5" />
      <rect x="100" y="83" width="8" height="0.9" rx="0.45" />
      <rect x="101.5" y="87" width="5" height="0.8" rx="0.4" />
    </g>
    <path d="M30 30 q3 -2.4 6 0 q3 -2.4 6 0" fill="none" stroke="#2a1838" stroke-width="0.9" stroke-linecap="round" />
    <path d="M44 24 q2 -1.6 4 0 q2 -1.6 4 0" fill="none" stroke="#2a1838" stroke-width="0.7" stroke-linecap="round" />
  </svg>
  <svg v-else class="scene" viewBox="0 0 160 100" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs>
      <linearGradient :id="`${id}-sky`" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#060b1f" />
        <stop offset="0.5" stop-color="#123a6b" />
        <stop offset="0.68" stop-color="#2c7fb8" />
      </linearGradient>
      <linearGradient :id="`${id}-sea`" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#0d3a5e" />
        <stop offset="1" stop-color="#040a18" />
      </linearGradient>
      <radialGradient :id="`${id}-moon`" cx="0.5" cy="0.5" r="0.5">
        <stop offset="0" stop-color="#d8f1ff" stop-opacity="0.55" />
        <stop offset="1" stop-color="#d8f1ff" stop-opacity="0" />
      </radialGradient>
    </defs>
    <rect width="160" height="100" :fill="`url(#${id}-sky)`" />
    <circle v-for="(s, i) in STARS" :key="i" :cx="s.x" :cy="s.y" :r="s.r" fill="#e8f4ff" :opacity="0.5 + s.r * 0.6" />
    <circle cx="36" cy="22" r="14" :fill="`url(#${id}-moon)`" />
    <circle cx="36" cy="22" r="6" fill="#eaf7ff" />
    <circle cx="38.6" cy="20.4" r="5.2" fill="#0d2347" />
    <path
      d="M0 70 V52 h8 v-6 h6 v10 h7 v-18 h5 v-4 h6 v22 h9 v-12 h8 v16 h6 v-26 h3 v-4 h4 v30 h8 v-10 h10 v14 h6 v-20 h7 v20 h8 v-14 h6 v-8 h5 v22 h9 v-16 h6 v18 h8 V70Z"
      fill="#081429"
    />
    <rect v-for="(w, i) in WINDOWS.filter((x) => x.on)" :key="`w${i}`" :x="w.x" :y="w.y" width="1.6" height="1.4" fill="#ffd27a" opacity="0.9" />
    <rect y="70" width="160" height="30" :fill="`url(#${id}-sea)`" />
    <g fill="#ffd27a" opacity="0.35">
      <rect x="20" y="74" width="10" height="0.8" rx="0.4" />
      <rect x="58" y="77" width="14" height="0.8" rx="0.4" />
      <rect x="96" y="75" width="9" height="0.8" rx="0.4" />
      <rect x="124" y="79" width="12" height="0.8" rx="0.4" />
    </g>
    <g fill="#cfeaff" opacity="0.4">
      <rect x="31" y="82" width="10" height="0.8" rx="0.4" />
      <rect x="33" y="86" width="6" height="0.7" rx="0.35" />
    </g>
  </svg>
</template>

<style scoped>
.scene,
.scene-img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  display: block;
}

.scene-img {
  object-fit: cover;
}
</style>
