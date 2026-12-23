<#
  wa.ps1 - Asistente propio para controlar WhatsApp (app de escritorio / WebView2) en Windows por UI Automation.
  Uso:
    wa.ps1 openapp  [-WindowName "Otra cuenta"]
    wa.ps1 chats    [-Limit 40] [-Offset 0] [-Archived] [-Raw]
    wa.ps1 search   -To "texto"
    wa.ps1 status
    wa.ps1 open     -To "@contacto"
    wa.ps1 read     -To "@contacto" [-Last 12] [-Scroll 3]
    wa.ps1 history  -To "@contacto" [-Scroll 5] [-Limit 40]
    wa.ps1 send     -To "@contacto" -Text "Hola" [-Slow] [-DryRun]
    wa.ps1 file     -To "@contacto" -Path "C:\ruta\doc.pdf" [-Caption "Adjunto documento"] [-DryRun]
    wa.ps1 searchchat -To "@contacto" -Text "factura"
    wa.ps1 markread -To "@contacto"
    wa.ps1 groupinfo -To "@grupo"
    wa.ps1 contactinfo [-To "@contacto"]
    wa.ps1 reply    -To "@contacto" -Text "respuesta" [-Slow] [-DryRun]
    wa.ps1 delete   -To "@contacto" -Text "texto del último mensaje" -ConfirmDelete
    wa.ps1 downloadmedia -To "@contacto"
    wa.ps1 archive  [-To "@contacto"] [-Unarchive]
    wa.ps1 pin      [-To "@contacto"]
    wa.ps1 unpin    [-To "@contacto"]
    wa.ps1 mute     [-To "@contacto"]
    wa.ps1 labels   [-To "@contacto"]
    wa.ps1 readreceipts [-To "@contacto"]
    wa.ps1 blockcontact [-To "@contacto"] -ConfirmBlock
    wa.ps1 selectchat -To "@contacto"
    wa.ps1 typing   [-To "@contacto"] -Text "texto"
  Notas:
    - DryRun del composer (send/reply): escribe el texto en la caja, verifica que quedó y lo borra sin enviar.
    - file -DryRun: prepara el adjunto (y el caption) y lo descarta con Esc sin enviar.
    - -WindowName elige otra ventana de WhatsApp (multicuenta) por coincidencia en el título.
    - -Archived (chats): abre la bandeja de archivados, la lee y vuelve.
    - -Scroll N (read): sube N páginas la conversación antes de leer (historial).
    - history: sube -Scroll N páginas (3 por defecto) con ScrollPattern y lista hasta -Limit mensajes visibles.
    - contactinfo/archive/pin/unpin/mute/labels/readreceipts/blockcontact/typing: si se indica -To abren ese chat; si no, actúan sobre el chat abierto.
    - archive -Unarchive: desarchiva en vez de archivar. blockcontact exige -ConfirmBlock (acción difícil de deshacer).
    - readreceipts: además de lo de read, interpreta el recibo del último mensaje (✓ enviado, ✓✓ entregado, ✓✓ azul leído).
    - selectchat: selecciona la fila del chat en la lista por UIA, sin abrirlo (para operaciones por lotes).
    - -Slow (send/reply) y typing: escriben carácter a carácter por SendKeys para que WhatsApp muestre "escribiendo..."; typing no envía (deja el texto en la caja).
    - Rate limit local: mínimo 1,5 s entre acciones UI (timestamp en archivo temporal).
    - Auto-recuperación: si algo falla a mitad de una acción, se re-localiza la ventana y se reintenta una vez.
  Controla la sesión YA vinculada de este PC, sin QR.
#>
param(
  [Parameter(Position = 0)]
  [ValidateSet('chats', 'open', 'openapp', 'read', 'dump', 'search', 'status', 'send', 'file', 'searchchat', 'markread', 'groupinfo', 'reply', 'forward', 'delete', 'downloadmedia', 'contactinfo', 'archive', 'pin', 'unpin', 'mute', 'labels', 'readreceipts', 'blockcontact', 'history', 'selectchat', 'typing')]
  [string]$Command = 'chats',
  [string]$To,
  [string]$Text,
  [string]$Path,
  [string]$Caption = '',
  [string]$Target,
  [string]$WindowName,
  [switch]$DryRun,
  [switch]$Archived,
  [switch]$Raw,
  [switch]$ConfirmDelete,
  [switch]$ConfirmBlock,
  [switch]$Unarchive,
  [switch]$Slow,
  [int]$Last = 12,
  [int]$Limit = 40,
  [int]$Offset = 0,
  [int]$Scroll = 0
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
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  public const uint LEFTDOWN = 0x02, LEFTUP = 0x04, RIGHTDOWN = 0x08, RIGHTUP = 0x10;
  public static void Click(int x, int y) {
    SetCursorPos(x, y);
    mouse_event(LEFTDOWN, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(60);
    mouse_event(LEFTUP, 0, 0, 0, IntPtr.Zero);
  }
  public static void RightClick(int x, int y) {
    SetCursorPos(x, y);
    mouse_event(RIGHTDOWN, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(60);
    mouse_event(RIGHTUP, 0, 0, 0, IntPtr.Zero);
  }
  public static void Focus(IntPtr h) { ShowWindow(h, 9); SetForegroundWindow(h); }
  public static void Maximize(IntPtr h) { ShowWindow(h, 3); }
}
'@
}

$AE = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$CT = [System.Windows.Automation.ControlType]

# Nombres genéricos del header del chat que no identifican al contacto.
$script:GenericHeaderNames = @(
  'Search', 'Buscar', 'Menu', 'Menú', 'Video call', 'Llamada de vídeo', 'Voice call', 'Llamada de voz',
  'Back', 'Atrás', 'Attach', 'Adjuntar', 'Emoji', 'Sticker', 'Stickers', 'Send', 'Enviar',
  'Microphone', 'Micrófono', 'New chat', 'Nuevo chat', 'Profile photo', 'Foto de perfil',
  'Communities', 'Comunidades', 'Status', 'Estados', 'Channels', 'Canales', 'Settings', 'Ajustes',
  'Archived', 'Archivados', 'Close', 'Cerrar', 'Dismiss', 'Descartar', 'More options', 'Más opciones',
  'Add participant', 'Añadir participante', 'Group info', 'Información del grupo', 'Forward', 'Reenviar',
  'Reply', 'Responder', 'Delete', 'Eliminar', 'Download', 'Descargar', 'Chat', 'Conversation', 'Conversación', 'WhatsApp'
)

# Estados de recibo que WhatsApp expone como grupo aparte.
$script:StatusRx = '^(Delivered|Read|Sent|Seen|Entregado|Leído|Enviado)$'

$script:WaWin = $null

# ------------------- Infraestructura -------------------

# Rate limit local: mínimo 1,5 s entre acciones UI, compartido entre procesos vía archivo temporal.
function Invoke-RateLimit {
  $minMs = 1500
  $tmp = $env:TEMP
  if (-not $tmp) { $tmp = [System.IO.Path]::GetTempPath() }
  $file = Join-Path $tmp 'wa-ui-ratelimit.txt'
  try {
    if (Test-Path $file) {
      $raw = ((Get-Content $file -Raw) + '').Trim()
      $ticks = 0
      try { $ticks = [long]$raw } catch { $ticks = 0 }
      if ($ticks -gt 0) {
        $last = [DateTime]::new($ticks, [DateTimeKind]::Utc)
        $elapsed = ([DateTime]::UtcNow - $last).TotalMilliseconds
        if ($elapsed -ge 0 -and $elapsed -lt $minMs) { Start-Sleep -Milliseconds ([int]($minMs - $elapsed)) }
      }
    }
  } catch { }
  try { [DateTime]::UtcNow.Ticks.ToString() | Set-Content -Path $file -Encoding Ascii } catch { }
}

function Send-Keys([string]$Keys) {
  Invoke-RateLimit
  [System.Windows.Forms.SendKeys]::SendWait($Keys)
}

# Preferencia de una ventana titulada «WhatsApp» según su programa (menor es mejor); -1 si
# no es WhatsApp: un navegador o un documento también pueden llevarlo en el título.
# Misma regla que wa_window_rank en uia_app.rs.
function Get-WaWindowRank([string]$Process, [string]$Title) {
  $bare = $Title.Trim() -replace '^\(\d+\) ', ''
  $exact = @('WhatsApp', 'WhatsApp Web', 'WhatsApp Business') -ccontains $bare
  if ($Process -eq 'msedgewebview2') { return 0 }
  if ($Process -eq 'WhatsApp.Root') { return 1 }
  if ($Process -eq 'WhatsApp') { return 2 }
  if (-not $exact) { return -1 }
  if ($Process -eq 'ApplicationFrameHost') { return 3 }
  if (@('msedge', 'chrome', 'brave', 'firefox', 'opera', 'vivaldi') -contains $Process) { return 4 }
  if (-not $Process) { return 5 }
  return -1
}

function Get-WaCandidates {
  $wins = $AE::RootElement.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition)
  $candidates = @()
  foreach ($w in $wins) {
    try {
      $n = $w.Current.Name
      if (-not $n) { continue }
      if ($n -notmatch 'WhatsApp') { continue }
      $p = Get-Process -Id $w.Current.ProcessId -ErrorAction SilentlyContinue
      $proc = ''
      if ($p) { $proc = $p.ProcessName }
      $rank = Get-WaWindowRank $proc $n
      if ($rank -lt 0) { continue }
      $candidates += [pscustomobject]@{ Win = $w; Proc = $proc; Rank = $rank }
    } catch { }
  }
  return $candidates
}

# Preferir el contenido real: WebView2 de la app de escritorio.
function Select-WaWindow($candidates) {
  if (-not $candidates) { return $null }
  $list = @($candidates)
  if ($list.Count -eq 0) { return $null }
  return @($list | Sort-Object Rank)[0].Win
}

function Find-WaWindowOnce {
  $all = @(Get-WaCandidates)
  if ($all.Count -eq 0) { return $null }
  if ($WindowName) {
    $nameLike = $WindowName
    $match = @($all | Where-Object { $_.Win.Current.Name -like "*$nameLike*" })
    if ($match.Count -eq 0) { return $null }
    return (Select-WaWindow $match)
  }
  return (Select-WaWindow $all)
}

# Compatibilidad con el nombre anterior.
function Get-WaWindow { return Find-WaWindowOnce }

# Respaldo para instalaciones Win32 (cuando la app de Store no está o no arranca).
function Start-WaAppWin32 {
  $cands = @()
  $cands += (Join-Path $env:LOCALAPPDATA 'WhatsApp\WhatsApp.exe')
  $cands += (Join-Path $env:LOCALAPPDATA 'Programs\WhatsApp\WhatsApp.exe')
  $cands += 'C:\Program Files\WhatsApp\WhatsApp.exe'
  $cands += 'C:\Program Files (x86)\WhatsApp\WhatsApp.exe'
  try {
    $glob = Join-Path $env:LOCALAPPDATA 'WhatsApp\app-*\WhatsApp.exe'
    $cands += @(Get-ChildItem -Path $glob -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | ForEach-Object { $_.FullName })
  } catch { }
  foreach ($c in $cands) {
    if ($c -and (Test-Path $c)) {
      Start-Process -FilePath $c | Out-Null
      return $c
    }
  }
  return $null
}

