# Asoma

Muestra la pantalla de tu iPhone o iPad en un PC con Windows, sin instalar nada en el dispositivo. [Read this in English](README.en.md).

El PC muestra un código QR, el dispositivo lo abre en Safari y la imagen va directa del uno al otro por tu red. Es gratuito, de código abierto y no necesita cuentas.

<p align="center">
  <img src="docs/images/pc.png" width="66%" alt="El PC muestra un código QR">
  <img src="docs/images/phone-ready.png" width="26%" alt="El iPhone explica qué opción elegir">
</p>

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

<p align="center">
  <img src="docs/images/pc-live.png" width="66%" alt="La pantalla del iPad en el PC">
  <img src="docs/images/phone-sharing.png" width="22%" alt="El iPhone indica que está compartiendo">
</p>

### «La conexión no es privada»

No deberías ver este aviso: el QR abre `asoma.kante.cc`. Solo aparece cuando la página la sirve tu propio PC, porque no hay Internet o porque lo has elegido. Safari exige HTTPS para compartir la pantalla y ninguna entidad certifica direcciones locales como `192.168.0.10`, así que el PC crea su propio certificado. En tu red de casa, toca **Mostrar detalles** y luego **Visitar este sitio web**. No lo aceptes en una red pública.

## Limitaciones

- **Sin sonido.** Safari solo comparte la imagen.
- **Giro a mano.** Safari no avisa cuando giras el dispositivo y la imagen puede salir tumbada. Pulsa **Girar** o la tecla R.
- **Sin conexión por cable.** El programa detecta el dispositivo por USB, pero todavía no recibe su imagen.
- **Apps protegidas.** Algunas apps de vídeo pueden ocultar su contenido al compartir la pantalla.

## Si se corta la imagen

El dispositivo vuelve a conectar solo durante un minuto, sin que tengas que tocar nada. Si no lo consigue, el PC dice la causa más probable: Wi-Fi floja, PC sin red o dispositivo que dejó de responder.

El registro guarda los detalles: paquetes perdidos, retraso, cortes y si iOS puso Safari en pausa. Ábrelo desde **¿No funciona? > Abrir registro**. No sale de tu PC.

## Privacidad

- El vídeo no pasa por ningún servidor.
- La página `asoma.kante.cc` solo transmite los datos necesarios para conectar los dos equipos, cifrados con una clave que va en el QR. Quien la administra no puede leerlos, aunque sí ve las direcciones IP públicas que se conectan.
- Con `page = ""` en los ajustes, nada sale de tu red.
- No hay cuentas, anuncios ni estadísticas.

## Usar tu propia página

La página pública y el pequeño programa que la acompaña están en [`relay`](relay). Puedes publicar tu copia en Cloudflare Workers con Node.js 22 y una cuenta gratuita:

```powershell
cd relay
npx wrangler login
npx wrangler deploy
```

El último comando muestra la dirección. Escríbela en `%APPDATA%\Asoma\config.toml` y reinicia el programa:

```toml
[web]
page = "https://asoma.tu-cuenta.workers.dev"
```

Con `page = ""`, solo se usa la página del PC.

## Memoria

| Situación | Memoria privada |
|---|---|
| En la bandeja | 5 MB |
| Ventana abierta | 145-165 MB |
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
| Página `asoma.kante.cc` | Probada con un iPhone real |
| Giro de la pantalla y aviso de conexión perdida | Probados con Chrome; falta un dispositivo real |
| Instalador | Creado, sin probar |
| Windows 11 | Sin probar |
| Imagen por cable USB | Pendiente; solo se detecta el dispositivo |
| Grabar en MP4 | Pendiente |

## Participar

Se agradecen los errores bien explicados, las traducciones y los cambios. Lee [CONTRIBUTING.md](CONTRIBUTING.md). Para un fallo de seguridad, sigue [SECURITY.md](SECURITY.md).

## Licencia

[GPL-3.0](LICENSE). Puedes usar, estudiar, modificar y compartir el programa, también con fines comerciales. Si distribuyes una versión modificada, tiene que seguir siendo libre y con su código disponible.

La fuente [Albert Sans](https://github.com/usted/Albert-Sans) se incluye con su propia licencia, [SIL Open Font 1.1](crates/mirror-desktop/ui/albert-sans.LICENSE.txt).

## Origen

La idea nació al estudiar [AirPlay-Windows](https://github.com/moieric11/AirPlay-Windows), de moieric11, también GPL-3.0. Asoma no incluye su código: usa las funciones estándar de Safari en lugar del protocolo AirPlay.

iPhone, iPad, Safari y AirPlay son marcas de Apple Inc. Windows es una marca de Microsoft. Este proyecto no tiene relación con ninguna de las dos.
