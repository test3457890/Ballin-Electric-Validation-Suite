param(
    [switch]$Download,
    [string]$Tag,
    [string]$Destination = (Get-Location).Path
)

$ErrorActionPreference = 'Stop'
$repository = 'test3457890/Ballin-Electric-Validation-Suite'
$api = "https://api.github.com/repos/$repository/releases"
$headers = @{ 'User-Agent' = 'BE-Validation-Preview-Downloader'; Accept = 'application/vnd.github+json' }
$tagPattern = '^v[0-9]+\.[0-9]+\.[0-9]+-[0-9A-Za-z]+(?:[.-][0-9A-Za-z]+)*$'

if ($Tag -and $Tag -cnotmatch $tagPattern) { throw 'Enter a prerelease tag such as v0.1.0-alpha.' }
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
if ($Tag) {
    $releases = @(Invoke-RestMethod -Uri "$api/tags/$Tag" -Headers $headers -TimeoutSec 15)
} else {
    $releases = @(Invoke-RestMethod -Uri "${api}?per_page=25" -Headers $headers -TimeoutSec 15)
}
$preview = $releases | Where-Object {
    $releaseTag = $_.tag_name
    $filename = "BE-Validation-$releaseTag-windows-x64-portable.zip"
    $_.prerelease -and -not $_.draft -and $releaseTag -cmatch $tagPattern -and
        $_.assets.name -ccontains $filename -and $_.assets.name -ccontains "$filename.sha256"
} | Sort-Object -Property published_at -Descending | Select-Object -First 1

if (-not $preview) { throw 'No published Windows preview with a corresponding checksum was found.' }
$tagName = $preview.tag_name
$name = "BE-Validation-$tagName-windows-x64-portable.zip"
$url = "https://github.com/$repository/releases/download/$tagName/$name"
$zipAsset = @($preview.assets | Where-Object name -CEQ $name)
$hashAsset = @($preview.assets | Where-Object name -CEQ "$name.sha256")
if ($zipAsset.Count -ne 1 -or $hashAsset.Count -ne 1 -or
    $zipAsset[0].browser_download_url -cne $url -or $hashAsset[0].browser_download_url -cne "$url.sha256") {
    throw 'GitHub returned unexpected preview asset locations.'
}
Write-Host "Windows x64 preview: $tagName (unsigned development build)"
Write-Host "Release: https://github.com/$repository/releases/tag/$tagName"
if (-not $Download) {
    Write-Host 'Use -Download to save and verify the ZIP.'
    return
}

$folder = Get-Item -LiteralPath $Destination
if (-not ($folder -is [IO.DirectoryInfo])) { throw 'Choose an existing destination directory.' }
$final = Join-Path $folder.FullName $name
if (Test-Path -LiteralPath $final) { throw "This preview already exists: $final" }
$nonce = [guid]::NewGuid().ToString('N')
$partial = Join-Path $folder.FullName (".$nonce.zip.part")
$checksum = Join-Path $folder.FullName (".$nonce.sha256.part")
$ProgressPreference = 'SilentlyContinue'
try {
    Invoke-WebRequest -UseBasicParsing -Uri "$url.sha256" -OutFile $checksum -TimeoutSec 20
    $entry = [IO.File]::ReadAllText($checksum).Trim()
    $pattern = '^([a-fA-F0-9]{64})[ \t]+\*?' + [regex]::Escape($name) + '$'
    $match = [regex]::Match($entry, $pattern)
    if (-not $match.Success) { throw 'The checksum file does not identify the selected Windows ZIP.' }

    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $partial -TimeoutSec 180
    $stream = [IO.File]::OpenRead($partial)
    $sha256 = [Security.Cryptography.SHA256]::Create()
    try { $actual = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '') }
    finally { $sha256.Dispose(); $stream.Dispose() }
    if ($actual -ne $match.Groups[1].Value) { throw 'Downloaded ZIP failed the SHA-256 check.' }

    [IO.File]::Move($partial, $final)
    Write-Host "Verified download: $final"
} finally {
    foreach ($file in $partial, $checksum) {
        if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) }
    }
}
