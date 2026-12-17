# GitHub Pages: publicar la documentación desde /docs

Cómo publicar una página sencilla de documentación usando la carpeta `docs/` de este repo como sitio (GitHub Pages con Jekyll). **Este documento no activa nada**: explica los pasos para hacerlo cuando se decida.

> Una vez activado, el sitio quedaría en `https://morakoku.github.io/whatsapp-mcp/` (Pages de proyecto). Ahora mismo no está activado.

---

## 1. Qué necesitas

- El repo público `Morakoku/whatsapp-mcp` (Pages en repos públicos es gratis).
- Un `docs/index.md` que será la portada.
- Cuidado: **todo** lo que esté en `docs/` pasa a ser público en la web (ya lo es en GitHub, pero se sirve renderizado). No pongas tokens, datos de clientes ni configuración privada.

## 2. Crear la portada `docs/index.md`

```markdown
---
title: whatsapp-mcp
---

# whatsapp-mcp

Asistente MCP para controlar WhatsApp en Windows desde agentes. Beta 0.01 (`0.1.0-beta`).

## Guías

- [Publicación y empaquetado](PUBLICACION.md)
- [Campañas de reactivación](CAMPANAS.md)
- [GIF demostrativo](DEMO.md)
- [Ideas de contribución](IDEAS-CONTRIBUCION.md)
- [Release 0.1.0-beta](RELEASE-0.1.0-beta.md)
- [Tutorial en video](TUTORIAL-VIDEO.md)
- [WhatsApp Business: pago vs gratis](WHATSAPP-BUSINESS-PAGO-VS-GRATIS.md)

## Enlaces

- [Repositorio](https://github.com/Morakoku/whatsapp-mcp)
- [Issues](https://github.com/Morakoku/whatsapp-mcp/issues)
- [README](../README.md) (en GitHub)
```

Notas:
- El `README.md` de la raíz **no** está dentro de `docs/`: un enlace relativo `../README.md` no funciona en el sitio. Usa la URL completa de GitHub.
- Los archivos que empiezan por `_` (o `_config.yml`) los procesa Jekyll y no se publican como páginas.

## 3. (Opcional) Tema y configuración

Crea `docs/_config.yml`:

```yaml
title: whatsapp-mcp
description: MCP para controlar WhatsApp en Windows desde agentes.
theme: jekyll-theme-minimal
```

Sin tema, Pages renderiza el Markdown con el estilo por defecto. `jekyll-theme-minimal` (o `cayman`, `primer`) es suficiente para una página de documentación.

## 4. Activar GitHub Pages

Se hace desde la web de GitHub (requiere permisos de administrador del repo):

1. Entra en **Settings → Pages** del repo: https://github.com/Morakoku/whatsapp-mcp/settings/pages
2. En **Build and deployment → Source**, elige **Deploy from a branch**.
3. En **Branch**, selecciona `master` (o la rama por defecto) y carpeta **`/docs`**.
4. Pulsa **Save**.

GitHub crea el deployment en unos minutos; el progreso se ve en la pestaña **Actions** (workflow `pages build and deployment`) y en **Settings → Pages**.

## 5. Verificar

- Abre `https://morakoku.github.io/whatsapp-mcp/` cuando el deploy termine.
- Comprueba que las guías enlazadas cargan y que no aparece nada privado.
- Si un enlace da 404, revisa mayúsculas y que el archivo esté dentro de `docs/`.

## 6. Desactivar o volver atrás

En **Settings → Pages → Source**, elige **None** y guarda. El sitio deja de publicarse (los deployments antiguos se pueden borrar en Actions → Environments).

---

## Checklist antes de activarlo

- [ ] `docs/index.md` revisado y con enlaces válidos.
- [ ] Ningún archivo de `docs/` contiene secretos, rutas locales o datos personales.
- [ ] El `README` del repo enlaza la página (sección «Documentación» o similar).
- [ ] Decidido el tema (`_config.yml`).
- [ ] Avisado en un issue o Discussion para que nadie se sorprenda.
