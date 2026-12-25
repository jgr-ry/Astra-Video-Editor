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
│ timeline/   Pistas, clips, estilo (Look), transiciones y TimelineOp          │
│ render/     Plan, compositor RGBA, capas, textos, preajustes y exportación   │
│ analysis.rs Sonoridad, silencios y cambios de plano · subtitles.rs SRT/VTT   │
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

**Transiciones.** `transition_frame` (Rust) y `transitionFrame` (TS) devuelven, para cada
lado, opacidad, desplazamiento, escala, estirado (escala distinta en horizontal y vertical),
giro, desenfoque, desenfoque de movimiento (gaussiano con desviación distinta en cada eje,
como `feGaussianBlur stdDeviation="x y"`) y separación de colores (rojo a la izquierda y azul
a la derecha, sumados en premultiplicado como los tres planos del filtro SVG), además de
máscaras (rectángulo, círculo, polígonos), fundidos de color y luces redondas fusionadas en
modo trama (`radial-gradient` + `mix-blend-mode: screen` en la vista previa). Los valores de
referencia se comprueban en las dos implementaciones.

**LUT 3D.** El núcleo lee el `.cube` (`render/lut.rs`) y lo cuantiza a 8 bits; la
vista previa recibe esa misma tabla y la sube como textura (las rebanadas de azul en una
cuadrícula), y el sombreador interpola rojo y verde con el filtro lineal de la textura y el
azul entre rebanadas: la misma interpolación trilineal, con los centros de celda en el
mismo sitio, que `Lut3d::sample`. El orden es el de la exportación: clave → LUT → color.

**Procesar en su sitio.** Lo que la vista previa no puede imitar en tiempo real (invertir,
reducir ruido) se procesa con FFmpeg en un archivo nuevo (`media/process.rs`): ProRes 422 +
PCM si hay imagen, WAV si no, con 2 s de margen a cada lado del clip. Ese archivo se añade a
la biblioteca y el clip lo usa (`TimelineOp::ReplaceSource`), todo en un solo paso de
deshacer; así la vista previa y la exportación siguen leyendo exactamente lo mismo. Al
invertir, la imagen se procesa por trozos (como mucho unos 400 MB de fotogramas en memoria)
que se unen en orden inverso sin recodificar.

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

**Estilo de clip (`Look`) y paridad.** Encuadre, transformación, opacidad, fundidos,
color, animaciones y máscara viven en `timeline/style.rs`. Las mismas fórmulas existen en
`src/lib/look.ts`: el color es una matriz 4×5 (balance de blancos → brillo → contraste →
saturación → matiz → sepia) que la vista previa aplica con `feColorMatrix` en sRGB y el
exportador con tablas por canal; viñeta, máscaras y transiciones usan la misma curva en
ambos lados. Las pruebas de Rust y de Vitest comparten valores de referencia, de modo que
un cambio en un lado sin el otro rompe las pruebas.

**Fotogramas clave.** `Look.keyframes` guarda, por propiedad (x, y, escala, giro, opacidad,
volumen), claves en fotogramas relativos al clip con su curva (`smooth`, `linear`, `hold`).
`eval_keys` (Rust) y `evalKeys` (TS) son la misma función. Las operaciones que mueven el
contenido respecto al inicio del clip (recortar por delante, rodar, dividir, velocidad,
cambio de frecuencia) desplazan o reescalan las claves. La exportación decodifica a la mayor
escala animada (hasta 2,5×) para que un zoom no pierda nitidez.

**Curvas de velocidad.** `timeline/speed.rs` (y `lib/speed.ts`, con valores de referencia
compartidos) define cada curva como una velocidad relativa en tramos rectos con media 1.
`Clip.speed_curve` guarda la curva y la ventana `[from, to]` que ocupa el clip; `speed` es la
media, así que el tramo de medio sigue siendo `duración × speed`. `Clip::source_at` da el
momento del medio en cada fotograma (con decimales) y `Clip::reshape` recorta un clip
conservando el contenido: al dividir o recortar, cada parte se queda con su ventana y su
nueva media. Al exportar se calcula, para cada fotograma de salida, el fotograma del medio que
se ve en su centro (lo mismo que hace el `<video>` de la vista previa) y un filtro `select` de
FFmpeg deja pasar solo esos, así los que la curva se salta no se escalan ni se copian. El
sonido pasa por un cambio de velocidad variable (`Varispeed`) que cambia el tono igual que
`preservesPitch = false`: interpola a velocidad normal o menor y, acelerado, promedia el tramo
de medio de cada muestra para que los agudos no se doblen. La ecualización de esos clips se
hace después, con los mismos biquads en Rust (`Biquad::coefficients`), como en la vista previa.

**Fusión y croma.** Los modos de fusión siguen las fórmulas de Compositing and Blending (lo
que hace `mix-blend-mode` en la vista previa). La clave de color es un «keyer» de diferencia
de color: `score = w · rgb` (1 en el color clave, 0 en los grises), alfa por rampa y
supresión del reflejo a lo largo del croma del color clave. Como necesita un `max`, la vista
previa la hace con un sombreador WebGL (`lib/chromaGl.ts`) en lugar de filtros SVG.

**Elementos multimedia reutilizables.** Un elemento conectado a Web Audio con
`createMediaElementSource` no se puede liberar; el monitor de programa los toma de un grupo
(`acquireElement`/`releaseElement`) y los devuelve parados y sin archivo.

