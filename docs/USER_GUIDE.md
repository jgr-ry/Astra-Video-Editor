# Guía de uso de Astra Video Editor

Esta guía explica cómo hacer un vídeo de principio a fin y dónde está cada herramienta.
Para ver todos los atajos dentro de la aplicación, pulsa **F1**.

## 1. Crear un proyecto

1. Abre Astra y pulsa **Nuevo proyecto**.
2. Escribe un nombre y elige el formato:
   - **Full HD 16:9** (1920×1080): YouTube y televisión;
   - **4K UHD**: máxima calidad;
   - **Vertical 9:16**: TikTok, Reels y Shorts;
   - **Cuadrado 1:1**: publicaciones de Instagram.
3. Elige dónde guardarlo. El proyecto es un archivo `.astra`. Haz doble clic en él para abrirlo.

Astra guarda una copia de recuperación cada pocos minutos (puedes cambiar el intervalo en
**Editar → Preferencias → Proyectos**). Si el equipo se apaga de golpe, al volver a abrir
Astra te ofrecerá recuperar el trabajo.

## 2. Importar tus archivos

- Arrastra vídeos, fotos, música o carpetas enteras a la ventana.
- O usa **Archivo → Importar medios** (Ctrl+I) o **Importar carpeta**.

Astra **nunca modifica tus archivos originales**: solo los lee. Si un formato no se puede
reproducir con fluidez (por ejemplo ProRes o vídeo de 10 bits), Astra prepara una copia
ligera para la vista previa. La exportación siempre usa el original a calidad completa.

En la biblioteca puedes crear carpetas, marcar favoritos (estrella), buscar y filtrar por
tipo. Si mueves los archivos de sitio, Astra te avisa al abrir el proyecto y te ayuda a
encontrarlos. **Archivo → Recopilar medios** copia todo lo que usa el proyecto a una
carpeta junto a él, ideal para llevarlo a otro equipo.

## 3. Montar en la línea de tiempo

- Pulsa **+** en una miniatura para añadirla donde está el cabezal, o arrástrala a una pista.
- Arrastra un clip para moverlo (también a otra pista). El **imán** lo pega a los cortes y al
  cabezal; pulsa **N** para activarlo o desactivarlo, o mantén **Alt** mientras arrastras.
- **Recortar**: arrastra el borde izquierdo o derecho de un clip. Con **Ctrl**, lo que viene
  detrás se desplaza para no dejar huecos.
- **Dividir**: coloca el cabezal y pulsa **S**.
- **Borrar**: **Supr** deja el hueco; **Mayús+Supr** lo cierra.
- **Deshacer**: Ctrl+Z, siempre, para cualquier cambio.

Trucos de montaje:

- **Alt + arrastrar un corte** entre dos clips mueve el corte sin cambiar la duración total.
- **Alt + arrastrar un clip** cambia qué parte del vídeo se ve, sin moverlo.
- **I** y **O** marcan la entrada y la salida para exportar solo un tramo.
- **M** añade un marcador.
- Clic derecho sobre un clip: separar el audio, congelar fotograma, dividir por cambios de plano…

Las pistas se pueden bloquear (candado), ocultar (ojo), silenciar (altavoz) y poner en
**solo** (botón **S**: solo suenan las pistas en solo) desde su cabecera. Con clic derecho
sobre la cabecera puedes cambiar el **volumen de toda la pista**.

## 4. Títulos, transiciones y efectos

En la parte superior izquierda, junto a **Medios**, hay tres pestañas más:

