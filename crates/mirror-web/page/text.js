'use strict';

/** Every text of the page. Loaded before page.js. */
const TEXT = {
  es: {
    ready: ['Comparte tu pantalla', 'Se verá en el PC que muestra el código. La imagen viaja solo por tu red.', 'Compartir pantalla'],
    connecting: ['Conectando', 'Espera un momento.', 'Compartir pantalla'],
    sharing: ['Tu pantalla se ve en el PC', 'Ya puedes abrir otras apps. No cierres Safari: se cortaría la imagen.', 'Dejar de compartir'],
    stopped: ['Has dejado de compartir', 'Puedes volver a empezar cuando quieras.', 'Compartir pantalla'],
    lost: ['Se cortó la conexión', 'Comprueba que este dispositivo y el PC siguen en la misma red Wi-Fi.', 'Compartir pantalla'],
    denied: ['No hay permiso para compartir', 'Toca el botón y acepta cuando lo pida Safari.', 'Compartir pantalla'],
    code: ['El código no es válido', 'Escribe el que aparece ahora en el PC.', 'Compartir pantalla'],
    busy: ['El PC no responde', 'Abre la ventana de Asoma en el PC y escanea el código que muestra ahora.', 'Compartir pantalla'],
    failed: ['No se pudo conectar', 'Comprueba que los dos están en la misma red Wi-Fi y que el firewall de Windows permite Asoma.', 'Compartir pantalla'],
    scan: ['Escanea el código del PC', 'Abre Asoma en el PC y apunta al código con la cámara de este dispositivo.', ''],
    unsupported: ['Este navegador no puede compartir la pantalla', 'Hace falta Safari en iOS 27 o iPadOS 27, o posterior. Puedes actualizar en Ajustes, General, Actualización de software.', ''],
    label: 'Código que aparece en el PC',
    hint: 'Safari marca solo su ventana. Para ver también las demás apps, elige la última opción:',
    picker: 'Compartir pantalla',
    entire: 'Compartir toda la pantalla',
  },
  en: {
    ready: ['Share your screen', 'It will appear on the PC that shows the code. The picture only travels through your network.', 'Share screen'],
    connecting: ['Connecting', 'One moment.', 'Share screen'],
    sharing: ['Your screen is on the PC', 'You can open other apps now. Do not close Safari: the picture would stop.', 'Stop sharing'],
    stopped: ['You stopped sharing', 'You can start again at any time.', 'Share screen'],
    lost: ['The connection was lost', 'Check that this device and the PC are still on the same Wi-Fi network.', 'Share screen'],
    denied: ['Sharing is not allowed', 'Tap the button and accept when Safari asks.', 'Share screen'],
    code: ['That code is not valid', 'Type the one the PC shows now.', 'Share screen'],
    busy: ['The PC does not answer', 'Open the Asoma window on the PC and scan the code it shows now.', 'Share screen'],
    failed: ['Could not connect', 'Check that both are on the same Wi-Fi network and that Windows Firewall allows Asoma.', 'Share screen'],
    scan: ['Scan the code on the PC', 'Open Asoma on the PC and point the camera of this device at the code.', ''],
    unsupported: ['This browser cannot share the screen', 'You need Safari on iOS 27 or iPadOS 27, or later. You can update in Settings, General, Software Update.', ''],
    label: 'Code shown on the PC',
    hint: 'Safari only selects its own window. To show your other apps too, choose the last option:',
    picker: 'Screen Sharing',
    entire: 'Share Entire Screen',
  },
};
