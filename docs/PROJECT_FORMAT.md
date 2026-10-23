# Formato de proyecto `.astra`

Un proyecto es un archivo JSON UTF-8 con sangría, legible y comparable con `diff`.
Las claves usan `camelCase`.

## Estructura (versión 1)

```jsonc
{
  "format": "astra-project",        // identifica el archivo
  "formatVersion": 1,               // versión de esta estructura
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
  "collections": [ { "id": "…", "name": "Para el corte", "mediaIds": ["…"] } ]
}
```

La línea de tiempo se añadirá en la fase 2 como campo nuevo (`timeline`). Los campos
nuevos con valor por defecto no requieren migración: los proyectos antiguos se abren igual.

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

Las copias de recuperación están en `%LOCALAPPDATA%\…\recovery\<id>.astra` con su ficha `<id>.json`.