- **Títulos**: arrastra una plantilla a la línea de tiempo. Haz clic en el título para cambiar
  el texto, la tipografía, el color, el contorno, la sombra o la caja de fondo en el inspector.
  En **Aparición** puedes hacer que el texto salga **letra a letra** (máquina de escribir),
  **palabra a palabra** o **línea a línea**, y elegir cuánto tarda.
  Debajo de los títulos están los **Fondos**: un color liso o un degradado (lineal o radial)
  que ocupa todo el cuadro. Al añadirlo con **+** va a la pista de vídeo de abajo, detrás de
  todo (si está ocupada, se crea una pista nueva debajo); también puedes arrastrarlo a la pista
  que quieras. En la pestaña **Fondo** del inspector cambias el tipo, los dos colores
  (con un botón para intercambiarlos) y el ángulo del degradado lineal. Como cualquier capa,
  admite posición, escala, opacidad, recorte, máscaras, fusión y fotogramas clave: con un
  fondo recortado tienes una barra de color para un rótulo.
- **Transiciones**: arrastra una sobre el corte entre dos clips. Hay 59, en grupos:
  - **Dinámicas**: barridos con desenfoque de movimiento en las cuatro direcciones, rebotes,
    estirar y voltear (en horizontal o en vertical);
  - **Efectos**: fallo digital, aberración cromática (separación de colores), sacudida de
    cámara, fuga de luz y quemado de película;
  - **Formas**: iris, iris suave, rombo, estrella, corazón, hexágono, cruz, caja y abrir; las formas
    crecen desde el centro sin deformarse, sea cual sea el formato del vídeo;
  - **Cortinillas**: rectas, diagonal, reloj, persianas, barras y cortinillas de borde suave;
  - **Zoom y giro**, **Fundidos** y **Movimiento**.

  Pasa el ratón por encima de una para verla en movimiento. Para cambiar su tipo o su
  duración, selecciónala (el distintivo sobre el corte) y usa el inspector; **Aplicar a
  todos los cortes** pone la misma transición, con la misma duración, en todos los cortes
  de las pistas de vídeo (se deshace en un paso).
- **Efectos**: arrastra un filtro sobre un clip para aplicarlo (o selecciona el clip y haz clic).
  Las **Animaciones de entrada** y **de salida** (girar, rebote, desenfocar, balanceo, caída,
  temblor, fallo digital…) se aplican al principio o al final del clip seleccionado; pasa el
  ratón por encima para verlas. Su duración se ajusta en la pestaña *Vídeo* del inspector.
  En **Composición** están la imagen en imagen (el clip pequeño en una esquina, con el mismo
  margen por los cuatro lados), la pantalla dividida (mitad izquierda o derecha, recortando
  los lados del clip) y **Pantalla completa** para volver a llenar el cuadro.

Para dar a varios clips el mismo aspecto, haz clic derecho en el clip ya retocado y elige
**Copiar efectos** (Ctrl+Alt+C); después selecciona los demás y **Pegar efectos**
(Ctrl+Alt+V). Se copian la composición, el color, la máscara, el recorte, la fusión, el croma,
las animaciones, los fotogramas clave y el sonido (volumen, ecualizador y fundidos).

## 5. Retocar un clip (inspector)

Selecciona un clip y usa las pestañas de la derecha:

- **Vídeo**: posición, escala, rotación, volteo, opacidad, encuadre (ajustar, rellenar, estirar),
  recorte de los bordes, máscara rectangular o elíptica, velocidad (de 0,1× a 16×), fundidos y animaciones de entrada
  y salida, y un **efecto** continuo (temblor, fallo digital, aberración, pulso de zoom,
  latido, desenfoque pulsante, parpadeo, flotar o balanceo) con su intensidad y su rapidez;
  también se aplican con un clic desde **Efectos › Efectos de vídeo**. En **Velocidad › Curva** eliges una rampa (Montaje, Héroe, Bala, Salto, Entrada
  rápida, Salida rápida, Frenar, Acelerar): el clip acelera y frena siguiendo el dibujo, dura
  lo mismo y recorre el mismo tramo del medio (la velocidad elegida pasa a ser la media). El
  sonido cambia de tono con la velocidad, como un disco. Puedes recortar, dividir o rodar el
  clip y cada parte conserva su trozo de curva. *Quitar* vuelve a la velocidad constante. También puedes mover, escalar y girar el clip arrastrando directamente en el monitor.
