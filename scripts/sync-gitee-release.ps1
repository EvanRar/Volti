param(
    [Parameter(Mandatory = $true)]
    [string]$Tag,
    [string]$DistDir = "dist",
    [string]$Owner = "Evanr5",
    [string]$Repo = "Volti"
)

$ErrorActionPreference = "Stop"

$token = $env:GITEE_TOKEN
if ([string]::IsNullOrWhiteSpace($token)) {
    Write-Host "GITEE_TOKEN is empty; skipping Gitee Releases mirror."
    exit 0
}
$token = $token.Trim()

function Sanitize-Message([string]$Text) {
    if ([string]::IsNullOrEmpty($Text)) { return "" }
    return $Text.Replace($token, "***")
}

function Invoke-GiteeCurl {
    param(
        [string]$Method,
        [string]$Url,
        [string]$JsonBody = "",
        [string]$UploadFile = "",
        [int]$MaxAttempts = 4
    )
    $lastResult = $null
    for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
        $respTmp = [System.IO.Path]::GetTempFileName()
        $bodyTmp = $null
        try {
            $argsList = @(
                "-sS", "--http1.1", "--tlsv1.2",
                "--connect-timeout", "30",
                "--max-time", "300",
                "-X", $Method,
                "-o", $respTmp,
                "-w", "%{http_code}"
            )
            if (-not [string]::IsNullOrEmpty($JsonBody)) {
                $bodyTmp = [System.IO.Path]::GetTempFileName()
                $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
                [System.IO.File]::WriteAllBytes($bodyTmp, $utf8NoBom.GetBytes($JsonBody))
                $argsList += @("-H", "Content-Type: application/json; charset=utf-8", "--data-binary", "@$bodyTmp")
            } elseif (-not [string]::IsNullOrEmpty($UploadFile)) {
                $argsList += @("-H", "Expect:", "-F", "access_token=$token", "-F", "file=@$UploadFile")
            }
            $argsList += $Url

            $httpCode = (& curl.exe @argsList 2>&1) | Out-String
            $curlExit = $LASTEXITCODE
            $respText = ""
            if (Test-Path $respTmp) {
                $respText = [System.IO.File]::ReadAllText($respTmp, [System.Text.Encoding]::UTF8)
            }
            $status = $httpCode.Trim()
            $lastResult = [PSCustomObject]@{
                ExitCode = $curlExit
                Status   = $status
                Body     = (Sanitize-Message $respText)
            }

            $isTransient = ($curlExit -ne 0) -or ($status -eq "429") -or ($status -match "^5\d\d$") -or (-not ($status -match "^[1-4]\d\d$"))
            if (-not $isTransient -or $attempt -ge $MaxAttempts) {
                return $lastResult
            }

            $delaySecs = [int](3 * [Math]::Pow(2, $attempt - 1))
            Write-Warning ("Gitee API transient failure (attempt {0}/{1}, exit={2}, status={3}); retrying in {4}s..." -f $attempt, $MaxAttempts, $curlExit, (Sanitize-Message $status), $delaySecs)
            Start-Sleep -Seconds $delaySecs
        } finally {
            if ($bodyTmp -and (Test-Path $bodyTmp)) { Remove-Item $bodyTmp -Force -ErrorAction SilentlyContinue }
            if (Test-Path $respTmp) { Remove-Item $respTmp -Force -ErrorAction SilentlyContinue }
        }
    }
    return $lastResult
}

function Invoke-GiteeGitPush {
    param(
        [string]$RemoteUrl,
        [string]$RefSpec,
        [int]$MaxAttempts = 3
    )
    $lastOut = ""
    for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
        $lastOut = (& git -c credential.helper= -c core.askPass= push --force $RemoteUrl $RefSpec 2>&1) | Out-String
        if ($LASTEXITCODE -eq 0) {
            return
        }
        if ($attempt -ge $MaxAttempts) {
            throw "git push $RefSpec to Gitee failed: $(Sanitize-Message $lastOut)"
        }
        $delaySecs = [int](3 * [Math]::Pow(2, $attempt - 1))
        Write-Warning ("Gitee git push transient failure for $RefSpec (attempt {0}/{1}); retrying in {2}s..." -f $attempt, $MaxAttempts, $delaySecs)
        Start-Sleep -Seconds $delaySecs
    }
}

Write-Host "Mirroring branch 'main' and tag '$Tag' to Gitee ($Owner/$Repo)..."
$remoteUrl = "https://Evanr5:${token}@gitee.com/${Owner}/${Repo}.git"

