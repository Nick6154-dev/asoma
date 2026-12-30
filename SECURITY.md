# Seguridad / Security

**Español.** No publiques un fallo de seguridad en una incidencia. Usa **Security > Report a vulnerability** en este repositorio de GitHub: solo lo verán quienes lo mantienen. Es un proyecto de voluntarios, sin plazo de respuesta garantizado. Solo se corrige la última versión.

**English.** Do not report a security problem in a public issue. Use **Security > Report a vulnerability** in this GitHub repository: only the maintainers will see it. This is a volunteer project with no guaranteed response time. Only the latest version is fixed.

## Qué protege Asoma / What Asoma protects

| Riesgo | Protección | Límite |
|---|---|---|
| Alguien de tu red envía su pantalla al PC | Código de seis caracteres, que cambia tras diez errores | Quien vea el QR puede usarlo |
| La página pública lee la negociación | Va cifrada con AES-GCM y una clave que solo está en el QR | Quien controle la página podría cambiar su código. Puedes publicar la tuya |
| Alguien intercepta el vídeo | WebRTC lo cifra siempre | |
| Alguien suplanta al PC en modo local | Ninguna en la primera conexión: el certificado es propio | Usa el modo local solo en redes de confianza |
| Robo de la clave del certificado | Se guarda cifrada con DPAPI, ligada a tu usuario de Windows | Un programa que se ejecute con tu usuario puede leerla |
