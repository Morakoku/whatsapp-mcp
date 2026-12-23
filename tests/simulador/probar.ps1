# Prueba wa.ps1 y el motor Rust de verdad contra una ventana que imita a WhatsApp.
# Mueve el ratón y teclea: no lo ejecutes con tu WhatsApp abierto.
param([string]$Exe = (Join-Path $PSScriptRoot '..\..\rust\target\debug\whatsapp-mcp.exe'))
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Exe = (Resolve-Path $Exe).Path
if (Get-Process -Name 'WhatsApp', 'WhatsApp.Root' -ErrorAction SilentlyContinue) { throw 'Cierra WhatsApp antes de probar.' }
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$dir = Join-Path ([IO.Path]::GetTempPath()) "wa-sim-$PID"
New-Item -ItemType Directory $dir | Out-Null
$log = Join-Path $dir 'enviado.txt'
$env:WA_SIM_LOG = $log
$app = Join-Path $dir 'WhatsApp.exe'
$code = Get-Content (Join-Path $PSScriptRoot 'WhatsAppSim.cs') -Raw -Encoding UTF8
Add-Type -TypeDefinition $code -OutputAssembly $app -OutputType WindowsApplication -ReferencedAssemblies PresentationFramework, PresentationCore, WindowsBase, System.Xaml, UIAutomationProvider, UIAutomationTypes, System.Core
# Señuelo: otro programa con un título parecido. No debe tocarse.
Copy-Item $app (Join-Path $dir 'Otro.exe')

$script:failed = 0
function Check([string]$What, [bool]$Ok, $Detail) {
  if ($Ok) { Write-Host "ok    $What" } else { $script:failed++; Write-Host "FALLA $What`n      $Detail" }
}
function Get-Sent { if (Test-Path $log) { return @(Get-Content $log -Encoding UTF8) } else { return @() } }

function Invoke-Wa {
  $old = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
  try { return ((& powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'wa.ps1') @args 2>&1 | ForEach-Object { "$_" }) -join "`n") }
  finally { $ErrorActionPreference = $old }
}

