# Agentes y modelos asignados (solo NVIDIA)

Asignación de modelo por agente según su función, usando **únicamente** los modelos del proveedor NVIDIA (`nim`, build.nvidia.com). Todos de costo 0. Se pasa como `model` al lanzar cada subagente.

| Agente | Función | Modelo asignado | Por qué |
|---|---|---|---|
| `explore` | explorar el código rápido | `nim/nvidia/nemotron-3.5-lightning-30b-a3b#high` | el más rápido para barridos de archivos |
| `general` | trabajo general (código, archivos, tareas) | `nim/z-ai/glm-5.3#high` | fuerte en código y seguimiento de instrucciones |
| `security-auditor` | auditoría de seguridad | `nim/nvidia/nemotron-3-ultra-550b-a55b#high` | el de mayor razonamiento para análisis cuidadoso |
| `devops_infrastructure_agent` | infra, serverless, QA, seguridad de datos | `nim/z-ai/glm-5.3#high` | código + infraestructura |
| `marketing_director_agent` | marketing, copy, mercado | `nim/google/gemma-4-31b-it#high` | buena redacción creativa |
| `sales_intelligence_agent` | prospección, propuestas, contratos | `nim/moonshotai/kimi-k3#high` | análisis + redacción de contexto largo |
| `hermes_agent` | orquestación de flujos | `nim/moonshotai/kimi-k3#high` | contexto largo para coordinar |
| `atlas_aos_archivist_agent` | documentación y SOPs | `nim/moonshotai/kimi-k3#high` | redacción extensa |
| `hephaestus_templates_agent` | plantillas JSON por industria | `nim/z-ai/glm-5.3#high` | precisión estructurada |
| *observer* (rol dentro de `general`) | ver imágenes/capturas | `%LOCALAPPDATA%\wa-observer\see.js` (API NVIDIA directa, `nvidia/nemotron-3.5-super-vl-120b-a12b`) | no hay modelo de visión en el proveedor `nim`; se usa la API de NVIDIA con la clave |
| *default* (cualquier otro caso) | — | `nim/nvidia/nemotron-3-super-120b-a12b#high` | equilibrio calidad/velocidad |

Notas:
- El `observer` no es un tipo propio de subagente: cuando se necesite ver una imagen se usa el helper de visión (`node see.js <imagen>`), que consulta la API de NVIDIA con la clave guardada fuera del repo.
- Los nombres con `#variante` indican el nivel de razonamiento (low/medium/high) cuando el modelo lo soporta.
- No se usan modelos del proveedor `opencode` en esta asignación.
