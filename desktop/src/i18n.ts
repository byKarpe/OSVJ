import { writable, get } from 'svelte/store';

export type Lang = 'es' | 'en';

const STORAGE_KEY = 'osvj.language';

function detectLanguage(): Lang {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === 'es' || saved === 'en') return saved;
  } catch {
    // almacenamiento no disponible
  }
  const nav = typeof navigator !== 'undefined' ? navigator.language || '' : '';
  return nav.toLowerCase().startsWith('es') ? 'es' : 'en';
}

export const language = writable<Lang>('es');

export function initLanguage(): void {
  const lang = detectLanguage();
  language.set(lang);
  try {
    document.documentElement.lang = lang;
  } catch {
    // sin DOM
  }
}

export function setLanguage(lang: Lang): void {
  language.set(lang);
  try {
    localStorage.setItem(STORAGE_KEY, lang);
    document.documentElement.lang = lang;
  } catch {
    // sin DOM
  }
}

export function locale(): string {
  return get(language) === 'en' ? 'en-US' : 'es-UY';
}

/** Traducciones exactas ES→EN de los textos visibles de la interfaz. */
const translations: Record<string, string> = {
  ': U': ': U',
  '¿Cómo querés trabajar?': 'How do you want to work?',
  '¿Convertir vídeos a DXV3?': 'Convert videos to DXV3?',
  '· Capa': '· Layer',
  '· Col': '· Col',
  '). El catálogo integrado sigue disponible.': '). The built-in catalog is still available.',
  '+ Color': '+ Color',
  'a la\n          v': 'to v',
  'Abre otra carpeta.': 'Open another folder.',
  'Abrir carpeta': 'Open folder',
  'Abrir carpeta de medios…': 'Open media folder…',
  'Abrir carpeta seleccionada': 'Open selected folder',
  'Abrir GitHub': 'Open GitHub',
  'Activa o añade un corte': 'Enable or add a slice',
  'Activar corte': 'Enable slice',
  'activo(s)': 'active',
  'Actualizaciones': 'Updates',
  'Actualizando…': 'Updating…',
  'Actualizar': 'Refresh',
  'Ahora sonando': 'Now playing',
  'Ajustes': 'Settings',
  'Ajustes abiertos': 'Settings opened',
  'Ajustes del programa': 'Application settings',
  'Ajustes guardados': 'Settings saved',
  'Al': 'To',
  'Alto': 'Height',
  'Altura': 'Height',
  'Altura objetivo': 'Target height',
  'An': 'Width',
  'Ancho': 'Width',
  'Añadir': 'Add',
  'Añadir canal': 'Add channel',
  'Añadir corte': 'Add slice',
  'Añadir fixture': 'Add fixture',
  'Añadir salida': 'Add output',
  'Añadir universo': 'Add universe',
  'Añadí primero un universo DMX': 'Add a DMX universe first',
  'Apagón de salida': 'Output blackout',
  'Apagón general': 'Master blackout',
  'Aplican a los fixtures seleccionados': 'Apply to selected fixtures',
  'Aplicar': 'Apply',
  'Arrancar sin precargar': 'Start without preloading',
  'Arrastra un corte para moverlo; usa el tirador inferior derecho para redimensionar.':
    'Drag a slice to move it; use the bottom-right handle to resize it.',
  'Art-Net multiuniverso · 512 canales por universo': 'Multi-universe Art-Net · 512 channels per universe',
  'Asignar a celda activa': 'Assign to active cell',
  'Ámbar': 'Amber',
  'Arcoíris': 'Rainbow',
  'Audio': 'Audio',
  'Azul': 'Blue',
  'Blanco': 'White',
  'BPM': 'BPM',
  'Buscar fixture integrado…': 'Search built-in fixture…',
  'Buscar marca o modelo: sharpy, beam, wash, par…': 'Search brand or model: sharpy, beam, wash, par…',
  'Buscar medios o escribir una carpeta…': 'Search media or type a folder…',
  'Cambiar de modo…': 'Change mode…',
  'Cambiar modo': 'Change mode',
  'Cambio por pasos': 'Step change',
  'canales': 'channels',
  'Cargando estudio…': 'Loading studio…',
  'Cargando LightShow…': 'Loading LightShow…',
  'Carpeta de datos': 'Data folder',
  'Carta de ajuste completa': 'Full test card',
  'Catálogo': 'Catalog',
  'Catálogo abierto por marca/modelo, con caché local': 'Open brand/model catalog with local cache',
  'Catálogo de fixtures': 'Fixture catalog',
  'Catálogo integrado': 'Built-in catalog',
  'Categoría': 'Category',
  'Celda activa': 'Active cell',
  'Celda vacía': 'Empty cell',
  'Centrar': 'Center',
  'Cerrar': 'Close',
  'ch)': 'ch)',
  'Círculo': 'Circle',
  'clip(s)': 'clip(s)',
  'Clips': 'Clips',
  'Color fijo': 'Solid color',
  'Combiná color, movimiento de color e intensidad; guardalo como pad':
    'Combine color, color movement and intensity; save it as a pad',
  'Comprobando caché…': 'Checking cache…',
  'Consejo: añade un corte por proyector o pantalla y colócalos en el lienzo. La vista previa usa el mismo motor de mapeo que la salida.':
    'Tip: add one slice per projector or screen and place them on the canvas. The preview uses the same mapping engine as the output.',
  'Consola de luces en vivo': 'Live lighting console',
  'Consola de luces en vivo · Art-Net multiuniverso': 'Live lighting console · Multi-universe Art-Net',
  'Constructor': 'Builder',
  'Convertidor DXV3': 'DXV3 converter',
  'Convertidor DXV3 abierto': 'DXV3 converter opened',
  'Convertir': 'Convert',
  'Convertir a DXV3': 'Convert to DXV3',
  'Convertir a DXV3…': 'Convert to DXV3…',
  'Convertir automáticamente': 'Convert automatically',
  'Convertir automáticamente al importar': 'Convert automatically on import',
  'Convertir clip': 'Convert clip',
  'Conversión a DXV3 completada': 'DXV3 conversion completed',
  'Conversión DXV3 completada': 'DXV3 conversion completed',
  'Convirtiendo a DXV3…': 'Converting to DXV3…',
  'Convirtiendo…': 'Converting…',
  'Corte': 'Slice',
  'Corte a pantalla completa': 'Fullscreen slice',
  'corte(s)': 'slice(s)',
  'Cortes (slices)': 'Slices',
  'CPU': 'CPU',
  'Creá movimientos y efectos simples o complejos y guardalos en el launchpad':
    'Create simple or complex movements and effects and save them to the launchpad',
  'Creador': 'Creator',
  'Creador de fixtures': 'Fixture creator',
  'Ctrl K': 'Ctrl K',
  'Cuadrado': 'Square',
  'Cuadrar 16:9': 'Fit 16:9',
  'de': 'of',
  'Definí los canales en orden DMX y guardá el perfil en tu catálogo':
    'Define the channels in DMX order and save the profile to your catalog',
  'Descargando índice de fixtures…': 'Downloading fixture index…',
  'Descargar v': 'Download v',
  'Desfase fixtures': 'Fixture offset',
  'Desplazamiento X': 'X offset',
  'Desplazamiento Y': 'Y offset',
  'Destino': 'Destination',
  'Destino (píxeles)': 'Destination (pixels)',
  'Destino IP': 'Destination IP',
  'Detener todas las capas': 'Stop all layers',
  'Dirección': 'Address',
  'DMX': 'DMX',
  'Duplicar': 'Duplicate',
  'Duplicar corte': 'Duplicate slice',
  'DXV3': 'DXV3',
  'DXV3 (.mov)': 'DXV3 (.mov)',
  'Efecto': 'Effect',
  'Efecto aplicado a los fixtures seleccionados': 'Effect applied to selected fixtures',
  'Efecto eliminado del launchpad': 'Effect removed from launchpad',
  'Efectos y colores': 'Effects and colors',
  'Ej: Cuadrado lento': 'E.g.: Slow square',
  'Ej: Strobe rojo': 'E.g.: Red strobe',
  'Elegí el modo de esta sesión. Podés cambiar cuando quieras.':
    'Choose the mode for this session. You can change it anytime.',
  'Elegí una forma, su tamaño, velocidad y desfase entre fixtures':
    'Choose a shape, its size, speed and offset between fixtures',
  'Elegir vídeo…': 'Choose video…',
  'Elige un medio o una celda de la matriz': 'Choose a media item or a matrix cell',
  'El fixture necesita al menos un canal': 'The fixture needs at least one channel',
  'Elipse': 'Ellipse',
  'elementos': 'items',
  'Eliminar': 'Delete',
  'Eliminar corte': 'Delete slice',
  'Eliminar del launchpad': 'Remove from launchpad',
  'Eliminar fixture': 'Delete fixture',
  'En caché': 'Cached',
  'En espera': 'Standby',
  'EN VIVO': 'LIVE',
  'Enfoque': 'Focus',
  'Enviar': 'Send',
  'Error de envío': 'Send error',
  'Error al convertir: ': 'Conversion error: ',
  'Escribí un nombre de modelo para el fixture': 'Enter a model name for the fixture',
  'Espejar fixtures alternos': 'Mirror alternate fixtures',
  'Estado': 'Status',
  'Estudio': 'Studio',
  'Fabricante': 'Manufacturer',
  'ffmpeg': 'ffmpeg',
  'fixture': 'fixture',
  'Fixture': 'Fixture',
  'fixture(s)': 'fixture(s)',
  'fixture(s) · perfil, modo, universo y dirección DMX':
    'fixture(s) · profile, mode, universe and DMX address',
  'fixture(s) reciben los pads': 'fixture(s) receive the pads',
  'Fixture importado al catálogo local': 'Fixture imported into the local catalog',
  'Fixtures': 'Fixtures',
  'Fixtures seleccionados': 'Selected fixtures',
  'Fixtures y universos': 'Fixtures and universes',
  'Fijo': 'Fixed',
  'Forma': 'Shape',
  'Formato': 'Format',
  'Fotogramas objetivo': 'Target frames',
  'fps': 'fps',
  'Frost': 'Frost',
  'Generador': 'Generator',
  'Generando miniaturas': 'Generating thumbnails',
  'Genérico': 'Generic',
  'GIF': 'GIF',
  'Gobo': 'Gobo',
  'GPU': 'GPU',
  'Grupo': 'Group',
  'Guarda o abre un proyecto para editar sus salidas.':
    'Save or open a project to edit its outputs.',
  'Guardar': 'Save',
  'Guardar ajustes': 'Save settings',
  'Guardar en launchpad': 'Save to launchpad',
  'Guardar perfil': 'Save profile',
  'Guardar proyecto': 'Save project',
  'Hay': 'There is',
  'Hay una actualización de OSVJ publicada en GitHub: pasás de la v':
    'An OSVJ update has been published on GitHub: you are on v',
  'Haz clic en una columna para lanzar; doble clic en una celda para lanzar ese clip':
    'Click a column to launch; double-click a cell to launch that clip',
  'Imagen': 'Image',
  'Inf. der.': 'Bottom right',
  'Inf. izq.': 'Bottom left',
  'Infinito (figura 8)': 'Infinity (figure 8)',
  'Intensidad': 'Intensity',
  'Interfaz Tauri + Svelte': 'Tauri + Svelte interface',
  'Invertir sentido': 'Reverse direction',
  'La biblioteca y las miniaturas se cargan en segundo plano mientras el estudio permanece cerrado.':
    'The library and thumbnails load in the background while the studio stays closed.',
  'La carta muestra hora, pantalla y tamaño del corte seleccionado; se actualiza al mover o redimensionar.':
    'The test card shows the time, screen and size of the selected slice; it updates when moved or resized.',
  'La columna ': 'Column ',
  'La conversión se pausa durante la reproducción o grabación. 0 conserva el tamaño original.':
    'Conversion pauses during playback or recording. 0 keeps the original size.',
  'La conversión sigue en segundo plano si sigues trabajando; el progreso queda en la barra inferior.':
    'Conversion continues in the background if you keep working; progress stays in the bottom bar.',
  'Lado a lado (espejado)': 'Side by side (mirrored)',
  'Lanza una columna o un clip para empezar': 'Launch a column or a clip to get started',
  'Lanza una columna o un clip para verlo aquí y en el monitor EN VIVO.':
    'Launch a column or a clip to see it here and on the LIVE monitor.',
  'Lanzador de clips': 'Clip launcher',
  'Lanzar clip en esta capa': 'Launch clip on this layer',
  'Las versiones nuevas se detectan en github.com/byKarpe/OSVJ usando etiquetas vX.Y.Z y te avisan al arrancar.':
    'New versions are detected at github.com/byKarpe/OSVJ using vX.Y.Z tags and notify you on startup.',
  'Leyendo biblioteca': 'Reading library',
  'Leyendo carpeta…': 'Reading folder…',
  'Lienzo de salida': 'Output canvas',
  'LightShow': 'LightShow',
  'Listo': 'Ready',
  'Llenar lienzo': 'Fill canvas',
  'Los cortes desactivados no se dibujan en la salida.':
    'Disabled slices are not drawn on the output.',
  'Maestro': 'Master',
  'Mapeo': 'Mapping',
  'Mapeo de salida': 'Output mapping',
  'Mapeo de salida abierto': 'Output mapping opened',
  'Mapeo de salida…': 'Output mapping…',
  'Más tarde': 'Later',
  'más…': 'more…',
  'Master': 'Master',
  'Maximizar': 'Maximize',
  'Medios': 'Media',
  'Menú': 'Menu',
  'Mezclar efectos': 'Blend effects',
  'Mi Moving Head': 'My Moving Head',
  'Minimizar': 'Minimize',
  'Modelo': 'Model',
  'Modo': 'Mode',
  'Modo 1': 'Mode 1',
  'Modo de color': 'Color mode',
  'Modo Estudio': 'Studio mode',
  'Modo LightShow': 'LightShow mode',
  'Modo LightShow · DMX': 'LightShow mode · DMX',
  'Mostrar u ocultar capa': 'Show or hide layer',
  'Motor': 'Engine',
  'Movimiento': 'Movement',
  'Movimiento aplicado a los fixtures seleccionados': 'Movement applied to selected fixtures',
  'Movimiento eliminado del launchpad': 'Movement removed from launchpad',
  'Movimientos': 'Movements',
  'MP4, MOV, MKV, AVI, WebM…': 'MP4, MOV, MKV, AVI, WebM…',
  'Mixto': 'Mixed',
  'Nada lanzado todavía': 'Nothing playing yet',
  'Negro': 'Black',
  'NEGRO': 'BLACK',
  'No avisar de esta versión': "Don't notify about this version",
  'No hay cortes. Añade uno para empezar a mapear.':
    'No slices. Add one to start mapping.',
  'No hay direcciones libres en el universo para ese fixture':
    'No free addresses in the universe for that fixture',
  'No hay perfiles disponibles': 'No profiles available',
  'No hay proyecto cargado': 'No project loaded',
  'No se pudo iniciar la interfaz': 'Could not start the interface',
  'No se pudo iniciar LightShow': 'Could not start LightShow',
  'No volver a preguntar': "Don't ask again",
  'Nombre': 'Name',
  'Nueva versión': 'New version',
  'Nueva versión disponible': 'New version available',
  'Nuevo efecto': 'New effect',
  'Nuevo movimiento': 'New movement',
  'o al': 'or to',
  'Objetivo': 'Target',
  'Opacidad': 'Opacity',
  'Open Fixture Library (online)': 'Open Fixture Library (online)',
  'OpenSource VJ': 'OpenSource VJ',
  'OpenSource VJ byKarpe': 'OpenSource VJ byKarpe',
  'Origen (0–1)': 'Origin (0–1)',
  'Óvalo': 'Oval',
  'Pads': 'Pads',
  'Pan': 'Pan',
  'Pan fino': 'Fine pan',
  'Pantalla': 'Screen',
  'paq.': 'pkg.',
  'paquete(s)': 'package(s)',
  'para añadir uno.': 'to add one.',
  'Parar todo': 'Stop all',
  'Parcheo de fixtures': 'Fixture patching',
  'Parpadeo': 'Blink',
  'Perfil': 'Profile',
  'Perfil creado: ': 'Profile created: ',
  'Perfiles de Open Fixture Library (MIT). Se importan a tu catálogo local; no se copian perfiles de software comercial.':
    'Open Fixture Library profiles (MIT). They are imported into your local catalog; profiles from commercial software are not copied.',
  'Perfiles genéricos listos para parchear': 'Generic profiles ready to patch',
  'Perspectiva (esquinas)': 'Perspective (corners)',
  'Personalizado': 'Custom',
  'Poné un nombre al efecto': 'Enter a name for the effect',
  'Poné un nombre al movimiento': 'Enter a name for the movement',
  'PREVIEW': 'PREVIEW',
  'Preparando motor y shaders': 'Preparing engine and shaders',
  'Profundidad': 'Depth',
  'Proyecto': 'Project',
  'Proyecto guardado': 'Project saved',
  'Publicada': 'Published',
  'Pulso': 'Pulse',
  'Quitar': 'Remove',
  'Quitar color': 'Remove color',
  'RAM': 'RAM',
  'Re-lanzar': 'Relaunch',
  'Rectángulo': 'Rectangle',
  'Redimensionar': 'Resize',
  'Redondeo': 'Rounding',
  'Reiniciar esquinas': 'Reset corners',
  'Reloj en marcha': 'Clock running',
  'Reloj en pausa': 'Clock paused',
  'Rendimiento': 'Performance',
  'Respiración': 'Breathe',
  'Resolución': 'Resolution',
  'Resolución de trabajo': 'Working resolution',
  'Rojo': 'Red',
  'Rombo': 'Diamond',
  'Rueda de color': 'Color wheel',
  'Ruta': 'Path',
  'Rutas y diagnóstico': 'Paths and diagnostics',
  'Salida': 'Output',
  'Salida Art-Net': 'Art-Net output',
  'Se abrirá la página de descarga de GitHub en tu navegador.':
    'The GitHub download page will open in your browser.',
  'Seguir trabajando': 'Keep working',
  'Selección': 'Selection',
  'Selecciona un medio en la biblioteca para asignarlo, o una celda de la matriz para lanzar su clip.':
    'Select a media item in the library to assign it, or a matrix cell to launch its clip.',
  'Secuencia': 'Sequence',
  'Shaders compilados': 'Shaders compiled',
  'Shaders en caché': 'Shaders cached',
  'Shutter': 'Shutter',
  'Sin conexión con el catálogo online (': 'No connection to the online catalog (',
  'Sin corte': 'No slice',
  'Sin fixtures. Añadí uno y elegí perfil, modo, universo y dirección.':
    'No fixtures. Add one and choose profile, mode, universe and address.',
  'Sin miniaturas pendientes': 'No pending thumbnails',
  'Sin resultados para «': 'No results for «',
  'Sin selección': 'No selection',
  'Strobe': 'Strobe',
  'Suavizado': 'Softness',
  'Subir': 'Up',
  'Superposición temporal de efectos y colores': 'Temporary overlay of effects and colors',
  'Sup. der.': 'Top right',
  'Sup. izq.': 'Top left',
  'Tamaño': 'Size',
  'Tilt': 'Tilt',
  'Tilt fino': 'Fine tilt',
  'Todas las capas detenidas': 'All layers stopped',
  'Todo en caché': 'Everything cached',
  'Todos': 'All',
  'Todavía no creaste efectos propios. Los que guardes aparecen acá y en el launchpad de Pads.':
    "You haven't created custom effects yet. Saved ones appear here and on the Pads launchpad.",
  'Todavía no creaste movimientos propios. Los que guardes aparecen acá y en el launchpad de Pads.':
    "You haven't created custom movements yet. Saved ones appear here and on the Pads launchpad.",
  'Todavía no hay fixtures parcheados. Andá a': 'No fixtures patched yet. Go to',
  'Transición suave': 'Smooth transition',
  'Triángulo': 'Triangle',
  'Ultravioleta': 'Ultraviolet',
  'U': 'U',
  'Universo': 'Universe',
  'Universo Art-Net': 'Art-Net universe',
  'Universos DMX': 'DMX universes',
  'Universos DMX, parcheo de fixtures, pads de movimiento, colores/efectos, mezcla temporal y Art-Net.':
    'DMX universes, fixture patching, movement pads, colors/effects, temporary blending and Art-Net.',
  'Usar sin convertir': 'Use without converting',
  'Usuario': 'User',
  'v': 'v',
  'Velocidad': 'Speed',
  'Velocidad efecto': 'Effect speed',
  'Verde': 'Green',
  'Ver progreso de conversión DXV3': 'View DXV3 conversion progress',
  'Versión': 'Version',
  'Versión actual': 'Current version',
  'Versión instalada': 'Installed version',
  'Vídeo': 'Video',
  'VIDEO': 'VIDEO',
  'Video en vivo, mapeo de pantallas, carta de ajuste, lanzador de clips, DXV3 y convertidor.':
    'Live video, screen mapping, test card, clip launcher, DXV3 and converter.',
  'vídeo(s) que no están en formato apto para GPU. Convertirlos a DXV3 libera CPU y\n          evita tirones durante el directo.':
    'video(s) not in a GPU-ready format. Converting them to DXV3 frees CPU and avoids stutters during live shows.',
  'Visible': 'Visible',
  'Vista previa': 'Preview',
  'Vista previa de la salida': 'Output preview',
  'Volver a': 'Back to',
  'X': 'X',
  'XF': 'XF',
  'Y': 'Y',
  'Zoom': 'Zoom',
  'Generando miniaturas…': 'Generating thumbnails…',
  'Iniciando…': 'Starting…',
  'Listo · ': 'Ready · ',
  'Cargando…': 'Loading…',
  'Actualizar índice': 'Refresh index',
  'Al día': 'Up to date',
  'Aplicar como efecto base': 'Apply as base effect',
  'Art-Net activo': 'Art-Net active',
  'Buscando en GitHub…': 'Searching GitHub…',
  'Buscar actualizaciones': 'Check for updates',
  'CAPA BASE': 'BASE LAYER',
  'Carpeta vacía': 'Empty folder',
  'Clic para aplicar el efecto/color base a los fixtures seleccionados.':
    'Click to apply the base effect/color to selected fixtures.',
  'Convierte vídeos a DXV3 para reproducirlos en GPU sin gastar CPU.':
    'Convert videos to DXV3 to play them on GPU without spending CPU.',
  'Elegir vídeo': 'Choose video',
  'Elige un vídeo para convertir': 'Choose a video to convert',
  'En marcha': 'Running',
  'ffmpeg listo': 'ffmpeg ready',
  'Importar y añadir': 'Import and add',
  'Índice online no cargado': 'Online index not loaded',
  'Mantener presionado para superponer': 'Hold to overlay',
  'Mezcla activa: mantené presionado un pad para superponerlo; al soltar vuelve el efecto base.':
    'Active blend: hold a pad to overlay it; release to return to the base effect.',
  'MEZCLA TEMPORAL ACTIVA': 'TEMPORARY BLEND ACTIVE',
  'No encontrado': 'Not found',
  'No se pudo comprobar': 'Could not check',
  'Renderizando vista previa…': 'Rendering preview…',
  'Rendimiento, conversión y rutas del programa.':
    'Performance, conversion and application paths.',
  'Salida Art-Net desactivada': 'Art-Net output disabled',
  'Salida en negro': 'Output blackout',
  'Salidas, cortes (slices), perspectiva y formas. Arrastra los cortes sobre el lienzo.':
    'Outputs, slices, perspective and shapes. Drag slices on the canvas.',
  'Sin grupo': 'Ungrouped',
  'Sin resultados': 'No results',
  'Sin señal en directo': 'No live signal',
  'Sin vista previa': 'No preview',
};

