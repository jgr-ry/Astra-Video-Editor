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
cambios de una importación se agrupan en un solo paso. Cada edición de la línea de tiempo
es un paso con nombre («Dividir», «Mover clips»…). Si los proyectos crecen mucho se
pasará a comandos con diferencias.

**Ediciones como operaciones del núcleo.** La línea de tiempo se edita solo con
`TimelineOp` (`timeline/ops.rs`): añadir, mover, recortar, dividir, borrar con ripple,
rodar, deslizar, pegar, separar audio, pistas y marcadores. La interfaz calcula la vista
previa del arrastre (con la misma lógica de límites, `lib/timeline.ts`) y envía una sola
operación al soltar; el núcleo la aplica, normaliza y valida las invariantes, y devuelve
la instantánea. Una operación inválida se rechaza sin tocar el proyecto.

**Autoguardado que no sobrescribe.** Las copias de recuperación van a la carpeta de
datos de la app; el archivo del usuario solo cambia cuando él guarda.

**Previsualización.** El reproductor de WebView2 (Chromium) reproduce H.264,
VP8/VP9, AV1, AAC, Opus, MP3, FLAC y WAV. `media/support.rs` decide si un medio
necesita proxy (ProRes, DNxHD, H.264 de 10 bits, AC-3, PCM en MOV…); si un formato
«probable» (HEVC, MKV) falla en el equipo, la interfaz pasa sola al proxy.

**Monitor de programa** (`ProgramView.vue`). Cada clip visible o audible tiene su
elemento multimedia; los que empiezan en los próximos 2 s se precargan ya situados en su
punto de entrada, de modo que los cortes no esperan a cargar. Un reloj maestro
(`requestAnimationFrame`) avanza el cabezal y corrige la deriva de cada elemento
(> 150 ms). Las capas de vídeo se encajan («contain») sobre negro respetando la
transparencia, que es la misma regla que aplicará la exportación. El audio pasa por
Web Audio (un nodo de ganancia por clip y un bus maestro con analizador), lo que permite
ganancias de hasta +12 dB como en el render.

**Exportación** (`render/`). Un compositor en Rust: un proceso de FFmpeg por clip
decodifica su tramo a fotogramas RGBA ya escalados y en la frecuencia del proyecto
(arrancan unos fotogramas antes de hacer falta), Rust compone las capas con las mismas
reglas que la vista previa (`render/plan.rs` replica `videoLayersAt`/`audibleClipsAt`) y
otro proceso de FFmpeg codifica lo que recibe por la entrada estándar. El audio se mezcla
antes, clip a clip, en un archivo de muestras f32 (no en memoria, para secuencias largas),
con la ganancia de cada clip y el mono a nivel completo en ambos canales como en Web
Audio. Se escribe en `.<nombre>.astra-parcial.<ext>` junto al destino y se renombra al
terminar; cancelar mata todos los procesos y borra los temporales. Las exportaciones
comparten un turno único (cola). Tener la composición en código propio (y no en un
`filter_complex` gigante) permite que transformaciones, fotogramas clave, transiciones y
efectos se calculen igual en la vista previa y en el resultado.

Rendimiento medido (2 núcleos, sin GPU, x264 «medium»): 1080p30 a ~18 fps; con
codificación por hardware el límite pasa a ser la decodificación.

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
  `tests/export.rs` exporta de verdad y comprueba con FFprobe y comparando píxeles: número
  exacto de fotogramas, capas encajadas y superpuestas, etiquetas BT.709, mezcla con ganancia,
  tramos, VP9/Opus, ProRes 4:2:2 10 bits, cancelación sin restos y validaciones.
- `pnpm test`: lógica pura de la interfaz (código de tiempo, filtros, formas de onda).
- `pnpm test:e2e`: la interfaz real en Chromium (motor de WebView2) con el **núcleo real**:
  `e2e/harness.ts` sustituye el puente IPC de Tauri por llamadas HTTP a
  `crates/astra-core/examples/harness_server.rs`, que ejecuta los mismos métodos de
  `Editor` que los comandos de Tauri y abre una copia limpia del proyecto de pruebas en
  cada carga. Comprueba biblioteca, reproducción, fotograma a fotograma, encuadre, guías,
  selección, menús y la línea de tiempo (añadir, arrastrar, mover, recortar, dividir,
  deshacer, ripple, inspector y reproducción del programa).
