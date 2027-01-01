$ErrorActionPreference = 'Continue'
git config --global --add safe.directory '*'
rustup target add x86_64-pc-windows-msvc
rustc -vV
if (Get-Command Set-DisplayResolution -ErrorAction SilentlyContinue) { Set-DisplayResolution -Width 1920 -Height 1080 -Force }
Get-CimInstance Win32_VideoController | Format-List Name, CurrentHorizontalResolution, CurrentVerticalResolution
Get-CimInstance Win32_Processor | Format-List Name, NumberOfLogicalProcessors
# Le schermate di benvenuto dei browser non sono quello che si prova qui.
foreach ($b in 'Microsoft\Edge', 'Google\Chrome') {
    $k = "HKLM:\SOFTWARE\Policies\$b"; New-Item $k -Force | Out-Null
    foreach ($v in @{ HideFirstRunExperience = 1; TranslateEnabled = 0; BrowserSignin = 0; PromotionalTabsEnabled = 0; DefaultBrowserSettingEnabled = 0; PrivacySandboxPromptEnabled = 0 }.GetEnumerator()) { New-ItemProperty $k $v.Key -Value $v.Value -PropertyType DWord -Force | Out-Null }
}
$f = 'C:\Program Files\Mozilla Firefox\distribution'; New-Item -ItemType Directory $f -Force | Out-Null
'{"policies":{"SkipTermsOfUse":true,"DontCheckDefaultBrowser":true,"OverrideFirstRunPage":"","TranslateEnabled":false,"DisableTelemetry":true}}' | Out-File "$f\policies.json" -Encoding ascii
$c = "$env:LOCALAPPDATA\Google\Chrome\User Data"; New-Item -ItemType Directory $c -Force | Out-Null; New-Item "$c\First Run" -ItemType File -Force | Out-Null
'{"distribution":{"skip_first_run_ui":true,"show_welcome_page":false,"import_bookmarks":false},"browser":{"has_seen_welcome_page":true}}' | Out-File 'C:\Program Files\Google\Chrome\Application\initial_preferences' -Encoding ascii
New-Item 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' -Force | Out-Null; New-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' DisablePrivacyExperience -Value 1 -PropertyType DWord -Force | Out-Null
