# Astra Video Editor

Editor de vídeo de escritorio para Windows 10/11. Interfaz propia, procesamiento
100 % local y una base técnica pensada para crecer hasta un editor profesional.

## Estado

| Fase | Contenido | Estado |
| --- | --- | --- |
| 1. Fundación | Proyectos, biblioteca multimedia, análisis con FFmpeg, miniaturas, formas de onda, proxies, previsualización, autoguardado y recuperación | Hecha |
| 2. Edición real | Línea de tiempo multipista, recorte, división, ripple, deshacer | Hecha |
| 3. Exportación | Render con FFmpeg, perfiles, progreso y cancelación | Hecha |
| 4. Herramientas creativas | Transformaciones, transiciones, efectos, títulos, audio, color | Hecha |
| 5. Funciones avanzadas | Máscaras, subtítulos, herramientas automáticas locales | Hecha |
| 6. Estabilización | Instalador, integración continua, actualizaciones, ayuda y guía de uso | Hecha |
| 7. Profesional | Fotogramas clave, 32 transiciones, modos de fusión, croma, destinos de exportación, audio por pista, revisión de errores | Hecha |

## Qué hace ya

- **Proyectos** `.astra`: crear desde plantillas (Full HD, 4K, vertical, cuadrado…),
  abrir, guardar, guardar como, duplicar, recientes y apertura con doble clic.
- **Guardado seguro**: escritura atómica con copia `.bak`; un corte de luz no corrompe el proyecto.
- **Autoguardado y recuperación**: copias de recuperación periódicas que se ofrecen tras un cierre inesperado.
- **Biblioteca**: importar archivos o carpetas (también arrastrando), carpetas anidadas,
  colecciones, favoritos, búsqueda sin tildes, filtros, orden natural, cuadrícula o lista.
- **Análisis real** con FFprobe: códecs, resolución, rotación de móviles, HDR, profundidad
  de color, frecuencia de fotogramas variable, pistas de audio.
- **Recursos en segundo plano** con progreso y cancelación: miniaturas, formas de onda y
  proxies de previsualización (con codificación por hardware si el equipo la admite).
- **Medios ausentes**: aviso al abrir, reubicación automática si se movió la carpeta,
  búsqueda en una carpeta y verificación por huella del contenido.
- **Recopilar medios** en una carpeta junto al proyecto, sin tocar los originales.
- **Monitor de previsualización**: reproducción, código de tiempo por fotograma, avance
  fotograma a fotograma, J/K/L, velocidades, ajustar/rellenar/100 %, zonas seguras,
  pantalla completa; si un formato no se reproduce, pasa solo a un proxy.
- **Línea de tiempo multipista**: añadir con un clic (`+` en la miniatura) o arrastrando,
  mover entre pistas, recortar bordes (Ctrl = ripple), edición rodante (Alt en un corte),
  deslizar el contenido (Alt en el clip), dividir (S / Ctrl+B), borrar con o sin cierre de
  hueco, copiar/pegar/duplicar, imán con guía, selección por lazo, marcadores, rango de
  entrada/salida (I/O), pistas con bloqueo, ocultar y silencio, y tiras de fotogramas y
  formas de onda dentro de cada clip.
- **Audio de los clips**: el vídeo lleva su audio y se puede separar a su propia pista
  (enlazado); volumen por clip en dB, hasta +12 dB; volumen y solo por pista; ecualizador
  con preajustes (mejorar voz, graves, agudos, radio) y **bajar la música con la voz**
  automáticamente.
- **Monitor de programa**: reproduce la secuencia con cortes sin saltos (los siguientes
  clips se precargan), corrige la deriva y respeta capas y transparencia.
- **Títulos y rótulos**: diez plantillas (título, elegante, impacto, rótulo inferior,
  subtítulo, manuscrito, máquina de escribir, palabra a palabra, capítulo, créditos) con seis tipografías incluidas, contorno,
  sombra, caja de fondo, alineación, interlineado y espaciado, y aparición letra a letra,
  palabra a palabra o línea a línea.
- **Fondos** de color liso o degradado (lineal con ángulo, o radial), con ocho
  preajustes; se colocan detrás de todo y se editan en el inspector.
- **59 transiciones**, con las dinámicas de los editores de móvil: barridos con desenfoque
  de movimiento, rebotes, estirar, voltear, zoom de impacto y zoom con giro; efectos (fallo
  digital, aberración cromática, sacudida, fuga de luz, quemado de película); fundidos
  (encadenado, a negro, a blanco, desenfocado, destello); cortinillas (laterales, diagonal,
  reloj, persianas, barras, cortinillas de borde suave); formas (iris, iris suave, rombo, estrella, corazón, hexágono, cruz, caja, abrir); movimiento (empujar, deslizar,
  barrido rápido) y zoom y giro. Se arrastran al corte, se editan en el inspector y se pueden
  **aplicar a todos los cortes** de una vez.
- **Fotogramas clave** de posición, escala, giro, opacidad y volumen, con curva suave,
  lineal o mantener; se crean con el rombo de cada propiedad o arrastrando en el monitor, y
  se marcan sobre el clip.
- **Modos de fusión** (multiplicar, trama, superponer, luz suave, oscurecer, aclarar, sumar,
  diferencia) y **clave de color (croma)** para quitar un fondo verde o azul, con tolerancia,
  borde suave y eliminación del reflejo.
- **Composición**: encuadre (ajustar, rellenar, estirar), posición, escala, rotación,
  volteo y opacidad; también arrastrando el clip directamente en el monitor, con imán al
  centro.
