# Gera os quadros da logo em caracteres do instalador (prunkie-frames.txt) e o fundo da lateral (sidebar.bmp).
# Mesma grade e mesma animação de src/glyphlogo.ts: cada caractere pisca como ruído e assenta no lugar.
# Rodar de novo só se a logo mudar:  powershell -File src-tauri\installer\gerar-frames.ps1
$ErrorActionPreference = 'Stop'
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path

$BIG = @(
  "      kkakk                      kkakk      ",
  "      kkakk     kkkkkkkkkkkk     kkakk      ",
  "         kkkkkkwwwwwwwwwwwwwwkkkkkk         ",
  "         kkwwwwwwwwwwwwwwwwwwwwwwkkk        ",
  "       kkwwwwwwwwwwwwwwwwwwwwwwwwwwwk       ",
  "      kwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwkk     ",
  "     kwwwwwwaaaaawwwwwwwwwwaaaaaawwwwwk     ",
  "    kkwwwwwwwwaawwwwwwwwwwwwaawwwwwwwwkk    ",
  " kkwkwwwwwwaaaaaaaawwwwwwaaaaaaaawwwwwwkwkk ",
  " kwwkwwwwwwaakkkkkaawwwwaaakkkkkaawwwwwkwwk ",
  " kwwkkwwwwwaakkkkkaawwwwwaakkkkkawwwwwwkwwk ",
  " kwwkkwwwwwwaaaaaawwwwwwwwaaaaaawwwwwwkkwwk ",
  "  kkkkwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwkkkk  ",
  "     kkwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwkk     ",
  "      kkwwwwwwwwkkkkkkkkkkkkwwwwwwwwwk      ",
  "       kkwwwwwwwwwwwwwwwwwwwwwwwwwwkk       ",
  "         kkwwwwwwwwwwwwwwwwwwwwwwkk         ",
  "            kkkkwwwwwwwwwwwwkkkkk           ",
  "                  kkkkkkkk                  "
)
$W = ($BIG | Measure-Object -Property Length -Maximum).Maximum
$rows = $BIG | ForEach-Object { $_.PadRight($W) }
$GLYPH = @{ 'k' = '#'; 'w' = ':'; 'a' = '@' }
$NOISE = '01<>/\[]{}*+=~$%&?'
$FORM = 26; $SCRAMBLE = 3
$rnd = New-Object System.Random 7

# Hora de cada célula entrar (0..1), sorteada uma vez.
$at = @{}
for ($r = 0; $r -lt $rows.Count; $r++) { for ($c = 0; $c -lt $W; $c++) { if ($rows[$r][$c] -ne ' ') { $at["$r,$c"] = $rnd.NextDouble() } } }

$out = New-Object System.Text.StringBuilder
function Add-Frame([int]$s, [bool]$done) {
  $amber = New-Object System.Collections.Generic.List[int]
  for ($r = 0; $r -lt $rows.Count; $r++) {
    $line = New-Object System.Text.StringBuilder
    for ($c = 0; $c -lt $W; $c++) {
      $k = [string]$rows[$r][$c]
      if ($k -eq ' ') { [void]$line.Append(' '); continue }
      $start = $at["$r,$c"] * $FORM
      $state = if ($done) { 'on' } elseif ($s -lt $start) { 'off' } elseif ($s -lt $start + $SCRAMBLE) { 'hot' } else { 'on' }
      switch ($state) {
        'off' { [void]$line.Append(' ') }
        'hot' { [void]$line.Append($NOISE[$rnd.Next($NOISE.Length)]); $amber.Add($r * ($W + 1) + $c) }
        'on'  { [void]$line.Append($GLYPH[$k]); if ($k -eq 'a') { $amber.Add($r * ($W + 1) + $c) } }
      }
    }
    [void]$out.Append($line.ToString()).Append("`r`n")
  }
  # Trechos em âmbar como pares início/tamanho (o RichEdit conta cada quebra de linha como 1 caractere).
  $runs = New-Object System.Collections.Generic.List[int[]]
  foreach ($i in ($amber | Sort-Object)) {
    if ($runs.Count -and $runs[$runs.Count - 1][0] + $runs[$runs.Count - 1][1] -eq $i) { $runs[$runs.Count - 1][1]++ } else { $runs.Add(@($i, 1)) }
  }
  [void]$out.Append("$($runs.Count)`r`n")
  foreach ($x in $runs) { [void]$out.Append("$($x[0])`r`n$($x[1])`r`n") }
}
for ($s = 0; $s -lt $FORM + $SCRAMBLE; $s++) { Add-Frame $s $false }
Add-Frame 0 $true
[IO.File]::WriteAllText("$dir\prunkie-frames.txt", $out.ToString(), (New-Object System.Text.ASCIIEncoding))

# Lateral: cor lisa do fundo do app. Esticada pelo Windows continua nítida (não há desenho para borrar).
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap 164, 314, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
$g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::FromArgb(0x0d, 0x0e, 0x10)); $g.Dispose()
$bmp.Save("$dir\sidebar.bmp", [System.Drawing.Imaging.ImageFormat]::Bmp); $bmp.Dispose()
"ok: $($rows.Count) linhas x $W colunas, $($FORM + $SCRAMBLE + 1) quadros"
