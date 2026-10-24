# Formato de proyecto `.astra`

Un proyecto es un archivo JSON UTF-8 con sangría, legible y comparable con `diff`.
Las claves usan `camelCase`.

## Estructura (versión 4)

```jsonc
{
  "format": "astra-project",        // identifica el archivo
  "formatVersion": 4,               // versión de esta estructura
  "id": "3f0c…",                    // UUID del proyecto (cambia al duplicar)
  "name": "Viaje a Lisboa",
  "createdAt": "2026-10-23T00:51:00Z",
  "modifiedAt": "2026-10-23T01:20:00Z",
  "appVersion": "0.1.0",            // versión de Astra que lo guardó
  "settings": {
    "width": 1920, "height": 1080,
    "frameRate": { "num": 30000, "den": 1001 },   // fracción exacta (29,97)
    "sampleRate": 48000, "audioChannels": 2
  },
  "media": [
    {
      "id": "…", "name": "Atardecer.mp4",
      "path": "C:\\Vídeos\\Atardecer.mp4",       // ruta absoluta del original
      "relativePath": "..\\Vídeos\\Atardecer.mp4", // respecto a la carpeta del proyecto
      "kind": "video",                             // video | audio | image
      "fingerprint": { "size": 401814, "hash": "32 hex" },
      "info": { /* metadatos de FFprobe, ver MediaInfo */ },
      "binId": null, "favorite": false,
      "importedAt": "…"
    }
  ],
  "bins": [ { "id": "…", "name": "Planos", "parentId": null } ],
  "collections": [ { "id": "…", "name": "Para el corte", "mediaIds": ["…"] } ],
  "luts": [                         // opcional: LUT 3D importadas (archivos .cube; se guardan por ruta, como los medios)
    { "id": "…", "name": "Cine cálido", "path": "C:\\LUTs\\Cine cálido.cube",
      "relativePath": "..\\LUTs\\Cine cálido.cube", "fingerprint": { "size": 1048576, "hash": "32 hex" } }
  ],
  "timeline": {
    "tracks": [                     // de abajo arriba: la última pista de vídeo se ve encima
      {
        "id": "…", "kind": "video", "name": "Vídeo 1",
        "locked": false, "hidden": false, "muted": false, "height": "normal",
        "volume": 0.5,              // opcional: ganancia de toda la pista (1 si se omite)
        "solo": true,               // opcional: con alguna pista en solo, solo suenan esas
        "clips": [
          {
            "id": "…",
            "source": { "type": "media", "mediaId": "…" },
            "start": 0,               // posición en fotogramas del proyecto (entero)
            "duration": 120,          // duración en fotogramas del proyecto
            "sourceInUs": 2500000,    // punto de entrada en el medio, en microsegundos
            "speed": 1.0,
            "linkId": "…",            // opcional: clips enlazados (vídeo + su audio separado)
            "enabled": true, "muted": false,
            "audioDetached": false,   // el audio del vídeo se ha separado a otra pista
            "volume": 1.0,            // ganancia lineal (0–4, es decir, hasta +12 dB)
            "audioFadeIn": 15,        // fundidos de sonido en fotogramas (opcionales)
            "audioFadeOut": 15,
            "look": {                 // aspecto (se omite todo lo que tenga su valor neutro)
              "fit": "cover",         // contain | cover | stretch
              "transform": { "x": 0.1, "y": 0, "scale": 1.2, "rotation": 5, "flipH": false, "flipV": false },
              "opacity": 0.9,
              "fadeIn": 10, "fadeOut": 10,
              "color": { "brightness": 1.05, "contrast": 1.1, "saturation": 1.2, "temperature": 0.2,
                         "tint": 0, "hue": 0, "sepia": 0, "blur": 0, "vignette": 0.3 },
              "animIn": { "kind": "slideLeft", "frames": 15 },
              "animOut": { "kind": "fade", "frames": 10 },
              "mask": { "shape": "ellipse", "cx": 0.5, "cy": 0.5, "width": 0.6, "height": 0.6,
                        "feather": 0.1, "invert": false },  // fracciones del propio clip
              "crop": { "left": 0.1, "top": 0, "right": 0.1, "bottom": 0 },  // bordes recortados (fracciones del clip)
              "blend": "screen",      // normal | multiply | screen | overlay | darken | lighten | add | difference | softLight
              "chroma": { "color": "#00ff00", "similarity": 0.4, "softness": 0.1, "spill": 0.5 },
              "lut": { "id": "…", "intensity": 0.8 },  // LUT del proyecto: tras la clave y antes del color
              "keyframes": {          // fotogramas clave por propiedad (relativos al inicio del clip)
                "x": [ { "frame": 0, "value": -0.25 }, { "frame": 60, "value": 0.25, "ease": "linear" } ],
                "volume": [ { "frame": 0, "value": 1 }, { "frame": 30, "value": 0.25 } ]
              }                       // propiedades: x, y, scale, rotation, opacity, volume
            },
            "freeze": false,          // fotograma congelado (muestra siempre sourceInUs, sin sonido)
            "eq": "voice"             // opcional: voice | bassBoost | bassCut | treble | radio
          },
          {
            "id": "…",
            "source": { "type": "text", "text": {
              "content": "Un día en Lisboa", "font": "Playfair Display", "bold": false, "italic": true,
              "size": 0.1,            // fracción de la altura del cuadro
              "color": "#ffffff", "align": "center", "lineHeight": 1.15, "letterSpacing": 0,
              "outline": 0, "outlineColor": "#000000", "shadow": true, "shadowColor": "#000000",
              "background": false, "backgroundColor": "#000000", "backgroundOpacity": 0.6,
              "reveal": { "kind": "typewriter", "frames": 45 }   // opcional: typewriter | words | lines
            } },
            "start": 0, "duration": 150
          },
          {
            "id": "…",
            // Fondo de color o degradado del tamaño del cuadro (interpolado en sRGB).
            // linear: como linear-gradient(<angle>deg, color, color2) de CSS (0 = hacia arriba);
            // radial: como radial-gradient(circle farthest-corner, color, color2).
            "source": { "type": "fill", "fill": { "kind": "linear", "color": "#ff7a59", "color2": "#8b3fb8", "angle": 160 } },
            "start": 0, "duration": 150
          }
        ],
        "transitions": [            // entre dos clips seguidos de la pista, centradas en el corte; en las pistas
                                    // de audio son fundidos cruzados de potencia constante (siempre "dissolve")
          { "id": "…", "left": "…", "right": "…", "kind": "dissolve", "frames": 30 }
        ]
      }
    ],
    "markers": [ { "id": "…", "frame": 90, "name": "", "color": "#f5a524" } ]
  }
}
```