interface Rule {
  re: RegExp;
  to: string;
}

/** Reglas para textos construidos con valores dinámicos. */
const rules: Rule[] = [
  { re: /^«(.+)» en (.+) · Columna (\d+)$/, to: '«$1» in $2 · Column $3' },
  { re: /^(.+) copia$/, to: '$1 copy' },
  { re: /^(\d+) de (\d+) · (.+)$/, to: '$1 of $2 · $3' },
  { re: /^(\d+) resultado\(s\) para «(.*)»$/, to: '$1 result(s) for «$2»' },
  { re: /^(.+) añadido en (.+) · dirección (.+)$/, to: '$1 added on $2 · address $3' },
  { re: /^(\d+) elementos$/, to: '$1 items' },
  { re: /^(\d+) medios$/, to: '$1 media items' },
  { re: /^(\d+) canales$/, to: '$1 channels' },
  { re: /^(\d+) en caché · (\d+) nuevas$/, to: '$1 cached · $2 new' },
  { re: /^(\d+) en caché$/, to: '$1 cached' },
  { re: /^Canal (\d+)$/, to: 'Channel $1' },
  { re: /^Capa (\d+) · Columna (\d+)$/, to: 'Layer $1 · Column $2' },
  { re: /^Capa (\d+) · «(.+)» lanzado$/, to: 'Layer $1 · «$2» launched' },
  { re: /^Columna (\d+) lanzada · (\d+) clip\(s\)$/, to: 'Column $1 launched · $2 clip(s)' },
  { re: /^Corte (\d+)$/, to: 'Slice $1' },
  { re: /^Efecto guardado en el launchpad: (.+)$/, to: 'Effect saved to launchpad: $1' },
  { re: /^Error al convertir: (.+)$/, to: 'Conversion error: $1' },
  { re: /^Fixture importado al catálogo local$/, to: 'Fixture imported into the local catalog' },
  { re: /^GitHub respondió (\d+)$/, to: 'GitHub responded $1' },
  { re: /^HTTP (\d+)$/, to: 'HTTP $1' },
  { re: /^Importado y añadido: (.+) · (.+)$/, to: 'Imported and added: $1 · $2' },
  { re: /^La columna (\d+) está vacía$/, to: 'Column $1 is empty' },
  { re: /^Listo · (.+)$/, to: 'Ready · $1' },
  { re: /^Movimiento guardado en el launchpad: (.+)$/, to: 'Movement saved to launchpad: $1' },
  { re: /^No se pudieron guardar los ajustes: (.+)$/, to: 'Could not save settings: $1' },
  { re: /^No se pudo abrir el enlace: (.+)$/, to: 'Could not open link: $1' },
  { re: /^No se pudo comprobar actualizaciones: (.+)$/, to: 'Could not check for updates: $1' },
  { re: /^No se pudo convertir (.+): (.+)$/, to: 'Could not convert $1: $2' },
  { re: /^No se pudo guardar: (.+)$/, to: 'Could not save: $1' },
  { re: /^No se pudo importar: (.+)$/, to: 'Could not import: $1' },
  { re: /^Nueva versión disponible: v(.+)$/, to: 'New version available: v$1' },
  { re: /^Pantalla (\d+)$/, to: 'Screen $1' },
  { re: /^Perfil creado: (.+)$/, to: 'Profile created: $1' },
  { re: /^Salida (\d+) creada$/, to: 'Output $1 created' },
  { re: /^Salida (\d+)$/, to: 'Output $1' },
  { re: /^Salida duplicada$/, to: 'Output duplicated' },
  { re: /^Salida eliminada$/, to: 'Output deleted' },
  { re: /^Tenés la última versión \(v(.+)\)$/, to: 'You have the latest version (v$1)' },
  { re: /^Universo (\d+)$/, to: 'Universe $1' },
  { re: /^Vista previa: (.+)$/, to: 'Preview: $1' },
  { re: /^(\d+)\.(\d+)\.(\d+) · Preparando el estudio$/, to: '$1.$2.$3 · Preparing the studio' },
  { re: /^v(\d+\.\d+\.\d+) · Preparando el estudio$/, to: 'v$1 · Preparing the studio' },
  { re: /^(\d+) de (\d+) · (.+)$/, to: '$1 of $2 · $3' },
  { re: /^Versión (\d+)$/, to: 'Version $1' },
  { re: /^(\d+)\.(\d+)\.(\d+)$/, to: '$1.$2.$3' },
];

