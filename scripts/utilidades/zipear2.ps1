$origen = "C:\Users\zota\Documents\STUDIO\Catalogo_Rust\dist"
$destino = "C:\Users\zota\Documents\STUDIO\Catalogo_Rust\dist\Catalogo_Premium_0.3.80.zip"
if (Test-Path $destino) { Remove-Item $destino -Force }
Compress-Archive -Path (Join-Path $origen "Catalogo.exe"), (Join-Path $origen "Catalogo.sig") -DestinationPath $destino -CompressionLevel Optimal
Write-Output ("tamano " + [math]::Round((Get-Item $destino).Length / 1MB, 2) + " MB")
