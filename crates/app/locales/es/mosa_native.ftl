## The name of this language, in this same language. It is shown in the list of languages

language-name = Español

## View menu

view = Ver
view-zoom = Zoom
view-zoom-hint = Ctrl + rueda para hacer zoom
view-zoom-out = Alejar
view-zoom-in = Acercar
view-zoom-level = { $percent }, volver al 100%
view-zoom-reset = Volver al 100% (Ctrl+0)
view-fit = Ajustar a la pantalla
view-fit-hint = Ajustar a la pantalla (Shift+1)
view-theme = Tema
view-theme-hint = { $key } cambia entre claro y oscuro
theme-light = Claro
theme-dark = Oscuro
theme-system = Sistema
language = Idioma
language-current = Idioma: { $language }

## Toolbar

tool-note = Nota
tool-link = Enlace
tool-to-do = Tareas
tool-table = Tabla
tool-line = Línea
tool-board = Tablero
tool-column = Columna
tool-color = Color
tool-document = Documento
tool-heading = Encabezado
card-convert-to-board = Convertir en tablero
card-convert-to-document = Convertir en documento
card-convert-to-heading = Convertir en encabezado
card-convert-to-note = Convertir en nota
card-create-a-shortcut-to-this-board = Crear un acceso directo a este tablero
card-create-synced-copy = Crear una copia sincronizada
card-find-original-board = Buscar el tablero original
tool-trash = Papelera
tool-upload = Subir
tool-icon = Icono
tool-edit = Editar
tool-caption = Pie de foto
tool-weight = Grosor
tool-back = Volver
tool-more-options = Más opciones
tool-upload-hint = Sube un archivo (también puedes arrastrarlo desde tu computadora)
tool-thin = Fina
tool-medium = Media
tool-thick = Gruesa
tool-tags = Etiquetas
tool-loop = Repetir
tool-comment = Comentario
tool-more = Más
tool-text-style = Estilo
tool-insert = Insertar
tool-strikethrough = Tachado
tool-start = Inicio
tool-end = Final
tool-label = Texto
tool-dashed = Discontinua
tool-bold = Negrita
tool-italic = Cursiva
tool-list = Lista
tool-numbered = Numerada
tool-row = Fila
tool-delete-row = Borrar fila
tool-delete-column = Borrar columna
tool-add-hint = Haz clic o arrastra para agregar: { $tool }
color-light-grey = Gris claro
color-grey = Gris
color-teal = Verde azulado
color-green = Verde
color-brown = Marrón
color-yellow = Amarillo
color-orange = Naranja
color-red = Rojo
color-pink = Rosa
color-purple = Morado
color-blue = Azul
color-dark-blue = Azul oscuro
color-no-color = Sin color
color-hex = Código hexadecimal del color
color-group = Colores
color-wrong = Escribe un código hexadecimal, como { $example }.
format-large-heading = Encabezado grande
format-heading = Encabezado
format-normal-text = Texto normal
format-code-block = Bloque de código
format-callout = Destacado
format-quote = Cita
color-gray = Gris
color-black = Negro
color-lime = Lima
format-swatch = { $group }: { $color }
format-color = Color
format-default = Predeterminado
format-highlight = Resaltado
format-divider-line = Línea divisoria
format-link-to-board = Enlace a un tablero
format-link-url = URL del enlace
format-inline-code = Código en línea
format-inline-code-hint = Código en línea ({ $key }+E)
icon-recommended = Recomendados
icon-letters-numbers = Letras y números
icon-upload-an-image = Subir una imagen
board-picker-search-boards = Buscar tableros
board-picker-no-results = No hay resultados.
board-picker-loading = Cargando…
board-picker-boards = Tableros
icon-remove-image = Quitar imagen
icon-upload-image = Subir imagen
icon-no-icons-found = No se encontraron iconos
icon-group = Iconos
icon-search = Buscar iconos
icon-search-placeholder = Buscar iconos...
card-bring-to-front = Traer al frente
card-send-to-back = Enviar al fondo
card-unlock-position = Desbloquear posición
card-lock-position = Bloquear posición

