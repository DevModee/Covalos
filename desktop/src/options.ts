import type { Prefs } from "./prefs";

// The single list of settings. The screen, the search, the checks of what was saved and the
// reset all come from here.
export type Category =
	| "general"
	| "look"
	| "editor"
	| "terminal"
	| "luma"
	| "chat"
	| "agents"
	| "usage"
	| "marketplace"
	| "alerts"
	| "keys"
	| "data"
	| "about";
type Base = { key: keyof Prefs; title: string; detail: string; group: string };
export type Option = Base &
	(
		| { kind: "switch" }
		| { kind: "choice"; choices: [string, string][] }
		| { kind: "number"; min: number; max: number; step: number; unit?: string }
	);

export const categories: [Category, string, string][] = [
	["general", "General", ""],
	["look", "Apariencia", ""],
	["alerts", "Avisos", ""],
	["keys", "Atajos de teclado", ""],
	["editor", "Editor", "Código"],
	["terminal", "Terminal", "Código"],
	["luma", "Luma", "Agentes"],
	["chat", "Conversación", "Agentes"],
	["agents", "Modelos y permisos", "Agentes"],
	["usage", "Uso y límites", "Agentes"],
	["marketplace", "Marketplace", "Covalos"],
	["data", "Datos y privacidad", "Covalos"],
	["about", "Acerca de", "Covalos"],
];

const on = (
	key: keyof Prefs,
	group: string,
	title: string,
	detail: string,
): Option => ({ kind: "switch", key, group, title, detail });
const pick = (
	key: keyof Prefs,
	group: string,
	title: string,
	detail: string,
	choices: [string, string][],
): Option => ({ kind: "choice", key, group, title, detail, choices });
const count = (
	key: keyof Prefs,
	group: string,
	title: string,
	detail: string,
	[min, max, step]: [number, number, number],
	unit?: string,
): Option => ({
	kind: "number",
	key,
	group,
	title,
	detail,
	min,
	max,
	step,
	unit,
});

