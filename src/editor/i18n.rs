//! Interface localization. English source strings are the keys; Spanish (neutral) is the
//! first translation. Unknown keys fall back to English, so agent output, file names,
//! commands and product names are never altered.
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Language {
    #[default]
    English,
    Spanish,
}

impl Language {
    pub(super) const ALL: [Self; 2] = [Self::English, Self::Spanish];
    pub(super) fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Spanish => "Español",
        }
    }
    /// Spanish when the Windows UI language is Spanish, English otherwise.
    pub(super) fn system() -> Self {
        #[cfg(windows)]
        {
            // LANGID: the low 10 bits are the primary language; 0x0A is Spanish.
            let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
            if id & 0x3ff == 0x0a {
                return Self::Spanish;
            }
        }
        #[cfg(not(windows))]
        if std::env::var("LANG").is_ok_and(|l| l.starts_with("es")) {
            return Self::Spanish;
        }
        Self::English
    }
}

thread_local! {
    static ACTIVE: Cell<Language> = const { Cell::new(Language::English) };
}

pub(super) fn set(language: Language) {
    ACTIVE.with(|a| a.set(language));
}

pub(super) fn active() -> Language {
    ACTIVE.with(Cell::get)
}

fn spanish() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| SPANISH.iter().copied().collect())
}

/// Translate an interface string for the active language.
pub(super) fn tr(text: &str) -> &str {
    if active() == Language::Spanish
        && let Some(es) = spanish().get(text)
    {
        return es;
    }
    text
}

