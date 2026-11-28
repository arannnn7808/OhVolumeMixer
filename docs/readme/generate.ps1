$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$data = Join-Path $PSScriptRoot "languages.txt"

$languages = [ordered]@{}
$current = $null
foreach ($line in Get-Content $data -Encoding UTF8) {
  if ($line -match '^\[(.+)\]$') { $current = $Matches[1]; $languages[$current] = @{}; continue }
  if ($current -and $line -match '^([A-Z0-9_]+)=(.*)$') { $languages[$current][$Matches[1]] = $Matches[2] }
}

$template = @'
<p align="center">
  <img src="{{ICON}}" width="96" alt="OhVolumeMixer">
</p>

<h1 align="center">OhVolumeMixer</h1>

<p align="center">
  <a href="{{DOWNLOAD_URL}}"><img src="{{BADGE_URL}}" alt="{{BADGE}}"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-{{VERSION}}-0A84FF?style=for-the-badge&labelColor=1F2328" alt="Version {{VERSION}}">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&labelColor=1F2328" alt="Windows 10 | 11">
  <img src="https://img.shields.io/badge/languages-21-8957E5?style=for-the-badge&labelColor=1F2328" alt="21 languages">
  <img src="https://img.shields.io/badge/Rust-B7410E?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
</p>

<p align="center">
{{FLAGS}}
</p>

<p align="center">{{TAGLINE}}</p>

<p align="center">
  <img src="{{IMAGES}}/osd.png" alt="OhVolumeMixer">
</p>

## {{H_FEATURES}}

- {{F1}}
- {{F2}}
- {{F3}}
- {{F4}}
- {{F5}}

## {{H_DOWNLOAD}}

{{DOWNLOAD}}

## {{H_SCREENSHOTS}}

<p align="center">
  <img src="{{IMAGES}}/shortcuts.png" width="49%" alt="">
  <img src="{{IMAGES}}/appearance.png" width="49%" alt="">
</p>

## {{H_CREDITS}}

{{FONTS}}: [Inter](https://github.com/rsms/inter), [Manrope](https://github.com/sharanda/manrope), [Nunito](https://github.com/googlefonts/nunito), [Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans), [Outfit](https://github.com/Outfitio/Outfit-Fonts) &middot; [SIL Open Font License 1.1]({{LICENSE}})
'@

$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$arrow = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="white" d="M12 3a1 1 0 0 1 1 1v9.59l3.3-3.3a1 1 0 1 1 1.4 1.42l-5 5a1 1 0 0 1-1.4 0l-5-5a1 1 0 1 1 1.4-1.42l3.3 3.3V4a1 1 0 0 1 1-1zM5 19h14a1 1 0 1 1 0 2H5a1 1 0 1 1 0-2z"/></svg>'
$logo = 'data:image/svg%2bxml;base64,' + [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($arrow))
$setup = 'releases/latest/download/OhVolumeMixer-Setup.exe'

function BadgeUrl($text) {
  $escaped = [Uri]::EscapeDataString($text.Replace('-', '--').Replace('_', '__'))
  "https://img.shields.io/badge/$escaped-0A84FF?style=for-the-badge&logo=$logo"
}

function Flags($fromRoot) {
  $items = foreach ($code in $languages.Keys) {
    $lang = $languages[$code]
    $link = if ($code -eq 'en') {
      if ($fromRoot) { 'README.md' } else { '../../README.md' }
    } elseif ($fromRoot) { "docs/i18n/README.$code.md" } else { "README.$code.md" }
    "  <a href=`"$link`"><img src=`"$($lang['FLAG'])`" height=`"20`" alt=`"$($lang['NAME'])`" title=`"$($lang['NAME'])`"></a>"
  }
  $items -join "`n"
}

function Render($code, $fromRoot) {
  $lang = $languages[$code]
  $paths = if ($fromRoot) {
    @{ ICON = 'assets/icon/ohvolumemixer.png'; IMAGES = 'docs/images'; RELEASES = '../../releases'; LICENSE = 'assets/fonts' }
  } else {
    @{ ICON = '../../assets/icon/ohvolumemixer.png'; IMAGES = '../images'; RELEASES = '../../../../releases'; LICENSE = '../../assets/fonts' }
  }
  $prefix = if ($fromRoot) { '../../' } else { '../../../../' }
  $paths['DOWNLOAD_URL'] = $prefix + $setup
  $paths['BADGE_URL'] = BadgeUrl $lang['BADGE']
  $paths['VERSION'] = $version
  $text = $template.Replace('{{FLAGS}}', (Flags $fromRoot))
  $text = $text.Replace('{{BADGE_URL}}', $paths['BADGE_URL'])
  foreach ($key in $lang.Keys) { $text = $text.Replace("{{$key}}", $lang[$key]) }
  foreach ($key in $paths.Keys) { $text = $text.Replace("{{$key}}", $paths[$key]) }
  if ($text -match '\{\{[A-Z0-9_]+\}\}') { throw "Unreplaced token in $code : $($Matches[0])" }
  $text
}

$utf8 = New-Object System.Text.UTF8Encoding $false
New-Item -ItemType Directory -Force "$root\docs\i18n" | Out-Null
[System.IO.File]::WriteAllText("$root\README.md", (Render 'en' $true), $utf8)
foreach ($code in $languages.Keys) {
  if ($code -eq 'en') { continue }
  [System.IO.File]::WriteAllText("$root\docs\i18n\README.$code.md", (Render $code $false), $utf8)
}