export const options: Partial<Record<Category, Option[]>> = {
	general: [
		pick(
			"welcome",
			"Al abrir Covalos",
			"Empezar con",
			"Luma te saluda en Chat y tus archivos quedan listos detrás.",
			[
				["luma", "Luma"],
				["last", "Donde quedé"],
			],
		),
		pick(
			"startMode",
			"Al abrir un proyecto",
			"Modo inicial",
			"Para los proyectos que abrís por primera vez. Los demás recuerdan el último que usaste.",
			[
				["ade", "Chat"],
				["ide", "Code"],
			],
		),
		on(
			"restore",
			"Al abrir un proyecto",
			"Retomar donde quedaste",
			"Vuelve a abrir los archivos y la conversación de la última vez.",
		),
		on(
			"homeFiles",
			"Al abrir un proyecto",
			"Archivos recientes en el inicio",
			"Los muestra junto a las tareas pendientes.",
		),
		on(
			"nav",
			"Paneles",
			"Lista de tareas en Chat",
			"Si la cerrás, tus conversaciones abiertas pasan arriba como pestañas.",
		),
		on(
			"tree",
			"Paneles",
			"Panel de archivos",
			"Árbol, búsqueda y cambios junto al código.",
		),
		on(
			"others",
			"Lista de tareas",
			"Tareas de otros proyectos",
			"Aparecen mezcladas con las del proyecto abierto.",
		),
		on(
			"byProject",
			"Lista de tareas",
			"Agrupar por proyecto",
			"Cuando hay tareas de varios proyectos, cada uno con su encabezado.",
		),
		on(
			"settled",
			"Lista de tareas",
			"Tareas resueltas",
			"Muestra el grupo Resueltos al final de la lista.",
		),
		on(
			"confirmRemove",
			"Confirmaciones",
			"Al borrar una conversación",
			"Pregunta antes de eliminarla. No se puede deshacer.",
		),
		on(
			"confirmTerminal",
			"Confirmaciones",
			"Al cerrar la terminal",
			"Cerrar termina lo que esté corriendo. Ocultarla no.",
		),
	],
	look: [
		pick("theme", "Color", "Tema", "El color de toda la ventana.", [
			["dark", "Oscuro"],
			["dim", "Tenue"],
			["light", "Claro"],
			["system", "Sistema"],
		]),
		pick(
			"accent",
			"Color",
			"Acento",
			"Marca lo que está activo y la acción principal.",
			[
				["lime", "Lima"],
				["ice", "Hielo"],
				["peach", "Durazno"],
			],
		),
		on(
			"contrast",
			"Color",
			"Más contraste",
			"Refuerza textos secundarios y bordes.",
		),
		pick("text", "Forma", "Texto", "El tamaño de la interfaz.", [
			["normal", "Normal"],
			["large", "Grande"],
		]),
		pick(
			"density",
			"Forma",
			"Densidad",
			"El espacio entre los elementos de las listas y la conversación.",
			[
				["compact", "Compacta"],
				["normal", "Normal"],
				["relaxed", "Amplia"],
			],
		),
		pick(
			"round",
			"Forma",
			"Esquinas",
			"Cuánto se redondean paneles, pestañas y botones.",
			[
				["less", "Firmes"],
				["normal", "Normales"],
				["more", "Suaves"],
			],
		),
		on(
			"glass",
			"Forma",
			"Vidrio",
			"Transparencia y desenfoque en lo que flota. Apagarlo alivia la placa de video.",
		),
		pick(
			"motion",
			"Movimiento",
			"Animaciones",
			"Transiciones entre modos, menús y paneles.",
			[
				["normal", "Normales"],
				["quick", "Rápidas"],
				["off", "Apagadas"],
			],
		),
		on(
			"icons",
			"Movimiento",
			"Íconos animados",
			"Un gesto corto al pasar por un botón.",
		),
	],
	alerts: [
		on(
			"cliUpdates",
			"Versiones",
			"Avisar versiones nuevas de los CLI",
			"Consulta a npm la última versión publicada. Actualizar siempre lo decidís vos.",
		),
		on(
			"toast",
			"Cuando otra tarea te necesita",
			"Aviso en la ventana",
			"Si termina, falla o pide permiso una tarea que no estás viendo.",
		),
		on(
			"flash",
			"Cuando otra tarea te necesita",
			"Barra de tareas de Windows",
			"Covalos titila si está en segundo plano. Nunca toma el foco.",
		),
		on(
			"sound",
			"Cuando otra tarea te necesita",
			"Sonido",
			"Dos notas cortas cuando Luma termina o pide permiso.",
		),
	],
	editor: [
		count(
			"codeSize",
			"Texto",
			"Tamaño",
			"El de la letra del código.",
			[10, 24, 1],
			"px",
		),
		pick(
			"codeFont",
			"Texto",
			"Tipografía",
			"Cascadia y Consolas dependen de que estén instaladas en Windows.",
			[
				["jetbrains", "JetBrains Mono"],
				["cascadia", "Cascadia Code"],
				["consolas", "Consolas"],
			],
		),
		pick(
			"codeLine",
			"Texto",
			"Interlineado",
			"El aire entre una línea y la siguiente.",
			[
				["tight", "Compacto"],
				["normal", "Normal"],
				["loose", "Amplio"],
			],
		),
		on(
			"ligatures",
			"Texto",
			"Ligaduras",
			"Une signos como => o !== en un solo dibujo.",
		),
		on(
			"wrap",
			"Vista",
			"Ajustar líneas largas",
			"Continúan abajo en vez de salirse del panel.",
		),
		on(
			"lineNumbers",
			"Vista",
			"Números de línea",
			"En el margen izquierdo del código.",
		),
		on(
			"activeLine",
			"Vista",
			"Resaltar la línea actual",
			"La línea en la que está el cursor.",
		),
		on(
			"matches",
			"Vista",
			"Resaltar coincidencias",
			"Marca las otras apariciones de lo que seleccionás.",
		),
		on(
			"crumbs",
			"Vista",
			"Ruta y símbolo",
			"La línea bajo las pestañas con el archivo y la función actual.",
		),
		pick(
			"indent",
			"Escritura",
			"Sangría",
			"Lo que agrega Tab. Automática usa la del propio archivo.",
			[
				["auto", "Automática"],
				["tab", "Tabulación"],
				["2", "2 espacios"],
				["4", "4 espacios"],
			],
		),
		count(
			"tabSize",
			"Escritura",
			"Ancho de la tabulación",
			"Cuántas columnas ocupa en pantalla. No cambia el archivo.",
			[2, 8, 1],
		),
		on(
			"brackets",
			"Escritura",
			"Cerrar paréntesis y comillas",
			"Agrega el signo de cierre al escribir el de apertura.",
		),
		on(
			"ghost",
			"Ayuda",
			"Sugerencias al escribir",
			"Salen del propio archivo. No usan tu cuenta.",
		),
		count(
			"ghostDelay",
			"Ayuda",
			"Espera de la sugerencia",
			"El tiempo sin escribir antes de mostrarla.",
			[80, 1000, 40],
			"ms",
		),
		on(
			"lint",
			"Ayuda",
			"Errores de sintaxis",
			"Subraya y cuenta los de JSON, JavaScript y TypeScript.",
		),
		on(
			"askLuma",
			"Ayuda",
			"Botón «Pedir a Luma»",
			"Aparece al seleccionar código. El atajo funciona igual.",
		),
		pick(
			"autosave",
			"Guardado",
			"Guardado automático",
			"Nunca guarda sobre un conflicto ni mientras Luma escribe ese archivo.",
			[
				["off", "Apagado"],
				["blur", "Al salir del editor"],
				["delay", "Al dejar de escribir"],
			],
		),
		on(
			"trim",
			"Guardado",
			"Quitar espacios al final",
			"Al guardar. En Markdown no, porque ahí significan un salto.",
		),
		on(
			"finalLine",
			"Guardado",
			"Terminar con una línea vacía",
			"La agrega al guardar si falta.",
		),
		on(
			"tidyAgent",
			"Guardado",
			"Aplicar también al terminar una edición de Luma",
			"Respeta las opciones de espacios y línea final de arriba en los archivos que cambió el agente. Omite los cambios ajenos y los turnos interrumpidos.",
		),
		on(
			"diffFold",
			"Comparación",
			"Plegar lo que no cambió",
			"Al comparar con el último commit muestra solo los cambios y su contexto.",
		),
	],
	terminal: [
		count(
			"termSize",
			"Texto",
			"Tamaño",
			"El de la letra de la terminal.",
			[10, 24, 1],
			"px",
		),
		pick("termCursor", "Cursor", "Forma", "El cursor de la terminal.", [
			["bar", "Barra"],
			["block", "Bloque"],
			["underline", "Subrayado"],
		]),
		on(
			"termBlink",
			"Cursor",
			"Parpadeo",
			"Se detiene si apagás las animaciones.",
		),
		pick(
			"termScroll",
			"Comportamiento",
			"Líneas que recuerda",
			"Hasta dónde podés subir. Más líneas ocupan más memoria.",
			[
				["1000", "1.000"],
				["4000", "4.000"],
				["10000", "10.000"],
				["50000", "50.000"],
			],
		),
		on(
			"termCopy",
			"Comportamiento",
			"Copiar al seleccionar",
			"Lo seleccionado queda en el portapapeles.",
		),
	],
	luma: [
		on(
			"follow",
			"En el código",
			"Seguir a Luma",
			"Abre el archivo que está escribiendo, salvo que estés escribiendo vos.",
		),
		pick(
			"pace",
			"En el código",
			"Escritura en vivo",
			"Fluida reparte el texto para que se lea. Inmediata lo muestra apenas llega.",
			[
				["flow", "Fluida"],
				["instant", "Inmediata"],
			],
		),
		pick(
			"dock",
			"En el código",
			"Panel en Code",
			"Cómo aparece en los proyectos que abrís por primera vez.",
			[
				["folded", "Plegado"],
				["open", "Abierto"],
				["wide", "Grande"],
			],
		),
		on(
			"presence",
			"Presencia",
			"Avisar lo que nota",
			"Señala errores, comprobaciones que fallan y pedidos que repetís. Usa lo que ya está en tu computadora, sin gastar tokens, y calla mientras escribís.",
		),
		on(
			"gaze",
			"Presencia",
			"Seguir el puntero",
			"Los ojos miran hacia donde vas.",
		),
		on("float", "Presencia", "Flotar", "Un vaivén suave cuando está quieta."),
	],
	chat: [
		pick(
			"profile",
			"Ahorro",
			"Perfil del agente",
			"Ajusta cuánto contexto conservar y cómo elegir el modelo automático. Los tres perfiles mantienen las comprobaciones.",
			[
				["save", "Ahorro"],
				["balanced", "Equilibrado"],
				["quality", "Máxima calidad"],
			],
		),
		on(
			"splitTasks",
			"Ahorro",
			"Separar tareas independientes",
			"Al cambiar de tema, ofrece otro chat. Si lo pedís o la tarea ya está resuelta, lo elige antes de enviar. Podés deshacer la elección.",
		),
		on(
			"projectHints",
			"Ahorro",
			"Ubicar el código con el mapa",
			"Incluye solo rutas, símbolos, líneas que cambiaron y comprobaciones útiles. El agente puede ampliar la búsqueda.",
		),
		on(
			"textHints",
			"Ahorro",
			"Compartir el mapa con agentes de texto",
			"También permite enviar las pistas del mapa y los diagnósticos a OpenCode y al CLI de terminal. Requiere activar el mapa.",
		),
		on(
			"guideSkills",
			"Ahorro",
			"Buenas prácticas integradas",
			"Activa solo las guías necesarias para aclarar, diagnosticar, probar, verificar o retomar una tarea. No instala nada en el proyecto.",
		),
		pick(
			"inputLimit",
			"Ahorro",
			"Tope de texto por envío",
			"Frena antes de enviar si el texto preparado supera esta estimación de tokens. Incluye el resumen y los adjuntos de texto. No cubre imágenes, historial interno, herramientas ni respuesta.",
			[
				["0", "Sin tope"],
				["4000", "4.000"],
				["8000", "8.000"],
				["16000", "16.000"],
				["32000", "32.000"],
			],
		),
		on(
			"brief",
			"Respuestas",
			"Cortas y directas",
			"Primero el resultado, sin introducciones ni nada que no hayas pedido. Si querés detalle, pedilo.",
		),
		on(
			"hints",
			"Respuestas",
			"Sugerir el próximo paso",
			"Aparece transparente en el cuadro, según tu objetivo. Tab lo escribe. Suma unas pocas palabras a cada respuesta.",
		),
		pick(
			"compact",
			"Respuestas",
			"Compactar chats largos",
			"Retoma el objetivo, las decisiones, los archivos y los pendientes en una sesión breve. Tu historial queda disponible. El resumen se arma en tu computadora.",
			[
				["auto", "Automático"],
				["ask", "Preguntar"],
				["off", "Nunca"],
			],
		),
		pick(
			"enter",
			"Escribir",
			"Enviar con",
			"La otra combinación agrega una línea.",
			[
				["enter", "Enter"],
				["ctrl", "Ctrl+Enter"],
			],
		),
		pick(
			"chatWidth",
			"Leer",
			"Ancho de la conversación",
			"En Chat, con el editor cerrado.",
			[
				["normal", "Normal"],
				["wide", "Amplio"],
			],
		),
		on(
			"grouped",
			"Leer",
			"Agrupar acciones",
			"Junta lecturas y comandos seguidos en una línea.",
		),
		on(
			"usage",
			"Leer",
			"Consumo de cada turno",
			"Tokens y costo equivalente, cuando el proveedor los informa.",
		),
		on(
			"rail",
			"Leer",
			"Marcas de navegación",
			"Un trazo por mensaje al costado para saltar a cualquiera.",
		),
	],
	agents: [
		on(
			"edits",
			"Permisos",
			"Permitir que edite archivos",
			"Apagado, Luma solo lee y responde. Para revisar cada cambio elegí «Aprobar» junto al mensaje.",
		),
		pick(
			"turnMinutes",
			"Gasto",
			"Tiempo máximo por turno",
			"Detiene el proceso del agente al cumplirse el plazo. Se conserva lo que ya alcanzó a hacer. Cada proveedor puede tener su propio límite menor.",
			[
				["0", "Sin tope"],
				["2", "2 min"],
				["5", "5 min"],
				["15", "15 min"],
				["30", "30 min"],
			],
		),
		pick(
			"budget",
			"Gasto",
			"Tope por turno",
			"Al llegar, termina la respuesta en curso y se detiene: puede pasarse un poco. Solo con Claude. Si usás un plan, es el costo equivalente.",
			[
				["0", "Sin tope"],
				["0.5", "US$ 0,50"],
				["1", "US$ 1"],
				["3", "US$ 3"],
				["10", "US$ 10"],
			],
		),
	],
};
export const all = Object.values(options).flat();
