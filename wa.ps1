<#
  wa.ps1 - Asistente propio para controlar WhatsApp (app de escritorio / WebView2) en Windows por UI Automation.
  Uso:
    wa.ps1 openapp
    wa.ps1 chats [-Limit 40] [-Offset 0]
    wa.ps1 search -To "texto"
    wa.ps1 status
    wa.ps1 open  -To "@contacto"
    wa.ps1 read  -To "@contacto" -Last 12
    wa.ps1 send  -To "@contacto" -Text "Hola" [-DryRun]
    wa.ps1 file  -To "@contacto" -Path "C:\ruta\doc.pdf" -Caption "Adjunto documento" [-DryRun]
  Controla la sesión YA vinculada de este PC, sin QR.
#>
param(
  [Parameter(Position = 0)]
  [ValidateSet('chats', 'open', 'openapp', 'read', 'dump', 'search', 'status', 'send', 'file')]
  [string]$Command = 'chats',
  [string]$To,
  [string]$Text,
  [string]$Path,
  [string]$Caption = '',
  [switch]$DryRun,
  [int]$Last = 12,
  [int]$Limit = 40,
  [int]$Offset = 0
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

if (-not ('WaMouse' -as [type])) {
  Add-Type @'
using System;
using System.Runtime.InteropServices;
public class WaMouse {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  public const uint LEFTDOWN = 0x02, LEFTUP = 0x04;
  public static void Click(int x, int y) {
    SetCursorPos(x, y);
    mouse_event(LEFTDOWN, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(60);
    mouse_event(LEFTUP, 0, 0, 0, IntPtr.Zero);
  }
  public static void Focus(IntPtr h) { ShowWindow(h, 9); SetForegroundWindow(h); }
}
'@
}

$AE = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$CT = [System.Windows.Automation.ControlType]

function Get-WaWindow {
  $wins = $AE::RootElement.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition)
  $candidates = @()
  foreach ($w in $wins) {
    $n = $w.Current.Name
    if (-not $n) { continue }
    if ($n -notmatch 'WhatsApp') { continue }
    $p = Get-Process -Id $w.Current.ProcessId -ErrorAction SilentlyContinue
    $proc = ''
    if ($p) { $proc = $p.ProcessName }
    $candidates += [pscustomobject]@{ Win = $w; Proc = $proc }
  }
  if ($candidates.Count -eq 0) { return $null }
  # Preferir el contenido real: WebView2 de la app de escritorio
  foreach ($c in $candidates) { if ($c.Proc -eq 'msedgewebview2') { return $c.Win } }
  foreach ($c in $candidates) { if ($c.Proc -eq 'WhatsApp.Root') { return $c.Win } }
  foreach ($c in $candidates) { if ($c.Proc -eq 'msedge') { return $c.Win } }
  return $candidates[0].Win
}

function Ensure-WaWindow {
  $w = Get-WaWindow
  if (-not $w) {
    $appId = '5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App'
    Start-Process -FilePath 'explorer.exe' -ArgumentList "shell:AppsFolder\$appId" | Out-Null
    for ($i = 0; $i -lt 40; $i++) {
      Start-Sleep -Milliseconds 750
      $w = Get-WaWindow
      if ($w) { break }
    }
    Start-Sleep -Milliseconds 2500
  }
  if (-not $w) { throw 'No se pudo abrir la app de WhatsApp.' }
  return $w
}

function Activate-Wa($w) {
  $h = [IntPtr]$w.Current.NativeWindowHandle
  if ($h -ne [IntPtr]::Zero) { [WaMouse]::Focus($h) | Out-Null }
  Start-Sleep -Milliseconds 700
}

function Find-By($parent, $name, $controlType) {
  $c1 = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $name)
  if ($controlType) {
    $c2 = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
    $cond = New-Object System.Windows.Automation.AndCondition($c1, $c2)
  } else { $cond = $c1 }
  return $parent.FindFirst($TS::Descendants, $cond)
}

function Find-All-By($parent, $controlType) {
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
  return $parent.FindAll($TS::Descendants, $cond)
}

function Find-Prefix($parent, $prefixes, $controlType) {
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
  $els = $parent.FindAll($TS::Descendants, $cond)
  foreach ($e in $els) {
    $n = $e.Current.Name
    if (-not $n) { continue }
    foreach ($p in $prefixes) { if ($n.StartsWith($p, [System.StringComparison]::OrdinalIgnoreCase)) { return $e } }
  }
  return $null
}

