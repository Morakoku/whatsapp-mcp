# Comprueba las funciones puras de wa.ps1 (destinatario, ventana, posición, escritura) sin
# abrir WhatsApp: extrae solo esas funciones del script.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$tokens = $null; $errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'wa.ps1'), [ref]$tokens, [ref]$errors)
foreach ($name in 'Get-NameWords', 'Test-SameRecipient', 'Test-ChatRow', 'Get-WaWindowRank', 'Get-ChatAreaLeft', 'ConvertTo-SendKeys') {
  $fn = $ast.Find({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name }.GetNewClosure(), $true)
  if (-not $fn) { throw "Falta la función $name en wa.ps1" }
  . ([scriptblock]::Create($fn.Extent.Text))
}
$cases = Get-Content (Join-Path $PSScriptRoot 'fixtures/recipients.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$total = 0; $failed = 0
foreach ($set in @(@('sameRecipient', 'Test-SameRecipient'), @('chatRow', 'Test-ChatRow', 'Get-WaWindowRank', 'Get-ChatAreaLeft', 'ConvertTo-SendKeys'))) {
  foreach ($c in $cases.($set[0])) {
    $total++
    $got = & $set[1] $c[0] $c[1]
    if ($got -isnot [bool] -or $got -ne $c[2]) { $failed++; Write-Host "FALLA $($set[1]) '$($c[0])' / '$($c[1])': $got" }
  }
}
function Test-Value($What, $Got, $Want) {
  $script:total++
  if ("$Got" -cne "$Want") { $script:failed++; Write-Host "FALLA $What`: '$Got' (se esperaba '$Want')" }
}
Test-Value 'ventana de la app' (Get-WaWindowRank 'WhatsApp.Root' 'WhatsApp') 1
Test-Value 'pestaña de WhatsApp' (Get-WaWindowRank 'chrome' '(3) WhatsApp') 4
Test-Value 'artículo en el navegador' (Get-WaWindowRank 'chrome' 'Usar WhatsApp - Google Chrome') -1
Test-Value 'documento' (Get-WaWindowRank 'WINWORD' 'WhatsApp.docx - Word') -1
$row = [pscustomobject]@{ X = 1984; Width = 536 }
Test-Value 'chat tras la lista' (Get-ChatAreaLeft 1920 1920 1 @($row)) 2520
Test-Value 'chat sin lista' (Get-ChatAreaLeft 1920 1920 1 @()) 2270
Test-Value 'saltos de línea' (ConvertTo-SendKeys "a+b`r`n`nc`td") 'a{+}b+{ENTER}+{ENTER}c d'

if ($failed -or $total -lt 20) { Write-Error "wa.ps1: $failed de $total casos fallan"; exit 1 }
Write-Host "wa.ps1: $total casos OK"
