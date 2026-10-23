# Licencias de terceros

Resumen de las dependencias que se distribuyen con Astra y sus obligaciones.
Revisa esta lista al añadir o actualizar dependencias.

## FFmpeg (LGPL 2.1 o posterior)

Astra ejecuta `ffmpeg.exe` y `ffprobe.exe` como procesos independientes. El instalador
incluye la **compilación LGPL «shared»** de [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds)
descargada por `scripts/fetch-ffmpeg.ps1`.

Obligaciones al distribuir:

- Incluir el texto de la licencia (el script copia `FFMPEG-LICENSE.txt` junto a los binarios).
- Indicar qué versión se distribuye y ofrecer el código fuente correspondiente (enlace a la
  versión exacta en el repositorio de FFmpeg/BtbN en la página de descargas y en «Acerca de»).
- No usar una compilación **GPL** (incluiría x264/x265 y obligaría a publicar Astra bajo GPL).
- Si se modifica FFmpeg, publicar esas modificaciones.

Consecuencias técnicas de usar LGPL: no hay `libx264`/`libx265`. Para H.264/H.265 Astra usa
los codificadores por hardware o del sistema (`h264_mf`/`hevc_mf` de Media Foundation, NVENC,
Quick Sync, AMF) y `libopenh264` o VP9/AV1 como alternativa por software.

### Patentes de códecs

H.264, H.265/HEVC y AAC están cubiertos por patentes gestionadas por pools (Via LA, Access
Advance). Usar los codificadores de Windows (Media Foundation) o de los fabricantes de GPU
traslada normalmente esa cobertura a la licencia del sistema o del controlador; antes de
comercializar Astra conviene una revisión legal. AV1, VP9 y Opus están libres de regalías.

## Dependencias de la aplicación

| Componente | Licencia | Uso |
| --- | --- | --- |
| Tauri y plugins (dialog, opener, log) | MIT / Apache-2.0 | Ventana, diálogos, registro |
| WebView2 Runtime | Microsoft (redistribuible) | Motor de la interfaz |
| Vue, Pinia | MIT | Interfaz |
| Lucide (`@lucide/vue`) | ISC | Iconos |
| Geist (`@fontsource-variable/geist`) | SIL OFL 1.1 | Tipografía |
| serde, serde_json, uuid, chrono, thiserror, log, parking_lot | MIT / Apache-2.0 | Núcleo |
| xxhash-rust | BSL-1.0 | Huellas de archivos |
| fs4 | MIT / Apache-2.0 | Espacio libre en disco |
| rustybuzz | MIT | Composición tipográfica de los textos (kerning, ligaduras) |
| ab_glyph | Apache-2.0 | Rasterizado de los glifos |
| png | MIT / Apache-2.0 | Imágenes de vista previa de los textos |
| tiny_http (solo pruebas) | MIT / Apache-2.0 | Servidor del arnés de pruebas |

### Fuentes incluidas en los títulos

Todas con la **SIL Open Font License 1.1**, que permite incluirlas y distribuirlas
con la aplicación (no se venden por separado). Se obtuvieron de Google Fonts a través
de los paquetes `@expo-google-fonts/*` y están en `crates/astra-core/fonts/`.

| Familia | Autores |
| --- | --- |
| Inter | Rasmus Andersson |
| Montserrat | Julieta Ulanovsky y colaboradores |
| Playfair Display | Claus Eggers Sørensen |
| Oswald | Vernon Adams, Kalapi Gajjar, Cyreal |
| Bebas Neue | Ryoichi Tsunekawa (Dharma Type) |
| Caveat | Pablo Impallari |

Solo para desarrollo y pruebas (no se distribuyen): Vite, Vitest, Playwright, TypeScript,
vue-tsc, tempfile (MIT/Apache-2.0).

Para generar el listado completo antes de publicar una versión:

```powershell
cargo install cargo-about; cargo about generate about.hbs > THIRD-PARTY.html
pnpm licenses list --prod
```
