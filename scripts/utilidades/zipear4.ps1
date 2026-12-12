$d = "C:\Users\zota\Documents\STUDIO\Catalogo_Rust\dist"
$simple = Join-Path $d "Catalogo_Premium_0.3.82.zip"
$completo = Join-Path $d "Catalogo_Premium_0.3.82_completo.zip"
foreach ($z in @($simple, $completo)) { if (Test-Path $z) { Remove-Item $z -Force } }
Compress-Archive -Path (Join-Path $d "Catalogo.exe"), (Join-Path $d "Catalogo.sig") -DestinationPath $simple -CompressionLevel Optimal
Compress-Archive -Path (Join-Path $d "Catalogo.exe"), (Join-Path $d "Catalogo.sig"), (Join-Path $d "Catalogo.apk"), (Join-Path $d "GeneradorLicencias.apk"), (Join-Path $d "GeneradorLicencias.exe"), (Join-Path $d "LEEME.txt") -DestinationPath $completo -CompressionLevel Optimal
Write-Output ("simple " + [math]::Round((Get-Item $simple).Length / 1MB, 2) + " MB / completo " + [math]::Round((Get-Item $completo).Length / 1MB, 2) + " MB")