## Start window and projects

start-list-unread = No se pudo leer la lista de proyectos: { $error }
start-search-projects = Buscar proyectos
start-project-name = Nombre del proyecto
start-list-unsaved = No se pudo guardar la lista de proyectos: { $error }
start-zip-unopened = No se pudo abrir el ZIP: { $error }
start-cant-create = No se puede crear el proyecto en esa ubicación.
start-zip-foreign = { $name } no se exportó desde Mosa Native.
start-choose = Elegir
start-picker-failed = No se pudo abrir el selector: { $error }
start-no-projects-found = No se encontraron proyectos
project-not-found = No se encontró la carpeta: { $folder }
start-more-options = Más opciones de { $name }
start-show-in-file-explorer = Mostrar en el Explorador de archivos
start-remove-from-list = Quitar de la lista
start-create = Crear
start-open = Abrir
start-browse = Examinar
start-back = Volver
start-create-new-project = Crear un proyecto nuevo
start-open-zip-as-project = Abrir un ZIP como proyecto
start-create-detail = Crea un proyecto de Mosa dentro de una carpeta.
start-open-folder-as-project = Abrir una carpeta como proyecto
start-open-detail = Elige una carpeta que ya exista en esta computadora.
start-zip-detail = Elige un ZIP exportado desde Mosa Native.
start-location-label = Ubicación: { $folder }
start-location = Ubicación
start-result = Tu proyecto se creará en { $folder }
start-result-unnamed = Ahí se creará una carpeta nueva con este nombre.
start-minimize = Minimizar
start-close = Cerrar
start-opening-zip = Abriendo el ZIP...
start-version = Versión { $version }
start-no-name = Escribe un nombre para el proyecto.
start-bad-name = Un nombre no puede empezar ni terminar con un punto, ni tener \ / : * ? " < > |
start-taken = Ya existe algo con ese nombre ahí.
project-unopened = No se pudo abrir { $folder }: { $error }
project-no-window = No se pudo abrir una ventana: { $error }
project-unprepared = No se pueden mover la papelera y las etiquetas de una versión anterior: { $error }

## Boards

board-home = Inicio
board-back-to = Volver a { $board }
board-links-left =
    { $more ->
        [0] No se pudieron corregir los enlaces en { $board }
       *[other] No se pudieron corregir los enlaces en { $board } y { $more } más
    }
board-tool-hint = { $tool } ({ $keys })
board-undo = Deshacer
board-redo = Rehacer
board-open-another-project = Abrir otro proyecto
board-open-another-hint = Abrir otro proyecto (Ctrl+O)
board-upload = Subir
board-import = Importar
board-file-unchosen = No se pudo elegir un archivo: { $error }
board-image-unchosen = No se pudo elegir una imagen: { $error }
board-tags = Etiquetas
board-comments = Comentarios
board-search = Buscar
board-search-hint = Buscar (Ctrl+K)
board-card-gone = Ya no está en este tablero.
board-unwatched = No se verán los cambios que hagan otros programas: { $error }
board-gone = Este tablero ya no existe.
board-old = Esta es la última versión que se pudo leer. { $error }
board-folder-gone = La carpeta de este tablero ya no está. Puede que se haya renombrado, movido o borrado.

## Export and import

export-zip-working = Exportando el ZIP...
zip-what-to-export = Qué exportar
zip-this-board = Este tablero
zip-whole-project = Todo el proyecto
zip-about-project = { $project }, con todos sus tableros.
zip-about-board = { $board }, con los tableros que tiene dentro.
zip-tags = Etiquetas
zip-tags-detail = Con sus nombres y colores
zip-comments = Comentarios
zip-comments-detail = Los de las tarjetas y las columnas
zip-outside-shortcuts =
    { $count ->
        [one] { $count } acceso directo lleva fuera de este tablero. Se incluye como nota.
       *[other] { $count } accesos directos llevan fuera de este tablero. Se incluyen como notas.
    }