- **Color y efectos**: doce filtros con vista previa, **LUT 3D** (.cube, con intensidad;
  la misma interpolación trilineal en WebGL y en la exportación), ajustes de brillo,
  contraste, saturación, temperatura, matiz, tono y sepia, **ruedas de color** de etalonaje
  (sombras, medios tonos y luces), desenfoque y viñeta.
- **Efectos de vídeo** que duran todo el clip (temblor, fallo digital, aberración, pulso de
  zoom, latido, desenfoque pulsante, parpadeo, flotar, balanceo), con intensidad y rapidez.
- **Animaciones** de entrada y salida (aparecer, deslizar, zoom, girar, rebote, desenfocar,
  balanceo, caída, deslizar con desenfoque, estirar, voltear, remolino, temblor, fallo
  digital) con miniaturas animadas, Ken Burns y fundidos.
- **Velocidad** de 0,1× a 16× manteniendo el tono del sonido, y **curvas de velocidad**
  (montaje, héroe, bala, salto, entrada y salida rápidas, frenar, acelerar) que aceleran y
  frenan el clip sin cambiar su duración, con el tono siguiendo a la velocidad; fundidos de sonido y
  **fundidos cruzados** de potencia constante entre clips de audio, y **efectos de voz**
  (eco, habitación y sala grande; la sala es una convolución por bloques en el dominio de
  la frecuencia, la misma respuesta al impulso que usa la vista previa).
- **Máscaras** rectangulares y elípticas con borde suavizado e inversión, y **recorte** de los bordes.
- **Congelar fotograma**, **capturar fotograma** como PNG (se añade a la biblioteca) y
  **medidor de nivel** de audio en el monitor.
- **Subtítulos**: importar SRT o WebVTT como textos editables y exportarlos como SRT.
- **Herramientas automáticas** (todo en el equipo, con FFmpeg): normalizar el volumen a
  una sonoridad objetivo (EBU R128), quitar silencios cerrando los huecos, **marcar el
  ritmo** de una canción (tempo y pulsos detectados en el equipo) para cortar a tiempo, dividir un
  vídeo por cambios de plano, **reducir el ruido** de fondo (midiendo antes el nivel del
  ruido) e **invertir** un clip (imagen y sonido). Cada una se deshace en un paso; las dos
  últimas crean una copia procesada y nunca tocan el original.
- La vista previa y la exportación usan las mismas fórmulas, comprobadas con pruebas.
- **Inspector del clip** con pestañas Texto, Fondo, Vídeo, Color y Audio.
- **Composición** de un clic (imagen en imagen en las cuatro esquinas, pantalla dividida) y
  **copiar y pegar efectos** de un clip a otros (Ctrl+Alt+C / Ctrl+Alt+V).
- **Exportación** con destinos de un clic (YouTube, redes sociales, WhatsApp o correo,
  seguir editando, solo audio): MP4 (H.264 o HEVC), WebM (VP9), MOV (ProRes 422) y solo audio (M4A,
  MP3, WAV); resoluciones con la proporción del proyecto, tres niveles de calidad,
  codificación por hardware (NVENC, Quick Sync, AMF, Media Foundation) si el equipo la
  admite, exportar solo el tramo de entrada a salida, tamaño estimado y comprobación de
  espacio libre, progreso real con tiempo restante, cancelación, cola (una exportación
  tras otra) y escritura en un archivo temporal que solo sustituye al final cuando está
  completo. Nunca permite sobrescribir un original.
- **Deshacer y rehacer** fiables de todas las operaciones de la biblioteca y la edición.
- **Ayuda integrada**: primeros pasos, lista de atajos (F1) y comprobación manual de
  actualizaciones. Sin telemetría: Astra solo se conecta a internet cuando lo pides.

Astra **nunca modifica** los archivos originales.

## Desarrollo

Requisitos: Windows 10/11 con WebView2, [Rust](https://rustup.rs) 1.85+, Node 22+, pnpm 10 y FFmpeg.

```powershell
pnpm install
powershell -ExecutionPolicy Bypass -File scripts/fetch-ffmpeg.ps1   # FFmpeg LGPL para la app
pnpm app:dev                                                        # app con recarga en caliente
pnpm app:build                                                      # instalador NSIS/MSI en target/release/bundle
```

Pruebas:

```powershell
pnpm test:core   # núcleo en Rust, con medios reales generados por FFmpeg
pnpm test        # lógica de la interfaz (Vitest)
pnpm test:e2e    # interfaz en Chromium con datos reales del núcleo (Playwright)
pnpm typecheck
```

Publicar una versión: sube la versión en `package.json`, `src-tauri/tauri.conf.json` y
`Cargo.toml`, compila con `pnpm app:build` y sube los instaladores de `target/release/bundle` a
una Release con la etiqueta `vX.Y.Z`. También se puede lanzar a mano «Publicar versión» en
GitHub Actions, que deja un borrador.

## Documentación

- [Guía de uso](docs/USER_GUIDE.md): cómo hacer un vídeo de principio a fin.

- [Arquitectura](docs/ARCHITECTURE.md): módulos, flujo de datos, decisiones y riesgos.
- [Formato de proyecto](docs/PROJECT_FORMAT.md): estructura de `.astra`, versiones y migraciones.
- [Licencias de terceros](docs/LICENSES.md): FFmpeg y dependencias, obligaciones de distribución.

## Licencia

© 2026 JoseGR. Todos los derechos reservados: puedes instalarla y usarla gratis, pero no copiar ni
repartir su código. Ver [LICENSE](LICENSE).
