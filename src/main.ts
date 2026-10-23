import { createApp } from "vue";
import { createPinia } from "pinia";
import "@fontsource-variable/geist";
import "./styles/tokens.css";
import "./styles/base.css";
import App from "./App.vue";

// El menú contextual nativo del navegador no tiene sentido en una app de escritorio
// (salvo en campos de texto, donde permite copiar y pegar).
window.addEventListener("contextmenu", (e) => {
  const target = e.target as HTMLElement | null;
  if (!target?.closest("input, textarea, [contenteditable]")) e.preventDefault();
});

createApp(App).use(createPinia()).mount("#app");