Invoke-GiteeGitPush -RemoteUrl $remoteUrl -RefSpec "HEAD:main"
Invoke-GiteeGitPush -RemoteUrl $remoteUrl -RefSpec "refs/tags/${Tag}"

$baseApi = "https://gitee.com/api/v5/repos/$Owner/$Repo"
$encodedTag = [System.Uri]::EscapeDataString($Tag)

Write-Host "Checking existing Gitee release for tag '$Tag'..."
$existing = Invoke-GiteeCurl -Method "GET" -Url "$baseApi/releases/tags/${encodedTag}?access_token=$token"
if ($existing.ExitCode -eq 0 -and $existing.Status -eq "200") {
    $existingObj = $existing.Body | ConvertFrom-Json
    if ($existingObj.id) {
        Write-Host "Removing previous Gitee release id=$($existingObj.id)..."
        $del = Invoke-GiteeCurl -Method "DELETE" -Url "$baseApi/releases/$($existingObj.id)?access_token=$token"
        if ($del.ExitCode -ne 0 -or ($del.Status -notmatch "^2\d\d$")) {
            throw "Failed to delete existing Gitee release (HTTP $($del.Status)): $($del.Body)"
        }
    }
}

$verNum = $Tag.TrimStart('v')
$changelogSection = ""
$changelogPath = Join-Path (Split-Path -Parent $PSScriptRoot) "CHANGELOG.md"
if (Test-Path $changelogPath) {
    $clRaw = Get-Content $changelogPath -Raw -Encoding UTF8
    $escapedVer = [regex]::Escape($verNum)
    if ($clRaw -match "(?ms)^## \[$escapedVer\][^\r\n]*\r?\n(.*?)(?=^## \[|\z)") {
        $changelogSection = "`n### 更新内容`n" + $Matches[1].Trim() + "`n"
    }
}

$releaseNotes = @"
## Volti · 伏微 $Tag (Windows 10/11 x64)

- **在线产品官网 / Website**: https://evanrar.github.io/Volti/
- **GitHub Releases**: https://github.com/EvanRar/Volti/releases/tag/$Tag
$changelogSection
### 发行文件说明 / Artifacts
- ``Volti-Setup-$Tag-x64.exe`` — 简体中文 / English 双语安装版（Per-User 免 UAC 权限，推荐）
- ``Volti-$Tag-x64-portable.zip`` — 绿色便携压缩包
- ``volti.exe`` — 单文件便携主程序（内置 Gitee / GitHub 双源自动更新与 SHA-256 校验）
- ``SHA256SUMS.txt`` — 构建文件 SHA-256 校验清单
"@

$payloadObj = [ordered]@{
    access_token     = $token
    tag_name         = $Tag
    name             = "Volti · 伏微 $Tag"
    body             = $releaseNotes
    target_commitish = "main"
    prerelease       = $false
}
$payloadJson = $payloadObj | ConvertTo-Json -Depth 4 -Compress

Write-Host "Creating Gitee release for '$Tag'..."
$created = Invoke-GiteeCurl -Method "POST" -Url "$baseApi/releases" -JsonBody $payloadJson
if ($created.ExitCode -ne 0 -or ($created.Status -notmatch "^2\d\d$")) {
    throw "Failed to create Gitee release (HTTP $($created.Status)): $($created.Body)"
}
$createdObj = $created.Body | ConvertFrom-Json
$releaseId = $createdObj.id
if (-not $releaseId) {
    throw "Gitee release response did not include release id: $($created.Body)"
}
Write-Host "Created Gitee release id=$releaseId."

$expectedFiles = @(
    "Volti-Setup-$Tag-x64.exe",
    "Volti-$Tag-x64-portable.zip",
    "volti.exe",
    "SHA256SUMS.txt"
)

foreach ($fileName in $expectedFiles) {
    $fullPath = Join-Path (Resolve-Path $DistDir).Path $fileName
    if (-not (Test-Path $fullPath)) {
        throw "Missing expected release artifact: $fullPath"
    }
    Write-Host "Uploading $fileName to Gitee release $releaseId..."
    $up = Invoke-GiteeCurl -Method "POST" -Url "$baseApi/releases/$releaseId/attach_files" -UploadFile $fullPath
    if ($up.ExitCode -ne 0 -or ($up.Status -notmatch "^2\d\d$")) {
        throw "Failed uploading $fileName to Gitee (HTTP $($up.Status)): $($up.Body)"
    }
    Write-Host "Uploaded $fileName (HTTP $($up.Status))."
}

Write-Host "Gitee release $Tag published successfully."