zip-outside-copies =
    { $count ->
        [one] { $count } copia sincronizada lleva fuera de este tablero. Se incluye como nota.
       *[other] { $count } copias sincronizadas llevan fuera de este tablero. Se incluyen como notas.
    }
zip-shortcuts =
    { $count ->
        [one] { $count } acceso directo
       *[other] { $count } accesos directos
    }
zip-copies =
    { $count ->
        [one] { $count } copia sincronizada
       *[other] { $count } copias sincronizadas
    }
zip-outside-both = { $shortcuts } y { $copies } llevan fuera de este tablero. Se incluyen como notas.
zip-export-as-zip = Exportar como ZIP
zip-export = Exportar
zip-cancel = Cancelar
zip-zip-saved = ZIP guardado
zip-failed = No se exportó el ZIP. { $problem }
export-working = Exportando la imagen...
export-empty = No hay nada en esa parte del tablero
export-failed = No se exportó la imagen. { $problem }
export = Exportar
export-as-zip = Exportar como ZIP...
import-a-zip = Importar un ZIP...
export-save-as-png = Guardar como PNG
export-copy-image = Copiar imagen
export-transparent = Fondo transparente
export-whole = Exportar todo el tablero
export-part = Exportar una parte del tablero
export-share = Compartir como ZIP
export-taken =
    { $kind ->
        [zip] Ya hay un ZIP llamado { $file } en esa carpeta.
       *[png] Ya hay una imagen llamada { $file } en esa carpeta.
    }
export-unsaved = Tus últimos cambios aún no se han guardado.
export-uncopied = No se pudo copiar: { $error }
export-saved = Imagen guardada
export-copied = Imagen copiada
export-saved-smaller = Imagen guardada. Es demasiado grande para la máxima calidad, así que quedó al { $percent }% de su tamaño.
export-copied-smaller = Imagen copiada. Es demasiado grande para la máxima calidad, así que quedó al { $percent }% de su tamaño.
export-not-png = El nombre de la imagen debe terminar en .png: { $file }
export-no-folder =
    { $kind ->
        [zip] No existe la carpeta para el ZIP: { $file }
       *[png] No existe la carpeta para la imagen: { $file }
    }
export-inside =
    { $kind ->
        [zip] Guarda el ZIP fuera del proyecto; si no, se convertiría en una tarjeta.
       *[png] Guarda la imagen fuera del proyecto; si no, se convertiría en una tarjeta.
    }
export-no-cards = No hay tarjetas en el tablero.
export-no-cards-there = No hay tarjetas en esa zona. Todas están en { $area }
export-undrawn = No se pudo dibujar el tablero: { $error }
export-uncreated = No se pudo crear la imagen: { $error }
export-image-unsaved = No se pudo guardar { $file }: { $error }
export-wrong-window = su ventana no es la esperada
export-mark-hint = Arrastra sobre la parte que quieres exportar. Pulsa Escape para cancelar.
import-working = Importando el ZIP...

## Panels and search

panel-close = Cerrar
panel-open-board = Abrir { $board }
comments-search-comments = Buscar comentarios
comments-empty = Selecciona una tarjeta y elige Comentario en la barra de herramientas para agregar el primero
search-none = No hay resultados.
comments = Comentarios
search-last-viewed = Últimos vistos
search-last-modified = Últimos modificados
search-relevance = Relevancia
search = Buscar
search-show-more = Mostrar { $count } más
search-more = + { $count } más
search-cut = Solo se muestran los primeros { $count }.
search-none-viewed = Aún no has visto ningún tablero.
search-recently-viewed = Vistos recientemente
search-sort = Ordenar resultados: { $order }
search-working = Buscando…
search-matches =
    { $count ->
        [one] { $count } coincidencia
       *[other] { $count } coincidencias
    }
search-all = Buscar en todos los tableros
search-results = Resultados
tags-unsaved = No se pueden guardar los colores y nombres de las etiquetas: { $error }

## Trash

