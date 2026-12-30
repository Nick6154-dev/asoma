# Arquitectura

La prioridad es ocupar la menor memoria posible. Las medidas son de Windows 10 x64.

## Recorrido

```text
iPhone o iPad (Safari)                         PC (asoma.exe)
        |  1. escanea el QR                          |
        |----- 2. oferta cifrada --> página <--------|  modo público
        |----- 2. oferta por HTTPS ----------------->|  modo local
        |<---- 3. respuesta -------------------------|
        |===== 4. vídeo WebRTC, directo por la red =>|
```

Safari captura la pantalla con `getDisplayMedia` y la envía en H.264, que codifica el propio dispositivo. WebView2 la decodifica y la muestra. La oferta se envía una sola vez, con todas las direcciones.

## Partes

| Carpeta | Función |
|---|---|
| `crates/mirror-desktop` | Programa: ventana (Tauri), bandeja e interfaz en `ui` |
| `crates/mirror-web` | Servidor HTTPS local, certificado, código de acceso y la página de Safari en `page` |
| `crates/mirror-net` | Servidor TCP con límites de conexiones y cierre ordenado |
| `crates/mirror-config` | Ajustes en TOML |
| `crates/mirror-log` | Registro con tamaño limitado |
| `crates/mirror-platform` | Funciones de Windows. Único lugar con `unsafe` |
| `relay` | Página pública: Cloudflare Worker y un Durable Object por sala |
| `tools/check_sharing.mjs` | Prueba completa con el programa real y Chrome |

La página de `mirror-web/page` es la misma en los dos modos.

## Decisiones

### 1. Safari y WebRTC, no AirPlay
Desde iOS 27, Safari puede compartir la pantalla. Así no hace falta instalar nada ni usar el protocolo privado de Apple, cuyo cifrado (FairPlay) no se puede distribuir con una licencia clara. A cambio, no hay sonido.

### 2. Tauri, con la ventana solo cuando hace falta
WebView2 ocupa unos 150 MB; el código Rust, menos de 5. Al cerrar la ventana se destruye WebView2 y queda la bandeja. La interfaz es HTML, CSS y JavaScript, sin framework ni compilación.

`--in-process-gpu` bajó la ventana de 147 a 95 MB en una medida. No se usa: Microsoft no lo recomienda en producción y un fallo gráfico cerraría todo WebView2.

### 3. Modo local: certificado propio y código
Safari solo permite capturar la pantalla en páginas HTTPS, y ninguna autoridad certifica direcciones privadas. El programa crea un certificado, lo cifra con DPAPI y lo conserva. Safari muestra un aviso.

Un código de seis caracteres impide que otro dispositivo de la red envíe su pantalla. Va detrás de `#`, que los navegadores no envían, y cambia tras diez errores.

### 4. Modo público: una página que no puede leer nada
`relay` pasa dos mensajes, la oferta y la respuesta, y no guarda nada.

- El PC crea una sala y una clave de 256 bits, y las pone en el QR detrás de `#`.
- Los mensajes van con AES-GCM. Incluyen la huella de la conexión de vídeo, así que no se puede suplantar al PC sin ver el QR.
- Quien administra la página ve las direcciones IP públicas y la hora de cada conexión.
- Quien controla la página podría cambiar su código. Por eso su dirección se puede cambiar en los ajustes, y con `page = ""` no se usa ninguna.
- Si la página no responde, el programa vuelve al modo local.

### 5. Girar a mano
Safari captura la pantalla del iPhone siempre en vertical y no marca el giro en la imagen. La página tampoco lo sabe cuando hay otra app delante. Por eso la ventana tiene un botón: es la persona quien ve cuál es la posición correcta. El giro es una transformación de CSS y no vuelve a codificar nada.

### 6. Cortes: detectar, recuperar y explicar
Al cerrar Safari no llega ninguna despedida. La ventana cuenta cada segundo los datos y las respuestas de comprobación. Tras 4 segundos sin ninguna, avisa; tras 25, termina. Contar las comprobaciones evita confundir una pantalla quieta con un corte.

Mientras tanto, la página del dispositivo sigue capturando y lo intenta de nuevo durante un minuto con una conexión y una oferta nuevas, por el mismo camino que la primera. Así no hay que volver a dar permiso. La ventana reconoce que es la continuación y no cambia de tamaño ni de giro.

`health.js` mide la pérdida de paquetes y el retraso de los últimos cinco segundos. Escribe en el registro los cambios y un resumen por minuto, y elige la causa que se muestra. La página envía cada cinco segundos lo que solo ella sabe: si iOS la pausó, si se quedó sin red y qué limita al codificador.

### 7. Qué lleva el ejecutable
`asoma.exe` incluye la interfaz y la página. Solo depende de WebView2, que ya está en Windows 11 y en casi todos los Windows 10. El instalador lo incluye completo (288 MB) para no necesitar Internet.

### 8. Cable USB, pendiente
La vía conocida es la de QuickTime. En Windows exige sustituir el controlador de Apple por otro genérico, con permisos de administrador. Por ahora solo se detecta el dispositivo.

## Límites

- Mensajes de la página pública: 64 KB y cuatro por dispositivo.
- Conexiones al servidor local: 16 a la vez.
- Registro: 1 MB, más una copia anterior.

## Crear el instalador

Descarga NSIS y WebView2 la primera vez:

```powershell
cd crates/mirror-desktop; npx @tauri-apps/cli@2.13.1 bundle --bundles nsis
```

Si Cargo falla con `os error 32` porque otro proceso usa `target`, compila en una ruta corta con `$env:CARGO_TARGET_DIR = "C:\build\asoma"`.
