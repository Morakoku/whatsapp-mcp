# Política de seguridad

## Reportar una vulnerabilidad

Este proyecto controla una aplicación de mensajería en un equipo real, así que los fallos de seguridad importan.

- **No abras un issue público** para vulnerabilidades.
- Usa **GitHub Security Advisories** del repo (pestaña *Security → Report a vulnerability*) para reportarla en privado.
- Incluye: versión, sistema operativo, pasos para reproducir y el impacto que ves.
- Responderemos lo antes posible y coordinaremos la divulgación contigo.

## Alcance

- Inyección de comandos en `wa.ps1`/`mcp-server.js`.
- Rutas de archivo fuera de lo permitido.
- Envíos que se hagan sin las reglas configuradas (lista blanca, cooldown, confirmación).
- Exposición de datos privados en logs o en la bitácora.

## Recomendaciones de uso

- Usa `dryRun` antes de enviar y activa `allowlist` si lo usas desatendido.
- La carpeta `audit/` contiene datos de mensajes: no la subas a ningún repositorio (ya está en `.gitignore`).
- La automatización de WhatsApp fuera de la API oficial puede incumplir sus términos: úsala con mensajes legítimos, consentidos y con moderación.