trash-unread = No se pudo leer la papelera: { $error }
trash-restored = Se restauró en { $place }
trash-restored-as = Se restauró en { $place } como { $name }
trash-board-gone = Su tablero ya no existe. { $restored }
trash-cant-restore = No se pudo restaurar: { $error }
trash-cant-delete = No se pudo eliminar: { $error }
trash-cant-empty = No se pudo vaciar la papelera: { $error }
trash-cancel = Cancelar
trash-delete-board = { $name } y todo lo que tiene dentro se eliminará para siempre. Esto no se puede deshacer.
trash-delete-card = { $name } se eliminará para siempre. Esto no se puede deshacer.
trash-delete-title = ¿Eliminar para siempre?
trash-delete-forever = Eliminar para siempre
trash-empty-title = ¿Vaciar la papelera?
trash-empty-trash = Vaciar papelera
trash-empty-detail = Todo lo que hay en la papelera se eliminará para siempre. Esto no se puede deshacer.
trash-from = De { $place }
trash-restore = Restaurar
trash-unknown-date = Fecha desconocida
trash-today = Hoy
trash-yesterday = Ayer
trash-date =
    { $month ->
        [1] { $day } ene { $year }
        [2] { $day } feb { $year }
        [3] { $day } mar { $year }
        [4] { $day } abr { $year }
        [5] { $day } may { $year }
        [6] { $day } jun { $year }
        [7] { $day } jul { $year }
        [8] { $day } ago { $year }
        [9] { $day } sep { $year }
        [10] { $day } oct { $year }
        [11] { $day } nov { $year }
       *[12] { $day } dic { $year }
    }
trash-is-empty = La papelera está vacía
trash = Papelera

## Tags

tags-placeholder = Escribe el nombre de la etiqueta…
tags-edit-named = Editar la etiqueta { $tag }
tags-edit-tag = Editar etiqueta
tags-cards =
    { $count ->
        [one] { $count } tarjeta
       *[other] { $count } tarjetas
    }
tags-show-cards =
    { $count ->
        [one] Mostrar { $count } tarjeta
       *[other] Mostrar { $count } tarjetas
    }
tags-back-to-tags = Volver a las etiquetas
tags-rename-tag = Renombrar etiqueta
tags-taken = Ya hay una etiqueta con ese nombre.
tags-delete-tag = Eliminar etiqueta
tags-used-on = Esta etiqueta se usa en { $cards }
tags-create = Crear la etiqueta ‘{ $tag }’
tags-hint = Con las etiquetas puedes marcar tarjetas y encontrarlas después en cualquier tablero.
tags = Etiquetas
tags-tag-name = Nombre de la etiqueta
tags-all-tags = Todas las etiquetas
tags-empty = Selecciona una tarjeta y elige Etiquetas en la barra de herramientas para agregar la primera
tags-none = Ninguna tarjeta tiene esta etiqueta
tray-close-unsorted = Cerrar Sin ordenar
tray-unsorted = Sin ordenar

## Cards and columns

card-board-not-found = No se encontró el tablero
card-words =
    { $count ->
        [one] { $count } palabra
       *[other] { $count } palabras
    }
card-boards =
    { $count ->
        [one] { $count } tablero
       *[other] { $count } tableros
    }
card-cards =
    { $count ->
        [one] { $count } tarjeta
       *[other] { $count } tarjetas
    }
card-documents =
    { $count ->
        [one] { $count } documento
       *[other] { $count } documentos
    }