function Set-ElementText($el, $value) {
  $vp = $null
  if ($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
    try {
      $vp.SetValue($value)
      Start-Sleep -Milliseconds 150
      $back = ''
      try { $back = $el.GetCurrentPropertyValue([System.Windows.Automation.ValuePattern]::ValueProperty) } catch { }
      if ($back -and $back.Trim() -eq $value.Trim()) { return 'value' }
    } catch { }
  }
  # Respaldo: foco + teclas reales (limpia lo que haya y escribe)
  $el.SetFocus()
  Start-Sleep -Milliseconds 200
  [System.Windows.Forms.SendKeys]::SendWait('^a')
  [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
  $clean = $value -replace '[\r\n\t\b]', ' '
  $escaped = [regex]::Replace($clean, '[+^%~()\[\]{}]', { param($m) '{' + $m.Value + '}' })
  [System.Windows.Forms.SendKeys]::SendWait($escaped)
  return 'keys'
}

function Click-Element($el) {
  $ip = $null
  if ($el.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$ip)) { $ip.Invoke(); return 'invoke' }
  $sp = $null
  if ($el.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$sp)) { $sp.Select(); return 'select' }
  $ecp = $null
  if ($el.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$ecp)) { $ecp.Expand(); return 'expand' }
  $leg = $null
  try {
    if ($el.TryGetCurrentPattern([System.Windows.Automation.LegacyIAccessiblePattern]::Pattern, [ref]$leg)) { $leg.DoDefaultAction(); return 'legacy' }
  } catch { }
  $rect = $el.Current.BoundingRectangle
  if ($rect.Width -gt 0) {
    [WaMouse]::Click([int]($rect.X + $rect.Width / 2), [int]($rect.Y + $rect.Height / 2))
    return 'mouse'
  }
  throw "No se pudo activar el elemento '$($el.Current.Name)'"
}

function Get-SearchEdit($win) {
  foreach ($name in @('Search or start a new chat', 'Buscar un chat o iniciar uno nuevo')) {
    $e = Find-By $win $name $CT::Edit
    if ($e) { return $e }
  }
  # Fallback: el Edit de la esquina superior izquierda (el buscador pierde el Name cuando tiene texto)
  $edits = Find-All-By $win $CT::Edit
  foreach ($e in $edits) {
    $r = $e.Current.BoundingRectangle
    if ($r.X -lt 400 -and $r.Y -lt 300) { return $e }
  }
  return $null
}

function Wait-Until([scriptblock]$Condition, [int]$TimeoutMs = 15000, [int]$IntervalMs = 250) {
  $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
  while ((Get-Date) -lt $deadline) {
    try { $v = & $Condition; if ($v) { return $v } } catch { }
    Start-Sleep -Milliseconds $IntervalMs
  }
  return $null
}

function Get-ChatRows($win) {
  $rows = Find-All-By $win $CT::DataItem
  $seen = @{}
  $out = @()
  foreach ($row in $rows) {
    $n = $row.Current.Name
    if (-not $n) { continue }
    $n = $n -replace '^(Ver estado|View status)\s+', ''
    $n = $n -replace '^\d+\s+(mensajes? no leídos?|mensajes? sin leer|unread messages?)\s+', ''
    $n = $n -replace '\s+\d{1,2}:\d{2}\s*([ap]\.?\s?m\.?)?$', ''
    $n = ($n -replace '\s+', ' ').Trim()
    if (-not $n -or $n -match '^(Pinned chat|Se fijó el chat\.)$') { continue }
    if ($seen.ContainsKey($n)) { continue }
    $seen[$n] = 1
    $out += $n
  }
  return $out
}

function Get-MessageEdit($win) {
  return Find-Prefix $win @('Type a message', 'Escribir un mensaje') $CT::Edit
}

