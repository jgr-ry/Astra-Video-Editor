<template>
  <!-- Estrella de Astra (versión simplificada del icono de la aplicación). -->
  <svg viewBox="0 0 24 24" aria-hidden="true" class="astra-mark">
    <defs>
      <linearGradient id="astra-mark-g" x1="0.15" y1="0.1" x2="0.85" y2="0.95">
        <stop offset="0" style="stop-color: color-mix(in oklab, var(--accent) 55%, white)" />
        <stop offset="0.55" style="stop-color: var(--accent)" />
        <stop offset="1" style="stop-color: color-mix(in oklab, var(--accent) 60%, #a06bff)" />
      </linearGradient>
    </defs>
    <path
      d="M12 1.5 C12.7 8.4 15.6 11.3 22.5 12 C15.6 12.7 12.7 15.6 12 22.5 C11.3 15.6 8.4 12.7 1.5 12 C8.4 11.3 11.3 8.4 12 1.5 Z"
      fill="url(#astra-mark-g)"
    />
  </svg>
</template>