card-note-not-found = No se encontró la nota
card-card-options = Opciones de la tarjeta
card-cut = Cortar
card-copy = Copiar
card-duplicate = Duplicar
card-move-to-board = Mover a un tablero
card-move-to-trash = Mover a la papelera
card-key-delete = Supr
column-untitled = Sin título
column-column-title = Título de la columna
column-drag-cards-here = Arrastra tarjetas aquí
column-expand = Expandir
column-collapse = Contraer
column-collapse-label = Contraer columna
column-expand-label = Expandir columna
comment = Comentario
comment-hint = Ctrl+Enter para guardar
comment-label = Comentario: { $text }
card-locked = Posición bloqueada
card-synced-copies = Copias sincronizadas
card-copies-here = Hay { $count } copias sincronizadas de esta tarjeta en este tablero
card-copies = Hay { $count } copias sincronizadas de esta tarjeta
card-shortcut = Acceso directo
card-invalid-link = Enlace no válido
card-line-label = Texto de la línea
card-paste-a-link = Pega un enlace
card-link-address = Dirección
card-document-name = Nombre del documento
card-board-name = Nombre del tablero
player-unmute = Activar sonido
player-mute = Silenciar
player-volume = Volumen
player-position = Posición
player-pause = Pausar
player-play = Reproducir
card-tags = Etiquetas: { $tags }
tray-hint = Las tarjetas de este tablero están en Sin ordenar. Arrástralas al tablero para colocarlas.
card-add-a-caption = Agrega un pie de foto
card-image-caption = Pie de foto de la imagen

## Messages of the board

warn-other-project = Las tarjetas solo se pueden pegar en el proyecto donde se copiaron.
warn-stale-copy = Estas tarjetas ya no se pueden pegar. Cópialas otra vez.
warn-cant =
    { $action ->
        [undo] No se pudo deshacer: { $error }
        [redo] No se pudo rehacer: { $error }
        [paste] No se pudo pegar: { $error }
        [duplicate] No se pudo duplicar: { $error }
        [layers] No se pudieron cambiar las capas: { $error }
        [card] No se pudo cambiar la tarjeta: { $error }
        [column] No se pudo cambiar la columna: { $error }
       *[line] No se pudo cambiar la línea: { $error }
    }
card-parent-board = Tablero superior
warn-cant-move = No se pudo mover al tablero: { $error }
warn-renamed = { $name } volvió como { $new }
warn-unread = No se pudo leer el tablero: { $error }
warn-columns = Las columnas no se pueden copiar. Elige sus tarjetas.
warn-cant-convert = No se pudo convertir la columna: { $error }
warn-board-stays = { $board } se queda encima de la columna, porque tiene algo nuevo.
warn-not-imported = No se pudo importar { $file }: { $error }
warn-not-pasted = No se pudo pegar la imagen.
warn-note-not-added = No se pudo agregar la nota: { $error }
warn-not-added = No se pudo agregar { $name }: { $error }
warn-not-created = No se pudo crear la tarjeta: { $error }
warn-folders = No se pueden agregar carpetas. Quedaron fuera: { $folders }
warn-no-address = Este enlace no tiene una dirección web que se pueda abrir.
warn-file-gone = { $file } ya no está en la carpeta.
card-runs = { $file } puede ejecutar un programa
card-runs-detail = Ábrelo solo si confías en su origen.
card-cancel = Cancelar
card-open = Abrir
warn-cant-restore-here = No se pudo restaurar { $card }: la tarjeta o este tablero ya no están ahí
warn-cant-restore = No se pudo restaurar { $card }: { $error }
import-title = ¿Importar este ZIP?
import-title-many = ¿Importar estos ZIP?
import-detail = { $file } tiene un tablero de Mosa Native. Se puede agregar aquí como un tablero más o dejarlo como archivo.
import-detail-many = { $count } de estos archivos tienen tableros de Mosa Native. Se pueden agregar aquí como tableros o dejarlos como archivos.
import-add-as-a-file = Agregar como archivo
import-add-as-files = Agregar como archivos
import-import-board = Importar tablero
import-import-boards = Importar tableros
import-cancel = Cancelar
warn-bad-link = Ese enlace no es válido. Usa una dirección que empiece con http:// o https://.
warn-cant-rename = No se pudo cambiar el nombre a "{ $name }": { $error }
warn-no-cover = { $file } no puede ser una portada: { $error }
warn-cant-cover = No se pudo cambiar la portada de { $board }: { $error }
warn-cant-color = No se pudo cambiar el color: { $error }
player-failed = No se pudo reproducir el sonido: { $error }
player-file-failed = No se pudo reproducir { $file }: { $error }
player-lost = El sonido se detuvo: el altavoz ya no está disponible.
warn-cant-tag =
    { $action ->
        [rename] No se pudo renombrar la etiqueta: { $error }
        [color] No se pudo cambiar el color de la etiqueta: { $error }
        [delete] No se pudo eliminar la etiqueta: { $error }
       *[restore] No se pudo recuperar la etiqueta: { $error }
    }