function Open-Chat($win, $contact) {
  if (-not $contact) { throw 'Falta -To (contacto o número).' }
  $search = Get-SearchEdit $win
  if (-not $search) { throw 'No se encontró el buscador de chats.' }
  $search.SetFocus()
  Start-Sleep -Milliseconds 300
  Set-ElementText $search $contact | Out-Null
  Start-Sleep -Milliseconds 2200
  [System.Windows.Forms.SendKeys]::SendWait('{DOWN}')
  Start-Sleep -Milliseconds 300
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
  Start-Sleep -Milliseconds 2200
  # Verificación: la caja de mensaje debe nombrar al contacto esperado
  $edit = Get-MessageEdit $win
  if ($edit) {
    $label = $edit.Current.Name
    $token = (($contact -replace '^@', '') -replace '\s', '')
    if ($label -and $token) {
      $labelNorm = ($label -replace '\s', '')
      $digitsTok = $token -replace '\D', ''
      $digitsLbl = $labelNorm -replace '\D', ''
      $ok = $labelNorm.IndexOf($token, [System.StringComparison]::OrdinalIgnoreCase) -ge 0
      if (-not $ok -and $digitsTok.Length -ge 6) { $ok = $digitsLbl.Contains($digitsTok) }
      if (-not $ok) { throw "El chat abierto no parece ser '$contact' (caja: '$label')." }
    }
  }
}

# ------------------- Comandos -------------------
$win = Ensure-WaWindow
Activate-Wa $win