Las posiciones son fotogramas enteros del proyecto para que no haya errores de redondeo
acumulados; el punto de entrada en el medio va en microsegundos porque cada medio puede
tener su propia frecuencia (o una variable). Si cambia la frecuencia del proyecto, la línea
de tiempo se reescala conservando los tiempos reales. Tras cada edición se comprueban las
invariantes (sin solapes en una pista, sin salirse del medio, tipos de pista correctos).

La versión 1 no tenía `timeline`; la migración `v1 → v2` añade una línea de tiempo vacía
con una pista de vídeo y una de audio. La versión 3 añade el aspecto de los clips, los
textos, las transiciones, la velocidad editable y los fundidos de sonido; todos tienen
valores neutros por defecto, así que la migración `v2 → v3` no cambia nada (la subida de
versión impide que una Astra antigua abra el proyecto y pierda esos datos al guardar).
La versión 4 añade fotogramas clave, recorte, modos de fusión, clave de color, volumen y
solo de pista, ecualización, aparición de textos y clips de fondo (`"type": "fill"`); también
son opcionales y neutros, y la migración `v3 → v4` tampoco cambia nada.

Los fotogramas clave (`ease`: `smooth` por omisión, `linear` o `hold`) van en fotogramas
relativos al inicio del clip y siguen al contenido al recortar, dividir o cambiar la
velocidad. Pueden quedar fuera del clip (p. ej. tras recortarlo): siguen marcando la curva.
Con fotogramas clave, el valor fijo de esa propiedad (`transform.x`, `opacity`, `volume`…)
deja de usarse.

Los desplazamientos (`x`, `y`) son fracciones del ancho y del alto del cuadro, y los
tamaños de texto y desenfoque, fracciones de su altura: un proyecto se ve igual al
exportarlo a cualquier resolución.

## Garantías

- **Nunca se modifican los originales**: el proyecto solo guarda rutas y metadatos.
- **Guardado atómico**: se escribe un temporal, se fuerza a disco y se renombra; la versión
  anterior queda como `proyecto.astra.bak`.
- **Reparación al abrir**: carpetas inexistentes, ciclos o colecciones con medios borrados se
  corrigen y se registran, en lugar de impedir la apertura.
- **Medios ausentes**: no se eliminan nunca. Se intenta la ruta relativa (carpeta del proyecto
  movida) verificando la huella; si no, se avisa y se ofrece reubicarlos.

## Versiones y migraciones

`crates/astra-core/src/project/format.rs`:

1. Incrementa `CURRENT_FORMAT_VERSION`.
2. Añade una función `fn(serde_json::Value) -> Result<Value>` al final de `MIGRATIONS` que
   convierta la versión anterior en la nueva trabajando sobre el JSON sin tipar.
3. Añade una prueba con un archivo real de la versión anterior.

Una comprobación en tiempo de compilación obliga a que haya exactamente una migración por
versión. Un proyecto de una versión **más nueva** que la aplicación no se abre: se muestra
`project_too_new` pidiendo actualizar Astra, para no perder datos que no entiende.

## Recursos derivados (fuera del proyecto)

En `%LOCALAPPDATA%\com.jgr-ry.astra-video-editor\cache\media-cache\`:

| Carpeta | Contenido |
| --- | --- |
| `thumbnails/<hash>.jpg` | Miniatura (480 px de ancho) |
| `waveforms/<hash>.awf` | Forma de onda: `AWF1`, u32 picos/s (LE), u64 número de picos (LE), pares (mín, máx) en i8 |
| `proxies/<hash>.mp4\|webm\|m4a\|png` | Copia ligera para previsualizar (máx. 720 p) |

Los **medios procesados** (clips invertidos o sin ruido) no son recursos derivados: son
medios del proyecto, en la carpeta `<proyecto> - medios procesados` junto al archivo
`.astra` (o en `%LOCALAPPDATA%\…\medios procesados\<id del proyecto>\` si el proyecto
aún no se ha guardado). «Recopilar medios» los copia como cualquier otro.

Las copias de recuperación están en `%LOCALAPPDATA%\…\recovery\<id>.astra` con su ficha `<id>.json`.
