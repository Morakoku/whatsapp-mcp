# Estado del trabajo

> Documento vivo: actualízalo al terminar cada paso. Última actualización: **2026-12-22**.
> Para seguir en otro equipo, dile a tu agente: «Lee ESTADO.md y continúa».

## Dónde está cada cosa

| Rama | Qué tiene |
|---|---|
| `master` | Versión estable: puntos 1 a 6 de la lista de mejoras |
| `prueba/simulador` | **Todo lo nuevo**: puntos 7 a 50 y los tres extras (versión 0.2.0). Pendiente de pasar a `master` |

## Seguir en Windows

Cierra antes tu agente, para que el `.exe` no esté en uso.

```powershell
git fetch origin
git switch prueba/simulador
git pull
cargo build --release --manifest-path rust/Cargo.toml
```

Después vuelve a abrir el agente. `wa-config.json` y `audit/` no se suben a git: siguen siendo los de cada equipo.

## Hecho

- [x] Motor Rust: reglas, campañas, clientes, mensajes programados, lectura por campos y diagnóstico
- [x] `wa.ps1`: ventana por proceso, saltos de línea y sin píxeles fijos
- [x] Motor Node: solo reglas de seguridad
- [x] npm preparado y workflow que publica el `.exe` en un zip
- [x] Documentación y [CHANGELOG](CHANGELOG.md)

## Falta

- [ ] **Simulador de WhatsApp en verde** (`tests/simulador/`). `wa.ps1` pasa sus comprobaciones. En el motor Rust ya se corrigieron el bloqueo inicial (BOM), la lista filtrada y la espera larga con nombres que no existen; falta confirmar el resto de la prueba. Mira el job `simulador` en [Actions](https://github.com/Morakoku/whatsapp-mcp/actions)
- [ ] Corregir lo que el simulador encuentre
- [ ] Probar con WhatsApp de verdad: **nada de lo nuevo se ha probado aún con la app real**
- [ ] Pasar `prueba/simulador` a `master`, confirmar el CI y borrar la rama
- [ ] Crear el tag `v0.2.0`, que publica el zip como beta ([RELEASE.md](docs/RELEASE.md)). Hasta entonces, el enlace de descarga del README no tiene archivo
- [ ] npm: requiere que el dueño de la cuenta cree el secreto `NPM_TOKEN`

## Cómo probar

```powershell
npm run check
npm test
cargo test --manifest-path rust/Cargo.toml
```

**Simulador:** cierra WhatsApp antes. Mueve el ratón y teclea, así que no toques el equipo mientras corre.

```powershell
cargo build --manifest-path rust/Cargo.toml
powershell -ExecutionPolicy Bypass -File tests\simulador\probar.ps1
```

**WhatsApp real, de menos a más riesgo:** `wa_diagnose` → buscar un cliente → leer su chat → `wa_send_text` con `dryRun` → un envío real a tu propio número.

## Cambios que se notan al actualizar

- Solo se envían archivos desde tus carpetas personales (`allowedRoots` para añadir otras).
- Borrar un mensaje exige indicar su texto (`match`).
- El agente ya no puede cambiar las reglas de envío.
- La espera entre mensajes al mismo contacto viene en 0 horas. Si tu `wa-config.json` tiene `"cooldownHoursPerContact": 6`, cámbialo a 0 para conversar con normalidad.

## Acuerdos

- Lo nuevo va en el motor Rust; Node solo recibe correcciones de seguridad.
- Se sube directo a `master`, sin PR, cuando el CI está en verde.
- Un envío `[pudo enviarse]` nunca se reintenta por otra vía.
