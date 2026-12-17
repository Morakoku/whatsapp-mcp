# Agentes y modelos asignados

Asignación de modelo por agente según su función (todos son de costo 0). Se pasa como `model` al lanzar cada subagente.

| Agente | Función | Modelo asignado | Por qué |
|---|---|---|---|
| `explore` | explorar el código rápido | `opencode/deepseek-v4.1-flash-free#high` | rápido y de contexto amplio |
| `general` | trabajo general (código, archivos, tareas) | `nim/z-ai/glm-5.3#high` | fuerte en código y seguimiento de instrucciones |
| `security-auditor` | auditoría de seguridad | `nim/nvidia/nemotron-3-ultra-550b-a55b#high` | el de mayor razonamiento para análisis cuidadoso |
| `devops_infrastructure_agent` | infra, serverless, QA, seguridad de datos | `nim/z-ai/glm-5.3#high` | código + infraestructura |
| `marketing_director_agent` | marketing, copy, mercado | `opencode/subq-savant-1.4-free#high` | buena redacción en español |
| `sales_intelligence_agent` | prospección, propuestas, contratos | `nim/moonshotai/kimi-k3#high` | análisis + redacción de contexto largo |
| `hermes_agent` | orquestación de flujos | `nim/moonshotai/kimi-k3#high` | contexto largo para coordinar |
| `atlas_aos_archivist_agent` | documentación y SOPs | `opencode/subq-savant-1.4-free#high` | redacción extensa |
| `hephaestus_templates_agent` | plantillas JSON por industria | `nim/z-ai/glm-5.3#high` | precisión estructurada |
| *observer* (rol dentro de `general`) | ver imágenes/capturas | `opencode/nemotron-3.5-super-vl-free#high` | es el único modelo de visión del catálogo |
| *default* (cualquier otro caso) | — | `opencode/subq-savant-1.4-free` | modelo actual de la sesión |

Notas:
- El `observer` no es un tipo propio de subagente: se lanza como `general` con el modelo de visión y la instrucción de describir la imagen.
- Respaldo para ver imágenes por API directa: `%LOCALAPPDATA%\wa-observer\see.js` (clave NVIDIA fuera del repo).
- Los nombres con `#variante` indican el nivel de razonamiento (low/medium/high/max) cuando el modelo lo soporta.