**Textos.** Se rasterizan en el núcleo (rustybuzz para la composición tipográfica y
ab_glyph para el dibujo) con seis familias OFL incluidas. La vista previa muestra el PNG
del mismo rasterizador (`text_preview`, en caché), así que el título se ve igual en el
monitor y en el archivo exportado.

**Transiciones** (32) centradas en el corte. Cada lado puede desplazarse, escalarse, girar,
desenfocarse o recortarse por un rectángulo, un círculo o polígonos (persianas, reloj,
rombo, diagonal); la vista previa usa `clip-path` y `<clipPath>` SVG con los mismos polígonos. el clip saliente se prolonga la mitad de la
duración y el entrante empieza antes; si no hay material de sobra se congela el primer o
último fotograma.

**Herramientas automáticas** (`analysis.rs`). Se ejecutan como trabajos en segundo plano
con FFmpeg (`loudnorm` para la sonoridad EBU R128, `silencedetect`, y `select`+`showinfo`
para cambios de plano). El resultado se aplica como **una sola** operación de deshacer.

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
| Previsualizar con efectos en tiempo real | La vista previa compone con CSS/SVG en el motor de la WebView (acelerado por GPU) usando las mismas fórmulas que el compositor de exportación, comprobadas con valores de referencia compartidos. Si hiciera falta, el compositor de Rust podría entregar fotogramas a la vista. |
| Equipos lentos | Proxies de previsualización, precarga de los clips siguientes y exportación por hardware cuando existe. |
| Códecs no disponibles en todos los Windows (HEVC, AV1) | Detección real por equipo, proxies automáticos y mensajes claros. |
| Licencias de H.264/H.265 en la exportación | Codificadores por hardware del sistema (Media Foundation, NVENC, QSV, AMF) sin GPL; ver LICENSES.md. |
| Proyectos grandes (miles de medios) | Instantáneas completas por IPC hoy; si crece, enviar parches por revisión. |
| Linux/macOS | No son objetivo; el código evita supuestos de Windows salvo en `ffmpeg.rs` (sin ventana de consola). |

## Privacidad y seguridad

- Sin telemetría. La única conexión a internet es la de las actualizaciones (peticiones
  anónimas a GitHub desde Rust, `src-tauri/src/updates.rs`), que se puede desactivar, y los
  enlaces de ayuda. La interfaz no puede conectarse a nada (`connect-src` solo permite el
  IPC) y el permiso de abrir enlaces está limitado al repositorio del proyecto.
- Una actualización solo se instala si su instalador es de una versión publicada en este
  repositorio y su tamaño y SHA-256 son los que da GitHub. Por su cuenta, solo tras 5 minutos
  sin nadie en el equipo, sin nada a pantalla completa ni cámara o micrófono en uso, sin
  cambios sin guardar, sin trabajos en marcha y sin otra ventana del editor abierta. Un
  intento fallido no se repite solo.
- El protocolo `asset` empieza con el ámbito vacío; el núcleo solo autoriza los archivos
  de medios del proyecto abierto y la caché.
- Los originales nunca se abren para escritura; la exportación rechaza un destino que
  coincida con un medio del proyecto y escribe en un temporal que se renombra al final.
- El servidor de pruebas (`examples/harness_server.rs`) es un ejemplo de Cargo: no se
  compila en la aplicación ni se incluye en el instalador.

## Integración continua

`.github/workflows/ci.yml` ejecuta en cada cambio: Clippy sin avisos y pruebas del núcleo
con FFmpeg real, comprobación de tipos y Vitest, las pruebas de extremo a extremo en
Chromium y, en Windows, las pruebas del núcleo y la compilación de los instaladores NSIS y
MSI (con el FFmpeg LGPL). `release.yml` crea un borrador de versión con los instaladores al
publicar una etiqueta `v*`.

## Pruebas

- `cargo test -p astra-core`: unidad e integración con medios reales generados por FFmpeg
  (H.264, VP9, ProRes 29,97, frecuencia variable, rotación, WAV/MP3/FLAC, PNG y archivos dañados).
  `tests/export.rs` exporta de verdad y comprueba con FFprobe y comparando píxeles: número
  exacto de fotogramas, capas encajadas y superpuestas, etiquetas BT.709, mezcla con ganancia,
  tramos, VP9/Opus, ProRes 4:2:2 10 bits, cancelación sin restos y validaciones.
  `tests/creative_export.rs` comprueba transformaciones, color, transiciones, textos y
  velocidad en el archivo exportado; `tests/smart_tools.rs`, sonoridad, silencios y planos.
- `pnpm test`: lógica pura de la interfaz (código de tiempo, filtros, formas de onda,
  fórmulas de estilo, opciones de exportación y comparación de versiones).
- `pnpm test:e2e`: la interfaz real en Chromium (motor de WebView2) con el **núcleo real**:
  `e2e/harness.ts` sustituye el puente IPC de Tauri por llamadas HTTP a
  `crates/astra-core/examples/harness_server.rs`, que ejecuta los mismos métodos de
  `Editor` que los comandos de Tauri y abre una copia limpia del proyecto de pruebas en
  cada carga. Comprueba biblioteca, reproducción, fotograma a fotograma, encuadre, guías,
  selección, menús, la línea de tiempo (añadir, arrastrar, mover, recortar, dividir,
  deshacer, ripple, inspector y reproducción del programa), la exportación, títulos,
  transiciones, efectos, subtítulos y herramientas automáticas.