$procs = @()
$server = $null
try {
  $env:WA_SIM_TITLE = 'Notas de WhatsApp Business'
  $procs += Start-Process (Join-Path $dir 'Otro.exe') -PassThru
  $env:WA_SIM_TITLE = 'WhatsApp'
  $procs += Start-Process $app -PassThru
  Start-Sleep -Seconds 4

  Write-Host '--- wa.ps1'
  $o = Invoke-Wa status
  Check 'elige la ventana de WhatsApp y no la parecida' ($o -match '"process":"WhatsApp"') $o
  $o = Invoke-Wa chats -Raw
  Check 'lista con contador de no leídos' ($o -match '2 unread messages Ana Ruiz') $o
  $o = Invoke-Wa search -To 'ruiz'
  Check 'busca' ($o -match 'Ana Ruiz' -and $o -notmatch 'Mariana') $o
  $o = Invoke-Wa read -To 'Ana Ruiz'
  Check 'lee con estado de entrega' ($o -match 'te paso el precio ahora 10:05 AM\s+\[recibo: Read\]') $o
  $o = Invoke-Wa chats
  Check 'lista completa aunque quede texto en el buscador' ($o -match 'Mariana' -and $o -match 'Tienda') $o
  $o = Invoke-Wa send -To 'Ana Ruiz' -Text 'solo ensayo' -DryRun
  Check 'el ensayo no envía' ((Get-Sent).Count -eq 0) (Get-Sent)
  $o = Invoke-Wa send -To 'Mari' -Text 'no debe salir'
  Check 'un nombre a medias no envía' ((Get-Sent).Count -eq 0) $o
  $o = Invoke-Wa send -To 'Ana Ruiz' -Text "desde ps (1+1)`n`nsegunda línea"
  Check 'envía un solo mensaje con sus saltos de línea' ((Get-Sent) -join '~' -ceq 'ENVIADO|Ana Ruiz|desde ps (1+1)\n\nsegunda línea') "$(Get-Sent)`n$o"

  Write-Host '--- motor Rust'
  Remove-Item $log
  $psi = New-Object Diagnostics.ProcessStartInfo $Exe
  $psi.WorkingDirectory = $root
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
  $psi.StandardOutputEncoding = New-Object Text.UTF8Encoding $false
  $server = [Diagnostics.Process]::Start($psi)
  $script:id = 0
  function Invoke-Tool([string]$Name, $Arguments) {
    $script:id++
    $json = @{ jsonrpc = '2.0'; id = $script:id; method = 'tools/call'; params = @{ name = $Name; arguments = $Arguments } } | ConvertTo-Json -Depth 8 -Compress
    $bytes = [Text.Encoding]::UTF8.GetBytes($json + "`n")
    $server.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
    $server.StandardInput.BaseStream.Flush()
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
      $next = $server.StandardOutput.ReadLineAsync()
      if (-not $next.Wait(90000)) { throw "$Name no respondió en 90 s" }
      $line = $next.Result
      if ($null -eq $line) { throw "$Name`: el servidor se cerró" }
      $r = $line | ConvertFrom-Json
      if ($r.error) { throw "$Name`: $line" }
    } until ($r.id -eq $script:id)
    Write-Host ("      {0}: {1:n1} s" -f $Name, $clock.Elapsed.TotalSeconds)
    return [pscustomobject]@{ Error = [bool]$r.result.isError; Text = $r.result.content[0].text; Data = $r.result.structuredContent }
  }
  $r = Invoke-Tool 'wa_unread_summary' @{}
  Check 'resumen de no leídos' ($r.Text -match 'Tienda') $r.Text
  $r = Invoke-Tool 'wa_search_chats' @{ to = 'Анна' }
  Check 'busca en otro alfabeto' ($r.Text -match 'Анна Иванова') $r.Text
  $r = Invoke-Tool 'wa_read_chat' @{ to = 'Ana Ruiz' }
  $m = @($r.Data.mensajes)
  Check 'lee por campos' ($m.Count -ge 3 -and $m[0].autor -eq 'contacto' -and $m[1].autor -eq 'yo' -and $m[1].estado -eq 'leído' -and $m[0].texto -eq 'hola, ¿precio del ramo?') ($r.Data | ConvertTo-Json -Depth 6)
  Check 'marca los mensajes como ajenos' ([bool]$r.Data.untrusted) $r.Text
  $r = Invoke-Tool 'wa_send_text' @{ to = 'Ana'; text = 'hola Ana'; dryRun = $true }
  Check 'ensaya con el nombre exacto' (-not $r.Error -and (Get-Sent).Count -eq 0) $r.Text
  Check 'por la vía nativa' ($r.Text -match 'DryRun: no enviado \(texto borrado de la caja de') $r.Text
  $r = Invoke-Tool 'wa_send_text' @{ to = 'Mari'; text = 'no'; confirm = $true }
  Check 'un nombre a medias no envía' ($r.Error -and (Get-Sent).Count -eq 0) $r.Text
  $r = Invoke-Tool 'wa_send_text' @{ to = 'Ana'; text = "uno`n`ndos 🌸"; confirm = $true }
  Check 'envía un solo mensaje con saltos y emoji' ((Get-Sent) -join '~' -ceq 'ENVIADO|Ana|uno\n\ndos 🌸') "$(Get-Sent)`n$($r.Text)"
  Check 'comprueba que quedó en el chat' ($r.Text -match 'verificado en el chat') $r.Text
  $r = Invoke-Tool 'wa_message_status' @{ to = 'Ana' }
  Check 'estado de entrega' ($r.Text -match 'entregado') $r.Text
  $r = Invoke-Tool 'wa_reply' @{ to = 'Ana Ruiz'; text = 'cuesta 20'; match = 'ramo'; confirm = $true }
  Check 'cita el mensaje pedido, no el último' ((Get-Sent)[-1] -ceq 'RESPUESTA a hola, ¿precio del ramo?|Ana Ruiz|cuesta 20') "$(Get-Sent)`n$($r.Text)"
  $r = Invoke-Tool 'wa_delete_message' @{ to = 'Ana Ruiz'; match = 'paso el precio'; dryRun = $true }
  Check 'el ensayo de borrado dice qué y de quién' ($r.Text -match 'tu mensaje.*te paso el precio ahora' -and (Get-Sent)[-1] -notmatch 'BORRADO') $r.Text
  $r = Invoke-Tool 'wa_delete_message' @{ to = 'Ana Ruiz'; match = 'paso el precio'; confirmDelete = $true }
  Check 'borra solo ese mensaje' ((Get-Sent)[-1] -ceq 'BORRADO|Ana Ruiz|te paso el precio ahora') "$(Get-Sent)`n$($r.Text)"
  $r = Invoke-Tool 'wa_ui_snapshot' @{ save = $true }
  Check 'instantánea de la pantalla' ($r.Text -match '"buscador": true' -and $r.Text -match '"cajaDeMensaje": true') $r.Text
  $before = (Get-Sent).Count
  $r = Invoke-Tool 'wa_diagnose' @{ to = 'Ana' }
  Check 'diagnóstico completo sin enviar' ($r.Text -match 'ensayar un env' -and $r.Text -notmatch '"ok": false' -and (Get-Sent).Count -eq $before) $r.Text
} finally {
  if ($server) { try { $server.StandardInput.Close(); if (-not $server.WaitForExit(5000)) { $server.Kill() } } catch { } }
  foreach ($p in $procs) { try { $p.Kill() } catch { } }
}
if ($failed) { Write-Host "$failed comprobaciones fallan"; exit 1 }
Write-Host 'Simulador: todo OK'
