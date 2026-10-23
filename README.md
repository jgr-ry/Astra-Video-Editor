# Astra Video Editor

Editor de vídeo de escritorio para Windows 10/11. Interfaz propia, procesamiento
100 % local y una base técnica pensada para crecer hasta un editor profesional.

## Estado

| Fase | Contenido | Estado |
| --- | --- | --- |
| 1. Fundación | Proyectos, biblioteca multimedia, análisis con FFmpeg, miniaturas, formas de onda, proxies, previsualización, autoguardado y recuperación | Hecha |
| 2. Edición real | Línea de tiempo multipista, recorte, división, ripple, deshacer | En desarrollo |
| 3. Exportación | Render con FFmpeg, perfiles, progreso y cancelación | Pendiente |
| 4. Herramientas creativas | Transformaciones, transiciones, efectos, títulos, audio, color | Pendiente |
| 5. Funciones avanzadas | Máscaras, subtítulos, IA local opcional | Pendiente |
| 6. Estabilización | Instalador, actualizaciones, documentación de usuario | Pendiente |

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
- **Deshacer y rehacer** fiables de todas las operaciones de la biblioteca.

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

## Documentación

- [Arquitectura](docs/ARCHITECTURE.md): módulos, flujo de datos, decisiones y riesgos.
- [Formato de proyecto](docs/PROJECT_FORMAT.md): estructura de `.astra`, versiones y migraciones.
- [Licencias de terceros](docs/LICENSES.md): FFmpeg y dependencias, obligaciones de distribución.