function Ensure-WaWindow {
  $w = Find-WaWindowOnce
  if ($w) { return $w }
  $existing = @(Get-WaCandidates)
  if ($WindowName -and $existing.Count -gt 0) {
    $names = ($existing | ForEach-Object { $_.Win.Current.Name }) -join ' | '
    throw "No hay ventana de WhatsApp que coincida con -WindowName '$WindowName'. Ventanas abiertas: $names"
  }
  # 1) App instalada desde la Store
  $storeStarted = $false
  try {
    Start-Process -FilePath 'explorer.exe' -ArgumentList 'shell:AppsFolder\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App' -ErrorAction Stop | Out-Null
    $storeStarted = $true
  } catch { $storeStarted = $false }
  if ($storeStarted) {
    for ($i = 0; $i -lt 16; $i++) {
      Start-Sleep -Milliseconds 750
      $w = Find-WaWindowOnce
      if ($w) { Start-Sleep -Milliseconds 2500; return $w }
    }
  }
  # 2) Respaldo: instalación Win32 en rutas típicas
  $w = Find-WaWindowOnce
  if ($w) { return $w }
  $exe = Start-WaAppWin32
  if ($exe) {
    Write-Warning "La app de Store no respondió; se inició la instalación Win32: $exe"
    for ($i = 0; $i -lt 16; $i++) {
      Start-Sleep -Milliseconds 750
      $w = Find-WaWindowOnce
      if ($w) { Start-Sleep -Milliseconds 2500; return $w }
    }
  }
  throw 'No se pudo abrir la app de WhatsApp (ni Store ni Win32).'
}

function Activate-Wa($w) {
  $h = [IntPtr]$w.Current.NativeWindowHandle
  if ($h -ne [IntPtr]::Zero) {
    [WaMouse]::Focus($h) | Out-Null
    # En ventana angosta WhatsApp oculta la lista de chats (y el buscador) al abrir un chat:
    # maximizar mantiene lista y conversación visibles y las operaciones estables.
    try {
      $r = $w.Current.BoundingRectangle
      if ($r.Width -gt 0 -and $r.Width -lt 1200) { [WaMouse]::Maximize($h) | Out-Null; Start-Sleep -Milliseconds 500 }
    } catch { }
  }
  Start-Sleep -Milliseconds 700
}

# Escala de la pantalla de la ventana (1.0 = 100 %).
function Get-WaScale($win) {
  $dpi = 0
  try { $dpi = [WaMouse]::GetDpiForWindow([IntPtr]$win.Current.NativeWindowHandle) } catch { }
  try { if ($dpi -eq 0) { $dpi = [WaMouse]::GetDpiForSystem() } } catch { }
  return ([Math]::Max(96, [int]$dpi) / 96.0)
}

# Dónde empieza el chat: el borde derecho de las filas de la lista; sin filas, estimación
# relativa a la ventana. Misma regla que chat_area_left en uia_app.rs.
function Get-ChatAreaLeft([double]$Left, [double]$Width, [double]$Scale, $Rows) {
  $best = $null
  foreach ($r in $Rows) {
    if ($r.Width -le 0 -or $r.X -ge ($Left + $Width / 2) -or ($r.X + $r.Width) -gt ($Left + $Width * 0.75)) { continue }
    if ($null -eq $best -or $r.X -lt $best.X) { $best = $r }
  }
  if ($null -ne $best) { return ($best.X + $best.Width) }
  return ($Left + [Math]::Min(350 * $Scale, $Width * 0.4))
}

function Get-ChatLeft($win) {
  $rows = @()
  foreach ($e in (Find-All-By $win $CT::DataItem)) { try { $rows += $e.Current.BoundingRectangle } catch { } }
  $w = $win.Current.BoundingRectangle
  return (Get-ChatAreaLeft $w.X $w.Width (Get-WaScale $win) $rows)
}

# Borde inferior aproximado de la cabecera del chat.
function Get-HeaderBottom($win) {
  return ($win.Current.BoundingRectangle.Y + 150 * (Get-WaScale $win))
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
  if ($controlType) {
    $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $controlType)
  } else {
    $cond = [System.Windows.Automation.Condition]::TrueCondition
  }
  $els = $parent.FindAll($TS::Descendants, $cond)
  foreach ($e in $els) {
    try {
      $n = $e.Current.Name
      if (-not $n) { continue }
      foreach ($p in $prefixes) { if ($n.StartsWith($p, [System.StringComparison]::OrdinalIgnoreCase)) { return $e } }
    } catch { }
  }
  return $null
}

# Normaliza para comparar nombres: sin acentos, sin espacios, minúsculas.
function Normalize-Name([string]$s) {
  if (-not $s) { return '' }
  $text = $s
  try {
    $formD = $s.Normalize([System.Text.NormalizationForm]::FormD)
    $sb = New-Object System.Text.StringBuilder
    foreach ($ch in $formD.ToCharArray()) {
      if ([System.Globalization.CharUnicodeInfo]::GetUnicodeCategory($ch) -ne [System.Globalization.UnicodeCategory]::NonSpacingMark) { [void]$sb.Append($ch) }
    }
    $text = $sb.ToString()
  } catch { }
  return (($text -replace '[\s\u00A0]', '').ToLowerInvariant())
}

# ¿El texto contiene el contacto esperado? Compara también solo dígitos para teléfonos.
function Test-NameMatch([string]$Haystack, [string]$Needle) {
  $h = Normalize-Name $Haystack
  $n = Normalize-Name ($Needle -replace '^@', '')
  if (-not $h -or -not $n) { return $false }
  if ($h.Contains($n)) { return $true }
  if ($h.Length -ge 4 -and $n.Contains($h)) { return $true }
  $dn = ($n -replace '\D', '')
  $dh = ($h -replace '\D', '')
  if ($dn.Length -ge 6 -and $dh.Contains($dn)) { return $true }
  # Teléfono escrito sin código de país: comparar los últimos 8 dígitos
  if ($dn.Length -ge 8 -and $dh.Length -ge 8) {
    $tail = $dn.Substring($dn.Length - 8)
    if ($dh.EndsWith($tail)) { return $true }
  }
  return $false
}

# Palabras de un nombre, sin acentos, mayúsculas ni signos (conserva otros alfabetos).
function Get-NameWords([string]$s) {
  if (-not $s) { return '' }
  $d = $s.ToLowerInvariant().Normalize([System.Text.NormalizationForm]::FormD)
  $d = [regex]::Replace($d, '\p{M}', '')
  return [regex]::Replace($d, '[^\p{L}\p{N}]+', ' ').Trim()
}

# ¿$Name es exactamente $Target? A diferencia de Test-NameMatch, "Ana" no es "Mariana" ni
# "Ana Ruiz". Misma semántica que same_recipient (Rust) y sameRecipient (lib.js).
function Test-SameRecipient([string]$Name, [string]$Target) {
  $t = $Target.Trim().TrimStart('@')
  $a = Get-NameWords $Name
  $b = Get-NameWords $t
  # Ordinal: la comparación cultural de Windows ignora los emojis.
  if (-not $a -or -not $b) { return ($t.Length -gt 0 -and [string]::Equals($Name.Trim(), $t, [System.StringComparison]::Ordinal)) }
  if ([string]::Equals($a, $b, [System.StringComparison]::Ordinal)) { return $true }
  $x = $a.Replace(' ', '')
  $y = $b.Replace(' ', '')
  if ($x -notmatch '^[0-9]{8,}$' -or $y -notmatch '^[0-9]{8,}$') { return $false }
  return ($x.EndsWith($y, [System.StringComparison]::Ordinal) -or $y.EndsWith($x, [System.StringComparison]::Ordinal))
}

# ¿La fila de la lista es el chat de $Target? Compara lo que hay antes del sello (hora,
# día o fecha) o la fila entera; nunca el último mensaje, que va detrás del sello.
function Test-ChatRow([string]$Row, [string]$Target) {
  $stamp = '^(\d{1,2}:\d{2}.*|\d{1,2}/\d{1,2}/\d{2,4}|today|yesterday|hoy|ayer|lunes|martes|miércoles|miercoles|jueves|viernes|sábado|sabado|domingo|monday|tuesday|wednesday|thursday|friday|saturday|sunday)[,.]?$'
  $n = ($Row -replace '\s+', ' ').Trim()
  $n = $n -replace '^(Ver estado|View status) ', ''
  $n = $n -replace '^\d+ (mensajes? no leídos?|mensajes? sin leer|mensajes? nuevos?|(unread|new) messages?) ', ''
  $words = @($n -split ' ')
  for ($k = 1; $k -le $words.Count; $k++) {
    if ($k -lt $words.Count -and $words[$k] -notmatch $stamp) { continue }
    if (Test-SameRecipient ($words[0..($k - 1)] -join ' ') $Target) { return $true }
  }
  return $false
}

# ¿El chat abierto es el de $contact? Hace falta que lo nombren la caja o la cabecera.
function Test-OpenChat($win, $contact) {
  $edit = Get-MessageEdit $win
  if (-not $edit) { return $false }
  $label = ''
  try { $label = $edit.Current.Name } catch { }
  $rest = $label -replace '^(Type a message|Escribir un mensaje|Escribe un mensaje)\s*((to|a|para)\s+)?', ''
  if (Test-SameRecipient $rest $contact) { return $true }
  return ((Test-ChatHeader $win $contact).State -eq 'ok')
}

# Teclea un texto con saltos de línea como Mayús+Intro: un Intro suelto enviaría el mensaje
# a medias. Un tabulador movería el foco, así que va como espacio.
function ConvertTo-SendKeys([string]$Value) {
  $lines = @(($Value -replace "`r`n", "`n" -replace "`r", "`n" -replace '[\t\x08]', ' ') -split "`n")
  $safe = $lines | ForEach-Object { [regex]::Replace($_, '[+^%~()\[\]{}]', { param($m) '{' + $m.Value + '}' }) }
  return (@($safe) -join '+{ENTER}')
}