- **Color**: filtros, **LUT**, brillo, contraste, saturación, temperatura, matiz, tono, sepia,
  desenfoque y viñeta. En **LUT** elige *Importar archivo .cube…* para añadir una LUT 3D (las
  que dan un estilo de color de cine o convierten el perfil «log» de una cámara) y regula su
  **intensidad**. La LUT se aplica antes de los ajustes de color, así que puedes corregir
  encima. Las LUT importadas quedan en el proyecto para usarlas en otros clips y viajan con él
  al **recopilar medios**. Las **ruedas de color** (Sombras, Medios, Luces) tiñen cada zona de
  luminosidad: arrastra el punto hacia un color (con Mayús, más fino; con las flechas, a
  pasos) y usa la barra de debajo para subir o bajar su nivel. Doble clic deja la rueda neutra.
- **Audio**: volumen (hasta +12 dB), fundidos de sonido, **fundidos cruzados** entre dos clips
  seguidos de una pista de audio (clic derecho → *Fundido cruzado con el siguiente*, o arrastra
  cualquier transición al corte; su duración se cambia en el inspector), **ecualizador** con preajustes
  (**Mejorar voz**, **Más graves**, **Quitar graves**, **Más agudos**, **Radio o teléfono**),
  **efectos de voz** (**Eco**, **Habitación**, **Sala grande**) y
  varias herramientas automáticas:
  - **Normalizar**: deja el clip a una sonoridad estándar;
  - **Quitar silencios**: corta las pausas y cierra los huecos;
  - **Marcar el ritmo**: en una canción, pone un marcador en cada pulso (o cada 2, cada
    compás o cada 2 compases). El imán de la línea de tiempo se ajusta a los marcadores, así
    que puedes cortar y colocar los clips a ritmo. También está en el menú contextual del clip;
  - **Bajar con la voz**: en la música, baja el volumen mientras se habla en otras pistas y lo
    sube después. Crea fotogramas clave de volumen, así que puedes retocar el resultado;
  - **Reducir ruido** (suave, medio o fuerte): quita el ruido de fondo constante, como un
    zumbido, un siseo o un ventilador. Astra mide primero el nivel del ruido en las partes
    más silenciosas y solo limpia lo que queda por debajo, así que la voz no cambia. En un
    vídeo, el sonido se separa a su propia pista para usar la versión limpia.

Al pie del inspector están las acciones rápidas: **Dividir**, **Separar audio**,
**Congelar fotograma** (inserta 2 s del fotograma del cabezal como imagen fija),
**Dividir por planos** (corta el vídeo en cada cambio de plano) e **Invertir** (el clip se
reproduce al revés, con su sonido). Invertir y reducir el ruido también están en el menú del
clip (clic derecho).

Invertir y reducir ruido crean una **copia procesada** del tramo del clip (con hasta 2 s de
margen a cada lado, para que puedas alargarlo después) y el clip pasa a usarla; el archivo
original no cambia nunca. Las copias se guardan en la carpeta «*nombre del proyecto* - medios
procesados», junto al proyecto (si aún no lo has guardado, en la carpeta de datos de Astra), y
aparecen en la biblioteca. Las de vídeo se guardan en ProRes, con la máxima calidad, y Astra
prepara su proxy para la vista previa.

Las herramientas automáticas funcionan en tu equipo, sin internet, y se deshacen con un solo Ctrl+Z.

### Animar con fotogramas clave

Posición, escala, rotación, opacidad y volumen se pueden animar:

1. Coloca el cabezal donde empieza el movimiento y pulsa el **rombo** junto a la propiedad.
   Se crea el primer fotograma clave con el valor actual.
2. Mueve el cabezal a otro punto del clip y cambia el valor (con el control, escribiéndolo o
   arrastrando el clip en el monitor). Astra crea otro fotograma clave y anima entre los dos.
3. Las flechas de **Claves** saltan de un fotograma clave a otro. En uno, puedes elegir la
   **curva** hasta el siguiente: **Suave** (arranca y frena), **Lineal** o **Mantener** (salto).