switch ($Command) {
  'openapp' {
    Write-Output 'WhatsApp abierto.'
  }
  'chats' {
    $names = Get-ChatRows $win
    $names | Select-Object -Skip $Offset -First $Limit | ForEach-Object { Write-Output $_ }
  }
  'search' {
    if (-not $To) { throw 'Falta -To (texto a buscar).' }
    $search = Get-SearchEdit $win
    if (-not $search) { throw 'No se encontró el buscador de chats.' }
    $search.SetFocus()
    Start-Sleep -Milliseconds 300
    Set-ElementText $search $To | Out-Null
    Start-Sleep -Milliseconds 1800
    Get-ChatRows $win | ForEach-Object { Write-Output $_ }
    Set-ElementText $search '' | Out-Null
  }
  'status' {
    $p = Get-Process -Id $win.Current.ProcessId -ErrorAction SilentlyContinue
    [pscustomobject]@{
      ok     = $true
      window = $win.Current.Name
      process = $p.ProcessName
      pid    = $win.Current.ProcessId
      rect   = "$($win.Current.BoundingRectangle)"
    } | ConvertTo-Json -Compress
  }
  'open' {
    Open-Chat $win $To
    Write-Output "Chat abierto: $To"
  }
  'read' {
    Open-Chat $win $To
    Start-Sleep -Milliseconds 900
    $groups = Find-All-By $win $CT::Group
    $msgs = @()
    foreach ($g in $groups) {
      $n = $g.Current.Name
      $r = $g.Current.BoundingRectangle
      if (-not $n -or $r.Width -le 0) { continue }
      if ($r.X -lt 400) { continue }
      if ($n -notmatch '\d{1,2}:\d{2}') { continue }
      $n = ($n -replace '\s+', ' ').Trim()
      if ($n -eq 'Delivered') { continue }
      $msgs += [pscustomobject]@{ Name = $n; Y = [int]$r.Y }
    }
    if ($msgs.Count -eq 0) { Write-Output '(sin mensajes visibles legibles)'; break }
    $key = @{}
    $ordered = @()
    foreach ($m in ($msgs | Sort-Object Y)) {
      if ($key.ContainsKey($m.Name)) { continue }
      $key[$m.Name] = 1
      $ordered += $m
    }
    $ordered | Select-Object -Last $Last | ForEach-Object { Write-Output $_.Name }
  }
  'dump' {
    Open-Chat $win $To
    $all = $win.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $rows = @()
    foreach ($e in $all) {
      $cur = $e.Current
      $n = $cur.Name
      $r = $cur.BoundingRectangle
      if (-not $n -or $r.Width -le 0) { continue }
      if ($r.X -lt 300) { continue }
      if ($r.Y -lt 100) { continue }
      $rows += [pscustomobject]@{ Y = [int]$r.Y; X = [int]$r.X; T = $cur.ControlType.ProgrammaticName.Replace('ControlType.', ''); N = $n }
    }
    $rows | Sort-Object Y | Select-Object -Last 30 | ForEach-Object { "[$($_.T)] ($($_.X),$($_.Y)) $($_.N.Substring(0, [Math]::Min(80, $_.N.Length)))" }
  }
  'send' {
    if (-not $Text) { throw 'Falta -Text.' }
    Open-Chat $win $To
    $edit = Get-MessageEdit $win
    if (-not $edit) { Start-Sleep -Seconds 1; $edit = Get-MessageEdit $win }
    if (-not $edit) { throw 'No se encontró la caja de mensaje.' }
    $edit.SetFocus()
    Start-Sleep -Milliseconds 300
    $how = Set-ElementText $edit $Text
    Start-Sleep -Milliseconds 500
    $vpRead = ''
    try { $vpRead = $edit.GetCurrentPropertyValue([System.Windows.Automation.ValuePattern]::ValueProperty) } catch { $vpRead = '(no legible)' }
    Write-Output "texto en caja ($how): $vpRead"
    if ($DryRun) {
      [System.Windows.Forms.SendKeys]::SendWait('^a')
      [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
      Write-Output 'DryRun: no enviado.'
      break
    }
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 800
    Write-Output "Mensaje enviado a $To ($how)."
  }
  'file' {
    if (-not $Path) { throw 'Falta -Path.' }
    if (-not (Test-Path $Path)) { throw "No existe el archivo: $Path" }
    $Path = (Resolve-Path $Path).Path
    Open-Chat $win $To
    $attach = Find-By $win 'Attach' $CT::Button
    if (-not $attach) { $attach = Find-By $win 'Adjuntar' $CT::Button }
    if (-not $attach) { throw 'No se encontró el botón Attach.' }
    Click-Element $attach | Out-Null
    Start-Sleep -Milliseconds 800
    $doc = Find-By $win 'Document' $CT::MenuItem
    if (-not $doc) { $doc = Find-By $win 'Documento' $CT::MenuItem }
    if (-not $doc) { throw 'No se encontró la opción Document.' }
    Click-Element $doc | Out-Null
    Start-Sleep -Milliseconds 2000

    # Diálogo nativo de archivo
    $dlg = $null
    for ($i = 0; $i -lt 20 -and -not $dlg; $i++) {
      $children = $AE::RootElement.FindAll($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::Window)))
      foreach ($c in $children) {
        $cn = $c.Current.Name
        if ($cn -and ($cn -match 'Open|Abrir') -and ($c.Current.ClassName -match '#32770|Dialog')) { $dlg = $c; break }
      }
      if (-not $dlg) { Start-Sleep -Milliseconds 500 }
    }
    if (-not $dlg) { throw 'No apareció el diálogo de selección de archivo.' }

    $edits = Find-All-By $dlg $CT::Edit
    $filenameEdit = $null
    foreach ($e in $edits) { if ($e.Current.Name -match 'File name|Nombre de archivo') { $filenameEdit = $e; break } }
    if (-not $filenameEdit -and $edits.Count -gt 0) { $filenameEdit = $edits[$edits.Count - 1] }
    if (-not $filenameEdit) { throw 'No se encontró el campo de nombre de archivo.' }
    Set-ElementText $filenameEdit $Path | Out-Null
    Start-Sleep -Milliseconds 500
    $openBtn = Find-By $dlg 'Open' $CT::Button
    if (-not $openBtn) { $openBtn = Find-By $dlg 'Abrir' $CT::Button }
    if (-not $openBtn) { throw 'No se encontró el botón Open del diálogo.' }
    Click-Element $openBtn | Out-Null
    Start-Sleep -Milliseconds 2500

    if ($Caption) {
      $cap = Find-Prefix $win @('Add a caption', 'Añadir comentario', 'Agregar comentario') $CT::Edit
      if ($cap) { Set-ElementText $cap $Caption | Out-Null; Start-Sleep -Milliseconds 500 }
    }
    if ($DryRun) {
      [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
      Start-Sleep -Milliseconds 500
      Write-Output 'DryRun: adjunto descartado (no enviado).'
      break
    }
    $send = Find-By $win 'Send 1 selected' $CT::Button
    if (-not $send) { $send = Find-Prefix $win @('Send', 'Enviar') $CT::Button }
    if (-not $send) { throw 'No se encontró el botón de enviar del adjunto.' }
    Click-Element $send | Out-Null
    Start-Sleep -Milliseconds 800
    Write-Output "Archivo enviado a $To : $Path"
  }
}
