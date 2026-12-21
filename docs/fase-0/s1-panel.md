# S1. Panel en macOS 27

**Pregunta:** ¿un panel hecho con Tauri abre sobre una app en pantalla completa, deja escribir y se cierra al hacer clic fuera? Se miden el tiempo de apertura y la memoria.

**Si falla:** ventana sin borde anclada al ícono, o panel nativo con el resto en Tauri (plan, fase 0).

## Cómo está hecho

- El panel es un `NSPanel` no activante, creado con `tauri-nspanel` 2.1.1 sobre la ventana de Tauri: nivel de la barra de menú, visible en todos los escritorios y sobre apps en pantalla completa, fuera del ciclo de ventanas.
- No activante quiere decir que recibe el teclado sin quitarle el foco a la app en la que está la persona.
- Se oculta cuando deja de ser la ventana con el teclado, es decir, al hacer clic fuera.
- La app corre como accesorio: sin ícono en el Dock hasta que se abre la ventana completa.
- La vista del panel se carga al arrancar y se queda cargada mientras está oculta, así que abrirlo no carga nada.
- El panel toma el alto de lo que muestra, sin pasar del borde inferior de la pantalla.
- En Windows y Linux, el mismo código usa una ventana sin borde, siempre encima, que se oculta al perder el foco.

El código está en `apps/desktop/src-tauri/src/panel.rs`.

## Resultados del 21 de diciembre de 2026

Mac con Apple Silicon, macOS 27.0.1, pantalla de 1728 × 1117 puntos a escala 2. Compilación de desarrollo con datos ficticios.

| Qué | Resultado |
|---|---|
| Sin ícono en el Dock | Pasa: la app corre como `UIElement` |
| Nivel del panel | Pasa: capa 25, la de la barra de menú |
| Alto según el contenido | Pasa: la vista pidió 859 puntos y el marco de la ventana quedó en 384 × 859 |
| Errores de las vistas | Ninguno en el registro |
| Memoria | Pendiente: ver abajo |
| Abre sobre una app en pantalla completa | Pendiente: necesita la pantalla encendida |
| Deja escribir sin quitar el foco | Pendiente: necesita la pantalla encendida |
| Se cierra al hacer clic fuera | Pendiente: necesita la pantalla encendida |
| Tiempo de apertura | Pendiente: la app ya lo mide, ver abajo |

La medición se hizo con la pantalla bloqueada y apagada. Por eso la lista de ventanas del sistema mostró el panel al 98 % de su tamaño (376 × 842): la animación de aparición quedó congelada en su primer cuadro porque no había pantalla que dibujar. La misma prueba con paneles propios de AppKit dio el tamaño exacto. Con la pantalla encendida, el panel debe medir 384 puntos de ancho.

La memoria medida en esas condiciones (274 MB entre la app y los procesos de WebKit, en compilación de desarrollo) no sirve para comparar con la meta, porque WebKit no dibujaba. La medida válida es la de la compilación de lanzamiento, con la pantalla encendida, el panel abierto una vez y el núcleo con la bandeja de desarrollo.

## Cómo terminar la prueba

Hace falta la pantalla encendida y unos dos minutos.

1. En `apps/desktop`, arranca la app con el registro a la vista:

   ```sh
   RUST_LOG=acoro_desktop=info pnpm tauri dev
   ```

2. Pon cualquier app en pantalla completa, por ejemplo Safari con `⌃⌘F`.
3. Haz clic en el punto de Acoro en la barra de menú. El panel debe aparecer encima, bajo el punto.
4. El registro muestra `panel open ms=…`: es el tiempo desde el clic hasta el segundo cuadro pintado del panel. La meta es menos de 150 ms. Abre y cierra el panel unas diez veces y anota el peor.
5. Escribe una respuesta en la línea abierta. La app de atrás debe seguir en pantalla completa y con su menú arriba.
6. Haz clic fuera del panel. Debe ocultarse.
7. Para la memoria, abre el panel una vez, ciérralo y espera un minuto. En el Monitor de Actividad, pestaña Memoria, busca «Acoro» y suma la columna Memoria de lo que aparece: la app y sus procesos de WebKit, que también son suyos. La meta es menos de 300 MB en reposo con cuatro cuentas. La cifra que vale es la de la compilación de lanzamiento (`pnpm tauri build`), no la de desarrollo.