function translateTrimmed(value: string): string | null {
  if (Object.prototype.hasOwnProperty.call(translations, value)) {
    return translations[value];
  }
  for (const rule of rules) {
    if (rule.re.test(value)) {
      return value.replace(rule.re, rule.to);
    }
  }
  return null;
}

/** Traduce un texto de interfaz preservando espacios exteriores. */
export function translateText(raw: string): string {
  if (get(language) !== 'en') return raw;
  const match = raw.match(/^(\s*)([\s\S]*?)(\s*)$/);
  if (!match) return raw;
  const [, lead, core, trail] = match;
  if (!core) return raw;
  const translated = translateTrimmed(core);
  return translated === null ? raw : `${lead}${translated}${trail}`;
}

interface NodeState {
  original: string;
  rendered: string;
}

const TEXT_ATTRS = ['placeholder', 'title', 'aria-label', 'alt'];

/**
 * Acción Svelte: traduce el subárbol DOM al inglés y lo restaura al español.
 * Escucha mutaciones para cubrir texto dinámico (toasts, estado, listas).
 */
export function translated(node: HTMLElement) {
  const textState = new WeakMap<Text, NodeState>();
  const attrState = new WeakMap<Element, Map<string, NodeState>>();
  let applying = false;

  function applyText(text: Text) {
    const cur = text.nodeValue ?? '';
    let state = textState.get(text);
    if (!state) {
      state = { original: cur, rendered: cur };
      textState.set(text, state);
    } else if (cur !== state.rendered && cur !== state.original) {
      state.original = cur;
    }
    const lang = get(language);
    const next = lang === 'en' ? translateText(state.original) : state.original;
    state.rendered = next;
    if (cur !== next) text.nodeValue = next;
  }

  function applyElement(el: Element) {
    for (const attr of TEXT_ATTRS) {
      const cur = el.getAttribute(attr);
      if (cur === null) continue;
      let map = attrState.get(el);
      if (!map) {
        map = new Map();
        attrState.set(el, map);
      }
      let state = map.get(attr);
      if (!state) {
        state = { original: cur, rendered: cur };
        map.set(attr, state);
      } else if (cur !== state.rendered && cur !== state.original) {
        state.original = cur;
      }
      const next = get(language) === 'en' ? translateText(state.original) : state.original;
      state.rendered = next;
      if (cur !== next) el.setAttribute(attr, next);
    }
  }

  function walk(root: Node) {
    applyTextOrElement(root);
    const children = root.childNodes;
    for (let i = 0; i < children.length; i += 1) walk(children[i]);
  }

  function applyTextOrElement(n: Node) {
    if (n.nodeType === Node.TEXT_NODE) applyText(n as Text);
    else if (n.nodeType === Node.ELEMENT_NODE) applyElement(n as Element);
  }

  let everTranslated = false;

  function applyFull() {
    if (applying) return;
    const lang = get(language);
    if (lang === 'es' && !everTranslated) return;
    if (lang === 'en') everTranslated = true;
    applying = true;
    try {
      walk(node);
    } finally {
      applying = false;
    }
  }

  const observer = new MutationObserver((records) => {
    if (applying) return;
    if (get(language) !== 'en') return;
    everTranslated = true;
    applying = true;
    try {
      for (const record of records) {
        if (record.type === 'childList') {
          for (let i = 0; i < record.addedNodes.length; i += 1) {
            walk(record.addedNodes[i]);
          }
        } else if (record.type === 'characterData') {
          applyText(record.target as Text);
        } else if (record.type === 'attributes' && record.target.nodeType === Node.ELEMENT_NODE) {
          applyElement(record.target as Element);
        }
      }
    } finally {
      applying = false;
    }
  });
  observer.observe(node, {
    childList: true,
    subtree: true,
    characterData: true,
    attributes: true,
    attributeFilter: TEXT_ATTRS,
  });
  const unsubscribe = language.subscribe(() => {
    queueMicrotask(applyFull);
  });
  applyFull();

  return {
    destroy() {
      observer.disconnect();
      unsubscribe();
    },
  };
}
