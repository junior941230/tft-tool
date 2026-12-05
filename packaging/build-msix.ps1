<#
  打包成 MSIX（Microsoft Store 上架用）。

  本機測試（開發人員模式，不需要簽章）：
    powershell -ExecutionPolicy Bypass -File packaging\build-msix.ps1 -Install

  上架用（值從 Partner Center 的「產品身分識別」頁面複製）：
    powershell -ExecutionPolicy Bypass -File packaging\build-msix.ps1 `
      -IdentityName "12345Name.TFT" -Publisher "CN=XXXXXXXX-XXXX-..." `
      -PublisherDisplayName "你的發行者名稱" -DisplayName "保留的應用程式名稱"

  輸出：target\msix\tft-tool_<版本>_x64.msix（上傳到 Partner Center，商店會幫忙簽章）
#>
param(
    [string]$IdentityName = "TftTool.Dev",
    [string]$Publisher = "CN=TftToolDev",
    [string]$PublisherDisplayName = "TFT Tool Dev",
    [string]$DisplayName = "TFT 統計",
    [switch]$Install,
    [switch]$NoBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Windows SDK 工具（取最新版）
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*" -Directory |
    Sort-Object { [version]$_.Name } -Descending |
    Where-Object { Test-Path "$($_.FullName)\x64\makeappx.exe" } | Select-Object -First 1
if (-not $sdk) { throw "找不到 Windows SDK（makeappx.exe）" }
$makeappx = "$($sdk.FullName)\x64\makeappx.exe"
$makepri = "$($sdk.FullName)\x64\makepri.exe"

if (-not $NoBuild) {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失敗" }
}

# 版本：Cargo.toml 的 0.1.2 → 0.1.2.0（商店規定第四段必須是 0）
$ver = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$msixVer = "$ver.0"

$out = Join-Path $root "target\msix"
$layout = Join-Path $out "layout"
if (Test-Path $layout) { Remove-Item -Recurse -Force $layout }
New-Item -ItemType Directory -Force "$layout\Assets" | Out-Null

Copy-Item "target\release\tft-tool.exe" $layout
Get-ChildItem "packaging\Assets\*.png" | Where-Object { $_.Name -ne "StoreListing300.png" } |
    Copy-Item -Destination "$layout\Assets"

$manifest = [IO.File]::ReadAllText("$root\packaging\AppxManifest.xml")
$manifest = $manifest.Replace("{{IDENTITY_NAME}}", $IdentityName).Replace("{{PUBLISHER}}", $Publisher)
$manifest = $manifest.Replace("{{PUBLISHER_DISPLAY_NAME}}", $PublisherDisplayName).Replace("{{DISPLAY_NAME}}", $DisplayName)
$manifest = $manifest.Replace("{{VERSION}}", $msixVer)
[IO.File]::WriteAllText("$layout\AppxManifest.xml", $manifest, (New-Object Text.UTF8Encoding $false))

# resources.pri：讓 Windows 依螢幕縮放挑選 scale-100 / scale-200 等圖示
$priconfig = Join-Path $out "priconfig.xml"
& $makepri createconfig /cf $priconfig /dq zh-TW /o | Out-Null
# 拿掉自動拆分資源套件的設定：單一 MSIX 只要一個 resources.pri
$cfg = [IO.File]::ReadAllText($priconfig) -replace '(?s)<packaging>.*?</packaging>', ''
[IO.File]::WriteAllText($priconfig, $cfg, (New-Object Text.UTF8Encoding $false))
& $makepri new /pr $layout /cf $priconfig /of "$layout\resources.pri" /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri 失敗" }

$msix = Join-Path $out "tft-tool_${msixVer}_x64.msix"
& $makeappx pack /d $layout /p $msix /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makeappx 失敗" }
"已產生 $msix（$([math]::Round((Get-Item $msix).Length / 1MB, 1)) MB）"

if ($Install) {
    # 開發人員模式下直接註冊資料夾，不需要簽章
    Get-AppxPackage -Name $IdentityName | Remove-AppxPackage
    Add-AppxPackage -Register "$layout\AppxManifest.xml"
    "已安裝測試版，可以從開始功能表開啟「$DisplayName」"
}