El rombo relleno indica que hay un fotograma clave en el cabezal (pulsarlo lo quita). Los
fotogramas clave se ven como rombos ámbar sobre el clip y se mueven con él al recortarlo o
dividirlo.

### Fusión y croma (pantalla verde)

En la pestaña **Vídeo**, **Fusión** decide cómo se mezcla el clip con lo que tiene debajo:
**Trama** o **Sumar** para luces y destellos sobre fondo negro, **Multiplicar** para sombras o
texturas, **Superponer** y **Luz suave** para dar contraste…

Para quitar un fondo verde o azul, activa **Croma**, elige el color (o uno propio) y ajusta:

- **Tolerancia**: cuánto se parece un color al fondo para quitarlo;
- **Borde suave**: lo gradual que es el borde del sujeto;
- **Quitar reflejo**: elimina el verde o azul que el fondo deja sobre el sujeto.

Pon el clip con croma en una pista por encima del fondo nuevo.

## 6. Subtítulos

- **Archivo → Importar subtítulos** carga un archivo SRT o WebVTT como títulos editables en
  una pista nueva.
- **Archivo → Exportar subtítulos** guarda los textos de una pista como SRT.

## 7. Exportar

1. Pulsa **Exportar** (arriba a la derecha) o Ctrl+E.
2. Si no quieres pensar en formatos, elige un destino en **Para…**: **YouTube**, **Redes
   sociales**, **WhatsApp o correo**, **Seguir editando** o **Solo audio**. O elige el formato:
   - **MP4 H.264**: funciona en todas partes (redes sociales, móviles, televisores);
   - **MP4 HEVC**: la misma calidad en menos espacio;
   - **WebM VP9**: para la web;
   - **MOV ProRes**: para seguir editando en otro programa;
   - **Solo audio**: M4A, MP3 o WAV.
3. Elige la resolución y la calidad (**Alta**, **Equilibrada** o **Archivo pequeño**). Astra muestra el tamaño aproximado y comprueba que haya
   espacio en el disco.
4. Pulsa **Exportar**. Puedes seguir editando mientras tanto; el progreso aparece abajo.

Si el equipo tiene tarjeta gráfica compatible (NVIDIA, Intel o AMD), Astra la usa para
exportar más rápido. El archivo final solo aparece cuando está completo, y Astra nunca te deja
sobrescribir uno de tus originales.

## 8. Capturar un fotograma

En el monitor de programa, pulsa el botón de la cámara para guardar el fotograma actual como
PNG. La imagen se añade también a la biblioteca.

## Privacidad

- Todo el procesamiento ocurre en tu equipo.
- Astra no envía estadísticas ni datos de uso.
- Solo se conecta a internet para buscar y descargar versiones nuevas en GitHub, de forma
  anónima, y si abres un enlace de ayuda.

## Actualizaciones

Astra busca versiones nuevas al abrirse y cada 6 horas, las descarga de fondo y las instala
cuando no estás usando el equipo: nunca con cambios sin guardar ni una exportación en marcha.
Después se vuelve a abrir sola con tu proyecto. En **Preferencias › Actualizaciones** puedes
instalarlas al momento, desactivar **Instalar solas** o no buscarlas.

## Problemas frecuentes

| Qué pasa | Qué hacer |
| --- | --- |
| Un medio aparece en rojo («ausente») | Lo moviste o borraste. Pulsa **Buscar en una carpeta…** en el aviso y elige dónde está ahora. |
| La vista previa va a tirones | Espera a que termine la copia de previsualización (lo indica el panel de tareas) o reduce el zoom del monitor. |
| La exportación tarda mucho | Elige calidad **Equilibrada** o **Archivo pequeño**, o una resolución menor; comprueba en **Preferencias → Acerca de** si hay aceleración por hardware. |
| La caché ocupa mucho | **Preferencias → Almacenamiento → Vaciar caché**. Se vuelve a generar cuando haga falta. |
