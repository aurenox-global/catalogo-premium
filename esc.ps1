$w = New-Object -ComObject WScript.Shell
Start-Sleep -Milliseconds 300
$w.SendKeys('{ESC}')
Write-Output "esc"