function Set-ElementText($el, $value) {
  $vp = $null
  if ($el.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) {
    try {
      $vp.SetValue($value)
      Start-Sleep -Milliseconds 150
      $back = ''
      try { $back = $el.GetCurrentPropertyValue([System.Windows.Automation.ValuePattern]::ValueProperty) } catch { }
      if ($back -and $back.Trim() -eq ([string]$value).Trim()) { return 'value' }
    } catch { }
  }
  # Respaldo: foco + teclas reales (limpia lo que haya y escribe)
  Invoke-RateLimit
  $el.SetFocus()
  Start-Sleep -Milliseconds 200
  [System.Windows.Forms.SendKeys]::SendWait('^a')
  [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
  [System.Windows.Forms.SendKeys]::SendWait((ConvertTo-SendKeys $value))
  return 'keys'
}

# Escribe en un buscador SOLO con teclas reales: con ValuePattern.SetValue el texto
# se ve en la caja, pero WhatsApp no filtra la lista sin eventos de teclado.
function Set-SearchText($el, [string]$value) {
  Invoke-RateLimit
  $el.SetFocus()
  Start-Sleep -Milliseconds 250
  [System.Windows.Forms.SendKeys]::SendWait('^a')
  [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
  $clean = ($value -replace '\s+', ' ').Trim()
  if (-not $clean) { return }
  Start-Sleep -Milliseconds 300
  $escaped = [regex]::Replace($clean, '[+^%~()\[\]{}]', { param($m) '{' + $m.Value + '}' })
  [System.Windows.Forms.SendKeys]::SendWait($escaped)
}

function Click-Element($el) {
  Invoke-RateLimit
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
  # Fallback: el Edit del panel izquierdo, por geometría RELATIVA a la ventana
  # (el buscador pierde el Name cuando tiene texto y la ventana puede estar en cualquier posición).
  $wr = $win.Current.BoundingRectangle
  $edits = Find-All-By $win $CT::Edit
  foreach ($e in $edits) {
    try {
      $r = $e.Current.BoundingRectangle
      if ($r.Width -le 0) { continue }
      if ($r.X -lt ($wr.X + $wr.Width * 0.45) -and $r.Y -lt ($wr.Y + 260)) { return $e }
    } catch { }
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

# Con -Raw, el nombre tal cual lo da WhatsApp: el resumen de no leídos necesita el contador.
function Get-ChatRows($win, [switch]$Raw) {
  $rows = Find-All-By $win $CT::DataItem
  $seen = @{}
  $out = @()
  foreach ($row in $rows) {
    try {
      $n = $row.Current.Name
      if (-not $n) { continue }
      if ($Raw) { $out += ($n -replace '\s+', ' ').Trim(); continue }
      $n = $n -replace '^(Ver estado|View status)\s+', ''
      $n = $n -replace '^\d+\s+(mensajes? no leídos?|mensajes? sin leer|mensajes? nuevos?|(unread|new) messages?)\s+', ''
      $n = $n -replace '\s+\d{1,2}:\d{2}\s*([ap]\.?\s?m\.?)?$', ''
      $n = ($n -replace '\s+', ' ').Trim()
      if (-not $n -or $n -match '^(Pinned chat|Se fijó el chat\.)$') { continue }
      if ($seen.ContainsKey($n)) { continue }
      $seen[$n] = 1
      $out += $n
    } catch { }
  }
  return $out
}

function Get-MessageEdit($win) {
  return Find-Prefix $win @('Type a message', 'Escribir un mensaje', 'Escribe un mensaje') $CT::Edit
}

# ------------------- Header del chat -------------------

function Get-HeaderNames($win) {
  $names = New-Object System.Collections.Generic.List[string]
  $left = Get-ChatLeft $win; $bottom = Get-HeaderBottom $win
  $all = $win.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  foreach ($e in $all) {
    try {
      $r = $e.Current.BoundingRectangle
      if ($r.Width -le 0) { continue }
      if ($r.Y -gt $bottom -or $r.X -lt $left) { continue }
      $n = $e.Current.Name
      if (-not $n) { continue }
      $n = ($n -replace '\s+', ' ').Trim()
      if ($n.Length -gt 80) { continue }
      $ctp = $e.Current.ControlType.ProgrammaticName
      if ($ctp -notmatch 'Button|Text|Heading|Group|Pane|ListItem|Image|Hyperlink') { continue }
      if ($script:GenericHeaderNames -contains $n) { continue }
      if ($n -match '(?i)header|encabezado|toolbar|barra de herramientas') { continue }
      if ($n -match '^\d{1,2}:\d{2}') { continue }
      # Presencia / estado / contadores no identifican al contacto
      if ($n -match '(?i)^(online$|en línea$|escribiendo|typing|last seen|última vez|visto por|hace \d+|today at|hoy a las|yesterday$|ayer$|\d+\s+(participants?|participantes?)|muted$|silenciado$|click to|haz clic)') { continue }
      if (-not $names.Contains($n)) { [void]$names.Add($n) }
    } catch { }
  }
  return $names
}

# Devuelve State = ok | mismatch | unknown y los nombres vistos.
function Test-ChatHeader($win, $contact) {
  $names = @(Get-HeaderNames $win)
  if ($names.Count -eq 0) { return [pscustomobject]@{ State = 'unknown'; Names = @() } }
  foreach ($n in $names) {
    if (Test-SameRecipient $n $contact) { return [pscustomobject]@{ State = 'ok'; Names = $names } }
  }
  return [pscustomobject]@{ State = 'mismatch'; Names = $names }
}

function Find-HeaderButton($win, $names) {
  $left = Get-ChatLeft $win; $bottom = Get-HeaderBottom $win
  $buttons = Find-All-By $win $CT::Button
  foreach ($b in $buttons) {
    try {
      $r = $b.Current.BoundingRectangle
      if ($r.Width -le 0 -or $r.Y -gt $bottom -or $r.X -lt $left) { continue }
      $n = $b.Current.Name
      if (-not $n) { continue }
      foreach ($want in $names) {
        if ($n -eq $want -or $n.StartsWith($want, [System.StringComparison]::OrdinalIgnoreCase)) { return $b }
      }
    } catch { }
  }
  return $null
}

# El bloque más ancho del header que no es un botón genérico: suele ser el contacto/grupo.
function Get-HeaderMainElement($win) {
  $best = $null
  $bestW = 0
  $left = Get-ChatLeft $win; $bottom = Get-HeaderBottom $win
  $all = $win.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  foreach ($e in $all) {
    try {
      $r = $e.Current.BoundingRectangle
      if ($r.Width -le 0 -or $r.Y -gt $bottom -or $r.X -lt $left) { continue }
      $n = $e.Current.Name
      if (-not $n) { continue }
      if ($script:GenericHeaderNames -contains $n) { continue }
      $ctp = $e.Current.ControlType.ProgrammaticName
      if ($ctp -notmatch 'Button|Group|Pane|Text|Heading') { continue }
      if ($r.Width -gt $bestW) { $best = $e; $bestW = $r.Width }
    } catch { }
  }
  return $best
}

# ------------------- Modales / recuperación -------------------

# Cierra banners o modales con botón Dismiss/Cerrar/Close/Descartar (máximo 2, con try/catch).
function Close-WaModals($win) {
  $closed = 0
  for ($i = 0; $i -lt 2; $i++) {
    $btn = $null
    foreach ($lbl in @('Dismiss', 'Descartar', 'Cerrar', 'Close')) {
      try { $b = Find-By $win $lbl $CT::Button; if ($b) { $btn = $b; break } } catch { }
    }
    if (-not $btn) {
      try { $btn = Find-Prefix $win @('Dismiss', 'Descartar') $CT::Button } catch { }
    }
    if (-not $btn) { break }
    try {
      $r = $btn.Current.BoundingRectangle
      if ($r.Width -le 0) { break }
      Click-Element $btn | Out-Null
      $closed++
      Start-Sleep -Milliseconds 500
    } catch { break }
  }
  return $closed
}

# Ejecuta la acción y, si falla a mitad, re-localiza la ventana y reintenta una vez.
function Invoke-WithRecovery([string]$What, [scriptblock]$Action, [int]$Retries = 1) {
  $attempt = 0
  while ($true) {
    try {
      & $Action
      return
    } catch {
      $attempt++
      if ($attempt -gt $Retries) { throw }
      Write-Warning "'$What' falló: $($_.Exception.Message)"
      Write-Warning "Re-localizando WhatsApp y reintentando ($attempt/$Retries)..."
      Start-Sleep -Milliseconds 800
      try {
        $script:WaWin = Ensure-WaWindow
        Activate-Wa $script:WaWin
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        Close-WaModals $script:WaWin | Out-Null
      } catch {
        throw "No se pudo recuperar la ventana de WhatsApp: $($_.Exception.Message)"
      }
    }
  }
}

# ------------------- Mensajes -------------------

function Get-MessageGroups($win) {
  $left = Get-ChatLeft $win
  $groups = Find-All-By $win $CT::Group
  $out = @()
  foreach ($g in $groups) {
    try {
      $n = $g.Current.Name
      $r = $g.Current.BoundingRectangle
      if (-not $n -or $r.Width -le 0) { continue }
      if ($r.X -lt $left) { continue }
      $n = ($n -replace '\s+', ' ').Trim()
      $isStatus = $n -match $script:StatusRx
      if (-not $isStatus) {
        if ($n -notmatch '\d{1,2}:\d{2}') { continue }
        # Contenedores que agrupan varios mensajes (más de 2 horas en el nombre)
        if ([regex]::Matches($n, '\d{1,2}:\d{2}').Count -gt 2) { continue }
      }
      $out += [pscustomobject]@{ Name = $n; Y = [int]$r.Y; X = [int]$r.X; W = [int]$r.Width; H = [int]$r.Height; Rect = $r; El = $g }
    } catch { }
  }
  return @($out | Sort-Object Y)
}

function Get-LastMessageGroup($win) {
  $groups = @(Get-MessageGroups $win)
  for ($i = $groups.Count - 1; $i -ge 0; $i--) {
    if ($groups[$i].Name -match $script:StatusRx) { continue }
    return $groups[$i]
  }
  return $null
}

# Mensajes legibles con estado de recibo adjunto cuando existe.
function Get-ReadableMessages($win) {
  $msgs = @(Get-MessageGroups $win)
  $ordered = @()
  $key = @{}
  $lastMsg = $null
  foreach ($m in $msgs) {
    if ($m.Name -match $script:StatusRx) {
      if ($lastMsg) { $lastMsg.Status = $m.Name }
      continue
    }
    $k = "$($m.Name)|$($m.Y)"
    if ($key.ContainsKey($k)) { continue }
    $key[$k] = 1
    $lastMsg = [pscustomobject]@{ Name = $m.Name; Y = $m.Y; Status = '' }
    $ordered += $lastMsg
  }
  return $ordered
}

# Punto dentro de la burbuja del mensaje (el descendiente con nombre más grande que la fila).
function Get-MessageHitPoint($g) {
  $best = $null
  $bestArea = 0
  try {
    $desc = $g.El.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($d in $desc) {
      try {
        $r = $d.Current.BoundingRectangle
        if ($r.Width -lt 40 -or $r.Height -lt 12) { continue }
        if ($r.Width -ge ($g.W - 5)) { continue }
        if (-not $d.Current.Name) { continue }
        $area = $r.Width * $r.Height
        if ($area -gt $bestArea) { $best = $r; $bestArea = $area }
      } catch { }
    }
  } catch { }
  if ($best) { return $best }
  return $g.Rect
}

# ------------------- Abrir chat -------------------

function Open-Chat($win, $contact) {
  if (-not $contact) { throw 'Falta -To (contacto o número).' }
  # Variantes de búsqueda: tal cual y sin el @ inicial
  $queries = @($contact)
  $stripped = $contact -replace '^@', ''
  if ($stripped -ne $contact) { $queries += $stripped }
  $delays = @(0, 250, 500, 1000)  # backoff exponencial entre intentos
  $lastErr = $null
  for ($attempt = 0; $attempt -lt $delays.Count; $attempt++) {
    if ($delays[$attempt] -gt 0) { Start-Sleep -Milliseconds $delays[$attempt] }
    try {
      Invoke-RateLimit
      # Asegurar que WhatsApp sea la ventana en primer plano antes de enviar teclas
      Activate-Wa $win
      $q = $queries[$attempt % $queries.Count]
      # El buscador puede tardar en reaparecer (ventana recién activada/maximizada
      # o con texto del intento anterior): esperar hasta 4 s antes de rendirse.
      $search = Wait-Until -TimeoutMs 4000 { Get-SearchEdit $win }
      if (-not $search) { throw 'No se encontró el buscador de chats.' }
      # Limpiar restos y escribir con TECLAS REALES: ValuePattern.SetValue deja el
      # valor "puesto" al leerlo de vuelta, pero WhatsApp no filtra sin eventos de
      # teclado del campo (el valor se veía en la caja y la lista no se movía).
      $search.SetFocus()
      Start-Sleep -Milliseconds 250
      [System.Windows.Forms.SendKeys]::SendWait('^a')
      [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
      Start-Sleep -Milliseconds 300
      $escapedQ = [regex]::Replace($q, '[+^%~()\[\]{}]', { param($m) '{' + $m.Value + '}' })
      [System.Windows.Forms.SendKeys]::SendWait($escapedQ)
      Start-Sleep -Milliseconds 300
      # Esperar a que el FILTRO se asiente de verdad: la lista debe ser estable
      # durante 3 sondeos seguidos y contener al contacto. OJO: el sello de la fila
      # no siempre es una hora: los chats de días anteriores muestran "Yesterday",
      # un día de semana ("Friday") o la fecha. Exigir \d{1,2}:\d{2} dejaba fuera
      # a todo chat que no fuera de hoy (p. ej. 'Nativa', del viernes).
      $rowStamp = '\d{1,2}:\d{2}|today|yesterday|hoy|ayer|lunes|martes|miércoles|miercoles|jueves|viernes|sábado|sabado|domingo|monday|tuesday|wednesday|thursday|friday|saturday|sunday|\d{1,2}/\d{1,2}/\d{2,4}'
      # OJO: sondeo en bucle normal, NO con Wait-Until: su scriptblock corre en un
      # scope hijo nuevo cada vez y $stable/$lastSnap/$found se reiniciaban en cada
      # sondeo, así que la lista NUNCA llegaba a "estable" (timeout siempre).
      $foundIdx = -1
      $lastSnap = ''
      $stable = 0
      $settled = $false
      $deadline = (Get-Date).AddMilliseconds(12000)
      while ((Get-Date) -lt $deadline) {
        $rows = Find-All-By $win $CT::DataItem
        $chatNames = @()
        foreach ($r in $rows) {
          $nm = $null
          try { $nm = $r.Current.Name } catch { }
          if (-not $nm) { continue }
          # Desde aquí el buscador repite chats por sus mensajes.
          if ($nm -match '^\s*(Messages|Mensajes)\s*$') { break }
          if ($nm -notmatch $rowStamp) { continue }
          $chatNames += ($nm -replace '\s+', ' ')
        }
        $snap = ($chatNames | Select-Object -First 5) -join '||'
        if ($snap -eq $lastSnap -and $snap) { $stable++ } else { $stable = 0; $lastSnap = $snap }
        if ($stable -ge 2) {
          for ($i = 0; $i -lt $chatNames.Count; $i++) {
            if (Test-ChatRow $chatNames[$i] $contact) { $foundIdx = $i; $settled = $true; break }
          }
          if ($settled) { break }
        }
        Start-Sleep -Milliseconds 250
      }
      if (-not $settled) { throw "No se encontró el chat '$contact' con ese nombre exacto. Usa el nombre completo." }
      # DOWN selecciona la primera fila: bajar (idx+1) veces hasta la fila exacta y abrir.
      for ($k = 0; $k -le $foundIdx; $k++) {
        [System.Windows.Forms.SendKeys]::SendWait('{DOWN}')
        Start-Sleep -Milliseconds 120
      }
      [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
      # Esperar la caja de mensaje del chat
      $edit = Wait-Until -TimeoutMs 8000 { Get-MessageEdit $win }
      if (-not $edit) { throw 'No se abrió la caja de mensaje del chat.' }
      # Tras abrir puede verse aún el chat anterior: esperar a que sea el pedido.
      if (-not (Wait-Until -TimeoutMs 8000 { Test-OpenChat $win $contact })) {
        $label = ''
        try { $label = (Get-MessageEdit $win).Current.Name } catch { }
        throw "El chat abierto no parece ser '$contact' (caja: '$label')."
      }
      return
    } catch {
      $lastErr = $_
      try {
        $s = Get-SearchEdit $win
        if ($s) {
          $s.SetFocus()
          [System.Windows.Forms.SendKeys]::SendWait('^a')
          [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
        }
      } catch { }
      # Si la ventana desapareció, no seguir: que el wrapper de recuperación re-localice.
      $alive = @(Get-WaCandidates)
      if ($alive.Count -eq 0) { throw }
      # La lista se vio y el nombre no está: repetir la misma búsqueda no lo cambia.
      if ("$lastErr" -match 'nombre exacto' -and $chatNames.Count -and $attempt + 1 -ge $queries.Count) { break }
    }
  }
  throw $lastErr
}

# Abre el chat de -To si se indicó; si no, exige que ya haya uno abierto.
function Ensure-ChatOpen($win, $contact) {
  if ($contact) { Open-Chat $win $contact; return }
  $edit = Get-MessageEdit $win
  if (-not $edit) { throw 'No hay un chat abierto. Indica -To "@contacto".' }
}

# ------------------- Desplazar el historial -------------------

function Scroll-ChatUp($win, [int]$Pages) {
  if ($Pages -le 0) { return }
  # 1) ScrollPattern sobre el mayor elemento desplazable del área de chat
  $left = Get-ChatLeft $win
  $bestSp = $null
  $bestArea = 0
  $all = $win.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  foreach ($e in $all) {
    try {
      $sp = $null
      if (-not $e.TryGetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern, [ref]$sp)) { continue }
      if (-not $sp.Current.VerticallyScrollable) { continue }
      $r = $e.Current.BoundingRectangle
      if ($r.Width -le 0 -or $r.X -lt $left) { continue }
      $area = $r.Width * $r.Height
      if ($area -gt $bestArea) { $bestSp = $sp; $bestArea = $area }
    } catch { }
  }
  if ($bestSp) {
    for ($i = 0; $i -lt $Pages; $i++) {
      try { $bestSp.Scroll([System.Windows.Automation.ScrollAmount]::NoAmount, [System.Windows.Automation.ScrollAmount]::LargeDecrement) } catch { break }
      Start-Sleep -Milliseconds 450
    }
    return 'scroll'
  }
  # 2) Respaldo: PageUp con el foco en la caja de mensaje
  $edit = Get-MessageEdit $win
  if ($edit) {
    $edit.SetFocus()
    for ($i = 0; $i -lt $Pages; $i++) { Send-Keys '{PGUP}' }
    return 'pageup'
  }
  throw 'No se pudo desplazar la conversación hacia arriba.'
}

# ------------------- Buscar dentro del chat -------------------

function Search-InChat($win, [string]$Query, [int]$MaxResults = 40) {
  if (-not $Query) { throw 'Falta -Text (texto a buscar dentro del chat).' }
  $btn = Find-HeaderButton $win @('Search', 'Buscar')
  if (-not $btn) { throw 'No se encontró la lupa (Search) del header del chat.' }
  $left = Get-ChatLeft $win; $bottom = Get-HeaderBottom $win
  Click-Element $btn | Out-Null
  $box = Wait-Until -TimeoutMs 5000 {
    $edits = Find-All-By $win $CT::Edit
    foreach ($e in $edits) {
      try {
        $r = $e.Current.BoundingRectangle
        if ($r.Width -le 0 -or $r.Y -gt $bottom -or $r.X -lt $left) { continue }
        return $e
      } catch { }
    }
    return $null
  }
  if (-not $box) { throw 'No apareció el buscador dentro del chat.' }
  $box.SetFocus()
  Start-Sleep -Milliseconds 200
  Set-ElementText $box $Query | Out-Null
  # Esperar resultados (ListItems/DataItems/Groups del área de chat)
  $results = Wait-Until -TimeoutMs 4000 {
    $list = @()
    foreach ($t in @($CT::ListItem, $CT::DataItem, $CT::Group)) {
      $els = Find-All-By $win $t
      foreach ($e in $els) {
        try {
          $r = $e.Current.BoundingRectangle
          $n = $e.Current.Name
          if (-not $n -or $r.Width -le 0 -or $r.X -lt $left -or $r.Y -lt $bottom) { continue }
          $n = ($n -replace '\s+', ' ').Trim()
          if ($n.Length -gt 300) { continue }
          $list += [pscustomobject]@{ Name = $n; Y = [int]$r.Y }
        } catch { }
      }
    }
    if ($list.Count -gt 0) { return $list } else { return $null }
  }
  # Cerrar la búsqueda
  try { Send-Keys '{ESC}' } catch { }
  Start-Sleep -Milliseconds 250
  $still = $null
  try {
    $edits = Find-All-By $win $CT::Edit
    foreach ($e in $edits) {
      try { if ($e.Current.BoundingRectangle.Y -le $bottom) { $still = $e; break } } catch { }
    }
  } catch { }
  if ($still) { try { Send-Keys '{ESC}' } catch { } }
  if (-not $results) { Write-Output "(sin resultados para '$Query')"; return }
  # Preferir resultados que mencionen la consulta
  $norm = Normalize-Name $Query
  $hits = @($results | Where-Object { (Normalize-Name $_.Name).Contains($norm) })
  if ($hits.Count -eq 0) { $hits = @($results) }
  $seen = @{}
  $printed = 0
  foreach ($r in ($hits | Sort-Object Y)) {
    if ($seen.ContainsKey($r.Name)) { continue }
    $seen[$r.Name] = 1
    Write-Output $r.Name
    $printed++
    if ($printed -ge $MaxResults) { break }
  }
}

# ------------------- Menú contextual del mensaje -------------------

function Find-ContextMenu($win) {
  foreach ($n in @('Menu', 'Menú', 'Context menu', 'Menú contextual')) {
    $m = Find-By $win $n $CT::Menu
    if ($m) { return $m }
  }
  $items = Find-All-By $win $CT::MenuItem
  if ($items.Count -gt 0) { return $items[0] }
  return $null
}

function Click-MenuItem($win, $labels) {
  $item = Wait-Until -TimeoutMs 3000 {
    foreach ($l in $labels) {
      $i = Find-By $win $l $CT::MenuItem
      if ($i) { return $i }
    }
    return $null
  }
  if (-not $item) { throw "No se encontró la opción del menú: $($labels -join ' / ')" }
  Click-Element $item | Out-Null
}

# Abre el menú del último mensaje: clic derecho sobre la burbuja o el botón de opciones.
function Open-LastMessageMenu($win) {
  $g = Get-LastMessageGroup $win
  if (-not $g) { throw 'No se encontraron mensajes en el chat.' }
  $hit = Get-MessageHitPoint $g
  Invoke-RateLimit
  try { [WaMouse]::RightClick([int]($hit.X + $hit.Width / 2), [int]($hit.Y + $hit.Height / 2)) } catch { }
  Start-Sleep -Milliseconds 500
  $menu = Find-ContextMenu $win
  if ($menu) { return $menu }
  # Respaldo: botón de opciones del mensaje
  $btn = Find-By $g.El 'Menu' $CT::Button
  if (-not $btn) { $btn = Find-By $g.El 'Menú' $CT::Button }
  if (-not $btn) { $btn = Find-Prefix $g.El @('Message options', 'Opciones del mensaje', 'More options', 'Más opciones') $CT::Button }
  if ($btn) {
    Click-Element $btn | Out-Null
    $menu = Wait-Until -TimeoutMs 2500 { Find-ContextMenu $win }
    if ($menu) { return $menu }
  }
  throw 'No se pudo abrir el menú del último mensaje.'
}

# ------------------- Acciones sobre el chat abierto -------------------

function Get-ChatMenuButton($win) {
  return (Find-HeaderButton $win @('Menu', 'Menú', 'More options', 'Más opciones'))
}

# Abre el menú (⋮) del header y ejecuta la opción pedida; si no está, comprueba la opuesta.
# Devuelve 'changed' o 'unchanged' (ya estaba en ese estado).
function Invoke-ChatMenuToggle($win, [string]$what, $onLabels, $offLabels, [bool]$wantOn) {
  $menuBtn = Get-ChatMenuButton $win
  if (-not $menuBtn) { throw 'No se encontró el menú (⋮) del header del chat.' }
  Click-Element $menuBtn | Out-Null
  $wanted = @()
  if ($wantOn) { $wanted = @($onLabels) } else { $wanted = @($offLabels) }
  $item = Wait-Until -TimeoutMs 2500 {
    foreach ($l in $wanted) { $i = Find-By $win $l $CT::MenuItem; if ($i) { return $i } }
    return $null
  }
  if (-not $item) {
    $opposite = @()
    if ($wantOn) { $opposite = @($offLabels) } else { $opposite = @($onLabels) }
    $opp = $null
    foreach ($l in $opposite) { $opp = Find-By $win $l $CT::MenuItem; if ($opp) { break } }
    try { Send-Keys '{ESC}' } catch { }
    Start-Sleep -Milliseconds 250
    if ($opp) { return 'unchanged' }
    throw "El menú del chat no ofrece la opción de $what."
  }
  Click-Element $item | Out-Null
  Start-Sleep -Milliseconds 700
  return 'changed'
}

function Find-PanelCloseButton($win) {
  $left = Get-ChatLeft $win
  try {
    $btns = Find-All-By $win $CT::Button
    foreach ($b in $btns) {
      try {
        $bn = $b.Current.Name
        $br = $b.Current.BoundingRectangle
        if ($br.Width -le 0 -or $br.X -lt $left) { continue }
        if ($bn -eq 'Close' -or $bn -eq 'Cerrar') { return $b }
      } catch { }
    }
  } catch { }
  return $null
}

# Contenedor del panel lateral de info: el primer ancestro del botón Close que parece un panel.
function Get-InfoPanel($win) {
  $left = Get-ChatLeft $win
  $close = Find-PanelCloseButton $win
  if (-not $close) { return $null }
  $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
  $el = $close
  for ($i = 0; $i -lt 8; $i++) {
    try {
      $parent = $walker.GetParent($el)
      if (-not $parent) { break }
      $r = $parent.Current.BoundingRectangle
      if ($r.Width -ge 250 -and $r.Height -ge 300 -and $r.X -ge $left) { return $parent }
      $el = $parent
    } catch { break }
  }
  return $null
}

# Cierra el panel lateral de info (botón Close/Cerrar del panel o Esc).
function Close-InfoPanel($win) {
  $b = Find-PanelCloseButton $win
  if ($b) {
    try { Click-Element $b | Out-Null; return } catch { }
  }
  Send-Keys '{ESC}'
}

# Filas legibles de un panel (info del contacto/grupo, etiquetas...).
function Get-PanelRows($root) {
  $list = @()
  foreach ($t in @($CT::ListItem, $CT::DataItem, $CT::Text, $CT::Heading)) {
    $els = Find-All-By $root $t
    foreach ($e in $els) {
      try {
        $r = $e.Current.BoundingRectangle
        $n = $e.Current.Name
        if (-not $n -or $r.Width -le 0) { continue }
        $n = ($n -replace '\s+', ' ').Trim()
        if ($n.Length -gt 300) { continue }
        $list += [pscustomobject]@{ Name = $n; Y = [int]$r.Y; X = [int]$r.X; El = $e }
      } catch { }
    }
  }
  return @($list | Sort-Object Y)
}

# Escribe el texto carácter a carácter (lento) para que WhatsApp muestre "escribiendo...".
function Type-TextSlow($el, [string]$value) {
  Invoke-RateLimit
  $el.SetFocus()
  Start-Sleep -Milliseconds 200
  [System.Windows.Forms.SendKeys]::SendWait('^a')
  [System.Windows.Forms.SendKeys]::SendWait('{DEL}')
  $clean = $value -replace "`r`n", "`n" -replace "`r", "`n" -replace '[\t\x08]', ' '
  $rand = New-Object System.Random
  $failed = $false
  foreach ($ch in $clean.ToCharArray()) {
    $s = [string]$ch
    $s = ConvertTo-SendKeys $s
    if ($ch -eq "`n") { $s = '+{ENTER}' }
    try {
      [System.Windows.Forms.SendKeys]::SendWait($s)
      Start-Sleep -Milliseconds ($rand.Next(55, 130))
    } catch { $failed = $true; break }
  }
  Start-Sleep -Milliseconds 300
  # Si SendKeys no supo escribir algún carácter (emoji, símbolos raros), se completa por ValuePattern.
  if ($failed) {
    Write-Warning 'Algún carácter no se pudo escribir por SendKeys; se completa el texto por ValuePattern.'
    Set-ElementText $el $value | Out-Null
  }
}

# ------------------- Comandos -------------------
$script:WaWin = Ensure-WaWindow
Activate-Wa $script:WaWin
try { Close-WaModals $script:WaWin | Out-Null } catch { }
$chatLeft = Get-ChatLeft $script:WaWin

switch ($Command) {
  'openapp' {
    Write-Output 'WhatsApp abierto.'
  }
  'chats' {
    $rows = @()
    if ($Archived) {
      $arch = Find-Prefix $script:WaWin @('Archived', 'Archivados') $CT::Button
      if (-not $arch) { $arch = Find-Prefix $script:WaWin @('Archived', 'Archivados') $CT::ListItem }
      if (-not $arch) { $arch = Find-Prefix $script:WaWin @('Archived', 'Archivados') $null }
      if (-not $arch) { throw 'No se encontró la entrada de chats archivados.' }
      Click-Element $arch | Out-Null
      Start-Sleep -Milliseconds 1200
      $rows = @(Get-ChatRows $script:WaWin)
      $rows | Select-Object -Skip $Offset -First $Limit | ForEach-Object { Write-Output $_ }
      $back = Find-By $script:WaWin 'Back' $CT::Button
      if (-not $back) { $back = Find-By $script:WaWin 'Atrás' $CT::Button }
      if ($back) { Click-Element $back | Out-Null } else { Send-Keys '{ESC}' }
    } else {
      # Con texto en el buscador (queda al abrir un chat) la lista está filtrada.
      $search = Get-SearchEdit $script:WaWin
      if ($search -and $search.Current.Name -notmatch '^(Search|Buscar)') {
        Set-SearchText $search ''
        Start-Sleep -Milliseconds 800
      }
      $rows = @(Get-ChatRows $script:WaWin -Raw:$Raw)
      $rows | Select-Object -Skip $Offset -First $Limit | ForEach-Object { Write-Output $_ }
    }
  }
  'search' {
    if (-not $To) { throw 'Falta -To (texto a buscar).' }
    $search = Get-SearchEdit $script:WaWin
    if (-not $search) { throw 'No se encontró el buscador de chats.' }
    $before = @(Get-ChatRows $script:WaWin) -join '||'
    $rows = @()
    $snap = ''
    try {
      Set-SearchText $search $To
      # Filtrada = distinta de la lista previa y repetida en 3 sondeos seguidos.
      # Bucle normal, no Wait-Until: su scriptblock reinicia las variables.
      $repeats = 0
      $deadline = (Get-Date).AddMilliseconds(8000)
      while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $rows = @(Get-ChatRows $script:WaWin)
        $now = $rows -join '||'
        if ($now -eq $snap) { $repeats++ } else { $repeats = 0; $snap = $now }
        if ($repeats -ge 2 -and $snap -and $snap -ne $before) { break }
      }
    } finally {
      try { Set-SearchText $search '' } catch { }
    }
    $hits = @($rows | Where-Object { Test-NameMatch $_ $To })
    if ($hits.Count -gt 0) {
      $hits | ForEach-Object { Write-Output $_ }
    } elseif ($snap -eq $before) {
      throw "El buscador no filtró la lista para '$To'."
    } else {
      # Filtrada sin el texto a la vista (p. ej. el número de un contacto guardado).
      $rows | ForEach-Object { Write-Output $_ }
    }
  }
  'status' {
    $p = Get-Process -Id $script:WaWin.Current.ProcessId -ErrorAction SilentlyContinue
    [pscustomobject]@{
      ok     = $true
      window = $script:WaWin.Current.Name
      process = $p.ProcessName
      pid    = $script:WaWin.Current.ProcessId
      rect   = "$($script:WaWin.Current.BoundingRectangle)"
    } | ConvertTo-Json -Compress
  }
  'open' {
    Invoke-WithRecovery 'abrir chat' {
      Open-Chat $script:WaWin $To
      Write-Output "Chat abierto: $To"
    }
  }
  'read' {
    Invoke-WithRecovery 'leer chat' {
      Open-Chat $script:WaWin $To
      if ($Scroll -gt 0) { Scroll-ChatUp $script:WaWin $Scroll | Out-Null }
      Start-Sleep -Milliseconds 700
      $ordered = @(Get-ReadableMessages $script:WaWin)
      if ($ordered.Count -eq 0) {
        Write-Output '(sin mensajes visibles legibles)'
      } else {
        $ordered | Select-Object -Last $Last | ForEach-Object {
          $line = $_.Name
          if ($_.Status) { $line = "$line  [recibo: $($_.Status)]" }
          Write-Output $line
        }
      }
    }
  }
  'dump' {
    Invoke-WithRecovery 'dump del chat' {
      Open-Chat $script:WaWin $To
      $left = Get-ChatLeft $script:WaWin
      $all = $script:WaWin.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      $rows = @()
      foreach ($e in $all) {
        try {
          $cur = $e.Current
          $n = $cur.Name
          $r = $cur.BoundingRectangle
          if (-not $n -or $r.Width -le 0) { continue }
          if ($r.X -lt $left) { continue }
          if ($r.Y -lt ($script:WaWin.Current.BoundingRectangle.Y + 100)) { continue }
          $rows += [pscustomobject]@{ Y = [int]$r.Y; X = [int]$r.X; T = $cur.ControlType.ProgrammaticName.Replace('ControlType.', ''); N = $n }
        } catch { }
      }
      $rows | Sort-Object Y | Select-Object -Last 30 | ForEach-Object { "[$($_.T)] ($($_.X),$($_.Y)) $($_.N.Substring(0, [Math]::Min(80, $_.N.Length)))" }
    }
  }
  'send' {
    if (-not $Text) { throw 'Falta -Text.' }
    Invoke-WithRecovery 'preparar mensaje' {
      Open-Chat $script:WaWin $To
      $edit = Wait-Until -TimeoutMs 8000 { Get-MessageEdit $script:WaWin }
      if (-not $edit) { throw 'No se encontró la caja de mensaje.' }
      $edit.SetFocus()
      Start-Sleep -Milliseconds 250
      if ($Slow) {
        Type-TextSlow $edit $Text
        $how = 'lento (carácter a carácter)'
        Start-Sleep -Milliseconds 1200
      } else {
        $how = Set-ElementText $edit $Text
      }
      $vpRead = ''
      try { $vpRead = $edit.GetCurrentPropertyValue([System.Windows.Automation.ValuePattern]::ValueProperty) } catch { $vpRead = '(no legible)' }
      Write-Output "texto en caja ($how): $vpRead"
    }
    if ($DryRun) {
      # DryRun del composer: el texto se escribió y se verificó; ahora se borra sin enviar.
      Send-Keys '^a'
      Send-Keys '{DEL}'
      Write-Output 'DryRun: no enviado (texto borrado de la caja).'
    } else {
      # El envío final no se reintenta para no duplicar mensajes.
      Send-Keys '{ENTER}'
      Start-Sleep -Milliseconds 800
      Write-Output "Mensaje enviado a $To."
    }
  }
  'file' {
    if (-not $Path) { throw 'Falta -Path.' }
    if (-not (Test-Path $Path)) { throw "No existe el archivo: $Path" }
    $Path = (Resolve-Path $Path).Path
    Invoke-WithRecovery 'preparar adjunto' {
      Open-Chat $script:WaWin $To
      $attach = Wait-Until -TimeoutMs 5000 {
        $a = Find-By $script:WaWin 'Attach' $CT::Button
        if (-not $a) { $a = Find-By $script:WaWin 'Adjuntar' $CT::Button }
        return $a
      }
      if (-not $attach) { throw 'No se encontró el botón Attach.' }
      Click-Element $attach | Out-Null
      $doc = Wait-Until -TimeoutMs 8000 {
        $d = Find-By $script:WaWin 'Document' $CT::MenuItem
        if (-not $d) { $d = Find-By $script:WaWin 'Documento' $CT::MenuItem }
        if (-not $d) { $d = Find-By $script:WaWin 'Document' $CT::Button }
        if (-not $d) { $d = Find-By $script:WaWin 'Documento' $CT::Button }
        if (-not $d) { $d = Find-By $script:WaWin 'Document' $CT::ListItem }
        if (-not $d) { $d = Find-By $script:WaWin 'Documento' $CT::ListItem }
        if (-not $d) { $d = Find-Prefix $script:WaWin @('Document', 'Documento') $null }
        return $d
      }
      if (-not $doc) { throw 'No se encontró la opción Document.' }
      Click-Element $doc | Out-Null
      # Diálogo nativo de archivo (puede tardar decenas de segundos la primera vez)
      $dlg = Wait-Until -TimeoutMs 45000 {
        $children = $AE::RootElement.FindAll($TS::Children, (New-Object System.Windows.Automation.PropertyCondition($AE::ControlTypeProperty, $CT::Window)))
        foreach ($c in $children) {
          try {
            $cn = $c.Current.Name
            if ($cn -and ($cn -match 'Open|Abrir') -and ($c.Current.ClassName -match '#32770|Dialog')) { return $c }
          } catch { }
        }
        return $null
      }
      $attached = $false
      if ($dlg) {
        $edits = Find-All-By $dlg $CT::Edit
        $filenameEdit = $null
        foreach ($e in $edits) { if ($e.Current.Name -match 'File name|Nombre de archivo') { $filenameEdit = $e; break } }
        if (-not $filenameEdit -and $edits.Count -gt 0) { $filenameEdit = $edits[$edits.Count - 1] }
        if (-not $filenameEdit) { throw 'No se encontró el campo de nombre de archivo.' }
        Set-ElementText $filenameEdit $Path | Out-Null
        Start-Sleep -Milliseconds 400
        $openBtn = Find-By $dlg 'Open' $CT::Button
        if (-not $openBtn) { $openBtn = Find-By $dlg 'Abrir' $CT::Button }
        if (-not $openBtn) { throw 'No se encontró el botón Open del diálogo.' }
        Click-Element $openBtn | Out-Null
        $attached = $true
      } else {
        # Respaldo: pegar el archivo desde el portapapeles (WhatsApp lo adjunta al pegar un archivo)
        $editBox = Get-MessageEdit $script:WaWin
        if (-not $editBox) { throw 'No apareció el diálogo de selección de archivo ni la caja de mensaje.' }
        Add-Type -AssemblyName System.Windows.Forms
        $files = New-Object System.Collections.Specialized.StringCollection
        $files.Add($Path) | Out-Null
        [System.Windows.Forms.Clipboard]::SetFileDropList($files)
        $editBox.SetFocus()
        Start-Sleep -Milliseconds 300
        Send-Keys '^v'
        $attached = [bool](Wait-Until -TimeoutMs 8000 { Find-By $script:WaWin 'Send 1 selected' $CT::Button })
      }
      if (-not $attached) { throw 'No se pudo adjuntar el archivo (ni diálogo nativo ni portapapeles).' }
      # Esperar la vista previa y el caption opcional
      $preview = Wait-Until -TimeoutMs 12000 {
        $s = Find-By $script:WaWin 'Send 1 selected' $CT::Button
        if (-not $s) { $s = Find-Prefix $script:WaWin @('Send', 'Enviar') $CT::Button }
        return $s
      }
      if (-not $preview) { throw 'No apareció la vista previa del adjunto.' }
      if ($Caption) {
        $cap = Wait-Until -TimeoutMs 4000 { Find-Prefix $script:WaWin @('Add a caption', 'Añadir comentario', 'Agregar comentario') $CT::Edit }
        if ($cap) { Set-ElementText $cap $Caption | Out-Null }
      }
    }
    if ($DryRun) {
      Send-Keys '{ESC}'
      Start-Sleep -Milliseconds 500
      Write-Output 'DryRun: adjunto descartado (no enviado).'
    } else {
      # El envío final no se reintenta para no duplicar el archivo.
      $send = Find-By $script:WaWin 'Send 1 selected' $CT::Button
      if (-not $send) { $send = Find-Prefix $script:WaWin @('Send', 'Enviar') $CT::Button }
      if (-not $send) { throw 'No se encontró el botón de enviar del adjunto.' }
      Click-Element $send | Out-Null
      Start-Sleep -Milliseconds 800
      Write-Output "Archivo enviado a $To : $Path"
    }
  }
  'searchchat' {
    Invoke-WithRecovery 'buscar dentro del chat' {
      Open-Chat $script:WaWin $To
      Search-InChat $script:WaWin $Text $Limit
    }
  }
  'markread' {
    Invoke-WithRecovery 'marcar como leído' {
      $w = $script:WaWin
      Open-Chat $w $To
      Write-Output "Chat abierto (se marca leído al abrirlo): $To"
      $menu = Find-HeaderButton $w @('Menu', 'Menú', 'More options', 'Más opciones')
      if ($menu) {
        Click-Element $menu | Out-Null
        $item = Wait-Until -TimeoutMs 2500 {
          $i = Find-By $w 'Mark as read' $CT::MenuItem
          if (-not $i) { $i = Find-By $w 'Marcar como leído' $CT::MenuItem }
          return $i
        }
        if ($item) {
          Click-Element $item | Out-Null
          Write-Output 'Menú: "marcar como leído" pulsado.'
        } else {
          $unread = Find-By $w 'Mark as unread' $CT::MenuItem
          if (-not $unread) { $unread = Find-By $w 'Marcar como no leído' $CT::MenuItem }
          Send-Keys '{ESC}'
          if ($unread) { Write-Output 'El chat ya estaba marcado como leído.' }
          else { Write-Output 'No se encontró la opción en el menú (el chat ya queda leído al abrirlo).' }
        }
      } else {
        Write-Output 'No se encontró el menú del header (el chat ya queda leído al abrirlo).'
      }
    }
  }
  'groupinfo' {
    Invoke-WithRecovery 'info del grupo' {
      $w = $script:WaWin
      Open-Chat $w $To
      $hdr = Get-HeaderMainElement $w
      if (-not $hdr) { throw 'No se encontró el encabezado del chat para abrir la info.' }
      Click-Element $hdr | Out-Null
      $rows = Wait-Until -TimeoutMs 8000 {
        $list = @()
        foreach ($t in @($CT::ListItem, $CT::DataItem)) {
          $els = Find-All-By $w $t
          foreach ($e in $els) {
            try {
              $r = $e.Current.BoundingRectangle
              $n = $e.Current.Name
              if (-not $n -or $r.Width -le 0 -or $r.X -lt $chatLeft) { continue }
              $n = ($n -replace '\s+', ' ').Trim()
              $list += [pscustomobject]@{ Name = $n; Y = [int]$r.Y; El = $e }
            } catch { }
          }
        }
        if ($list.Count -gt 0) { return $list } else { return $null }
      }
      $minY = 0
      try {
        $all = $w.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($e in $all) {
          try {
            if ($e.Current.Name -match '(?i)^\d+\s+(participants?|participantes?)$') { $minY = [int]$e.Current.BoundingRectangle.Y; break }
          } catch { }
        }
      } catch { }
      $lines = @()
      if ($rows) {
        $skipRx = '(?i)^(Add participant|Añadir participante|Invite via link|Invitar mediante enlace|Group settings|Ajustes del grupo|Exit group|Salir del grupo|Media|Archivos|Links|Enlaces|Muted|Silenciado|Search|Buscar|Close|Cerrar|Back|Atrás|View all|Ver todo|Notifications|Notificaciones|Starred|Destacados|Stickers|GIF|Polls|Encuestas|Events|Eventos|Contacts|Contactos)'
        $seen = @{}
        foreach ($it in ($rows | Sort-Object Y)) {
          if ($it.Y -lt $minY) { continue }
          if ($it.Name -match $skipRx) { continue }
          if ($seen.ContainsKey($it.Name)) { continue }
          $seen[$it.Name] = 1
          $isAdmin = $false
          if ($it.Name -match '(?i)(group admin|administrador del grupo|\badmin\b)') { $isAdmin = $true }
          if (-not $isAdmin) {
            try {
              $desc = $it.El.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
              foreach ($d in $desc) {
                try { if ($d.Current.Name -match '(?i)admin|administrador') { $isAdmin = $true; break } } catch { }
              }
            } catch { }
          }
          $clean = ($it.Name -replace '(?i),?\s*(group admin|administrador del grupo|admin)\.?', '').Trim()
          $tag = ''
          if ($isAdmin) { $tag = ' [admin]' }
          $lines += "$clean$tag"
          if ($lines.Count -ge 300) { break }
        }
      }
      # Cerrar el panel de info (botón Close/Cerrar dentro del panel o Esc)
      $closeBtn = $null
      try {
        $btns = Find-All-By $w $CT::Button
        foreach ($b in $btns) {
          try {
            $bn = $b.Current.Name
            $br = $b.Current.BoundingRectangle
            if ($br.Width -le 0 -or $br.X -lt $chatLeft) { continue }
            if ($bn -eq 'Close' -or $bn -eq 'Cerrar') { $closeBtn = $b; break }
          } catch { }
        }
      } catch { }
      if ($closeBtn) { try { Click-Element $closeBtn | Out-Null } catch { Send-Keys '{ESC}' } } else { Send-Keys '{ESC}' }
      if (-not $rows) { throw 'No se encontró la lista de participantes (¿es un grupo? ¿se abrió el panel?).' }
      if ($lines.Count -eq 0) { Write-Output '(sin participantes legibles; prueba wa.ps1 dump -To "<grupo>")' }
      $lines | ForEach-Object { Write-Output $_ }
    }
  }
  'reply' {
    if (-not $Text) { throw 'Falta -Text.' }
    Invoke-WithRecovery 'preparar respuesta' {
      Open-Chat $script:WaWin $To
      Open-LastMessageMenu $script:WaWin | Out-Null
      Click-MenuItem $script:WaWin @('Reply', 'Responder')
      $edit = Wait-Until -TimeoutMs 6000 { Get-MessageEdit $script:WaWin }
      if (-not $edit) { throw 'No se encontró la caja de mensaje tras pulsar Responder.' }
      $edit.SetFocus()
      Start-Sleep -Milliseconds 250
      if ($Slow) {
        Type-TextSlow $edit $Text
        Start-Sleep -Milliseconds 1200
      } else {
        Set-ElementText $edit $Text | Out-Null
      }
    }
    if ($DryRun) {
      Send-Keys '{ESC}'
      Send-Keys '{ESC}'
      Write-Output 'DryRun: respuesta no enviada.'
    } else {
      Send-Keys '{ENTER}'
      Start-Sleep -Milliseconds 800
      Write-Output "Respuesta enviada a $To."
    }
  }
  'forward' {
    # Retirado: elegía la primera fila del diálogo sin comprobar quién era.
    throw 'El reenvío solo está disponible con wa_forward (motor Rust), que comprueba el destinatario.'
  }
  'delete' {
    if (-not $ConfirmDelete) { throw 'Borrar un mensaje requiere -ConfirmDelete (confirmación explícita).' }
    if (-not $Text) { throw 'Falta -Text: parte del texto del último mensaje, para no borrar otro por error.' }
    Invoke-WithRecovery 'preparar borrado' {
      $w = $script:WaWin
      Open-Chat $w $To
      $last = Get-LastMessageGroup $w
      if (-not $last -or -not (Normalize-Name $last.Name).Contains((Normalize-Name $Text))) {
        throw "El último mensaje no contiene '$Text': no se borra nada."
      }
      Open-LastMessageMenu $w | Out-Null
      Click-MenuItem $w @('Delete', 'Eliminar')
    }
    # Confirmación: acción irreversible, sin reintento automático.
    $everyone = Wait-Until -TimeoutMs 3000 {
      return (Find-Prefix $script:WaWin @('Delete for everyone', 'Eliminar para todos') $CT::RadioButton)
    }
    if ($everyone) { try { Click-Element $everyone | Out-Null } catch { } }
    $confirm = Wait-Until -TimeoutMs 4000 {
      $b = Find-By $script:WaWin 'Delete' $CT::Button
      if (-not $b) { $b = Find-By $script:WaWin 'Eliminar' $CT::Button }
      return $b
    }
    if (-not $confirm) { throw 'No apareció el diálogo de confirmación de borrado.' }
    Click-Element $confirm | Out-Null
    Start-Sleep -Milliseconds 800
    Write-Output 'Último mensaje borrado.'
  }
  'downloadmedia' {
    Invoke-WithRecovery 'descargar media' {
      $w = $script:WaWin
      Open-Chat $w $To
      $groups = @(Get-MessageGroups $w)
      if ($groups.Count -eq 0) { throw 'No se encontraron mensajes en el chat.' }
      $mediaRx = '(?i)(image|imagen|foto|photo|video|vídeo|audio|document|documento|sticker|gif|archivo|file|pdf|\.jpg|\.jpeg|\.png|\.mp4|\.mp3|\.pdf)'
      $done = $false
      for ($i = $groups.Count - 1; $i -ge 0 -and -not $done; $i--) {
        $g = $groups[$i]
        $isMedia = $g.Name -match $mediaRx
        $img = $null
        $dl = $null
        try {
          $imgs = Find-All-By $g.El $CT::Image
          if ($imgs.Count -gt 0) { $img = $imgs[0]; $isMedia = $true }
        } catch { }
        try {
          $btns = Find-All-By $g.El $CT::Button
          foreach ($b in $btns) {
            $bn = $b.Current.Name
            if ($bn -match '(?i)(download|descargar)') { $dl = $b; break }
          }
        } catch { }
        if (-not $isMedia -and -not $dl) { continue }
        if ($dl) {
          Click-Element $dl | Out-Null
          Write-Output "Descargando media: $($g.Name)"
          $done = $true
          break
        }
        if ($img) {
          Click-Element $img | Out-Null
          Start-Sleep -Milliseconds 900
          $vdl = Wait-Until -TimeoutMs 4000 {
            $b = Find-By $w 'Download' $CT::Button
            if (-not $b) { $b = Find-By $w 'Descargar' $CT::Button }
            return $b
          }
          if ($vdl) {
            Click-Element $vdl | Out-Null
            Write-Output "Descargando media: $($g.Name)"
            $done = $true
          }
          Send-Keys '{ESC}'
          Start-Sleep -Milliseconds 400
        }
      }
      if (-not $done) { throw 'No se encontró un adjunto descargable en los últimos mensajes.' }
    }
  }
  'contactinfo' {
    Invoke-WithRecovery 'info del contacto' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      $hdr = Get-HeaderMainElement $w
      if (-not $hdr) { throw 'No se encontró el encabezado del chat para abrir la ficha.' }
      Click-Element $hdr | Out-Null
      $opened = Wait-Until -TimeoutMs 8000 {
        if (Find-PanelCloseButton $w) { return $true }
        if (Find-Prefix $w @('Contact info', 'Info. del contacto', 'Información del contacto', 'Group info', 'Info. del grupo') $null) { return $true }
        return $false
      }
      if (-not $opened) { throw 'No se abrió la ficha del contacto.' }
      Start-Sleep -Milliseconds 600
      $panel = Get-InfoPanel $w
      $rows = @()
      if ($panel) { $rows = @(Get-PanelRows $panel) } else { $rows = @(Get-PanelRows $w) }
      $skipRx = '(?i)^(Close|Cerrar|Back|Atrás|Search|Buscar|Menu|Menú|More options|Más opciones|Media|Archivos|Links|Enlaces|Starred|Destacados|Notifications|Notificaciones|Mute|Silenciar|Block|Bloquear|Report|Denunciar|Delete chat|Eliminar chat|Export chat|Exportar chat|Clear chat|Vaciar chat|Encryption|Cifrado|Disappearing messages|Mensajes temporales|Add to list|Añadir a la lista|Add to group|Añadir al grupo|View all|Ver todo|Create group with|Crear grupo con|Add participant|Añadir participante)$'
      $seen = @{}
      $name = ''
      $phone = ''
      $about = ''
      foreach ($it in $rows) {
        $n = $it.Name
        if ($n -match $skipRx) { continue }
        if ($seen.ContainsKey($n)) { continue }
        $seen[$n] = 1
        if (-not $phone -and $n -match '^\+?[\d][\d\s\-().]{5,}$') { $phone = $n; continue }
        if (-not $name) { $name = $n; continue }
        if (-not $about) { $about = $n }
      }
      if ($name) { Write-Output "nombre: $name" }
      if ($phone) { Write-Output "teléfono: $phone" }
      if ($about) { Write-Output "info: $about" }
      if (-not $name -and -not $phone -and -not $about) { Write-Output '(ficha sin datos legibles; prueba wa.ps1 dump)' }
      Close-InfoPanel $w
    }
  }
  'archive' {
    Invoke-WithRecovery 'archivar chat' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      $r = Invoke-ChatMenuToggle $w 'archivar' @('Archive chat', 'Archivar chat', 'Archive', 'Archivar') @('Unarchive chat', 'Desarchivar chat', 'Unarchive', 'Desarchivar') (-not $Unarchive)
      $who = $To
      if (-not $who) { $who = '(chat abierto)' }
      if ($r -eq 'unchanged') {
        if ($Unarchive) { Write-Output "Sin cambios: el chat ya estaba desarchivado ($who)." }
        else { Write-Output "Sin cambios: el chat ya estaba archivado ($who)." }
      } else {
        if ($Unarchive) { Write-Output "Chat desarchivado: $who" } else { Write-Output "Chat archivado: $who" }
      }
    }
  }
  'pin' {
    Invoke-WithRecovery 'fijar chat' {
      Ensure-ChatOpen $script:WaWin $To
      $r = Invoke-ChatMenuToggle $script:WaWin 'fijar' @('Pin chat', 'Fijar chat', 'Pin', 'Fijar') @('Unpin chat', 'Desfijar chat', 'Unpin', 'Desfijar') $true
      if ($r -eq 'unchanged') { Write-Output 'Sin cambios: el chat ya estaba fijado.' } else { Write-Output 'Chat fijado.' }
    }
  }
  'unpin' {
    Invoke-WithRecovery 'desfijar chat' {
      Ensure-ChatOpen $script:WaWin $To
      $r = Invoke-ChatMenuToggle $script:WaWin 'desfijar' @('Pin chat', 'Fijar chat', 'Pin', 'Fijar') @('Unpin chat', 'Desfijar chat', 'Unpin', 'Desfijar') $false
      if ($r -eq 'unchanged') { Write-Output 'Sin cambios: el chat ya estaba sin fijar.' } else { Write-Output 'Chat desfijado.' }
    }
  }
  'mute' {
    Invoke-WithRecovery 'silenciar chat' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      $menuBtn = Get-ChatMenuButton $w
      if (-not $menuBtn) { throw 'No se encontró el menú (⋮) del header del chat.' }
      Click-Element $menuBtn | Out-Null
      $item = Wait-Until -TimeoutMs 2500 {
        foreach ($l in @('Mute notifications', 'Mute', 'Silenciar notificaciones', 'Silenciar')) {
          $i = Find-By $w $l $CT::MenuItem
          if ($i) { return $i }
        }
        return $null
      }
      if (-not $item) {
        $un = $null
        foreach ($l in @('Unmute notifications', 'Unmute', 'Reactivar notificaciones', 'Reactivar')) { $un = Find-By $w $l $CT::MenuItem; if ($un) { break } }
        try { Send-Keys '{ESC}' } catch { }
        if ($un) { Write-Output 'Sin cambios: el chat ya estaba silenciado.'; return }
        throw 'El menú del chat no ofrece la opción de silenciar.'
      }
      Click-Element $item | Out-Null
      Start-Sleep -Milliseconds 800
      # Duración, si el diálogo la ofrece (preferencia: siempre)
      foreach ($lbl in @('Always', 'Siempre', '1 week', '1 semana', '8 hours', '8 horas')) {
        $opt = Find-By $w $lbl $CT::RadioButton
        if (-not $opt) { $opt = Find-By $w $lbl $CT::MenuItem }
        if ($opt) { try { Click-Element $opt | Out-Null; Start-Sleep -Milliseconds 250 } catch { }; break }
      }
      # Confirmar si hay botón de silenciar en el diálogo
      foreach ($lbl in @('Mute', 'Silenciar')) {
        $btn = Find-By $w $lbl $CT::Button
        if ($btn) { Click-Element $btn | Out-Null; break }
      }
      Start-Sleep -Milliseconds 500
      Write-Output 'Chat silenciado.'
    }
  }
  'labels' {
    Invoke-WithRecovery 'leer etiquetas' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      $menuBtn = Get-ChatMenuButton $w
      if (-not $menuBtn) { throw 'No se encontró el menú (⋮) del header del chat.' }
      Click-Element $menuBtn | Out-Null
      $labelItem = Wait-Until -TimeoutMs 2500 {
        $items = Find-All-By $w $CT::MenuItem
        foreach ($i in $items) {
          try { if ($i.Current.Name -match '(?i)(label|etiqueta)') { return $i } } catch { }
        }
        return $null
      }
      if (-not $labelItem) {
        Send-Keys '{ESC}'
        Write-Output '(sin etiquetas: el menú del chat no ofrece etiquetas; suelen existir solo en WhatsApp Business)'
        return
      }
      Click-Element $labelItem | Out-Null
      Start-Sleep -Milliseconds 800
      # Leer etiquetas marcadas sin cambiar nada (solo se consulta el estado)
      $marked = @()
      foreach ($t in @($CT::CheckBox, $CT::ListItem, $CT::MenuItem)) {
        $els = Find-All-By $w $t
        foreach ($e in $els) {
          try {
            $n = $e.Current.Name
            $r = $e.Current.BoundingRectangle
            if (-not $n -or $r.Width -le 0 -or $r.X -lt $chatLeft) { continue }
            $on = $false
            $tp = $null
            if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$tp)) {
              if ($tp.Current.ToggleState -eq [System.Windows.Automation.ToggleState]::On) { $on = $true }
            } else {
              $sp = $null
              if ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$sp)) { if ($sp.Current.IsSelected) { $on = $true } }
            }
            if ($on) { $marked += $n }
          } catch { }
        }
      }
      Send-Keys '{ESC}'
      Start-Sleep -Milliseconds 300
      Send-Keys '{ESC}'
      $marked = @($marked | Select-Object -Unique)
      if ($marked.Count -eq 0) { Write-Output '(sin etiquetas marcadas en este chat)' }
      else { $marked | ForEach-Object { Write-Output "etiqueta: $_" } }
    }
  }
  'readreceipts' {
    Invoke-WithRecovery 'leer recibos' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      Start-Sleep -Milliseconds 600
      $groups = @(Get-MessageGroups $w)
      if ($groups.Count -eq 0) { Write-Output '(sin mensajes visibles)'; return }
      $lastMsg = $null
      for ($i = $groups.Count - 1; $i -ge 0; $i--) {
        if ($groups[$i].Name -notmatch $script:StatusRx) { $lastMsg = $groups[$i]; break }
      }
      if (-not $lastMsg) { Write-Output '(no se encontró un mensaje del que leer el recibo)'; return }
      $raw = @()
      foreach ($g in $groups) {
        if ($g.Y -lt ($lastMsg.Y - 30)) { continue }
        if ($g.Name -match $script:StatusRx) { $raw += $g.Name }
      }
      # Buscar también marcas de verificación dentro del último mensaje
      try {
        $desc = $lastMsg.El.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($d in $desc) {
          try {
            $dn = $d.Current.Name
            if ($dn -and $dn -match '[✓✔]') { $raw += $dn }
          } catch { }
        }
      } catch { }
      $raw = @($raw | Select-Object -Unique)
      Write-Output "último mensaje: $($lastMsg.Name)"
      if ($raw.Count -eq 0) {
        Write-Output 'recibo: (no visible: puede ser un mensaje recibido o aún no enviado)'
        return
      }
      Write-Output "recibo: $($raw -join ' / ')"
      $state = $raw[0]
      if ($state -match '(?i)^(sent|enviado)$') { Write-Output 'estado: ✓ enviado (un check)' }
      elseif ($state -match '(?i)^(delivered|entregado)$') { Write-Output 'estado: ✓✓ entregado (doble check gris)' }
      elseif ($state -match '(?i)^(read|seen|leído)$') { Write-Output 'estado: ✓✓ azul (leído)' }
      else { Write-Output "estado: $state" }
    }
  }
  'blockcontact' {
    if (-not $ConfirmBlock) { throw 'Bloquear un contacto requiere -ConfirmBlock (confirmación explícita).' }
    Invoke-WithRecovery 'bloquear contacto' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      $menuBtn = Get-ChatMenuButton $w
      if (-not $menuBtn) { throw 'No se encontró el menú (⋮) del header del chat.' }
      Click-Element $menuBtn | Out-Null
      $item = Wait-Until -TimeoutMs 2500 {
        foreach ($l in @('Block', 'Bloquear')) { $i = Find-By $w $l $CT::MenuItem; if ($i) { return $i } }
        return $null
      }
      if (-not $item) {
        $opp = $null
        foreach ($l in @('Unblock', 'Desbloquear')) { $opp = Find-By $w $l $CT::MenuItem; if ($opp) { break } }
        try { Send-Keys '{ESC}' } catch { }
        if ($opp) { Write-Output 'Sin cambios: el contacto ya estaba bloqueado.'; return }
        throw 'El menú del chat no ofrece la opción de bloquear.'
      }
      Click-Element $item | Out-Null
      Start-Sleep -Milliseconds 600
      $confirm = Wait-Until -TimeoutMs 4000 {
        $b = Find-By $w 'Block' $CT::Button
        if (-not $b) { $b = Find-By $w 'Bloquear' $CT::Button }
        if (-not $b) { $b = Find-Prefix $w @('Block', 'Bloquear') $CT::Button }
        return $b
      }
      $who = $To
      if (-not $who) { $who = '(chat abierto)' }
      if ($confirm) {
        Click-Element $confirm | Out-Null
        Start-Sleep -Milliseconds 700
        Write-Output "Contacto bloqueado: $who"
      } else {
        Write-Output "Se pulsó 'Bloquear' pero no apareció el diálogo de confirmación; revisa el estado en WhatsApp."
      }
    }
  }
  'history' {
    Invoke-WithRecovery 'leer historial' {
      $w = $script:WaWin
      Open-Chat $w $To
      $pages = $Scroll
      if ($pages -le 0) { $pages = 3 }
      Scroll-ChatUp $w $pages | Out-Null
      Start-Sleep -Milliseconds 900
      $ordered = @(Get-ReadableMessages $w)
      if ($ordered.Count -eq 0) {
        Write-Output '(sin mensajes visibles legibles; prueba más páginas con -Scroll)'
      } else {
        $max = $Limit
        if ($max -le 0) { $max = 100 }
        $ordered | Select-Object -First $max | ForEach-Object {
          $line = $_.Name
          if ($_.Status) { $line = "$line  [recibo: $($_.Status)]" }
          Write-Output $line
        }
      }
    }
  }
  'selectchat' {
    Invoke-WithRecovery 'seleccionar chat' {
      if (-not $To) { throw 'Falta -To (nombre del chat a seleccionar).' }
      $w = $script:WaWin
      # Lista de chats: el List más a la izquierda de la ventana
      $list = Wait-Until -TimeoutMs 3000 {
        $lists = Find-All-By $w $CT::List
        $best = $null
        $bestX = 99999
        foreach ($l in $lists) {
          try {
            $r = $l.Current.BoundingRectangle
            if ($r.Width -le 0) { continue }
            if ([int]$r.X -lt $bestX) { $best = $l; $bestX = [int]$r.X }
          } catch { }
        }
        return $best
      }
      $findRow = {
        $scope = $list
        if (-not $scope) { $scope = $w }
        foreach ($t in @($CT::DataItem, $CT::ListItem)) {
          $rows = Find-All-By $scope $t
          foreach ($r in $rows) {
            try {
              $rr = $r.Current.BoundingRectangle
              if ($rr.Width -le 0) { continue }
              if (-not $list -and $rr.X -gt 450) { continue }
              if (Test-ChatRow $r.Current.Name $To) { return $r }
            } catch { }
          }
        }
        return $null
      }
      $row = Wait-Until -TimeoutMs 4000 $findRow
      if (-not $row) {
        $search = Get-SearchEdit $w
        if ($search) {
          Set-SearchText $search $To
          $row = Wait-Until -TimeoutMs 5000 $findRow
          Set-SearchText $search ''
          Start-Sleep -Milliseconds 400
        }
      }
      if (-not $row) { throw "No se encontró el chat '$To' en la lista." }
      $name = ''
      try { $name = $row.Current.Name } catch { }
      $sel = $null
      if ($row.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$sel)) {
        $sel.Select()
        Write-Output "Chat seleccionado (sin abrir): $name"
      } else {
        $row.SetFocus()
        Write-Output "Chat enfocado (sin abrir; la lista no soporta selección UIA): $name"
      }
    }
  }
  'typing' {
    if (-not $Text) { throw 'Falta -Text.' }
    Invoke-WithRecovery 'escribir despacio' {
      $w = $script:WaWin
      Ensure-ChatOpen $w $To
      $edit = Wait-Until -TimeoutMs 8000 { Get-MessageEdit $w }
      if (-not $edit) { throw 'No se encontró la caja de mensaje.' }
      Type-TextSlow $edit $Text
    }
    $who = $To
    if (-not $who) { $who = 'el chat abierto' }
    Write-Output "Texto escrito lentamente (sin enviar) en $who."
  }
}
