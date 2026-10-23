# Arquitectura de Astra Video Editor

## Visión general

```
┌──────────────────────────── Ventana (WebView2) ─────────────────────────────┐
│  Vue 3 + TypeScript (src/)                                                  │
│  ┌──────────┐ ┌──────────────┐ ┌───────────┐ ┌──────────────┐                │
│  │Biblioteca│ │   Monitor    │ │ Inspector │ │Línea de tiempo│  componentes  │
│  └────┬─────┘ └──────┬───────┘ └─────┬─────┘ └──────┬───────┘                │
│       └──────── Pinia: project · jobs · app · ui · layout ──────┘            │
│                    │ lib/api.ts (invoke tipado)   ▲ eventos astra://*         │
└────────────────────┼──────────────────────────────┼──────────────────────────┘
                     ▼                              │
┌─────────────── src-tauri (capa fina) ─────────────┴──────────────────────────┐
│ commands.rs: envoltorios de Editor · sink.rs: eventos → ventana               │
│ protocolo asset: solo los archivos de medios del proyecto y la caché          │
└────────────────────┬─────────────────────────────────────────────────────────┘
                     ▼
┌──────────────────── crates/astra-core (sin interfaz) ────────────────────────┐
│ editor.rs   Fachada: proyectos, biblioteca, recursos, recuperación           │
│ session.rs  Proyecto abierto + historial deshacer/rehacer + estado de medios │
│ project/    Modelo, formato .astra, migraciones, plantillas                  │
│ media/      Análisis (ffprobe), huellas, miniaturas, ondas, proxies, relink  │
│ jobs.rs     Trabajos en segundo plano con progreso, cancelación y límites    │
│ ffmpeg.rs   Localización y ejecución de FFmpeg, detección de codificadores   │
│ recovery.rs · recent.rs · settings.rs                                        │
└────────────────────┬─────────────────────────────────────────────────────────┘
                     ▼
               ffmpeg.exe / ffprobe.exe (LGPL, procesos externos)
```

## Decisiones

**Tauri 2 + Rust + Vue.** Ejecutable pequeño, WebView2 nativo de Windows 11 y un
núcleo en Rust rápido y seguro. La interfaz web permite el nivel de acabado visual
que pide el producto; todo lo pesado ocurre en Rust.

**El núcleo no conoce la interfaz.** `astra-core` no depende de Tauri. Emite eventos a
través del trait `EventSink`. Así se prueba con `cargo test` usando medios reales y
cualquier lógica nueva entra primero en el núcleo, con pruebas.

**FFmpeg como proceso externo**, no enlazado. Un archivo dañado no puede tumbar la
aplicación (como mucho falla un proceso), cualquier operación se cancela matando el
proceso y la frontera de licencias es nítida (LGPL, sin componentes GPL).

**El proyecto es la única fuente de verdad.** Miniaturas, formas de onda y proxies son
recursos derivados en la caché, nombrados por la huella del archivo
(XXH3-128 del tamaño + primer y último MiB). Se comparten entre proyectos y se pueden
borrar sin perder nada.

**Deshacer por instantáneas.** Cada cambio guarda una copia del proyecto anterior
(máx. 100 pasos), de modo que deshacer restaura exactamente el estado previo. Los
cambios de una importación se agrupan en un solo paso. Con la línea de tiempo (fase 2)
se valorará pasar a comandos con diferencias si el tamaño lo requiere.

**Autoguardado que no sobrescribe.** Las copias de recuperación van a la carpeta de
datos de la app; el archivo del usuario solo cambia cuando él guarda.

**Previsualización.** Fase 1: el reproductor de WebView2 (Chromium) reproduce H.264,
VP8/VP9, AV1, AAC, Opus, MP3, FLAC y WAV. `media/support.rs` decide si un medio
necesita proxy (ProRes, DNxHD, H.264 de 10 bits, AC-3, PCM en MOV…); si un formato
«probable» (HEVC, MKV) falla en el equipo, la interfaz pasa sola al proxy.

## Concurrencia

- Los comandos de Tauri se ejecutan fuera del hilo de la interfaz; los costosos son `async`.
- Los trabajos de FFmpeg pesados (miniaturas, ondas, proxies) comparten un límite de
  concurrencia (la mitad de los núcleos, entre 1 y 4) para no saturar el equipo.
- La sesión está tras un `Mutex`; ningún proceso de FFmpeg se ejecuta con el cerrojo tomado.
- Un pánico dentro de un trabajo se captura y se informa como fallo del trabajo.

## Codificación por hardware

`EncoderCatalog::detect` lista los codificadores de FFmpeg y prueba de verdad cada
uno por hardware (NVENC, Quick Sync, AMF, Media Foundation) con una codificación de
5 fotogramas. Solo se usan los que funcionan en el equipo. Si no hay ninguno se usa
software (`libopenh264`/`libvpx-vp9` con la compilación LGPL).

## Riesgos técnicos y plan

| Riesgo | Plan |
| --- | --- |
| Previsualizar la línea de tiempo con efectos en tiempo real | Fase 2: reproducción de cortes con el reproductor nativo y caché de fotogramas. Fase 4: compositor en Rust (decodificación FFmpeg + wgpu) que entrega fotogramas a la vista; la exportación usará la **misma** cadena de efectos para que previsualización y resultado coincidan. |
| Códecs no disponibles en todos los Windows (HEVC, AV1) | Detección real por equipo, proxies automáticos y mensajes claros. |
| Licencias de H.264/H.265 en la exportación | Codificadores por hardware del sistema (Media Foundation, NVENC, QSV, AMF) sin GPL; ver LICENSES.md. |
| Proyectos grandes (miles de medios) | Instantáneas completas por IPC hoy; si crece, enviar parches por revisión. |
| Linux/macOS | No son objetivo; el código evita supuestos de Windows salvo en `ffmpeg.rs` (sin ventana de consola). |

## Pruebas

- `cargo test -p astra-core`: unidad e integración con medios reales generados por FFmpeg
  (H.264, VP9, ProRes 29,97, frecuencia variable, rotación, WAV/MP3/FLAC, PNG y archivos dañados).
- `pnpm test`: lógica pura de la interfaz (código de tiempo, filtros, formas de onda).
- `pnpm test:e2e`: la interfaz real en Chromium (motor de WebView2), con la instantánea
  generada por el núcleo; comprueba reproducción, fotograma a fotograma, encuadre, guías,
  selección y menús. Solo se sustituye el puente IPC (`e2e/harness.ts`).
