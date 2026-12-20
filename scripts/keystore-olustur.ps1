# Kalkan DPI - release imza anahtarı (keystore) oluşturur ve GitHub secret için base64 metnini hazırlar.
# Kullanım (PowerShell):  powershell -ExecutionPolicy Bypass -File scripts\keystore-olustur.ps1
# Anahtar repo DIŞINA, kullanıcı klasörüne kaydedilir. Bu dosyayı ve şifreleri ASLA kaybetme ve GitHub'a yükleme.

$ErrorActionPreference = "Stop"

function Find-Keytool {
    $candidates = @()
    if ($env:JAVA_HOME) { $candidates += Join-Path $env:JAVA_HOME "bin\keytool.exe" }
    $candidates += "C:\Program Files\Android\Android Studio\jbr\bin\keytool.exe"
    foreach ($dir in @("$env:USERPROFILE\.jdks", "$env:USERPROFILE\.toolchains")) {
        if (Test-Path $dir) {
            $candidates += Get-ChildItem $dir -Recurse -Filter keytool.exe -ErrorAction SilentlyContinue |
                Select-Object -ExpandProperty FullName
        }
    }
    $onPath = Get-Command keytool.exe -ErrorAction SilentlyContinue
    if ($onPath) { $candidates += $onPath.Source }
    foreach ($c in $candidates) { if ($c -and (Test-Path $c)) { return $c } }
    throw "keytool bulunamadı. Android Studio veya bir JDK kurulu olmalı."
}

function Read-Plain([string]$prompt) {
    $secure = Read-Host $prompt -AsSecureString
    $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
    try { return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr) }
    finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr) }
}

$keytool = Find-Keytool
Write-Host "keytool: $keytool"

$outDir = Join-Path $env:USERPROFILE "kalkan-keystore"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$keystore = Join-Path $outDir "kalkan-release.jks"
if (Test-Path $keystore) {
    throw "$keystore zaten var. Üzerine yazmıyorum (eski anahtarla imzalı sürümler güncellenemez hale gelir)."
}

$alias = Read-Host "Anahtar takma adı (alias) [kalkan]"
if ([string]::IsNullOrWhiteSpace($alias)) { $alias = "kalkan" }
$storePass = Read-Plain "Keystore şifresi (en az 6 karakter)"
$storePass2 = Read-Plain "Keystore şifresi (tekrar)"
if ($storePass -ne $storePass2) { throw "Şifreler eşleşmiyor." }
if ($storePass.Length -lt 6) { throw "Şifre en az 6 karakter olmalı." }
$name = Read-Host "Sertifikada görünecek ad (ör. Abdurrahman Erdem)"
if ([string]::IsNullOrWhiteSpace($name)) { $name = "Kalkan DPI" }

# PKCS12 keystore'da anahtar şifresi keystore şifresiyle aynı olur.
& $keytool -genkeypair -v `
    -keystore $keystore -storetype PKCS12 `
    -alias $alias -keyalg RSA -keysize 4096 -validity 10000 `
    -storepass $storePass -keypass $storePass `
    -dname "CN=$name, O=Kalkan DPI, C=TR"
if ($LASTEXITCODE -ne 0) { throw "keytool hata verdi." }

$b64Path = Join-Path $outDir "keystore-base64.txt"
[Convert]::ToBase64String([IO.File]::ReadAllBytes($keystore)) | Set-Content -NoNewline -Encoding ascii $b64Path
Get-Content $b64Path -Raw | Set-Clipboard

Write-Host ""
Write-Host "Tamam. Keystore: $keystore" -ForegroundColor Green
Write-Host "Base64 metni panoya kopyalandı ve şuraya da yazıldı: $b64Path"
Write-Host ""
Write-Host "GitHub > repo > Settings > Secrets and variables > Actions > New repository secret:"
Write-Host "  KEYSTORE_BASE64   = (panodaki metin)"
Write-Host "  KEYSTORE_PASSWORD = (girdiğin şifre)"
Write-Host "  KEY_ALIAS         = $alias"
Write-Host "  KEY_PASSWORD      = (aynı şifre)"
Write-Host ""
Write-Host "Secret'ları ekledikten sonra keystore-base64.txt dosyasını silebilirsin."
Write-Host "kalkan-release.jks dosyasını ve şifreyi güvenli bir yere YEDEKLE (ör. şifreli USB / parola yöneticisi)."
