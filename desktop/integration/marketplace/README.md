# Marketplace de Covalos Desktop

Abrí **Ajustes → Marketplace**. Filtrá por Plugins, Skills, Temas o Instalados. Cada ficha indica qué hace la extensión y qué permiso recibe al activarla. Desactivarla conserva la instalación. Desinstalarla quita su registro y, si la importaste, la copia local de Covalos. El archivo original se conserva.

El catálogo viene con Desktop. Las novedades de las extensiones incluidas llegan con la aplicación. Para instalar o actualizar temas y guías locales, elegí **Importar archivo**, revisá los datos y confirmá el cambio. Esta versión no publica paquetes en Internet.

## Control de Spotify

En Windows, elegí **Plugins → Control de Spotify → Instalar**. En Chat, encima del pie de la barra de tareas, aparece el control plegable. Abrí la aplicación de Spotify para Windows para que anuncie su sesión. La portada, el progreso y los botones dependen de la información que exponga Windows. Covalos omite las portadas que superan 512 KiB o llegan en formatos distintos de PNG y JPEG.

| Atajo inicial | Acción |
| --- | --- |
| Ctrl + Alt + J | Pista anterior |
| Ctrl + Alt + K | Pausar o reanudar |
| Ctrl + Alt + L | Pista siguiente |

Podés cambiarlos en **Ajustes → Atajos de teclado**. También funcionan con la barra oculta. Los diálogos y la terminal conservan sus propias teclas. Desactivar la extensión detiene las consultas y libera los atajos.

El control usa la sesión multimedia local de Spotify. No necesita credenciales en Covalos. No controla las pestañas del navegador ni guarda las canciones en el historial del proyecto.

## Paquetes locales

El catálogo integrado y los archivos locales tienen orígenes distintos. Covalos reconoce los paquetes propios por su presencia en el código compilado. El autor de un archivo local es una declaración de quien escribió el archivo. La huella SHA-256 solo sirve para comparar los bytes con una copia de confianza.

## Probar un paquete

Ejecutá estos comandos desde `desktop` con la misma versión de Node que usás para las pruebas. La herramienta valida sin instalar, llamar a un agente o abrir el editor.

```powershell
node tools/check-extension.mjs integration/marketplace/equipo.accesibilidad.covalos.json
node tools/check-extension.mjs integration/marketplace/equipo.ciruela.covalos.json
node --test tests/marketplace.test.mjs
```

Si te dieron una huella por un canal de confianza, agregala como segundo argumento después del archivo. El proceso termina con un código distinto de cero si la huella difiere, el archivo es inválido o el paquete necesita otra versión de Desktop.

## Qué contiene cada archivo

Usá JSON en UTF-8, de hasta 16 KiB, sin campos adicionales. Podés partir de [una guía de accesibilidad](equipo.accesibilidad.covalos.json) o de [una paleta oscura](equipo.ciruela.covalos.json).

| Campo | Contenido |
| --- | --- |
| `format` | Número entero 1 |
| `id` | Dos partes separadas por punto. Cada parte empieza con una letra y tiene de 2 a 31 letras minúsculas ASCII, números o guiones. El prefijo `covalos.` está reservado |
| `kind` | `skill` para una guía o `theme` para una paleta |
| `author`, `name`, `summary` | Autor, nombre y descripción de una línea. Límites de 46, 56 y 190 caracteres |
| `version`, `requires` | Versión del paquete y versión mínima de Desktop en tres números, por ejemplo `1.0.0` y `1.3.1` |
| `instructions` | Solo en una guía. Hasta 1.600 caracteres. Evitá secretos y datos personales |
| `colors` | Solo en un tema. Objeto con una base y cuatro colores |

En `colors`, elegí `dark`, `dim` o `light` como `base`. Cada color de `canvas`, `surface`, `panel` y `accent` se escribe como `#RRGGBB`. Covalos comprueba contraste de texto, acento, botones y foco. Se mantiene un solo tema activo. Al desactivarlo, vuelve la apariencia elegida en los ajustes. El archivo no admite CSS, imágenes externas ni scripts.

## Alcance de una guía

Las cinco guías de fábrica se seleccionan según la tarea. Una guía de texto instalada se adjunta a un pedido solo si está habilitada, está activa la opción de buenas prácticas y el pedido comienza con su identificador precedido por `/`. El mensaje inicial del proyecto puede quedar delante.

```text
/equipo.accesibilidad Revisá el formulario de búsqueda.
```

Covalos manda el texto al proveedor elegido en modo de solo lectura, dentro del presupuesto del turno. La guía no se copia al historial local. El proveedor puede conservarla como parte del contexto de su sesión. Desactivarla evita que se vuelva a adjuntar. Para empezar sin un contexto previo, abrí un chat nuevo.

## Mantenimiento

- El inventario se guarda en esta computadora bajo `covalos.marketplace.1`, separado de las preferencias y del proyecto. Se admiten hasta 48 archivos locales.
- Una actualización local debe conservar el identificador, el tipo y el autor declarado y subir la versión. Revisá todo el contenido nuevo antes de aceptarla. Una actualización de un paquete inactivo lo mantiene inactivo.
- El tipo y la versión delimitan el permiso. Los complementos ejecutables solo pueden formar parte de una compilación de Covalos. Un JSON local no puede registrar acciones nativas.
- Los ejemplos y la herramienta no publican archivos en ningún servicio.
