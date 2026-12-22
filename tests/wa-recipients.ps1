# Comprueba Test-SameRecipient y Test-ChatRow de wa.ps1 con los casos compartidos, sin
# abrir WhatsApp: extrae solo esas funciones del script.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$tokens = $null; $errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'wa.ps1'), [ref]$tokens, [ref]$errors)
foreach ($name in 'Get-NameWords', 'Test-SameRecipient', 'Test-ChatRow') {
  $fn = $ast.Find({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name }.GetNewClosure(), $true)
  if (-not $fn) { throw "Falta la función $name en wa.ps1" }
  . ([scriptblock]::Create($fn.Extent.Text))
}
$cases = Get-Content (Join-Path $PSScriptRoot 'fixtures/recipients.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$total = 0; $failed = 0
foreach ($set in @(@('sameRecipient', 'Test-SameRecipient'), @('chatRow', 'Test-ChatRow'))) {
  foreach ($c in $cases.($set[0])) {
    $total++
    $got = & $set[1] $c[0] $c[1]
    if ($got -isnot [bool] -or $got -ne $c[2]) { $failed++; Write-Host "FALLA $($set[1]) '$($c[0])' / '$($c[1])': $got" }
  }
}
if ($failed -or $total -lt 20) { Write-Error "wa.ps1: $failed de $total casos fallan"; exit 1 }
Write-Host "wa.ps1: $total casos de destinatario OK"