/// Translate a template and substitute `{key}` placeholders.
pub(super) fn trf(template: &'static str, values: &[(&str, String)]) -> String {
    let mut out = tr(template).to_owned();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

const SPANISH: &[(&str, &str)] = &[
    ("Open Guided Mode", "Abrir Modo Guiado"),
    ("Guided Learning Studio", "Estudio de Aprendizaje Guiado"),
    (
        "Describe what to build or paste a repository or course link. Covalos turns it into steps you type yourself.",
        "Describí qué querés construir o pegá un link a un repositorio o curso. Covalos lo convierte en pasos que escribís vos.",
    ),
    ("Learn mode", "Aprender"),
    (
        "Explanations per line, call flow on hover, XP and streaks",
        "Explicación por línea, flujo de llamadas al pasar el mouse, XP y racha",
    ),
    ("Code only", "Solo código"),
    (
        "Type the code line by line, without explanations",
        "Escribís el código línea por línea, sin explicaciones",
    ),
    (
        "Code-along without explanation cards",
        "Código paso a paso, sin tarjetas de explicación",
    ),
    (
        "Explanations, call flow on hover and XP",
        "Explicaciones, flujo de llamadas al pasar el mouse y XP",
    ),
    (
        "Paste a link (e.g. aprenderust.dev, GitHub repo) or write what you want to learn…",
        "Pegá un link (ej. aprenderust.dev, repo de GitHub) o escribí qué querés aprender…",
    ),
    ("Building lesson…", "Armando lección…"),
    ("Start lesson →", "Empezar lección →"),
    ("Quick start", "Inicio rápido"),
    ("Learn this repo", "Aprender de este repo"),
    ("Hands-on lab", "Lab práctico"),
    ("Explain another way ↻", "Explicámelo de otra forma ↻"),
    (
        "Ask the AI to explain this block in simpler words with an analogy",
        "Pedile a la IA que explique este bloque de otra forma, más simple y con una analogía",
    ),
    ("Learn hover", "Hover didáctico"),
    (
        "Highlight code blocks on hover in the editor to explain what they do and what calls what",
        "Resaltar bloques de código al pasar el mouse en el editor para explicar qué hacen y qué función llama a qué",
    ),
    ("Call flow", "Flujo de llamadas"),
    ("Why this block", "Por qué este bloque"),
    ("Code block", "Bloque de código"),
    ("React hook", "hook de React"),
    ("method call", "llamada a método"),
    ("imported function", "función importada"),
    ("function call", "llamada a función"),
    ("Save your changes?", "¿Guardar los cambios?"),
    (
        "This file has unsaved changes.",
        "Este archivo tiene cambios sin guardar.",
    ),
    (
        "One or more files have unsaved changes.",
        "Uno o más archivos tienen cambios sin guardar.",
    ),
    (
        "Choose how the agent should work in this project.",
        "Elegí cómo querés que trabaje el agente en este proyecto.",
    ),
    ("Commands", "Comandos"),
    ("Ask in this workspace", "Preguntar en este proyecto"),
    ("Open Luma Notch", "Abrir Luma"),
    (
        "Ask Luma or search files and commands",
        "Decile a Luma o buscá archivos y comandos",
    ),
    ("Waiting for your OK", "Esperando tu OK"),
    ("Search files (Ctrl+P)", "Buscar archivos (Ctrl+P)"),
    ("Agents & sessions", "Agentes y sesiones"),
    (
        "Search files and commands (Ctrl+P)",
        "Buscar archivos y comandos (Ctrl+P)",
    ),
    ("Open Agent Hub", "Abrir Agent Hub"),
    (
        "Scale spring and hover animations.",
        "Escala las animaciones de interfaz.",
    ),
    (
        "Independent text and icon scale for the file tree.",
        "Escala independiente para el árbol de archivos.",
    ),
    (
        "Scale the whole window interface.",
        "Escala toda la interfaz de la ventana.",
    ),
    (
        "How views enter when switching screens.",
        "Cómo entran las vistas al cambiar de pantalla.",
    ),
    (
        "Strengthen borders around panels and inputs.",
        "Refuerza los bordes de paneles y campos.",
    ),
    ("Reset", "Restablecer"),
    ("Good morning", "Buenos días"),
    ("Good afternoon", "Buenas tardes"),
    ("Good evening", "Buenas noches"),
    ("Continue where you left off", "Continuar donde dejaste"),
    ("Resume Guided Mode", "Retomar Modo Guiado"),
    ("Continue", "Continuar"),
    ("Pop out ↗", "Otra pantalla ↗"),
    ("Dock ↙", "Acoplar ↙"),
    (
        "Dock Guided Mode back inside the editor window",
        "Volver a acoplar el Modo Guiado dentro de la ventana del editor",
    ),
    (
        "Open Guided Mode in its own window so you can move or maximize it on another screen",
        "Abrir el Modo Guiado en una ventana propia para moverlo o maximizarlo en otra pantalla",
    ),
    (
        "Increase Guided Mode text size",
        "Aumentar tamaño del texto guiado",
    ),
    (
        "Decrease Guided Mode text size",
        "Reducir tamaño del texto guiado",
    ),
    ("Steps", "Pasos"),
    ("Copy line", "Copiar línea"),
    ("Minimap", "Minimapa"),
    ("Code minimap", "Minimapa de código"),
    (
        "Show an interactive code overview on the right edge (hold Alt anytime to peek).",
        "Mostrar un resumen interactivo del código a la derecha (mantené Alt en cualquier momento para espiar).",
    ),
    (
        "Toggle code minimap (hold Alt anytime to peek)",
        "Mostrar u ocultar el minimapa (mantené Alt en cualquier momento para espiar)",
    ),
    ("Lines", "Líneas"),
    ("Click to jump", "Clic para ir"),
    ("+ Add provider", "+ Añadir proveedor"),
    ("Account storage", "Almacenamiento de la cuenta"),
    (
        "Add a provider to sign in with your subscription.",
        "Añadí un proveedor para iniciar sesión con tu suscripción.",
    ),
    ("Authenticated as {email}", "Sesión iniciada como {email}"),
    ("Cancel installation", "Cancelar instalación"),
    ("Cancelling installation", "Cancelando instalación"),
    ("Display name", "Nombre visible"),
    ("Downloaded {size} MiB", "{size} MiB descargados"),
    ("Downloading runtime", "Descargando el runtime"),
    (
        "Email unavailable from provider",
        "El proveedor no informa el correo",
    ),
    ("Enable provider", "Activar proveedor"),
    ("Install runtime", "Instalar runtime"),
    ("Installing runtime", "Instalando el runtime"),
    ("Open sign-in link", "Abrir enlace de inicio de sesión"),
    ("Copy sign-in link", "Copiar enlace de inicio de sesión"),
    ("PC login", "Sesión del equipo"),
    (
        "Plan unavailable from provider",
        "El proveedor no informa el plan",
    ),
    ("Preparing installation", "Preparando la instalación"),
    ("Provider sign-in", "Inicio de sesión del proveedor"),
    ("Providers", "Proveedores"),
    ("Runtime", "Runtime"),
    (
        "Waiting for Google sign-in.",
        "Esperando que inicies sesión con Google.",
    ),
    ("Manage providers", "Administrar proveedores"),
    ("Provider controlled", "Configurado por el proveedor"),
    ("Conversation options", "Opciones de la conversaci\u{f3}n"),
    ("Thread details", "Detalles de la conversaci\u{f3}n"),
    ("Limits", "L\u{ed}mites"),
    ("Cost", "Costo"),
    ("Tokens", "Tokens"),
    ("Session", "Sesi\u{f3}n"),
    ("Weekly", "Semanal"),
    ("remaining", "disponible"),
    ("Resets in", "Se renueva en"),
    (
        "Refresh to update",
        "Actualiz\u{e1} para consultar la cuota",
    ),
    (
        "Usage limits unavailable",
        "Sin datos de cuota del proveedor",
    ),
    ("Checking usage", "Consultando la cuota\u{2026}"),
    ("Cost not reported", "El proveedor no inform\u{f3} el costo"),
    ("Working", "Trabajando"),
    ("All accounts", "Todas las cuentas"),
    ("Starting", "Iniciando"),
    (
        "The provider did not apply the selected model.",
        "El proveedor no aplic\u{f3} el modelo elegido.",
    ),
    (
        "The provider did not apply the selected reasoning level.",
        "El proveedor no aplic\u{f3} el razonamiento elegido.",
    ),
    ("File name", "Nombre del archivo"),
    ("Folder name", "Nombre de la carpeta"),
    ("New terminal here", "Abrir terminal aqu\u{ed}"),
    ("Copy relative path", "Copiar ruta relativa"),
    (
        "Enter a path inside the workspace.",
        "Ingresá una ruta dentro del proyecto.",
    ),
    (
        "The path points outside the editable workspace.",
        "La ruta queda fuera de la carpeta editable del proyecto.",
    ),
    ("Missing parent folder.", "Falta la carpeta de destino."),
    ("Enter a name.", "Ingresá un nombre."),
    (
        "A folder cannot be moved into itself.",
        "Elegí un destino fuera de la carpeta que querés mover.",
    ),
    (
        "Select a regular file or folder inside the workspace.",
        "Elegí un archivo o carpeta dentro del proyecto.",
    ),
    (
        "That name is already in use.",
        "Ese nombre ya existe en la carpeta.",
    ),
    (
        "The parent folder does not exist.",
        "La carpeta de destino no existe.",
    ),
    ("Interface font", "Fuente de la interfaz"),
    ("Code font", "Fuente del c\u{f3}digo"),
    (
        "Menus, panels and conversations",
        "Men\u{fa}s, paneles y conversaciones",
    ),
    ("Editor and terminal", "Editor y terminal"),
    ("Reasoning", "Razonamiento"),
    ("Search models...", "Buscar modelos..."),
    ("Select model", "Elegir modelo"),
    ("Show more", "Mostrar más"),
    ("Add API key", "Añadir clave API"),
    (
        "Search & install official best-practice skills from skills.sh.",
        "Buscá e instalá skills de skills.sh.",
    ),
    ("No favorite models", "Todavía no tenés modelos favoritos"),
    ("No matching models", "No se encontraron modelos"),
    ("Add favorite", "Añadir a favoritos"),
    ("Remove favorite", "Quitar de favoritos"),
    ("Signing in", "Iniciando sesión"),
    ("Verifying sign-in", "Verificando inicio de sesión"),
    (
        "Starting Antigravity sign-in.",
        "Iniciando el acceso de Antigravity.",
    ),
    (
        "Checking Antigravity access and models.",
        "Comprobando el acceso y los modelos de Antigravity.",
    ),
    ("Migration required", "Migración necesaria"),
    (
        "Gemini CLI personal sign-in moved to Antigravity.",
        "Google trasladó el acceso con cuentas personales de Gemini CLI a Antigravity.",
    ),
    ("Set up Antigravity", "Configurar Antigravity"),
    ("Shared Google sign-in", "Sesión compartida de Google"),
    ("Dismiss notice", "Cerrar aviso"),
    ("Connect account", "Conectar cuenta"),
    ("Model unavailable", "Modelo no disponible"),
    (
        "The selected account is unavailable. Choose an account before sending.",
        "La cuenta seleccionada no está disponible. Elegí una cuenta antes de enviar.",
    ),
    (
        "The provider account changed. Start a new conversation for this login.",
        "Cambió la cuenta del proveedor. Iniciá una conversación nueva para esta sesión.",
    ),
    (
        "This model is no longer available for the selected account.",
        "El modelo ya no está disponible para la cuenta seleccionada.",
    ),
    (
        "The provider did not confirm a subscription login.",
        "El proveedor no confirmó el inicio de sesión por suscripción.",
    ),
    (
        "Codex could not confirm a fresh catalog for this account. Check sign-in to retry.",
        "Codex no pudo confirmar un catálogo actualizado para esta cuenta. Verificá el inicio de sesión para reintentar.",
    ),
    (
        "Sign in with the provider to use this account.",
        "Iniciá sesión con el proveedor para usar esta cuenta.",
    ),
    (
        "Connect an enabled agent account before starting a plan.",
        "Conectá una cuenta de agente habilitada antes de iniciar un plan.",
    ),
    (
        "This runtime does not expose the requested permission mode.",
        "Este runtime no ofrece el modo de permisos solicitado.",
    ),
    (
        "Codex did not confirm the API-key login.",
        "Codex no confirmó la conexión con la clave API.",
    ),
    (
        "Open a project folder first.",
        "Primero abrí una carpeta de proyecto.",
    ),
    (
        "Agents publish their results here as tasks finish.",
        "Los agentes publican resultados acá cuando terminan sus tareas.",
    ),
    (
        "Ask for a change, a review or an explanation. The agent works in the folder shown above.",
        "Pedí un cambio, una revisión o una explicación. El agente trabaja en la carpeta indicada arriba.",
    ),
    (
        "Connect Claude Code, Codex or Gemini with an official method",
        "Conectá una cuenta con el método oficial de su proveedor",
    ),
    (
        "Roles, accounts and budgets are set in the Orchestrator page. Your message becomes the objective.",
        "Los roles, las cuentas y los presupuestos se configuran en el orquestador. Tu mensaje se convierte en el objetivo.",
    ),
    ("Key saved", "Clave guardada"),
    ("No key", "Sin clave"),
    ("Set key.", "Configurar clave"),
    ("Authenticated", "Autenticado"),
    ("Checking.", "Verificando…"),
    ("Extra", "Extra alto"),
    ("Ultra", "Ultra"),
    ("Max", "Máximo"),
    ("Installation cancelled.", "Instalación cancelada."),
    ("Checking your account…", "Verificando tu cuenta…"),
    (
        "Before sending, pick a verified model.",
        "Antes de enviar, elegí un modelo verificado.",
    ),
    ("Copy output", "Copiar salida"),
    (
        "Copy the terminal text, including scrollback",
        "Copiar el texto de la terminal, incluido el historial",
    ),
    (
        "Interrupt the running program",
        "Interrumpir el programa en ejecución",
    ),
    ("Already formatted.", "El archivo ya tiene formato."),
    (
        "The language server could not format this file.",
        "El servidor de lenguaje no pudo formatear este archivo.",
    ),
    (
        "No language server can format this file.",
        "Ningún servidor de lenguaje puede formatear este archivo.",
    ),
    ("+ Add AI", "+ Añadir IA"),
    ("+ New conversation", "+ Nueva conversación"),
    ("Add", "Añadir"),
    ("Add AI", "Añadir IA"),
    (
        "Add a decision or contract for all agents",
        "Agregá una decisión o contrato para todos los agentes",
    ),
    ("Add an account first.", "Primero agregá una cuenta."),
    ("Add another", "Añadir otra"),
    (
        "Agents are unavailable.",
        "Los agentes no están disponibles.",
    ),
    ("Allow for session", "Permitir en la sesión"),
    (
        "An agent is writing the plan…",
        "Un agente está escribiendo el plan…",
    ),
    (
        "Anyone with the link can open it until you stop the tunnel. No Cloudflare account is used.",
        "Cualquiera con el enlace puede abrirlo hasta que detengas el túnel. No se usa ninguna cuenta de Cloudflare.",
    ),
    ("Automatic", "Automático"),
    ("Cancel plan", "Cancelar plan"),
    ("Check again", "Comprobar de nuevo"),
    ("Check sign-in", "Comprobar sesión"),
    (
        "Choose the planning account",
        "Elegí la cuenta que planifica",
    ),
    ("Close", "Cerrar"),
    ("Close preview", "Cerrar vista previa"),
    ("Close split", "Cerrar división"),
    (
        "Close this conversation (its worktree is removed only if unchanged)",
        "Cerrar esta conversación (su worktree se borra solo si no tiene cambios)",
    ),
    (
        "Close this terminal and stop its process",
        "Cerrar esta terminal y detener su proceso",
    ),
    (
        "Cloudflare creates a temporary trycloudflare.com address that forwards to",
        "Cloudflare crea una dirección temporal trycloudflare.com que redirige a",
    ),
    ("Connect an AI to start", "Conectá una IA para empezar"),
    ("Copy address", "Copiar dirección"),
    ("Copy link", "Copiar enlace"),
    ("Covalos Orchestrator", "Orquestador de Covalos"),
    ("Create link", "Crear enlace"),
    (
        "Creating the temporary link…",
        "Creando el enlace temporal…",
    ),
    ("Default", "Predeterminado"),
    (
        "Default model (optional)",
        "Modelo predeterminado (opcional)",
    ),
    (
        "Describe an objective; the orchestrator plans and assigns it",
        "Describí un objetivo; el orquestador lo planifica y lo asigna",
    ),
    ("Detect again", "Detectar de nuevo"),
    (
        "Each task in its own git worktree",
        "Cada tarea en su propio worktree de git",
    ),
    (
        "Files changed in this folder",
        "Archivos cambiados en esta carpeta",
    ),
    (
        "Finish signing in in the console window.",
        "Terminá de iniciar sesión en la ventana de consola.",
    ),
    ("How to connect", "Cómo conectar"),
    ("Keep mine", "Conservar los míos"),
    ("Label", "Etiqueta"),
    ("Loading the page…", "Cargando la página…"),
    ("Message the agent", "Escribile al agente"),
    ("Model", "Modelo"),
    ("Name (e.g. Work)", "Nombre (p. ej. Trabajo)"),
    ("New conversation", "Nueva conversación"),
    ("New terminal", "Nueva terminal"),
    (
        "No changes in this folder.",
        "No hay cambios en esta carpeta.",
    ),
    ("No problems reported.", "No hay problemas reportados."),
    (
        "No textual diff (new or binary file).",
        "Sin diff de texto (archivo nuevo o binario).",
    ),
    ("Not installed on this PC", "No está instalado en esta PC"),
    ("Open Orchestrator", "Abrir Orquestador"),
    ("Open a project folder", "Abrí una carpeta de proyecto"),
    ("Open in its own window", "Abrir en su propia ventana"),
    (
        "Open in the Covalos preview",
        "Abrir en la vista previa de Covalos",
    ),
    ("Open in the browser", "Abrir en el navegador"),
    ("Open in the editor", "Abrir en el editor"),
    ("Orchestrator", "Orquestador"),
    ("Output", "Salida"),
    ("Paste the API key", "Pegá la clave de API"),
    ("Pause", "Pausar"),
    ("Permissions", "Permisos"),
    (
        "Plans an objective and assigns roles to your accounts",
        "Planifica un objetivo y asigna roles a tus cuentas",
    ),
    ("Ports", "Puertos"),
    ("Preview", "Vista previa"),
    ("Provider default", "Modelo por defecto del proveedor"),
    ("Problems", "Problemas"),
    ("Public link for port", "Enlace público para el puerto"),
    ("Publish decision", "Publicar decisión"),
    ("Recover", "Recuperar"),
    ("Refresh", "Actualizar"),
    ("Reload", "Recargar"),
    ("Reload from disk", "Recargar desde el disco"),
    ("Remove", "Quitar"),
    ("Resume", "Reanudar"),
    (
        "Running… open another tab with + to keep working",
        "En ejecución… abrí otra pestaña con + para seguir trabajando",
    ),
    ("Send", "Enviar"),
    ("Set API key…", "Configurar clave de API…"),
    (
        "Share this port publicly?",
        "¿Compartir este puerto públicamente?",
    ),
    ("Share…", "Compartir…"),
    ("Show system ports", "Mostrar puertos del sistema"),
    (
        "Show two terminals side by side",
        "Mostrar dos terminales lado a lado",
    ),
    ("Sign in", "Iniciar sesión"),
    ("Sign in (official)", "Iniciar sesión (oficial)"),
    ("Sign in now", "Iniciar sesión ahora"),
    ("Split", "Dividir"),
    (
        "Split: show a second conversation",
        "Dividir: mostrar una segunda conversación",
    ),
    ("Start objective", "Iniciar objetivo"),
    (
        "Stop the process and its children",
        "Detener el proceso y sus hijos",
    ),
    ("Stop tunnel", "Detener túnel"),
    ("Stopping…", "Deteniendo…"),
    (
        "Stopping… waiting for the provider to exit",
        "Deteniendo… esperando que el proveedor termine",
    ),
    ("Talk to", "Hablar con"),
    ("Technical log", "Registro técnico"),
    (
        "Tell the agent which file is open in the editor",
        "Indicarle al agente qué archivo está abierto en el editor",
    ),
    (
        "The embedded preview needs Windows WebView2. Use Open in the browser.",
        "La vista previa integrada necesita WebView2 de Windows. Usá Abrir en el navegador.",
    ),
    (
        "This account is signed out.",
        "Esta cuenta no tiene la sesión iniciada.",
    ),
    ("Watch its conversation", "Ver su conversación"),
    (
        "WebView2 could not start. Use Open in the browser.",
        "WebView2 no pudo iniciar. Usá Abrir en el navegador.",
    ),
    (
        "Work in its own git worktree",
        "Trabajar en su propio worktree de git",
    ),
    ("Working…", "Trabajando…"),
    (
        "Working… you can stop the turn",
        "Trabajando… podés detener el turno",
    ),
    ("added", "añadida"),
    ("default model", "modelo predeterminado"),
    ("detected", "detectado"),
    ("events", "eventos"),
    ("is not installed", "no está instalado"),
    ("is running", "está en ejecución"),
    ("is starting…", "está iniciando…"),
    ("not found", "no encontrado"),
    ("other model id", "otro id de modelo"),
    ("stopped", "se detuvo"),
    ("Checking…", "Comprobando…"),
    ("Signed out", "Sesión cerrada"),
    ("API key stored", "Clave de API guardada"),
    ("No API key", "Sin clave de API"),
    ("Status unknown", "Estado desconocido"),
    ("Not installed", "No instalado"),
    ("Read only", "Solo lectura"),
    ("Supervised", "Supervisado"),
    ("Edit inside workdir", "Editar dentro de la carpeta"),
    ("CLI sign-in", "Sesión del CLI"),
    ("Isolated sign-in", "Sesión aislada"),
    ("API key", "Clave de API"),
    ("Template planner", "Planificador de plantilla"),
    ("One role", "Un rol"),
    ("An agent writes the plan", "Un agente escribe el plan"),
    ("Port", "Puerto"),
    ("Address", "Dirección"),
    ("Process", "Proceso"),
    (
        "Use my existing CLI sign-in",
        "Usar mi sesión actual del CLI",
    ),
    ("New isolated sign-in", "Nueva sesión aislada"),
    ("Anthropic API key", "Clave de API de Anthropic"),
    ("OpenAI API key", "Clave de API de OpenAI"),
    ("Gemini API key", "Clave de API de Gemini"),
    ("Quick chat", "Chat rápido"),
    ("Roles", "Roles"),
    ("Budget", "Presupuesto"),
    ("Objective", "Objetivo"),
    ("Results", "Resultados"),
    ("Live run", "Ejecución en vivo"),
    ("Shared context", "Contexto compartido"),
    ("Interrupted plans", "Planes interrumpidos"),
    ("Agents", "Agentes"),
    (
        "Agents — sessions, providers and the side chat (Ctrl+Shift+A)",
        "Agentes — sesiones, proveedores y chat lateral (Ctrl+Shift+A)",
    ),
    ("Explorer zoom", "Zoom del Explorador"),
    ("Toggle sidebar", "Mostrar u ocultar barra lateral"),
    ("Filter files…", "Filtrar archivos…"),
    ("Clear filter", "Limpiar filtro"),
    ("Focus mode", "Modo enfoque"),
    ("Notifications", "Notificaciones"),
    ("Search notifications", "Buscar notificaciones"),
    ("No notifications yet.", "Todavía no hay notificaciones."),
    ("Clear all", "Limpiar todo"),
    ("All", "Todo"),
    ("Covalos", "Covalos"),
    ("Agent", "Agente"),
    ("GitHub", "GitHub"),
    ("Initial setup", "Configuración inicial"),
    (
        "Choose a few defaults before you start.",
        "Elegí algunos valores iniciales antes de empezar.",
    ),
    ("Done", "Listo"),
    ("Import", "Importar"),
    (
        "Import settings from another editor",
        "Importar configuración de otro editor",
    ),
    ("Import from another editor", "Importar desde otro editor"),
    (
        "Import matching setup from VS Code, Cursor, Windsurf, or Zed.",
        "Importar configuración compatible de VS Code, Cursor, Windsurf o Zed.",
    ),
    (
        "Import font size, theme, and density from VS Code, Cursor, Windsurf, or Zed.",
        "Importar tamaño de fuente, tema y densidad de VS Code, Cursor, Windsurf o Zed.",
    ),
    (
        "Use tighter spacing across code and lists.",
        "Usar espaciado más compacto en código y listas.",
    ),
    (
        "Disable animations and ambient transitions.",
        "Desactivar animaciones y transiciones ambientales.",
    ),
    ("Search settings", "Buscar configuración"),
    ("Editor", "Editor"),
    ("Integrations", "Integraciones"),
    ("Version", "Versión"),
    (
        "Switch interface language live.",
        "Cambiar el idioma de la interfaz en vivo.",
    ),
    (
        "Show the quick setup checklist on the Welcome view.",
        "Mostrar la lista de configuración rápida en la pantalla de inicio.",
    ),
    ("Show again", "Mostrar de nuevo"),
    ("Visible", "Visible"),
    (
        "Keyboard shortcut to open Library Studio.",
        "Atajo de teclado para abrir Library Studio.",
    ),
    (
        "Syntax palette independent of the UI theme.",
        "Paleta de sintaxis independiente del tema de la interfaz.",
    ),
    (
        "Suppress taskbar attention when agents finish.",
        "Silenciar avisos en la barra de tareas cuando terminan los agentes.",
    ),
    ("Pull Requests", "Pull Requests"),
    ("Issues", "Issues"),
    (
        "Install GitHub CLI (gh) and run gh auth login to view PRs and issues.",
        "Instalá GitHub CLI (gh) y ejecutá gh auth login para ver PRs e issues.",
    ),
    (
        "No open items found.",
        "No se encontraron elementos abiertos.",
    ),
    ("Commit message", "Mensaje del commit"),
    ("Stage all", "Preparar todo"),
    ("Commit", "Commit"),
    ("Filter changes", "Filtrar cambios"),
    ("History", "Historial"),
    (
        "Search message, author, hash…",
        "Buscar mensaje, autor, hash…",
    ),
    ("Files", "Archivos"),
    ("Navigation", "Navegación"),
    ("Surface brightness", "Claridad de superficies"),
    (
        "Adjust background clarity across chrome, Explorer, and editor.",
        "Ajustá la claridad de fondo en la barra, el Explorador y el editor.",
    ),
    ("Projects", "Proyectos"),
    (
        "Agents work inside a project. Open a folder, then start a conversation here.",
        "Los agentes trabajan dentro de un proyecto. Abrí una carpeta para iniciar una conversación acá.",
    ),
    (
        "Covalos drives Claude Code and Codex through their official CLIs. Your sign-in stays with each CLI.",
        "Covalos ejecuta Claude Code y Codex mediante sus CLIs oficiales. Tu inicio de sesión queda en cada CLI.",
    ),
    ("Where should we begin?", "¿Por dónde empezamos?"),
    (
        "Ask anything, @ to add context",
        "Preguntá lo que quieras, @ para agregar contexto",
    ),
    ("Auto skills", "Skills automáticas"),
    ("Manual skills", "Skills manuales"),
    (
        "Automatically attach matching enabled skills without asking.",
        "Adjuntar automáticamente las skills activas compatibles sin preguntar.",
    ),
    ("Review my changes", "Revisar mis cambios"),
    ("Plan an implementation", "Planificar una implementación"),
    ("Find and fix a bug", "Buscar y corregir un bug"),
    ("Write tests for a change", "Escribir tests para un cambio"),
    (
        "Importing skill from GitHub…",
        "Importando skill desde GitHub…",
    ),
    ("Connected accounts & CLIs", "Cuentas y CLIs conectados"),
    (
        "Use your Claude, Codex, or Gemini subscription via official CLI or connect an API key.",
        "Usá tu suscripción de Claude, Codex o Gemini mediante el CLI oficial o conectá una API key.",
    ),
    ("Install CLI", "Instalar CLI"),
    ("Installing CLI…", "Instalando CLI…"),
    (
        "Connect with your subscription CLI or an API key.",
        "Conectá con tu suscripción por CLI o una API key.",
    ),
    (
        "Ask anything. @ files, $ skills, / commands",
        "Preguntá lo que quieras. @ archivos, $ skills, / comandos",
    ),
    ("Effort", "Esfuerzo"),
    ("Low", "Bajo"),
    ("Medium", "Medio"),
    ("High", "Alto"),
    ("View usage", "Ver uso"),
    ("turns", "turnos"),
    ("Agent usage", "Uso de agentes"),
    ("Input tokens", "Tokens de entrada"),
    ("Output tokens", "Tokens de salida"),
    ("Session total", "Total de sesiones"),
    ("Local workspaces", "Espacios locales"),
    ("Turns", "Turnos"),
    ("Completed turns", "Turnos completados"),
    (
        "Start a conversation to see token usage.",
        "Iniciá una conversación para ver el uso de tokens.",
    ),
    ("Models", "Modelos"),
    ("Accounts", "Cuentas"),
    ("Detecting…", "Detectando…"),
    ("Sessions", "Sesiones"),
    (
        "Global agent rules (local)",
        "Reglas globales de agentes (local)",
    ),
    (
        "Saved locally on this PC (agent-rules.md). Applied to models, Agent Hub, and Luma.",
        "Guardado localmente en esta PC (agent-rules.md). Se aplica a los modelos, Agent Hub y Luma.",
    ),
    (
        "Write strict rules for all AI models, Agent Hub, and Luma…",
        "Escribí reglas estrictas para todos los modelos de IA, Agent Hub y Luma…",
    ),
    ("Save rules", "Guardar reglas"),
    (
        "Saved local agent rules.",
        "Reglas locales de agentes guardadas.",
    ),
    ("Thinking effort", "Esfuerzo de razonamiento"),
    ("Extra High", "Extra alto"),
    ("Interface scale", "Escala de la interfaz"),
    ("Reset editor zoom", "Restablecer zoom del editor"),
    ("Reset Explorer zoom", "Restablecer zoom del Explorador"),
    ("Reset interface scale", "Restablecer escala"),
    (
        "Ctrl + wheel or Ctrl +/− zooms the panel under the pointer; Ctrl+0 resets it.",
        "Ctrl + rueda o Ctrl +/− amplía el panel bajo el puntero; Ctrl+0 lo restablece.",
    ),
    ("Navigation transitions", "Transiciones de navegación"),
    ("Subtle", "Sutiles"),
    ("Expressive", "Expresivas"),
    ("Discord Rich Presence", "Discord Rich Presence"),
    (
        "Show Covalos activity in Discord",
        "Mostrar la actividad de Covalos en Discord",
    ),
    ("Application ID", "Application ID"),
    ("Show current activity", "Mostrar la actividad actual"),
    ("Show language", "Mostrar el lenguaje"),
    ("Show project name", "Mostrar el nombre del proyecto"),
    ("Show session time", "Mostrar el tiempo de sesión"),
    ("Discord is not running", "Discord no está abierto"),
    ("Connected", "Conectado"),
    (
        "Enter a valid Application ID",
        "Ingresá un Application ID válido",
    ),
    (
        "Paths, file names, prompts and accounts are never sent. Only the local Discord app receives the status.",
        "Nunca se envían rutas, nombres de archivo, prompts ni cuentas. Solo la app local de Discord recibe el estado.",
    ),
    ("Claude · Codex · Gemini", "Claude · Codex · Gemini"),
    ("Library Studio", "Library Studio"),
    ("Library Studio shortcut", "Atajo de Library Studio"),
    ("Open Library Studio", "Abrir Library Studio"),
    ("Close Library Studio", "Cerrar Library Studio"),
    ("Accent color", "Color de acento"),
    ("Add to favorites", "Agregar a favoritos"),
    ("Remove from favorites", "Quitar de favoritos"),
    ("Add to project", "Añadir al proyecto"),
    (
        "Already part of Covalos. Use the Playground tab to tune and apply it.",
        "Ya forma parte de Covalos. Usá la pestaña Playground para ajustarlo y aplicarlo.",
    ),
    ("Available offline", "Disponible sin conexión"),
    ("Back", "Volver"),
    ("CATEGORIES", "CATEGORÍAS"),
    ("LIBRARY", "BIBLIOTECA"),
    ("FILTERS", "FILTROS"),
    ("Cached locally.", "Guardado en caché local."),
    ("Not stored by Covalos.", "Covalos no lo almacena."),
    ("Categories", "Categorías"),
    ("Close details", "Cerrar detalles"),
    ("Code", "Código"),
    ("Compatible", "Compatible"),
    ("Confirm and install", "Confirmar e instalar"),
    (
        "Conflicts (existing files)",
        "Conflictos (archivos existentes)",
    ),
    ("Copy install command", "Copiar comando de instalación"),
    ("Created", "Creados"),
    ("Modified", "Modificados"),
    ("Damping ratio", "Amortiguamiento"),
    ("Stiffness", "Rigidez"),
    ("Pixel size", "Tamaño de píxel"),
    ("Dependencies", "Dependencias"),
    ("Dev dependencies", "Dependencias de desarrollo"),
    ("npm dependencies", "Dependencias npm"),
    ("Registry dependencies", "Dependencias del registro"),
    ("Discover", "Descubrir"),
    ("External", "Externo"),
    ("Favorites", "Favoritos"),
    (
        "Fetching from the official registry…",
        "Descargando desde el registro oficial…",
    ),
    ("For this workspace", "Para este workspace"),
    ("compatible results first", "primero los compatibles"),
    ("Framework", "Framework"),
    ("Free", "Gratis"),
    ("Free + Pro", "Gratis + Pro"),
    ("Paid", "Pago"),
    ("Included in Covalos", "Incluido en Covalos"),
    ("Ready to install", "Listo para instalar"),
    ("Needs setup", "Requiere configuración"),
    ("Not compatible", "No compatible"),
    ("Install", "Instalar"),
    ("Installation failed", "La instalación falló"),
    ("Installed", "Instalados"),
    ("Installing {id}…", "Instalando {id}…"),
    ("License", "Licencia"),
    (
        "License: {license}. A backup of package.json, lockfiles and config is taken first.",
        "Licencia: {license}. Antes se respaldan package.json, los lockfiles y la configuración.",
    ),
    ("Link only", "Solo enlace"),
    ("Load source", "Cargar código"),
    (
        "Loads the component source from its official registry and caches it locally (permissive license).",
        "Carga el código del componente desde su registro oficial y lo guarda en caché local (licencia permisiva).",
    ),
    (
        "Loads the component source from its official registry for viewing. Covalos does not store it: the license forbids redistribution.",
        "Carga el código del componente desde su registro oficial solo para verlo. Covalos no lo almacena: la licencia prohíbe redistribuirlo.",
    ),
    (
        "Native Covalos resource. Its implementation lives in the Covalos source tree:",
        "Recurso nativo de Covalos. Su implementación está en el código de Covalos:",
    ),
    ("Native to Covalos", "Nativo de Covalos"),
    (
        "Rendered by the editor itself, available offline.",
        "Renderizado por el propio editor, disponible sin conexión.",
    ),
    ("No framework detected", "Sin framework detectado"),
    (
        "No results. Try a broader term or turn off a filter.",
        "Sin resultados. Probá un término más amplio o quitá un filtro.",
    ),
    ("No workspace open", "Sin workspace abierto"),
    ("Not synced yet", "Sin sincronizar"),
    (
        "Official registries reviewed for Library Studio. Only metadata is stored for sources that forbid redistribution.",
        "Registros oficiales revisados para Library Studio. Para las fuentes que prohíben redistribuir solo se guardan metadatos.",
    ),
    (
        "Official registries, licenses and what Covalos may store.",
        "Registros oficiales, licencias y qué puede almacenar Covalos.",
    ),
    ("Offline", "Sin conexión"),
    ("Open license", "Licencia abierta"),
    (
        "Only Covalos resources are available offline. Sync the catalog to add the official registries.",
        "Sin conexión solo están los recursos de Covalos. Sincronizá el catálogo para sumar los registros oficiales.",
    ),
    (
        "Open a workspace to install components into it.",
        "Abrí un workspace para instalar componentes en él.",
    ),
    ("Open documentation", "Abrir documentación"),
    ("Open live demo", "Abrir demo en vivo"),
    ("Overview", "Resumen"),
    (
        "Overwrite the conflicting files",
        "Sobrescribir los archivos en conflicto",
    ),
    ("Playground", "Playground"),
    ("Pricing", "Precio"),
    (
        "Reading the registry item and checking the workspace…",
        "Leyendo el ítem del registro y revisando el workspace…",
    ),
    ("Recently viewed", "Vistos recientemente"),
    ("Registry item", "Ítem del registro"),
    ("Repository", "Repositorio"),
    ("Requires", "Requiere"),
    (
        "Restores package.json, lockfiles and config from the backup and deletes the created files.",
        "Restaura package.json, lockfiles y configuración desde el respaldo y elimina los archivos creados.",
    ),
    ("Retry", "Reintentar"),
    ("Revert changes", "Revertir cambios"),
    ("Revert failed", "No se pudo revertir"),
    (
        "Reverted. Packages already in node_modules are pruned by your package manager on the next install.",
        "Revertido. Los paquetes que ya están en node_modules los limpia tu gestor de paquetes en la próxima instalación.",
    ),
    ("Review before installing", "Revisá antes de instalar"),
    (
        "Search components, animations, backgrounds, icons…",
        "Buscar componentes, animaciones, fondos, iconos…",
    ),
    ("Source", "Fuente"),
    ("Sources", "Fuentes"),
    (
        "Source is not shown: the license is commercial or could not be verified. Open the official site instead.",
        "El código no se muestra: la licencia es comercial o no se pudo verificar. Abrí el sitio oficial.",
    ),
    ("Sync catalog", "Sincronizar catálogo"),
    (
        "Sync the catalog to see components for this workspace.",
        "Sincronizá el catálogo para ver componentes para este workspace.",
    ),
    ("Syncing {n} sources…", "Sincronizando {n} fuentes…"),
    ("Target: {path}", "Destino: {path}"),
    (
        "The preview above updates live.",
        "La vista previa se actualiza en vivo.",
    ),
    (
        "Unreachable on last sync",
        "Inaccesible en la última sincronización",
    ),
    ("Use as Home background", "Usar como fondo de inicio"),
    ("Variants", "Variantes"),
    (
        "Web components run in a browser runtime. Covalos keeps its renderer native, so a sandboxed web preview is not part of this build. Open the official demo, or install the component and run your project's dev server.",
        "Los componentes web se ejecutan en un navegador. Covalos mantiene su renderer nativo, así que esta versión no incluye una vista previa web aislada. Abrí la demo oficial, o instalá el componente y ejecutá el servidor de desarrollo de tu proyecto.",
    ),
    ("just now", "recién"),
    ("{n} days ago", "hace {n} días"),
    ("{n} entries cached", "{n} entradas en caché"),
    (
        "{n} entries · offline catalog",
        "{n} entradas · catálogo sin conexión",
    ),
    (
        "{n} entries · synced {age}",
        "{n} entradas · sincronizado {age}",
    ),
    ("{n} h ago", "hace {n} h"),
    ("{n} min ago", "hace {n} min"),
    (
        "{n} more — refine the search to see them",
        "{n} más — refiná la búsqueda para verlos",
    ),
    ("{n} results", "{n} resultados"),
    ("Components", "Componentes"),
    ("Animations", "Animaciones"),
    ("Backgrounds", "Fondos"),
    ("Icons", "Iconos"),
    ("Typography", "Tipografía"),
    ("Templates", "Plantillas"),
    ("AI Components", "Componentes de IA"),
    ("Data Visualization", "Visualización de datos"),
    ("Open source", "Código abierto"),
    (
        "Use only, no redistribution",
        "Uso permitido, sin redistribución",
    ),
    ("Commercial", "Comercial"),
    ("License not verified", "Licencia no verificada"),
    ("Close diff", "Cerrar diferencias"),
    ("Copy path", "Copiar ruta"),
    ("No repository", "Sin repositorio"),
    ("Show diff", "Ver diferencias"),
    ("Tracking", "Siguiendo"),
    ("Working tree clean", "Árbol de trabajo limpio"),
    ("Merge conflicts", "Conflictos de fusión"),
    ("Staged changes", "Cambios preparados"),
    ("Untracked files", "Archivos sin seguimiento"),
    ("Refresh changes", "Actualizar cambios"),
    ("Back to changes", "Volver a los cambios"),
    (
        "This folder is not a Git repository.",
        "Esta carpeta no es un repositorio Git.",
    ),
    ("No differences.", "Sin diferencias."),
    ("Working tree", "Árbol de trabajo"),
    ("Follow theme", "Seguir el tema"),
    ("Code colors", "Colores del código"),
    ("Editor density", "Densidad del editor"),
    ("Compact", "Compacta"),
    ("Comfortable", "Cómoda"),
    ("Detach to floating editor", "Desprender a editor flotante"),
    ("Dock back into tabs", "Acoplar de nuevo en pestañas"),
    ("Floating editors", "Editores flotantes"),
    ("Dock all", "Acoplar todos"),
    ("Changes", "Cambios"),
    // Chrome, navigation and Home
    ("File", "Archivo"),
    ("Search files and commands", "Buscar archivos y comandos"),
    ("Quick access", "Acceso rápido"),
    ("Close window", "Cerrar ventana"),
    ("Maximize or restore", "Maximizar o restaurar"),
    ("Minimize", "Minimizar"),
    ("Toggle Codex panel", "Mostrar u ocultar el panel de Codex"),
    ("Explorer", "Explorador"),
    ("Search", "Buscar"),
    ("Git", "Git"),
    ("Source control", "Control de código"),
    ("Settings", "Configuración"),
    ("New file", "Nuevo archivo"),
    ("Refresh files", "Actualizar archivos"),
    ("Open folder", "Abrir carpeta"),
    ("Open file", "Abrir archivo"),
    ("Create project", "Crear proyecto"),
    ("New folder", "Nueva carpeta"),
    ("Open folder…", "Abrir carpeta…"),
    ("Open file…", "Abrir archivo…"),
    ("New file…", "Nuevo archivo…"),
    ("Create project…", "Crear proyecto…"),
    ("Save", "Guardar"),
    ("Save all", "Guardar todo"),
    ("Close tab", "Cerrar pestaña"),
    ("Saved all files", "Todos los archivos se guardaron"),
    (
        "Find a file or explore your workspace.",
        "Busca un archivo o explora tu espacio de trabajo.",
    ),
    (
        "Open a project or continue your work.",
        "Abre un proyecto o retoma tu trabajo.",
    ),
    ("Recent projects", "Proyectos recientes"),
    ("Welcome to Covalos", "Te damos la bienvenida a Covalos"),
    ("About Covalos", "Acerca de Covalos"),
    (
        "Native Rust IDE with multi-agent orchestration",
        "IDE nativo en Rust con orquestación multiagente",
    ),
    (
        "Nocturne Design System · Native Rust renderer (eframe/egui).",
        "Sistema de diseño Nocturne · Renderer nativo en Rust (eframe/egui).",
    ),
    (
        "Third-party assets: Lucide Icons (ISC), Material Icon Theme (MIT), Geist & IBM Plex Mono (OFL).",
        "Recursos de terceros: Lucide Icons (ISC), Material Icon Theme (MIT), Geist e IBM Plex Mono (OFL).",
    ),
    ("Terminal", "Terminal"),
    ("Status", "Estado"),
    ("Loading…", "Cargando…"),
    (
        "Open a folder to browse files.",
        "Abre una carpeta para explorar sus archivos.",
    ),
    (
        "Directory scan was interrupted.",
        "La lectura de la carpeta se interrumpió.",
    ),
    // Palette commands
    ("Search workspace", "Buscar en el espacio de trabajo"),
    ("Find in active file", "Buscar en el archivo activo"),
    ("Save active file", "Guardar archivo activo"),
    ("Toggle terminal", "Mostrar u ocultar la terminal"),
    ("Toggle Agent Hub", "Mostrar u ocultar Agent Hub"),
    ("Open settings", "Abrir configuración"),
    (
        "Ask Codex in this workspace",
        "Preguntar a Codex en este espacio de trabajo",
    ),
    (
        "Find a file, > command, @ project, ? Codex",
        "Buscar archivo, > comando, @ proyecto, ? Codex",
    ),
    ("Enter a command…", "Escribe un comando…"),
    ("Enter  Open", "Enter  Abrir"),
    ("Esc", "Esc"),
    ("No matching items.", "No hay coincidencias."),
    // Find and search
    ("Find in file", "Buscar en el archivo"),
    ("Find text in files", "Buscar texto en los archivos"),
    ("Close find", "Cerrar búsqueda"),
    ("Next match (F3)", "Siguiente coincidencia (F3)"),
    (
        "Previous match (Shift+F3)",
        "Coincidencia anterior (Mayús+F3)",
    ),
    ("No matches", "Sin coincidencias"),
    // Files and dialogs
    ("New file here…", "Nuevo archivo aquí…"),
    ("New folder here…", "Nueva carpeta aquí…"),
    ("Rename or move…", "Renombrar o mover…"),
    ("Rename or move", "Renombrar o mover"),
    ("Delete…", "Eliminar…"),
    ("Delete", "Eliminar"),
    ("Deleted from workspace", "Eliminado del espacio de trabajo"),
    (
        "Path relative to the workspace",
        "Ruta relativa al espacio de trabajo",
    ),
    ("Create", "Crear"),
    ("Cancel", "Cancelar"),
    ("Confirm", "Confirmar"),
    ("Discard", "Descartar"),
    ("Keep editing", "Seguir editando"),
    (
        "This permanently deletes a file or an empty folder.",
        "Esto elimina de forma permanente un archivo o una carpeta vacía.",
    ),
    (
        "Save or close the modified file before deleting it.",
        "Guarda o cierra el archivo modificado antes de eliminarlo.",
    ),
    (
        "Choose a directory to open as a workspace.",
        "Elige una carpeta para abrirla como espacio de trabajo.",
    ),
    (
        "Conversation could not be saved",
        "No se pudo guardar la conversación",
    ),
    (
        "Your latest chat changes are still in memory.",
        "Tus últimos cambios del chat siguen en memoria.",
    ),
    ("Retry save and close", "Reintentar guardar y cerrar"),
    ("Close without saving chat", "Cerrar sin guardar el chat"),
    ("UTF-8", "UTF-8"),
    // Settings
    ("Appearance", "Apariencia"),
    ("Theme", "Tema"),
    ("Language", "Idioma"),
    (
        "Tune the workspace for long editing sessions.",
        "Ajusta el espacio de trabajo para sesiones largas de edición.",
    ),
    ("Editor font size", "Tamaño de fuente del editor"),
    ("High contrast controls", "Controles de alto contraste"),
    ("Compact interface", "Interfaz compacta"),
    ("Reduce motion", "Reducir movimiento"),
    (
        "Quiet agent notifications",
        "Silenciar notificaciones de agentes",
    ),
    (
        "Taskbar attention interval",
        "Intervalo de aviso en la barra de tareas",
    ),
    ("Background & ASCII", "Fondo y ASCII"),
    ("Preset", "Estilo"),
    ("Animate backgrounds", "Animar fondos"),
    ("Pointer reactions", "Reacciones al puntero"),
    ("Also show behind code", "Mostrar también detrás del código"),
    (
        "Off by default. Keep the code area quiet.",
        "Desactivado por defecto. Mantiene tranquila el área de código.",
    ),
    ("Custom color", "Color personalizado"),
    ("Ambient FPS", "FPS en reposo"),
    (
        "Animation pauses without focus, when minimized, or with Reduce motion.",
        "La animación se pausa sin foco, al minimizar o con Reducir movimiento.",
    ),
    ("Speed", "Velocidad"),
    ("Density", "Densidad"),
    ("Intensity", "Intensidad"),
    ("Pattern", "Patrón"),
    ("Luma companion", "Luma, la compañera"),
    (
        "Show Luma in workspace",
        "Mostrar a Luma en el espacio de trabajo",
    ),
    ("Animate Luma", "Animar a Luma"),
    (
        "Follow pointer and open companion",
        "Seguir el puntero y abrir el companion",
    ),
    ("Motion intensity", "Intensidad del movimiento"),
    ("Size", "Tamaño"),
    (
        "Original celestial silk moth. Its state follows actual agent and search activity.",
        "Personaje original de Covalos. Su estado sigue la actividad real de agentes y búsquedas.",
    ),
    ("Agent editing", "Edición con agentes"),
    (
        "Control how proposed changes reach your editor.",
        "Controla cómo llegan al editor los cambios propuestos.",
    ),
    (
        "Allow Auto buffer edits",
        "Permitir ediciones automáticas del búfer",
    ),
    ("Off", "Desactivado"),
    ("Minimal", "Mínimo"),
    ("High Contrast", "Alto contraste"),
    // Agent Hub
    ("Agent Hub", "Agent Hub"),
    ("Conversations", "Conversaciones"),
    ("Live agents", "Agentes en vivo"),
    ("Tasks", "Tareas"),
    ("Project memory", "Memoria del proyecto"),
    ("Skills", "Skills"),
    ("Back to editor", "Volver al editor"),
    ("Workspace", "Espacio de trabajo"),
    ("General", "General"),
    ("AGENTS", "AGENTES"),
    ("Detect installed agents", "Detectar agentes instalados"),
    ("Ready", "Listo"),
    ("CLI not found", "CLI no encontrada"),
    (
        "Detected · adapter pending",
        "Detectado · adaptador pendiente",
    ),
    ("Adapter pending", "Adaptador pendiente"),
    ("New chat", "Nuevo chat"),
    ("Chat ↗", "Chatear ↗"),
    (
        "Start a fresh conversation",
        "Iniciar una conversación nueva",
    ),
    ("Workspace · read only", "Espacio de trabajo · solo lectura"),
    (
        "Open a workspace to begin",
        "Abre un espacio de trabajo para empezar",
    ),
    (
        "General · no workspace or active file",
        "General · sin espacio de trabajo ni archivo activo",
    ),
    (
        "Isolated conversation · workspace tools disabled",
        "Conversación aislada · herramientas del espacio de trabajo desactivadas",
    ),
    (
        "Restored · send to reconnect",
        "Restaurada · envía un mensaje para reconectar",
    ),
    ("Open a workspace", "Abre un espacio de trabajo"),
    (
        "Explore a file, work through an idea or plan your next change.",
        "Explora un archivo, desarrolla una idea o planifica tu próximo cambio.",
    ),
    (
        "Choose a project to give this conversation context.",
        "Elige un proyecto para darle contexto a esta conversación.",
    ),
    ("Explain the active file", "Explica el archivo activo"),
    ("Find risky code paths", "Busca rutas de código riesgosas"),
    ("Summarize this project", "Resume este proyecto"),
    ("Message {name}", "Escribe a {name}"),
    ("Message {name}…", "Escribe a {name}…"),
    ("Send · Enter", "Enviar · Enter"),
    ("Stop", "Detener"),
    ("Copy", "Copiar"),
    ("Copied", "Copiado"),
    ("Copy message", "Copiar mensaje"),
    ("Something went wrong", "Algo salió mal"),
    ("Active file", "Archivo activo"),
    (
        "Attach up to 24 KB from the current buffer, including unsaved edits.",
        "Adjunta hasta 24 KB del búfer actual, incluidos los cambios sin guardar.",
    ),
    ("Conversation", "Conversaci\u{f3}n"),
    ("Fork conversation", "Ramificar conversaci\u{f3}n"),
    (
        "Request Fast from Claude. Uses separately billed credits when available.",
        "Solicita Fast a Claude. Si est\u{e1} disponible, usa cr\u{e9}ditos que se cobran aparte.",
    ),
    (
        "Let Claude use dynamic workflows for larger tasks.",
        "Permite que Claude use flujos de trabajo din\u{e1}micos para tareas grandes.",
    ),
    (
        "The selected Claude mode is unavailable for this model or CLI version.",
        "El modo de Claude elegido no est\u{e1} disponible para este modelo o versi\u{f3}n del CLI.",
    ),
    ("Standard", "Est\u{e1}ndar"),
    ("Terminal command", "Comando de terminal"),
    ("Conversation history", "Historial de conversaciones"),
    ("No conversations yet", "Todav\u{ed}a no hay conversaciones"),
    ("AI assistant", "Asistente IA"),
    ("Copy response", "Copiar respuesta"),
    ("You", "Vos"),
    ("Preparing session", "Preparando la sesi\u{f3}n"),
    ("Writing response", "Escribiendo"),
    (
        "Draft your next message",
        "Escrib\u{ed} tu pr\u{f3}ximo mensaje",
    ),
    ("Waiting for response", "Esperando respuesta"),
    (
        "Inspecting workspace",
        "Inspeccionando el espacio de trabajo",
    ),
    ("Stopping", "Deteniendo"),
    ("Request stopped.", "Solicitud detenida."),
    ("Awaiting approval", "Esperando aprobación"),
    (
        "Plan a change or review an edit before applying it.",
        "Planifica un cambio o revisa una edición antes de aplicarla.",
    ),
    (
        "Keep goals and decisions with this workspace.",
        "Guarda objetivos y decisiones junto a este espacio de trabajo.",
    ),
    (
        "Review reusable instructions and choose them for tasks.",
        "Revisa instrucciones reutilizables y elígelas para tus tareas.",
    ),
    (
        "Ask creates a plan and review. Assist proposes a change to your active file.",
        "Preguntar crea un plan y una revisión. Asistir propone un cambio en tu archivo activo.",
    ),
    ("Ask · plan and review", "Preguntar · plan y revisión"),
    ("Assist · propose edit", "Asistir · proponer edición"),
    ("Auto · edit buffer", "Auto · editar búfer"),
    (
        "Assist requires a workspace file under 24 KB.",
        "Asistir requiere un archivo del espacio de trabajo de menos de 24 KB.",
    ),
    (
        "Auto applies an eligible replacement to the active buffer. Use Save to write the file.",
        "Auto aplica un reemplazo elegible en el búfer activo. Usa Guardar para escribir el archivo.",
    ),
    (
        "Ask Claude to review the Codex plan",
        "Pedir a Claude que revise el plan de Codex",
    ),
    (
        "Sends the task text and generated plan to Claude in an isolated directory.",
        "Envía la tarea y el plan generado a Claude en una carpeta aislada.",
    ),
    ("Describe the task…", "Describe la tarea…"),
    ("Task", "Tarea"),
    ("Review", "Revisión"),
    ("Claude review", "Revisión de Claude"),
    ("Plan and review", "Plan y revisión"),
    ("Before", "Antes"),
    ("After", "Después"),
    ("Diff", "Diferencias"),
    ("Staged", "Preparado"),
    ("Apply to editor buffer", "Aplicar al búfer del editor"),
    ("Reject", "Rechazar"),
    (
        "The proposed edit was based on a different buffer. Request a fresh edit.",
        "La edición propuesta se basaba en otro búfer. Solicita una nueva edición.",
    ),
    (
        "Apply a proposed replacement to the editor buffer",
        "Aplicar un reemplazo propuesto al búfer del editor",
    ),
    ("Independent review", "Revisión independiente"),
    ("View Codex conversation", "Ver la conversación de Codex"),
    (
        "Install the CLI to start this conversation.",
        "Instala la CLI para iniciar esta conversación.",
    ),
    ("Project notes", "Notas del proyecto"),
    (
        "Goals, decisions, and references…",
        "Objetivos, decisiones y referencias…",
    ),
    ("Save project notes", "Guardar notas del proyecto"),
    (
        "Project notes saved locally",
        "Notas del proyecto guardadas localmente",
    ),
    (
        "Include saved notes in agent tasks",
        "Incluir las notas guardadas en las tareas de agentes",
    ),
    (
        "Choose whether these saved notes are included in an agent task.",
        "Elige si estas notas se incluyen en una tarea de agente.",
    ),
    (
        "Open a workspace to keep project notes.",
        "Abre un espacio de trabajo para guardar notas del proyecto.",
    ),
    (
        "Open a workspace to run a task.",
        "Abre un espacio de trabajo para ejecutar una tarea.",
    ),
    ("GitHub skill URL", "URL de la skill en GitHub"),
    ("Fetch preview", "Obtener vista previa"),
    ("Install disabled", "Instalar desactivada"),
    ("Enabled", "Activada"),
    ("Use in tasks", "Usar en tareas"),
    ("Deselect for tasks", "Quitar de las tareas"),
    (
        "Review GitHub instructions before enabling them for tasks.",
        "Revisa las instrucciones de GitHub antes de activarlas para tus tareas.",
    ),
    (
        "Use a public GitHub URL ending in /blob/<ref>/…/SKILL.md.",
        "Usa una URL pública de GitHub que termine en /blob/<ref>/…/SKILL.md.",
    ),
    ("Hide", "Ocultar"),
    // Companion and Luma
    ("Luma", "Luma"),
    ("Companion ↗", "Companion ↗"),
    ("LUMA  ·  COMPANION", "LUMA  ·  COMPANION"),
    ("Your decision is needed", "Se necesita tu decisión"),
    ("Work in motion", "Trabajo en curso"),
    ("A quiet workspace", "Un espacio tranquilo"),
    ("{n} running", "{n} en curso"),
    ("{n} waiting", "{n} en espera"),
    ("{n} done", "{n} listos"),
    ("{n} approval needed", "{n} aprobación pendiente"),
    ("{n} approvals needed", "{n} aprobaciones pendientes"),
    ("{n} agent working", "{n} agente trabajando"),
    ("{n} agents working", "{n} agentes trabajando"),
    ("All quiet", "Todo en calma"),
    ("Close companion", "Cerrar companion"),
    ("No agents running", "No hay agentes en ejecución"),
    (
        "Sessions from Agent Hub and connected tools appear here with live status, approvals and results.",
        "Las sesiones de Agent Hub y de las herramientas conectadas aparecen aquí con su estado en vivo, aprobaciones y resultados.",
    ),
    (
        "Review the operation above. Allowing applies once.",
        "Revisa la operación. El permiso se aplica una sola vez.",
    ),
    ("Allow once", "Permitir una vez"),
    ("Deny", "Denegar"),
    ("Allowed once", "Permitido una vez"),
    ("Denied", "Denegado"),
    (
        "Answer this request in its original terminal.",
        "Responde a esta solicitud en su terminal original.",
    ),
    ("Copy session ID", "Copiar ID de sesión"),
    ("Open workspace ↗", "Abrir espacio de trabajo ↗"),
    ("Open in Agent Hub ↗", "Abrir en Agent Hub ↗"),
    (
        "Buffer change ready for review",
        "Cambio en el búfer listo para revisar",
    ),
    (
        "The proposed edit is staged in Agent Hub. Nothing has been saved to disk.",
        "La edición propuesta está preparada en Agent Hub. No se guardó nada en el disco.",
    ),
    ("Review change", "Revisar cambio"),
    ("ACTIVITY", "ACTIVIDAD"),
    (
        "Connected tools report their own activity. Approvals stay in the original tool unless a request appears here.",
        "Las herramientas conectadas informan su propia actividad. Las aprobaciones se gestionan en la herramienta original, salvo que la solicitud aparezca aquí.",
    ),
    ("Show agents ↗", "Ver agentes ↗"),
    (
        "The reported workspace is unavailable.",
        "El espacio de trabajo informado no está disponible.",
    ),
    ("Ready when you are", "Lista cuando quieras"),
    ("Thinking", "Pensando"),
    ("Coding", "Programando"),
    ("Searching", "Buscando"),
    ("Waiting for approval", "Esperando aprobación"),
    ("Completed", "Completado"),
    ("Needs attention", "Requiere atención"),
    ("Resting", "Descansando"),
    ("Running", "En curso"),
    ("Idle", "Inactivo"),
    ("Failed", "Falló"),
    ("Disconnected", "Desconectado"),
    ("Options", "Opciones"),
    ("Coming soon", "Próximamente"),
    (
        "Gemini CLI chat is coming soon. Use Codex or Claude Code for now.",
        "El chat con Gemini CLI llega pronto. Por ahora usá Codex o Claude Code.",
    ),
    ("Guided Mode", "Modo Guiado"),
    ("Open in Guided Mode", "Abrir en Modo Guiado"),
    ("Error", "Error"),
    ("Warning", "Advertencia"),
    ("Info", "Info"),
    ("Hint", "Sugerencia"),
    (
        "Not installed in node_modules. Install it with:",
        "No está instalado en node_modules. Instalalo con:",
    ),
    (
        "Could not read a valid guided plan from that reply.",
        "No se pudo leer un plan guiado válido en esa respuesta.",
    ),
    (
        "Ask the AI for a step-by-step lyric code-along with dependency-safe file order.",
        "Pedile a la IA un plan paso a paso tipo lyrics sin imports rotos.",
    ),
    (
        "Invalid guided file path.",
        "Ruta de archivo guiado inválida.",
    ),
    ("Flexible", "Flexible"),
    ("Strict", "Estricto"),
    ("Why?", "¿Por qué?"),
    ("Step", "Paso"),
    ("Target file", "Archivo objetivo"),
    ("Open file →", "Abrir archivo →"),
    (
        "All guided steps completed!",
        "¡Todos los pasos completados!",
    ),
    ("Step completed!", "¡Paso completado!"),
    ("← Prev", "← Anterior"),
    ("Skip line", "Saltar línea"),
    ("Finish", "Finalizar"),
    ("Next step →", "Siguiente paso →"),
    ("Next file", "Siguiente archivo"),
    ("Step order", "Orden de pasos"),
    ("Natural (Just-in-Time)", "Natural (Just-in-Time)"),
    ("Dependencies first", "Dependencias primero"),
    ("Line matching", "Sincronización"),
    ("Show step explanations", "Mostrar explicación de cada paso"),
    // Tools panel
    ("Reading Git…", "Leyendo Git…"),
    ("No changes to display.", "No hay cambios para mostrar."),
    ("Agent log", "Registro de agentes"),
    (
        "Open a project to run commands.",
        "Abre un proyecto para ejecutar comandos.",
    ),
    (
        "Run a command from the project folder.",
        "Ejecuta un comando desde la carpeta del proyecto.",
    ),
    (
        "Editor operations appear here.",
        "Las operaciones del editor aparecen aquí.",
    ),
    (
        "Agent activity appears here.",
        "La actividad de los agentes aparece aquí.",
    ),
    // Agent Hub, Settings API Keys & Session Home Chat
    ("AI Chat", "Chat de IA"),
    ("API Keys", "Claves API"),
    ("Check", "Verificar"),
    (
        "Installing CLI in background…",
        "Instalando CLI en segundo plano…",
    ),
    ("Paste API key", "Pegá la clave API"),
    ("Set key…", "Configurar clave…"),
    ("Use", "Usar"),
    ("Use PC login", "Usar sesión del PC"),
    ("GitHub or skills.sh URL", "URL de GitHub o skills.sh"),
    (
        "· Moves to right panel when editing",
        "· Se mueve al panel derecho al editar",
    ),
    // Conversation list and navigation
    ("Pin", "Fijar"),
    ("Unpin", "Desfijar"),
    ("Pinned", "Fijados"),
    ("Archive", "Archivar"),
    ("Unarchive", "Desarchivar"),
    ("Archived", "Archivados"),
    ("Delete conversation", "Eliminar conversación"),
    ("Go back (Alt+Left)", "Atrás (Alt+Izquierda)"),
    ("Go forward (Alt+Right)", "Adelante (Alt+Derecha)"),
    // Editor fundamentals and Guided Mode detail
    (
        "Show or hide the Guided Mode window",
        "Mostrar u ocultar la ventana de Modo Guiado",
    ),
    ("Wrap", "Ajuste"),
    (
        "Toggle word wrap (Alt+Z)",
        "Alternar ajuste de línea (Alt+Z)",
    ),
    ("Reveal in Explorer", "Mostrar en el Explorador"),
    ("Font ligatures", "Ligaduras tipográficas"),
    (
        "Draw =>, !=, ->, <= and similar sequences as single symbols.",
        "Dibuja =>, !=, ->, <= y secuencias similares como un único símbolo.",
    ),
    ("Word wrap", "Ajuste de línea"),
    (
        "Wrap long lines at the editor width (Alt+Z).",
        "Ajusta las líneas largas al ancho del editor (Alt+Z).",
    ),
    ("Inline suggestions", "Sugerencias en línea"),
    (
        "Dimmed completion after the caret. Tab accepts, Ctrl+Right accepts a word, Esc dismisses.",
        "Autocompletado atenuado tras el cursor. Tab acepta, Ctrl+Derecha acepta una palabra, Esc descarta.",
    ),
    ("Detail", "Detalle"),
    (
        "Explain what each line of the active block does",
        "Explicar qué hace cada línea del bloque activo",
    ),
    (
        "Switch between flexible and strict line matching",
        "Alternar entre coincidencia de líneas flexible y estricta",
    ),
    (
        "Show why this block is written now",
        "Mostrar por qué se escribe este bloque ahora",
    ),
    ("This line", "Esta línea"),
    ("This block", "Este bloque"),
    (
        "Mark the current line as typed and move on",
        "Marcar la línea actual como escrita y continuar",
    ),
    ("End this guided session", "Terminar esta sesión guiada"),
    (
        "Blank line that separates blocks for readability.",
        "Línea en blanco que separa bloques para facilitar la lectura.",
    ),
    (
        "Comment for readers; it does not run.",
        "Comentario para quien lee; no se ejecuta.",
    ),
    (
        "Imports a dependency so this file can use it.",
        "Importa una dependencia para que este archivo pueda usarla.",
    ),
    (
        "Directive or decorator that configures the code that follows.",
        "Directiva o decorador que configura el código que sigue.",
    ),
    (
        "Declares a type that describes the shape of data.",
        "Declara un tipo que describe la forma de los datos.",
    ),
    (
        "Declares a function: a named, reusable block of logic.",
        "Declara una función: un bloque de lógica con nombre y reutilizable.",
    ),
    (
        "Returns a value to whoever called this code.",
        "Devuelve un valor a quien llamó a este código.",
    ),
    (
        "Branches: runs code only when a condition holds.",
        "Bifurca: ejecuta código solo si se cumple una condición.",
    ),
    (
        "Loops over items, repeating the block for each one.",
        "Recorre elementos y repite el bloque para cada uno.",
    ),
    (
        "Closes the block opened above.",
        "Cierra el bloque abierto arriba.",
    ),
    (
        "Markup: describes an element rendered on screen.",
        "Marcado: describe un elemento que se muestra en pantalla.",
    ),
    (
        "Sets a style property or design token value.",
        "Define una propiedad de estilo o el valor de un token de diseño.",
    ),
    (
        "Exports a value so other files can import it.",
        "Exporta un valor para que otros archivos puedan importarlo.",
    ),
    (
        "Stores a value in a named variable.",
        "Guarda un valor en una variable con nombre.",
    ),
    (
        "Opens a block; the lines below belong to it.",
        "Abre un bloque; las líneas de abajo le pertenecen.",
    ),
    (
        "Statement that runs as part of this step.",
        "Instrucción que se ejecuta como parte de este paso.",
    ),
    ("Cancelled", "Cancelada"),
    ("Skipped", "Omitida"),
    (
        "Give Luma an order; it staffs and coordinates the agents",
        "Dale una orden a Luma; asigna y coordina a los agentes",
    ),
    ("Give an order ↗", "Dar una orden ↗"),
    ("LUMA  ·  LEAD DEVELOPER", "LUMA  ·  DESARROLLADORA LÍDER"),
    (
        "Luma could not start this order.",
        "Luma no pudo iniciar esta orden.",
    ),
    ("Luma · lead developer", "Luma · desarrolladora líder"),
    ("Open Luma", "Abrir Luma"),
    ("Order cancelled.", "Orden cancelada."),
    (
        "Plan written. The team is starting.",
        "Plan escrito. El equipo está arrancando.",
    ),
    ("Starting…", "Iniciando…"),
    ("Team run cancelled.", "Ejecución del equipo cancelada."),
    (
        "Team run finished with failures.",
        "La ejecución del equipo terminó con fallos.",
    ),
    (
        "Team run finished. Every task succeeded.",
        "La ejecución del equipo terminó. Todas las tareas salieron bien.",
    ),
    (
        "Tell Luma what to build or fix",
        "Decile a Luma qué construir o arreglar",
    ),
    (
        "The agent runtime is unavailable.",
        "El entorno de agentes no está disponible.",
    ),
    (
        "The answer could not be recorded.",
        "No se pudo registrar la respuesta.",
    ),
    (
        "The team plan could not start.",
        "El plan del equipo no pudo iniciarse.",
    ),
    ("Waiting for its turn", "Esperando su turno"),
    ("Waiting for your confirmation", "Esperando tu confirmación"),
    ("an agent", "un agente"),
    ("provider default", "predeterminado del proveedor"),
    ("{task} failed.", "{task} falló."),
    (
        "{task} hit a problem and will retry.",
        "{task} tuvo un problema y lo va a reintentar.",
    ),
    (
        "{task} needs your confirmation.",
        "{task} necesita tu confirmación.",
    ),
    ("{task}: done.", "{task}: listo."),
    (
        "{task}: working on {account}.",
        "{task}: trabajando en {account}.",
    ),
    ("The chat {title} failed.", "El chat {title} falló."),
    ("Max effort", "Esfuerzo máximo"),
    ("Use {effort}", "Usar {effort}"),
    ("Keep {effort}", "Mantener {effort}"),
    ("Rules", "Reglas"),
    ("Skills & rules", "Skills y reglas"),
    ("Team run", "Ejecución del equipo"),
    ("TEAM", "EQUIPO"),
    ("NEEDS YOUR CONFIRMATION", "NECESITA TU CONFIRMACIÓN"),
    (
        "Strict rules every model, agent and Luma follows.",
        "Reglas estrictas que siguen todos los modelos, agentes y Luma.",
    ),
    (
        "Goals and decisions kept with this workspace.",
        "Objetivos y decisiones guardados con este espacio de trabajo.",
    ),
    (
        "Luma never uses more effort than this. Medium suits most work.",
        "Luma nunca usa más esfuerzo que este. Medio sirve para casi todo.",
    ),
    (
        "No team run yet. Click Luma and give it an order; it picks the agents, model and effort.",
        "Todavía no hay ejecución del equipo. Hacé clic en Luma y dale una orden; elige los agentes, el modelo y el esfuerzo.",
    ),
    (
        "Luma picks the agents, model and effort within your ceiling. Your message becomes its order.",
        "Luma elige los agentes, el modelo y el esfuerzo dentro de tu límite. Tu mensaje se convierte en su orden.",
    ),
    (
        "Give Luma an order. It rates the work, picks the model and effort within your ceiling, launches the agents and reports back here.",
        "Dale una orden a Luma. Evalúa el trabajo, elige el modelo y el esfuerzo dentro de tu límite, lanza a los agentes y te informa acá.",
    ),
    (
        "This looks like {assessed} effort, above your {ceiling} ceiling. Raise it for this order, or keep {ceiling}?",
        "Esto parece de esfuerzo {assessed}, por encima de tu límite {ceiling}. ¿Lo subís para esta orden o mantenés {ceiling}?",
    ),
    (
        "Rated {rated}. {account} · {model} ({effort} effort) is planning a team of up to 3 agents, each in its own worktree.",
        "Evaluado como {rated}. {account} · {model} (esfuerzo {effort}) está planificando un equipo de hasta 3 agentes, cada uno en su propio worktree.",
    ),
    (
        "Rated {rated}. One developer on {account} · {model} ({effort} effort) is working in the project.",
        "Evaluado como {rated}. Un desarrollador en {account} · {model} (esfuerzo {effort}) está trabajando en el proyecto.",
    ),
    ("COVALOS account", "Cuenta COVALOS"),
    ("Account", "Cuenta"),
    (
        "Sign in to keep your settings in sync and to reach this computer from the COVALOS phone app.",
        "Iniciá sesión para sincronizar tu configuración y manejar esta computadora desde la app móvil de COVALOS.",
    ),
    (
        "Opens your browser. COVALOS never sees your password.",
        "Abre tu navegador. COVALOS nunca ve tu contraseña.",
    ),
    ("Signed in as {who}.", "Sesión iniciada como {who}."),
    ("your account", "tu cuenta"),
    ("Sign out", "Cerrar sesión"),
    (
        "Sign out to change the server.",
        "Cerrá sesión para cambiar el servidor.",
    ),
    (
        "Open the sign-in page again",
        "Abrir de nuevo la página de inicio de sesión",
    ),
    (
        "Finish signing in in your browser.",
        "Terminá de iniciar sesión en tu navegador.",
    ),
    ("Sign-in cancelled.", "Inicio de sesión cancelado."),
    ("Signed out.", "Sesión cerrada."),
    (
        "Your session ended. Sign in again.",
        "Tu sesión terminó. Iniciá sesión de nuevo.",
    ),
    (
        "This system has no supported credential store, so you stay signed in only until COVALOS closes.",
        "Este sistema no tiene un almacén de credenciales compatible, así que la sesión dura hasta que cierres COVALOS.",
    ),
    ("Cloud Config Sync", "Sincronización en la nube"),
    (
        "Syncs theme, fonts, density, pinned and favorite chats, agent rules and skills. Folders, files, notes, provider accounts and API keys stay on this computer.",
        "Sincroniza tema, fuentes, densidad, chats fijados y favoritos, reglas de agentes y skills. Las carpetas, archivos, notas, cuentas de proveedores y claves de API se quedan en esta computadora.",
    ),
    ("Upload settings", "Subir configuración"),
    ("Download settings", "Bajar configuración"),
    ("Sync automatically", "Sincronizar automáticamente"),
    ("Settings uploaded.", "Configuración subida."),
    (
        "Settings downloaded from the cloud.",
        "Configuración bajada de la nube.",
    ),
    ("Already in sync.", "Ya está sincronizado."),
    (
        "Nothing saved in the cloud yet. Upload first.",
        "Todavía no hay nada guardado en la nube. Subí la configuración primero.",
    ),
    (
        "Agent rules look like they contain a secret, so they were not uploaded.",
        "Las reglas de agentes parecen contener un secreto, así que no se subieron.",
    ),
    ("Phone app", "App móvil"),
    (
        "While COVALOS is open, the phone app can see your agents and Luma, send them messages and deny pending requests. Commands follow the same approval rules as this computer.",
        "Mientras COVALOS esté abierto, la app móvil puede ver tus agentes y a Luma, enviarles mensajes y denegar solicitudes pendientes. Los comandos siguen las mismas reglas de aprobación que esta computadora.",
    ),
    (
        "Allow the phone app to reach this computer",
        "Permitir que la app móvil se conecte a esta computadora",
    ),
    (
        "Let the phone allow pending requests",
        "Dejar que el celular permita solicitudes pendientes",
    ),
    (
        "Sensitive actions are only approved on this computer, and nothing allowed from the phone is remembered.",
        "Las acciones sensibles solo se aprueban en esta computadora, y nada de lo permitido desde el celular queda recordado.",
    ),
    ("Sign in to connect.", "Iniciá sesión para conectar."),
    ("Connecting…", "Conectando…"),
    ("Download the phone app", "Descargar la app móvil"),
    ("Server", "Servidor"),
    (
        "Using {host} from {source}.",
        "Usando {host} desde {source}.",
    ),
    ("settings", "la configuración"),
    ("environment", "las variables de entorno"),
    (
        "Server address, empty for COVALOS_SUPABASE_URL",
        "Dirección del servidor, vacía para usar COVALOS_SUPABASE_URL",
    ),
    ("Public anon key", "Clave anon pública"),
    ("Phone app: {message}", "App móvil: {message}"),
    ("Status sent.", "Estado enviado."),
    (
        "Open a project folder on the computer first.",
        "Primero abrí una carpeta de proyecto en la computadora.",
    ),
    (
        "Luma needs a higher effort ceiling. Confirm it on the computer.",
        "Luma necesita un límite de esfuerzo más alto. Confirmalo en la computadora.",
    ),
    ("Luma took the order.", "Luma tomó la orden."),
    ("Unknown conversation.", "Conversación desconocida."),
    ("Message sent.", "Mensaje enviado."),
    (
        "This request is no longer pending.",
        "Esta solicitud ya no está pendiente.",
    ),
    (
        "Allowing from the phone is off. Turn it on in Settings or answer on the computer.",
        "Permitir desde el celular está desactivado. Activalo en Configuración o respondé en la computadora.",
    ),
    (
        "This is a sensitive action. Approve it on the computer.",
        "Es una acción sensible. Aprobala en la computadora.",
    ),
    ("Allowed once.", "Permitido una vez."),
    ("Denied.", "Denegado."),
    ("project folder", "carpeta del proyecto"),
    ("Home", "Inicio"),
    ("Orchestrate with Luma", "Orquestar con Luma"),
    ("Guided Mode options", "Opciones del Modo Guiado"),
    ("Lesson", "Lección"),
    ("Matching", "Comparación"),
    (
        "Ignores quote style, extra spaces and trailing semicolons",
        "Ignora el tipo de comillas, los espacios de más y el punto y coma final",
    ),
    (
        "The line must match character by character",
        "La línea tiene que coincidir carácter por carácter",
    ),
    ("Learning helpers", "Ayudas para aprender"),
    ("Step summary", "Resumen del paso"),
    (
        "Show why this step exists above the code",
        "Muestra arriba del código para qué sirve este paso",
    ),
    ("Line explanation", "Explicación de la línea"),
    (
        "Explain what each part of the current line does",
        "Explica qué hace cada parte de la línea actual",
    ),
    ("Text size", "Tamaño del texto"),
    (
        "Column {col}: you typed {found}, the line has {expected}.",
        "Columna {col}: escribiste {found}, la línea tiene {expected}.",
    ),
    (
        "The line ends here; remove the extra {found}.",
        "La línea termina acá; borrá el {found} de más.",
    ),
    ("a space", "un espacio"),
    ("a tab", "un tab"),
    ("A number value.", "Un valor numérico."),
    (
        "Calls the function {name} and uses what it returns.",
        "Llama a la función {name} y usa lo que devuelve.",
    ),
    (
        "Calls the method {name} on the value before the dot.",
        "Llama al método {name} del valor que está antes del punto.",
    ),
    (
        "Reads {name} from the value before the dot.",
        "Lee {name} del valor que está antes del punto.",
    ),
    ("Text value (a string).", "Un valor de texto (string)."),
    (
        "The module path or package name to import.",
        "La ruta del módulo o el nombre del paquete a importar.",
    ),
    (
        "The name being declared: {name}.",
        "El nombre que se declara: {name}.",
    ),
    (
        "Brings code from another module into this file.",
        "Trae código de otro módulo a este archivo.",
    ),
    (
        "Names the module the import comes from.",
        "Indica de qué módulo viene lo importado.",
    ),
    (
        "Makes this available to other files.",
        "Lo deja disponible para otros archivos.",
    ),
    (
        "The main thing a module exports.",
        "Lo principal que exporta un módulo.",
    ),
    (
        "Declares a name whose value is not reassigned.",
        "Declara un nombre cuyo valor no se reasigna.",
    ),
    ("Declares a variable.", "Declara una variable."),
    (
        "Declares a variable (older JavaScript form).",
        "Declara una variable (forma vieja de JavaScript).",
    ),
    (
        "Allows the value to change after it is set.",
        "Permite que el valor cambie después de asignarlo.",
    ),
    ("Declares a function.", "Declara una función."),
    (
        "Sends a value back to whoever called the function.",
        "Devuelve un valor a quien llamó a la función.",
    ),
    (
        "Marks code that can wait for slow work without blocking.",
        "Marca código que puede esperar trabajo lento sin bloquear.",
    ),
    (
        "Waits for an async result before going on.",
        "Espera un resultado async antes de seguir.",
    ),
    (
        "Runs the block only when the condition is true.",
        "Ejecuta el bloque solo si la condición es verdadera.",
    ),
    (
        "Runs when the condition before it was false.",
        "Se ejecuta cuando la condición anterior fue falsa.",
    ),
    (
        "Repeats the block for each item.",
        "Repite el bloque por cada elemento.",
    ),
    (
        "Repeats the block while the condition stays true.",
        "Repite el bloque mientras la condición siga siendo verdadera.",
    ),
    (
        "Picks a branch by comparing a value against cases.",
        "Elige una rama comparando un valor contra casos.",
    ),
    (
        "Creates an object from a class.",
        "Crea un objeto a partir de una clase.",
    ),
    (
        "Declares a class: data plus the functions that use it.",
        "Declara una clase: datos más las funciones que los usan.",
    ),
    (
        "Declares a type that groups named fields.",
        "Declara un tipo que agrupa campos con nombre.",
    ),
    (
        "Declares a type that is one of a fixed set of variants.",
        "Declara un tipo que es una de varias variantes fijas.",
    ),
    (
        "Describes the shape of a value for the type checker.",
        "Describe la forma de un valor para el chequeo de tipos.",
    ),
    ("Adds methods to a type.", "Agrega métodos a un tipo."),
    (
        "Makes it visible outside this module.",
        "Lo hace visible fuera de este módulo.",
    ),
    (
        "Brings a path into scope so it can be used by its short name.",
        "Trae una ruta al scope para usarla por su nombre corto.",
    ),
    (
        "Raises an error that stops this code path.",
        "Lanza un error que corta este camino del código.",
    ),
    (
        "Runs code that may fail, so the error can be handled.",
        "Ejecuta código que puede fallar para poder manejar el error.",
    ),
    (
        "Handles the error raised in the try block.",
        "Maneja el error lanzado en el bloque try.",
    ),
    (
        "Gives the type of a value as text.",
        "Da el tipo de un valor como texto.",
    ),
    ("Means there is no value.", "Significa que no hay valor."),
    (
        "A yes or no value (boolean).",
        "Un valor de sí o no (booleano).",
    ),
    (
        "Node's global object with information about the running program.",
        "El objeto global de Node con información del programa en ejecución.",
    ),
    (
        "Environment variables: settings that live outside the code.",
        "Variables de entorno: configuración que vive fuera del código.",
    ),
    (
        "The developer console, for printing messages.",
        "La consola de desarrollo, para imprimir mensajes.",
    ),
    (
        "Strict equality: same value and same type.",
        "Igualdad estricta: mismo valor y mismo tipo.",
    ),
    (
        "Strict inequality: different value or type.",
        "Desigualdad estricta: distinto valor o tipo.",
    ),
    (
        "Arrow function: parameters on the left, body on the right.",
        "Función flecha: parámetros a la izquierda, cuerpo a la derecha.",
    ),
    (
        "Optional chaining: stops if the value is null or undefined.",
        "Encadenamiento opcional: se detiene si el valor es null o undefined.",
    ),
    (
        "Uses the right side when the left is null or undefined.",
        "Usa el lado derecho cuando el izquierdo es null o undefined.",
    ),
    (
        "Both sides must be true.",
        "Los dos lados tienen que ser verdaderos.",
    ),
    (
        "Either side can be true; also gives a fallback value.",
        "Alcanza con que un lado sea verdadero; también da un valor de respaldo.",
    ),
    (
        "Path separator: reaches inside a module or type.",
        "Separador de ruta: entra a un módulo o tipo.",
    ),
    (
        "The return type comes next.",
        "A continuación viene el tipo de retorno.",
    ),
    (
        "Spreads the items of an array or object.",
        "Expande los elementos de un array u objeto.",
    ),
    ("Equality comparison.", "Comparación de igualdad."),
    ("Inequality comparison.", "Comparación de desigualdad."),
    (
        "Assigns the value on the right to the name on the left.",
        "Asigna el valor de la derecha al nombre de la izquierda.",
    ),
    (
        "Negates: true becomes false and the other way around.",
        "Niega: verdadero pasa a falso y al revés.",
    ),
    (
        "Returns the error early if this failed.",
        "Devuelve el error antes si esto falló.",
    ),
    (
        "Destructuring: takes named parts out of a module or object.",
        "Desestructuración: saca partes con nombre de un módulo u objeto.",
    ),
    // Mode switcher
    ("Guided", "Guiado"),
    ("Student", "Estudiante"),
    (
        "Guided Mode: type code line by line from an agent's plan (Ctrl+Shift+G)",
        "Modo Guiado: escribí el código línea por línea siguiendo el plan de un agente (Ctrl+Shift+G)",
    ),
    (
        "Agents: sessions, providers and the side chat (Ctrl+Shift+H)",
        "Agentes: sesiones, proveedores y el chat lateral (Ctrl+Shift+H)",
    ),
    (
        "Student Mode: lessons, practice and progress (Ctrl+Shift+L)",
        "Modo Estudiante: lecciones, práctica y progreso (Ctrl+Shift+L)",
    ),
    // Student Mode
    ("Python from scratch", "Python desde cero"),
    (
        "Variables, types and conditionals",
        "Variables, tipos y condicionales",
    ),
    (
        "Lists, dictionaries and loops",
        "Listas, diccionarios y bucles",
    ),
    (
        "Functions, return values and errors",
        "Funciones, valores de retorno y errores",
    ),
    ("Files, JSON and modules", "Archivos, JSON y módulos"),
    ("Classes and objects", "Clases y objetos"),
    ("SQLite with sqlite3", "SQLite con sqlite3"),
    ("Guided project with tests", "Proyecto guiado con tests"),
    ("Types and functions", "Tipos y funciones"),
    ("Arrays and objects", "Arrays y objetos"),
    ("Unions and error handling", "Uniones y manejo de errores"),
    ("GROUP BY and aggregates", "GROUP BY y agregados"),
    ("What do you want to learn?", "¿Qué querés aprender?"),
    (
        "Short lessons, your own code, real tests. The tutor guides; you write.",
        "Lecciones cortas, tu propio código, tests reales. El profesor guía; vos escribís.",
    ),
    ("Choose a track", "Elegí una ruta"),
    (
        "Pick a track above to start",
        "Elegí una ruta arriba para empezar",
    ),
    (
        "Answer the tutor or ask a question",
        "Respondé al profesor o hacé una pregunta",
    ),
    ("lessons", "lecciones"),
    ("Day", "Día"),
    ("day streak", "días de racha"),
    ("Practice", "Práctica"),
    ("Progress", "Progreso"),
    ("Professional Git", "Git profesional"),
    ("Technical English", "Inglés técnico"),
    ("Code and correctness", "Código y correctitud"),
    ("Autonomy", "Autonomía"),
    ("Correctness", "Correctitud"),
    ("Clarity", "Claridad"),
    ("English", "Inglés"),
    ("Average score", "Puntaje promedio"),
    ("Longest streak", "Racha más larga"),
    ("To review", "Para repasar"),
    ("Sync progress now", "Sincronizar progreso ahora"),
    ("Syncing progress", "Sincronizando progreso"),
    ("Progress synced.", "Progreso sincronizado."),
    (
        "Sign in to a COVALOS account to sync.",
        "Iniciá sesión en una cuenta COVALOS para sincronizar.",
    ),
    (
        "Could not save progress.",
        "No se pudo guardar el progreso.",
    ),
    ("Dismiss", "Descartar"),
    ("Exercise", "Ejercicio"),
    ("Bridge exercise", "Ejercicio puente"),
    ("Run & Grade", "Ejecutar y evaluar"),
    ("Explain this error", "Explicame este error"),
    ("Show tip", "Ver tip"),
    (
        "Each hint lowers the autonomy score.",
        "Cada pista baja el puntaje de autonomía.",
    ),
    ("Tests passed", "Tests aprobados"),
    (
        "Passed. Next lesson unlocked.",
        "Aprobado. Siguiente lección desbloqueada.",
    ),
    (
        "Bridge done. Back to the lesson exercise.",
        "Puente listo. Volvemos al ejercicio de la lección.",
    ),
    ("A smaller step first.", "Primero, un paso más chico."),
    (
        "Under 70. Fix it and run again.",
        "Menos de 70. Corregilo y volvé a ejecutar.",
    ),
    (
        "The run took longer than 20 seconds and was stopped.",
        "La ejecución tardó más de 20 segundos y se detuvo.",
    ),
    ("Branch", "Rama"),
    ("Create branch", "Crear rama"),
    ("Switched to", "Cambiaste a"),
    ("Committed", "Commit creado"),
    (
        "Nothing to commit yet.",
        "Todavía no hay cambios para commitear.",
    ),
    (
        "Commit after each step that passes its tests.",
        "Commiteá después de cada paso que pasa sus tests.",
    ),
    ("Send (Enter)", "Enviar (Enter)"),
    ("Listening...", "Escuchando..."),
    ("Stop listening", "Dejar de escuchar"),
    (
        "Microphone level (dictation is not available yet)",
        "Nivel del micrófono (el dictado todavía no está disponible)",
    ),
    ("No microphone found", "No se encontró un micrófono"),
    (
        "Could not open the microphone",
        "No se pudo abrir el micrófono",
    ),
    (
        "Microphone input is only available on Windows for now",
        "Por ahora el micrófono solo funciona en Windows",
    ),
    ("Tips", "Tips"),
    ("Ask a quick question", "Hacé una pregunta rápida"),
    (
        "The tutor is unavailable.",
        "El profesor no está disponible.",
    ),
    (
        "Connect an AI in Agents to use the tutor.",
        "Conectá una IA en Agentes para usar al profesor.",
    ),
    ("Student Mode tutor", "Profesor del Modo Estudiante"),
    ("Student Mode turn", "Turno del Modo Estudiante"),
    ("Flowchart", "Diagrama de flujo"),
    (
        "The tutor session was closed.",
        "La sesión del profesor se cerró.",
    ),
    (
        "The tutor did not answer. Check the session in Agents.",
        "El profesor no respondió. Revisá la sesión en Agentes.",
    ),
    ("Could not save file.", "No se pudo guardar el archivo."),
    // Tray
    (
        "Keep running in the tray",
        "Seguir en la bandeja del sistema",
    ),
    (
        "Closing the window keeps COVALOS in the notification area so the phone bridge stays connected. Ending it from Task Manager takes it offline.",
        "Al cerrar la ventana, COVALOS queda en el área de notificaciones y el puente con el celular sigue conectado. Si lo cerrás desde el Administrador de tareas, pasa a offline.",
    ),
    ("Available on Windows.", "Disponible en Windows."),
    ("Open Covalos", "Abrir Covalos"),
    ("Quit", "Salir"),
    (
        "COVALOS is running. The phone bridge stays connected.",
        "COVALOS sigue abierto. El puente con el celular sigue conectado.",
    ),
    (
        "Could not create the tray icon.",
        "No se pudo crear el ícono de la bandeja.",
    ),
    // Updates
    ("Check for updates", "Buscar actualizaciones"),
    ("Checking for updates.", "Buscando actualizaciones."),
    (
        "Covalos checks for updates when it starts.",
        "Covalos busca actualizaciones al iniciar.",
    ),
    ("You are up to date.", "Tenés la última versión."),
    ("{version} is available.", "{version} está disponible."),
    ("Downloading", "Descargando"),
    ("Update ready", "Actualización lista"),
    ("Updates", "Actualizaciones"),
    ("Update", "Actualizar"),
    (
        "Update available: {version}",
        "Actualización disponible: {version}",
    ),
    ("Downloading {percent}%", "Descargando {percent}%"),
    ("Downloading {version}.", "Descargando {version}."),
    ("Restart now", "Reiniciar ahora"),
    ("Open installer", "Abrir instalador"),
    ("Release notes", "Notas de la versión"),
    ("Save your files first", "Guardá tus archivos primero"),
    (
        "No installer for this system.",
        "No hay instalador para este sistema.",
    ),
    (
        "The installer is open. Finish it, then restart Covalos.",
        "El instalador está abierto. Terminalo y después reiniciá Covalos.",
    ),
    ("Close project", "Cerrar proyecto"),
    ("Build", "Compilación"),
    // Student Mode tutor accounts
    ("Tutor", "Profesor"),
    ("Checking AI accounts", "Verificando cuentas de IA"),
    ("Connect an AI", "Conectar una IA"),
    (
        "Open Agents to sign in to Claude Code, Codex or Antigravity.",
        "Abrí Agentes para iniciar sesión en Claude Code, Codex o Antigravity.",
    ),
    ("Connecting to your AI", "Conectando con tu IA"),
    ("The tutor now runs on", "Ahora el profesor usa"),
    // Gemini CLI retirement
    ("Replaced by Antigravity", "Reemplazado por Antigravity"),
    (
        "Google moved Gemini CLI to Antigravity. Add Antigravity and remove this account.",
        "Google pasó Gemini CLI a Antigravity. Agregá Antigravity y quitá esta cuenta.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_falls_back_to_english_and_switches_live() {
        set(Language::Spanish);
        assert_eq!(tr("Open folder"), "Abrir carpeta");
        assert_eq!(tr("main.rs"), "main.rs");
        assert_eq!(
            trf("{n} agents working", &[("n", "3".into())]),
            "3 agentes trabajando"
        );
        set(Language::English);
        assert_eq!(tr("Open folder"), "Open folder");
    }

    #[test]
    fn every_routed_interface_string_has_a_spanish_translation() {
        let sources = [
            include_str!("panels.rs"),
            include_str!("hub.rs"),
            include_str!("shell.rs"),
            include_str!("companion_ui.rs"),
            include_str!("files.rs"),
            include_str!("tools.rs"),
            include_str!("skills.rs"),
            include_str!("agent_chat.rs"),
            include_str!("agent_hub.rs"),
            include_str!("terminal.rs"),
            include_str!("preview.rs"),
            include_str!("lsp.rs"),
            include_str!("guided.rs"),
            include_str!("luma_ui.rs"),
            include_str!("cloud_ui.rs"),
            include_str!("modes.rs"),
            include_str!("student/ui.rs"),
            include_str!("student/flowchart.rs"),
            include_str!("student_host.rs"),
            include_str!("tray.rs"),
            include_str!("update_ui.rs"),
            include_str!("../editor.rs"),
        ];
        let table = spanish();
        let mut missing = Vec::new();
        for source in sources {
            for marker in ["tr(\"", "trf(\""] {
                for (at, _) in source.match_indices(marker) {
                    // Whole-word calls only: skip `str("…` and similar.
                    let before = source[..at].chars().next_back().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' {
                        continue;
                    }
                    let rest = &source[at + marker.len()..];
                    let key = rest.split('"').next().unwrap_or_default();
                    if !table.contains_key(key) {
                        missing.push(key.to_owned());
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "untranslated keys: {missing:#?}");
    }

    #[test]
    fn spanish_table_has_one_entry_per_key() {
        let mut seen = std::collections::HashSet::new();
        let mut duplicated: Vec<&str> = SPANISH
            .iter()
            .filter(|(en, _)| !seen.insert(*en))
            .map(|(en, _)| *en)
            .collect();
        duplicated.sort_unstable();
        assert!(duplicated.is_empty(), "duplicated keys: {duplicated:#?}");
    }
}
