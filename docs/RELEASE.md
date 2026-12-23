# Release

Cómo cortar una versión de whatsapp-mcp y cómo verificar lo publicado.

## 1. Preparar la versión

1. Parte de `master` con el CI en verde (`git pull`).
2. Sube la misma versión en `package.json` y `rust/Cargo.toml` (y compila, para que se actualice `rust/Cargo.lock`).
3. Pasa «[Sin publicar]» a la versión en `CHANGELOG.md`.
4. Comprueba que compila y pasa las pruebas:

```powershell
npm run check; npm test
cargo test --locked --manifest-path rust/Cargo.toml
```

## 2. Commit y tag

```powershell
git add -A
git commit -m "Version X.Y.Z"
git push origin master

git tag vX.Y.Z
git push origin vX.Y.Z
```

El tag debe ser `vX.Y.Z` y coincidir con `version` de `package.json` y `rust/Cargo.toml`: el workflow
`Release` aborta si no coinciden.

## 3. Qué hace el workflow

Al empujar el tag, `.github/workflows/release.yml` (en `windows-latest`):

1. Compila el motor Rust.
2. Crea `whatsapp-mcp-windows.zip` (el `.exe`, `wa.ps1` y el ejemplo de configuración), comprueba que arranca y genera `SHA256SUMS.txt`.
3. Crea la GitHub Release con esos archivos y el `.exe` suelto. Las versiones 0.x salen marcadas como beta.
4. Publica en npm **solo si existe el secreto `NPM_TOKEN`**. Para activarlo: entra en npmjs.com con la cuenta dueña de `@morakoku`, crea un token de publicación limitado a ese paquete y guárdalo tú en GitHub → Settings → Secrets and variables → Actions con ese nombre.

Si se re-ejecuta el workflow, sube de nuevo los assets con `--clobber` en vez de fallar.

## 4. Verificar la descarga

Desde la página de Releases del repo (`https://github.com/Morakoku/whatsapp-mcp/releases`):

```powershell
# Windows
gh release download vX.Y.Z --repo Morakoku/whatsapp-mcp
Get-FileHash .\whatsapp-mcp.exe -Algorithm SHA256
```

En Linux/macOS, con el `SHA256SUMS.txt` descargado junto al binario:

```bash
sha256sum -c SHA256SUMS.txt        # Linux
shasum -a 256 -c SHA256SUMS.txt    # macOS
```

El hash calculado debe coincidir con el de `SHA256SUMS.txt` (y con el que muestra
la Release). No importan mayúsculas/minúsculas: `Get-FileHash` muestra el hash en
mayúsculas y `SHA256SUMS.txt` lo guarda en minúsculas.

## 5. Si algo falla

- Mira el job `release` en la pestaña Actions y corrígelo; puedes re-ejecutarlo desde ahí.
- Para rehacer el tag: `git tag -d vX.Y.Z`, `git push origin :refs/tags/vX.Y.Z` y repetir el paso 2.
- Para rehacer la Release: `gh release delete vX.Y.Z --repo Morakoku/whatsapp-mcp` y volver a empujar el tag.
