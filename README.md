# Asoma

Muestra la pantalla de tu iPhone o iPad en un PC con Windows, sin instalar nada en el dispositivo. [Read this in English](README.en.md).

El PC muestra un código QR, el dispositivo lo abre en Safari y la imagen va directa del uno al otro por tu red. Es gratuito, de código abierto y no necesita cuentas.

## Requisitos

| | Necesitas |
|---|---|
| iPhone | iOS 27 o posterior, con Safari |
| iPad | iPadOS 27 o posterior, con Safari |
| PC | Windows 10 u 11 de 64 bits |
| Red | Los dos en la misma red Wi-Fi o local |

Las versiones anteriores de Safari no permiten compartir la pantalla. Puedes actualizar en **Ajustes > General > Actualización de software**.

## Cómo se usa

1. Abre Asoma en el PC. Si Windows pregunta por el firewall, permite el acceso.
2. Apunta al código con la cámara del iPhone o iPad y abre el enlace.
3. Toca **Compartir pantalla**.
4. Elige **Compartir toda la pantalla** (*Share Entire Screen*). Safari marca solo su propia ventana y, si la dejas así, no se verán las demás apps.

Ya puedes abrir otras apps. No cierres Safari: se cortaría la imagen.

### «La conexión no es privada»

Este aviso aparece cuando la página la sirve tu propio PC. Safari exige HTTPS para compartir la pantalla y ninguna entidad certifica direcciones locales como `192.168.0.10`, así que el PC crea su propio certificado. En tu red de casa, toca **Mostrar detalles** y luego **Visitar este sitio web**. No lo aceptes en una red pública.

El aviso no aparece si se usa la página pública (más abajo).

## Limitaciones

- **Sin sonido.** Safari solo comparte la imagen.
- **Sin conexión por cable.** El programa detecta el dispositivo por USB, pero todavía no recibe su imagen.
- **Apps protegidas.** Algunas apps de vídeo pueden ocultar su contenido al compartir la pantalla.

## Privacidad

- El vídeo no pasa por ningún servidor.
- La página pública solo transmite los datos necesarios para conectar los dos equipos, cifrados con una clave que va en el QR. Quien la administra no puede leerlos, aunque sí ve las direcciones IP públicas que se conectan.
- No hay cuentas, anuncios ni estadísticas.

## Página pública, sin aviso

La carpeta [`relay`](relay) contiene la página y un pequeño programa para Cloudflare Workers. Para publicar la tuya necesitas Node.js 22 y una cuenta gratuita de Cloudflare:

```powershell
cd relay
npx wrangler login
npx wrangler deploy
```

El último comando muestra la dirección. Escríbela en `%APPDATA%\Asoma\config.toml` y reinicia el programa:

```toml
[web]
page = "https://share-screen.tu-cuenta.workers.dev"
```

Si la página no está disponible, el programa usa la del propio PC.

## Memoria

| Situación | Memoria privada |
|---|---|
| En la bandeja | 5 MB |
| Ventana abierta | 140-150 MB |
| Mostrando la pantalla | 215-260 MB |

Casi todo corresponde a WebView2, el componente de Windows que dibuja la ventana. Se libera al cerrarla.

## Compilar

Necesitas Rust estable y las herramientas de C++ de Visual Studio.

```powershell
cargo build --release --locked -p mirror-desktop
```

El programa queda en `target/release/asoma.exe`. El diseño está en [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Estado

| Función | Estado |
|---|---|
| Compartir desde un iPhone y un iPad por Wi-Fi | Probado con dispositivos reales |
| Página pública de Cloudflare | Probada con Chrome; falta Safari |
| Giro de la pantalla y aviso de conexión perdida | Probados con Chrome; falta un dispositivo real |
| Instalador | Creado, sin probar |
| Windows 11 | Sin probar |
| Imagen por cable USB | Pendiente; solo se detecta el dispositivo |
| Grabar en MP4 | Pendiente |

## Participar

Se agradecen los errores bien explicados, las traducciones y los cambios. Lee [CONTRIBUTING.md](CONTRIBUTING.md). Para un fallo de seguridad, sigue [SECURITY.md](SECURITY.md).

## Licencia

[GPL-3.0](LICENSE). Puedes usar, estudiar, modificar y compartir el programa, también con fines comerciales. Si distribuyes una versión modificada, tiene que seguir siendo libre y con su código disponible.

## Origen

La idea nació al estudiar [AirPlay-Windows](https://github.com/moieric11/AirPlay-Windows), de moieric11, también GPL-3.0. Asoma no incluye su código: usa las funciones estándar de Safari en lugar del protocolo AirPlay.

iPhone, iPad, Safari y AirPlay son marcas de Apple Inc. Windows es una marca de Microsoft. Este proyecto no tiene relación con ninguna de las dos.