warn-cant-tag-in =
    { $action ->
        [rename] No se pudo renombrar la etiqueta en { $boards }
        [color] No se pudo cambiar el color de la etiqueta en { $boards }
        [delete] No se pudo eliminar la etiqueta en { $boards }
       *[restore] No se pudo recuperar la etiqueta en { $boards }
    }
warn-choose-version = Elige primero qué versión de la nota se queda.
warn-cant-lines = No se pudieron cambiar las líneas: { $error }
warn-cant-trash = No se pudo mover a la papelera: { $error }
warn-column-stays = Una columna no se eliminó: otro programa la cambió.
warn-cant-restore-column = No se pudo restaurar una columna o una línea: { $error }
warn-not-in-trash = No se pudo restaurar { $card }: ya no está en la papelera
warn-cant-edit = No se puede editar { $note }: { $error }
warn-cant-read = No se puede leer { $note }: { $error }
save-failed = Tus últimos cambios no se han guardado. { $problem }
save-conflict = Otro programa también cambió { $note }. ¿Cuál se queda?
save-keep-mine = Conservar la mía
save-use-the-file = Usar el archivo
save-changed-outside = Otro programa también cambió { $note }.
save-unsaved = Tus últimos cambios no se han guardado
save-keep-open = Mantener abierto
save-close-without-saving = Cerrar sin guardar

## Images

image-unread = no se pudo leer
image-crop = Recortar
image-rotate-left = Girar a la izquierda
image-flip-horizontal = Voltear horizontalmente
image-flip-vertical = Voltear verticalmente
image-edit-image = Editar imagen
image-discard = Descartar
image-cancel = Cancelar
image-save = Guardar
image-edit-named = Editar { $image }
image-copying = Copiando la imagen…
image-uncopied = No se pudo copiar la imagen: { $error }
image-copied = Imagen copiada
image-copy-image = Copiar imagen
image-large-image = Imagen grande
image-zoom-out = Alejar
image-real-size = Tamaño real
image-zoom-in = Acercar
image-fit-to-the-window = Ajustar a la ventana
image-edit = Editar
image-edit-hint = Recortar, girar o voltear

## Reasons of an error. Most of them go after another sentence and a colon

error-damaged = { $file } está dañado: { $reason }
error-damaged-trash = el índice de la papelera está dañado: { $reason }
error-not-object = no es un objeto
error-not-list = no es una lista
error-key-not-list = "{ $key }" no es una lista
error-no-tag-list = no tiene una lista de etiquetas
error-unreadable = no se cambió nada, porque no se puede leer el board.json de { $boards }
error-in-trash = { $board } (en la papelera)
error-the-trash = la papelera
error-no-tag = no hay ninguna etiqueta llamada "{ $tag }"
error-tag-taken = ya hay una etiqueta llamada "{ $tag }"
error-changed = otro programa cambió el archivo
error-moved = otro programa cambió o borró { $card }
error-line-moved = otro programa cambió o borró la línea
error-column-moved = otro programa cambió o borró la columna
error-restacked = otro programa cambió el orden de las tarjetas
error-not-text = el archivo no es texto UTF-8
error-bad-name = un nombre no puede estar vacío, empezar ni terminar con un punto, ni tener \ / : * ? " < > |
error-taken = ya existe algo con ese nombre
error-gone = { $card } ya no está en su tablero
error-inside-itself = un tablero no puede ir dentro de sí mismo
error-not-cover = no es una imagen PNG, JPG, GIF o WebP que se pueda leer
error-zip-damaged = está dañado
error-zip-unsafe = tiene archivos con nombres que no son seguros
error-zip-foreign = no se exportó desde Mosa Native
error-zip-too-big = su contenido es demasiado grande para el tamaño del ZIP
